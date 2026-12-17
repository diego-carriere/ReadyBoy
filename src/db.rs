//! SQLite storage: settings, finished games and their answers.
//! Any failure disables saving and is reported on stderr; the game stays playable.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::types::Value;
use rusqlite::{Connection, TransactionBehavior, params};

use crate::game::{Answer, Settings};
use crate::stats::{NOTES, StatsData, StatsGame, Tally};

pub const HISTORY_LIMIT: usize = 500;
pub const MAX_PRESETS: usize = 16;
/// The presets a new database starts with: (name, clef, low, high); all streams, third, 2 min, normal speed.
pub const DEFAULT_PRESETS: [(&str, usize, u8, u8, u8, u8); 12] = [
    ("easy G", 0, 16, 22, 40, 0), ("medium G", 0, 16, 28, 20, 0), ("hard G", 0, 12, 32, 10, 10),
    ("easy F", 1, 10, 16, 40, 0), ("medium F", 1, 4, 16, 20, 0), ("hard F", 1, 0, 20, 10, 10),
    ("easy G+F", 2, 12, 19, 40, 0), ("medium G+F", 2, 4, 28, 20, 0), ("hard G+F", 2, 0, 32, 10, 10),
    ("expert G", 0, 12, 32, 10, 30), ("expert F", 1, 0, 20, 10, 30), ("expert G+F", 2, 0, 32, 10, 30),
];
/// Presets of the first nine entries of `DEFAULT_PRESETS` existed before schema 4: it gives them their shares.
const OLD_PRESETS: usize = 9;

/// A record: (score, time in ms for a page game, notes on the page for a melody page: the length of those pages
/// varies, so they are ranked by right answers over notes).
pub type Best = (i32, Option<i64>, Option<i32>);

/// Rank of a game of the `games` table: its score, or for a melody page its share of right answers.
const RANK: &str = "CASE WHEN melody = 1 AND kind = 1 THEN score * 1.0 / NULLIF((SELECT COUNT(*) FROM answers WHERE game_id = games.id), 0) ELSE score END";

const SCHEMA_V1: &str = "
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE games (
        id INTEGER PRIMARY KEY,
        started_at INTEGER NOT NULL,
        clef INTEGER NOT NULL,
        low INTEGER NOT NULL, high INTEGER NOT NULL,
        interval INTEGER NOT NULL,
        duration_ms INTEGER NOT NULL,
        max_speed INTEGER NOT NULL,
        score INTEGER NOT NULL,
        finished INTEGER NOT NULL
    );
    CREATE TABLE answers (
        game_id INTEGER NOT NULL REFERENCES games(id),
        seq INTEGER NOT NULL,
        note INTEGER NOT NULL,
        key INTEGER,
        correct INTEGER NOT NULL,
        response_ms INTEGER,
        PRIMARY KEY (game_id, seq)
    );
    CREATE INDEX games_by_settings ON games (finished, clef, low, high, interval, duration_ms, max_speed, score);
    PRAGMA user_version = 1;";

/// Version 2: page games. Old games are stream games (kind 0); `elapsed_ms` is the time a page game took.
const MIGRATE_V2: &str = "
    ALTER TABLE games ADD COLUMN kind INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE games ADD COLUMN elapsed_ms INTEGER;
    DROP INDEX games_by_settings;
    CREATE INDEX games_by_settings ON games (finished, kind, clef, low, high, interval, duration_ms, max_speed, score);
    PRAGMA user_version = 2;";

/// Version 3: named presets; games point to theirs (NULL = custom). Records start afresh (the user's choice).
/// `DEFAULT_PRESETS` are inserted after it, in the same transaction.
const MIGRATE_V3: &str = "
    CREATE TABLE presets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        kind INTEGER NOT NULL, clef INTEGER NOT NULL,
        low INTEGER NOT NULL, high INTEGER NOT NULL,
        interval INTEGER NOT NULL,
        duration_ms INTEGER NOT NULL,
        max_speed INTEGER NOT NULL
    );
    DELETE FROM answers;
    DELETE FROM games;
    ALTER TABLE games ADD COLUMN preset_id INTEGER REFERENCES presets(id);
    DROP INDEX games_by_settings;
    CREATE INDEX games_by_settings ON games (finished, preset_id, kind, clef, low, high, interval, duration_ms, max_speed, score);
    PRAGMA user_version = 3;";

/// Schema 4: the shares of half and eighth notes. Games before it were all quarter notes, hence the 0 defaults.
const MIGRATE_V4: &str = "
    ALTER TABLE presets ADD COLUMN half INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE presets ADD COLUMN eighth INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE games ADD COLUMN half INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE games ADD COLUMN eighth INTEGER NOT NULL DEFAULT 0;
    DROP INDEX games_by_settings;
    CREATE INDEX games_by_settings ON games (finished, preset_id, kind, clef, low, high, interval, half, eighth, duration_ms, max_speed, score);
    PRAGMA user_version = 4;";

/// Schema 5: games and presets can play tunes of the collection instead of random notes.
const MIGRATE_V5: &str = "
    ALTER TABLE presets ADD COLUMN melody INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE games ADD COLUMN melody INTEGER NOT NULL DEFAULT 0;
    DROP INDEX games_by_settings;
    CREATE INDEX games_by_settings ON games (finished, preset_id, kind, clef, low, high, interval, half, eighth, melody, duration_ms, max_speed, score);
    PRAGMA user_version = 5;";

/// Schema 6: abandoned games are no longer saved, and the ones already saved go.
const MIGRATE_V6: &str = "
    DELETE FROM answers WHERE game_id IN (SELECT id FROM games WHERE finished = 0);
    DELETE FROM games WHERE finished = 0;
    PRAGMA user_version = 6;";

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: i64,
    pub name: String,
    pub settings: Settings,
}

fn default_settings(&(_, clef, low, high, half, eighth): &(&str, usize, u8, u8, u8, u8)) -> Settings {
    Settings { clef, low, high, half, eighth, ..Settings::default() }
}

fn default_presets() -> Vec<Preset> {
    let ids = 1..;
    ids.zip(DEFAULT_PRESETS.iter()).map(|(id, p)| Preset { id, name: p.0.into(), settings: default_settings(p) }).collect()
}

/// `conn` is `None` when nothing is saved. Settings and presets are read from caches, loaded once and written
/// through, so the frame loop never queries the database (and still works with saving disabled).
pub struct Db {
    conn: Option<Connection>,
    cache: RefCell<HashMap<String, i64>>,
    presets: RefCell<Vec<Preset>>,
    /// Next id of a preset added without a database: above every id ever given, so none is reused.
    next_id: Cell<i64>,
}

pub struct GameRecord<'a> {
    pub started_at: i64,
    pub settings: Settings,
    pub score: i32,
    pub finished: bool,
    pub answers: &'a [Answer],
    /// Time a page game took; `None` for a stream game.
    pub elapsed_ms: Option<i64>,
    /// `None` for a custom game.
    pub preset_id: Option<i64>,
}

pub struct HistoryRow {
    /// Local day number of the start, as in `StatsGame::day`.
    pub epoch_day: i64,
    /// The preset's id; `None` for a custom game.
    pub preset_id: Option<i64>,
    /// Notes answered: the length of a finished page.
    pub total: i32,
    pub month: u8,
    pub day: u8,
    pub time: String,
    pub settings: Settings,
    pub score: i32,
    pub finished: bool,
    pub elapsed_ms: Option<i64>,
    /// The oldest of the best finished games of its preset, or at these settings for a custom game.
    pub record: bool,
    /// The preset's name; `None` for a custom game.
    pub preset: Option<String>,
}

pub(crate) fn warn(msg: impl std::fmt::Display) {
    crate::platform::log(&msg.to_string());
}

/// Warns on an error, so a failed query reads as "no data".
fn logged<T>(r: rusqlite::Result<T>) -> Option<T> {
    r.map_err(|e| warn(format!("database error: {e}"))).ok()
}

/// `$XDG_DATA_HOME/readyboy/readyboy.db` when that is absolute, else under `$HOME/.local/share`.
#[cfg_attr(target_os = "android", allow(dead_code))] // the Android path comes from `platform`
pub fn data_path(xdg_data_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let base = match xdg_data_home.map(PathBuf::from).filter(|p| p.is_absolute()) {
        Some(p) => p,
        None => PathBuf::from(home.filter(|h| !h.is_empty())?).join(".local/share"),
    };
    Some(base.join("readyboy").join("readyboy.db"))
}

/// Moves the database saved under the former name (`solfaread/solfaread.db`) to `path`, once.
fn migrate_from_solfaread(path: &Path) {
    let old = path.parent().map(|d| d.with_file_name("solfaread").join("solfaread.db"));
    if let Some(old) = old.filter(|o| !path.exists() && o.exists()) {
        let moved = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::rename(&old, path));
        if let Err(e) = moved { warn(format!("cannot move the old database: {e}")) }
    }
}

/// An integer from the database in the range of its target type: garbage never wraps or panics.
fn narrow<T: TryFrom<i64>>(v: Option<i64>, min: i64, max: i64, default: T) -> T {
    v.and_then(|v| T::try_from(v.clamp(min, max)).ok()).unwrap_or(default)
}

fn settings_from([kind, clef, low, high, interval, duration_ms, max_speed, half, eighth, melody]: [Option<i64>; 10]) -> Settings {
    let d = Settings::default();
    let (min, max) = (i64::from(i32::MIN), i64::from(i32::MAX));
    Settings {
        kind: narrow(kind, 0, 255, d.kind),
        clef: narrow(clef, 0, 255, d.clef),
        low: narrow(low, 0, 255, d.low),
        high: narrow(high, 0, 255, d.high),
        interval: narrow(interval, 0, 255, d.interval),
        duration_ms: narrow(duration_ms, min, max, d.duration_ms),
        max_speed: narrow(max_speed, min, max, d.max_speed),
        half: narrow(half, 0, 255, d.half),
        eighth: narrow(eighth, 0, 255, d.eighth),
        melody: narrow(melody, 0, 1, 0) != 0,
    }
    .clamped()
}

/// An integer column read leniently: anything else (text, blob, NULL) is `None`.
fn int(v: Value) -> Option<i64> {
    match v { Value::Integer(i) => Some(i), _ => None }
}

fn load_presets(c: &Connection) -> rusqlite::Result<Vec<Preset>> {
    let q = "SELECT id, name, kind, clef, low, high, interval, duration_ms, max_speed, half, eighth, melody FROM presets ORDER BY id";
    c.prepare(q)?
        .query_map([], |r| {
            let v = |i| r.get::<_, Value>(i).map(int);
            let name = match r.get::<_, Value>(1)? { Value::Text(t) => t, Value::Integer(i) => i.to_string(), _ => String::new() };
            Ok(Preset { id: r.get(0)?, name, settings: settings_from([v(2)?, v(3)?, v(4)?, v(5)?, v(6)?, v(7)?, v(8)?, v(9)?, v(10)?, v(11)?]) })
        })?
        .collect()
}

fn init(conn: &mut Connection) -> Result<(), Box<dyn std::error::Error>> {
    conn.busy_timeout(Duration::from_millis(1000))?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
        0 => tx.execute_batch(&[SCHEMA_V1, MIGRATE_V2, MIGRATE_V3, MIGRATE_V4, MIGRATE_V5, MIGRATE_V6].concat())?,
        1 => tx.execute_batch(&[MIGRATE_V2, MIGRATE_V3, MIGRATE_V4, MIGRATE_V5, MIGRATE_V6].concat())?,
        2 => tx.execute_batch(&[MIGRATE_V3, MIGRATE_V4, MIGRATE_V5, MIGRATE_V6].concat())?,
        3 => {
            tx.execute_batch(&[MIGRATE_V4, MIGRATE_V5, MIGRATE_V6].concat())?;
            // The nine presets of schema 3 get their shares, found by name (the player may have changed their notes);
            // the experts are new.
            for p in &DEFAULT_PRESETS[..OLD_PRESETS] {
                tx.execute("UPDATE presets SET half = ?1, eighth = ?2 WHERE name = ?3", params![p.4, p.5, p.0])?;
            }
            for p in &DEFAULT_PRESETS[OLD_PRESETS..] {
                insert_preset(&tx, None, p.0, &default_settings(p))?;
            }
            return Ok(tx.commit()?);
        }
        4 => {
            tx.execute_batch(&[MIGRATE_V5, MIGRATE_V6].concat())?;
            return Ok(tx.commit()?);
        }
        5 => {
            tx.execute_batch(MIGRATE_V6)?;
            return Ok(tx.commit()?);
        }
        6 => return Ok(tx.commit()?),
        v => return Err(format!("schema version {v} is newer than this game").into()),
    }
    for p in default_presets() {
        insert_preset(&tx, None, &p.name, &p.settings)?;
    }
    Ok(tx.commit()?)
}

/// `id` `None` lets SQLite number the row.
fn insert_preset(c: &Connection, id: Option<i64>, name: &str, s: &Settings) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO presets (id, name, kind, clef, low, high, interval, duration_ms, max_speed, half, eighth, melody) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![id, name, s.kind as i64, s.clef as i64, s.low, s.high, s.interval, s.duration_ms, s.max_speed, s.half, s.eighth, s.melody],
    )?;
    Ok(())
}

impl Db {
    fn new(conn: Option<Connection>) -> Db {
        let load = |c: &Connection| -> rusqlite::Result<Vec<(String, String)>> {
            c.prepare("SELECT key, value FROM settings")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
        };
        let rows = conn.as_ref().and_then(|c| logged(load(c))).unwrap_or_default();
        let cache = rows.into_iter().filter_map(|(k, v)| Some((k, v.trim().parse().ok()?))).collect();
        let presets = match &conn {
            Some(c) => logged(load_presets(c)).unwrap_or_default(),
            None => default_presets(),
        };
        // Above every id ever given, deleted ones included (AUTOINCREMENT's counter).
        let seq = |c: &Connection| c.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'presets'", [], |r| r.get::<_, i64>(0));
        let last = conn.as_ref().and_then(|c| seq(c).ok()).unwrap_or(0);
        let next_id = Cell::new(presets.iter().map(|p| p.id).max().unwrap_or(0).max(last) + 1);
        Db { conn, cache: RefCell::new(cache), presets: RefCell::new(presets), next_id }
    }

    pub fn open() -> Db {
        match crate::platform::db_path() {
            Some(path) => {
                migrate_from_solfaread(&path);
                Db::open_at(&path)
            }
            None => {
                warn("no data directory: nothing will be saved");
                Db::disabled()
            }
        }
    }

    pub fn open_at(path: &Path) -> Db {
        let open = || -> Result<Connection, Box<dyn std::error::Error>> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut conn = Connection::open(path)?;
            init(&mut conn)?;
            Ok(conn)
        };
        match open() {
            Ok(conn) => Db::new(Some(conn)),
            Err(e) => {
                warn(format!("cannot use {}, nothing will be saved: {e}", path.display()));
                Db::disabled()
            }
        }
    }

    pub fn disabled() -> Db {
        Db::new(None)
    }

    /// None when absent or not an integer.
    pub fn setting(&self, key: &str) -> Option<i64> {
        self.cache.borrow().get(key).copied()
    }

    pub fn set_setting(&self, key: &str, value: i64) {
        self.cache.borrow_mut().insert(key.to_owned(), value);
        if let Some(c) = &self.conn {
            logged(c.execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2)", params![key, value.to_string()]));
        }
    }

    pub fn flag(&self, key: &str) -> bool {
        self.setting(key).is_some_and(|v| v != 0)
    }

    pub fn flag_or(&self, key: &str, default: bool) -> bool {
        self.setting(key).map_or(default, |v| v != 0)
    }

    pub fn load_settings(&self) -> Settings {
        settings_from(["kind", "clef", "low", "high", "interval", "duration_ms", "max_speed", "half", "eighth", "melody"].map(|k| self.setting(k)))
    }

    /// One transaction: a single commit instead of nine.
    pub fn save_settings(&self, s: &Settings) {
        let rows = [("kind", s.kind as i64), ("clef", s.clef as i64), ("low", s.low.into()), ("high", s.high.into()), ("interval", s.interval.into()), ("duration_ms", s.duration_ms.into()), ("max_speed", s.max_speed.into()), ("half", s.half.into()), ("eighth", s.eighth.into()), ("melody", i64::from(s.melody))];
        self.cache.borrow_mut().extend(rows.map(|(k, v)| (k.to_owned(), v)));
        if let Some(c) = &self.conn {
            logged((|| {
                let tx = c.unchecked_transaction()?; // rolls back on drop if an insert fails
                for (k, v) in rows {
                    tx.execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2)", params![k, v.to_string()])?;
                }
                tx.commit()
            })());
        }
    }

    /// The game and its answers in one transaction; returns the game id.
    pub fn save_game(&self, g: &GameRecord) -> Option<i64> {
        let conn = self.conn.as_ref()?;
        let write = || -> rusqlite::Result<i64> {
            let tx = conn.unchecked_transaction()?;
            let s = &g.settings;
            tx.execute(
                "INSERT INTO games (started_at, clef, low, high, interval, duration_ms, max_speed, score, finished, kind, elapsed_ms, preset_id, half, eighth, melody) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![g.started_at, s.clef as i64, s.low, s.high, s.interval, s.duration_ms, s.max_speed, g.score, g.finished, s.kind as i64, g.elapsed_ms, g.preset_id, s.half, s.eighth, s.melody],
            )?;
            let id = tx.last_insert_rowid();
            {
                let mut ins = tx.prepare("INSERT INTO answers VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
                for (seq, a) in g.answers.iter().enumerate() {
                    ins.execute(params![id, seq as i64, a.note, a.key.map(|k| k as i64), a.correct, a.response_ms])?;
                }
            }
            tx.commit()?;
            Ok(id)
        };
        logged(write())
    }

    /// Best (score, time, page length) among finished games of `preset` (`None`: custom games) of the same kind at exactly these
    /// settings; page games ignore duration and speed (hidden in page mode). Ties on score (on the share of right
    /// answers for a melody page) go to the shorter time (always NULL in stream).
    pub fn best(&self, s: &Settings, preset: Option<i64>) -> Option<Best> {
        let q = format!("SELECT score, elapsed_ms, CASE WHEN melody = 1 AND kind = 1 THEN (SELECT COUNT(*) FROM answers WHERE game_id = games.id) END FROM games WHERE finished = 1 AND preset_id IS ?8 AND kind = ?7 AND clef = ?1 AND low = ?2
                 AND high = ?3 AND interval = ?4 AND half = ?9 AND eighth = ?10 AND melody = ?11 AND (kind = 1 OR (duration_ms = ?5 AND max_speed = ?6))
                 ORDER BY {RANK} DESC, elapsed_ms ASC LIMIT 1");
        let params = params![s.clef as i64, s.low, s.high, s.interval, s.duration_ms, s.max_speed, s.kind as i64, preset, s.half, s.eighth, s.melody];
        let row = self.conn.as_ref()?.query_row(&q, params, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)));
        logged(match row {
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            r => r.map(Some),
        })?
    }

    /// Newest first; `None` when the database is unavailable.
    pub fn history(&self, limit: usize) -> Option<Vec<HistoryRow>> {
        // Record ids are computed in one pass over the finished games, then matched with the newest rows.
        let q = format!("WITH best AS (
                    SELECT id FROM (SELECT id, ROW_NUMBER() OVER (
                        PARTITION BY preset_id, kind, clef, low, high, interval, half, eighth, melody,
                            CASE kind WHEN 0 THEN duration_ms END, CASE kind WHEN 0 THEN max_speed END
                        ORDER BY {RANK} DESC, elapsed_ms ASC, started_at ASC, id ASC) AS rn
                        FROM games WHERE finished = 1) WHERE rn = 1),
                 recent AS (SELECT * FROM games ORDER BY started_at DESC, id DESC LIMIT ?1)
                 SELECT CAST(strftime('%m', g.started_at, 'unixepoch', 'localtime') AS INTEGER),
                    CAST(strftime('%d', g.started_at, 'unixepoch', 'localtime') AS INTEGER),
                    strftime('%H:%M', g.started_at, 'unixepoch', 'localtime'),
                    g.kind, g.clef, g.low, g.high, g.interval, g.duration_ms, g.max_speed, g.score, g.finished,
                    g.id IN (SELECT id FROM best), g.elapsed_ms, p.name, g.half, g.eighth, g.melody, (SELECT COUNT(*) FROM answers WHERE game_id = g.id),
                    CAST(strftime('%s', date(g.started_at, 'unixepoch', 'localtime')) AS INTEGER) / 86400, g.preset_id
                 FROM recent g LEFT JOIN presets p ON p.id = g.preset_id ORDER BY g.started_at DESC, g.id DESC");
        let conn = self.conn.as_ref()?;
        let read = || -> rusqlite::Result<Vec<HistoryRow>> {
            conn.prepare(&q)?
                .query_map([limit.min(HISTORY_LIMIT) as i64], |r| {
                    let int = |i| r.get::<_, Option<i64>>(i);
                    Ok(HistoryRow {
                        total: narrow(int(18)?, 0, i64::from(i32::MAX), 0),
                        epoch_day: int(19)?.unwrap_or(0),
                        preset_id: int(20)?,
                        month: narrow(int(0)?, 0, 255, 0),
                        day: narrow(int(1)?, 0, 255, 0),
                        time: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        settings: settings_from([int(3)?, int(4)?, int(5)?, int(6)?, int(7)?, int(8)?, int(9)?, int(15)?, int(16)?, int(17)?]),
                        score: narrow(int(10)?, i64::from(i32::MIN), i64::from(i32::MAX), 0),
                        finished: int(11)? == Some(1),
                        record: int(12)? == Some(1),
                        elapsed_ms: int(13)?,
                        preset: r.get::<_, Value>(14).map(|v| match v { Value::Text(t) => Some(t), _ => None })?,
                    })
                })?
                .collect()
        };
        logged(read())
    }

    /// Every game as the Progress tab needs it, oldest first, with today's day number: days are SQLite's local
    /// days since 1970-01-01. `None` when the database is unavailable.
    pub fn stats_data(&self) -> Option<StatsData> {
        let q = "SELECT CAST(strftime('%s', date(started_at, 'unixepoch', 'localtime')) AS INTEGER) / 86400,
                    preset_id, kind, score, finished, elapsed_ms, duration_ms, id, clef
                 FROM games WHERE date(started_at, 'unixepoch', 'localtime') IS NOT NULL ORDER BY started_at, id";
        let conn = self.conn.as_ref()?;
        let read = || -> rusqlite::Result<StatsData> {
            let today = conn.query_row("SELECT CAST(strftime('%s', date('now', 'localtime')) AS INTEGER) / 86400", [], |r| r.get(0))?;
            let mut ids = Vec::new();
            let mut games = conn
                .prepare(q)?
                .query_map([], |r| {
                    let int = |i| r.get::<_, Value>(i).map(int);
                    ids.push(int(7)?.unwrap_or(-1));
                    Ok(StatsGame {
                        day: int(0)?.unwrap_or(0),
                        preset: int(1)?,
                        kind: narrow(int(2)?, 0, 255, 0),
                        score: narrow(int(3)?, i64::from(i32::MIN), i64::from(i32::MAX), 0),
                        finished: int(4)? == Some(1),
                        elapsed_ms: int(5)?,
                        duration_ms: int(6)?.unwrap_or(0),
                        clef: narrow(int(8)?, 0, 2, 0) as usize,
                        notes: [Tally::default(); NOTES],
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            // A never-answered note is no row: `seen` counts every answer, wrong ones and misses alike. Per pitch.
            let index: HashMap<i64, usize> = ids.into_iter().enumerate().map(|(i, id)| (id, i)).collect();
            let mut per_note = conn.prepare(
                "SELECT game_id, note, COUNT(*), SUM(correct = 0), SUM(response_ms), COUNT(response_ms) FROM answers GROUP BY game_id, note",
            )?;
            let mut rows = per_note.query([])?;
            while let Some(r) = rows.next()? {
                let int = |i| r.get::<_, Value>(i).map(int);
                let (Some(i), Some(note)) = (int(0)?.and_then(|id| index.get(&id).copied()), int(1)?.filter(|n| (0..NOTES as i64).contains(n))) else { continue };
                let t = &mut games[i].notes[note as usize];
                let to_u32 = |v: Option<i64>| u32::try_from(v.unwrap_or(0)).unwrap_or(0);
                t.seen += to_u32(int(2)?);
                t.wrong += to_u32(int(3)?);
                t.ms_sum += int(4)?.unwrap_or(0);
                t.ms_n += to_u32(int(5)?);
            }
            Ok(StatsData { today, games })
        };
        logged(read())
    }

    /// In creation order.
    pub fn presets(&self) -> Vec<Preset> {
        self.presets.borrow().clone()
    }

    /// The new preset's id; `None` once there are `MAX_PRESETS`.
    pub fn add_preset(&self, name: &str, s: &Settings) -> Option<i64> {
        if self.presets.borrow().len() >= MAX_PRESETS {
            return None;
        }
        // The id is chosen here, not by SQLite, so the cache and the file agree even after a failed insert.
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        if let Some(c) = &self.conn {
            logged(insert_preset(c, Some(id), name, s));
        }
        self.presets.borrow_mut().push(Preset { id, name: name.into(), settings: *s });
        Some(id)
    }

    /// Whether a built-in preset is missing (by name) and there is room to add it back.
    pub fn can_restore_presets(&self) -> bool {
        let presets = self.presets.borrow();
        presets.len() < MAX_PRESETS && DEFAULT_PRESETS.iter().any(|d| !presets.iter().any(|p| p.name == d.0))
    }

    /// Adds back the built-in presets no preset is named after, while there is room; returns how many.
    pub fn restore_presets(&self) -> usize {
        let missing: Vec<_> = DEFAULT_PRESETS.iter().filter(|d| !self.presets.borrow().iter().any(|p| p.name == d.0)).collect();
        missing.into_iter().take_while(|d| self.add_preset(d.0, &default_settings(d)).is_some()).count()
    }

    pub fn rename_preset(&self, id: i64, name: &str) {
        if let Some(p) = self.presets.borrow_mut().iter_mut().find(|p| p.id == id) {
            p.name = name.into();
        }
        if let Some(c) = &self.conn {
            logged(c.execute("UPDATE presets SET name = ?2 WHERE id = ?1", params![id, name]));
        }
    }

    /// Games of the preset; 0 with saving disabled, `None` when the count fails (the caller
    /// must then not take it for 0: "set" would delete games unconfirmed).
    pub fn preset_games(&self, id: i64) -> Option<i64> {
        let count = |c: &Connection| c.query_row("SELECT COUNT(*) FROM games WHERE preset_id = ?1", [id], |r| r.get(0));
        match &self.conn {
            Some(c) => logged(count(c)),
            None => Some(0),
        }
    }

    /// Gives the preset new settings and deletes its games and their answers, in one transaction.
    pub fn overwrite_preset(&self, id: i64, s: &Settings) {
        if let Some(p) = self.presets.borrow_mut().iter_mut().find(|p| p.id == id) {
            p.settings = *s;
        }
        if let Some(c) = &self.conn {
            logged((|| {
                let tx = c.unchecked_transaction()?;
                tx.execute("DELETE FROM answers WHERE game_id IN (SELECT id FROM games WHERE preset_id = ?1)", [id])?;
                tx.execute("DELETE FROM games WHERE preset_id = ?1", [id])?;
                tx.execute(
                    "UPDATE presets SET kind = ?2, clef = ?3, low = ?4, high = ?5, interval = ?6, duration_ms = ?7, max_speed = ?8, half = ?9, eighth = ?10, melody = ?11 WHERE id = ?1",
                    params![id, s.kind as i64, s.clef as i64, s.low, s.high, s.interval, s.duration_ms, s.max_speed, s.half, s.eighth, s.melody],
                )?;
                tx.commit()
            })());
        }
    }

    /// Deletes the preset; its games stay, as custom games.
    pub fn delete_preset(&self, id: i64) {
        self.presets.borrow_mut().retain(|p| p.id != id);
        if let Some(c) = &self.conn {
            logged((|| {
                let tx = c.unchecked_transaction()?;
                tx.execute("UPDATE games SET preset_id = NULL WHERE preset_id = ?1", [id])?;
                tx.execute("DELETE FROM presets WHERE id = ?1", [id])?;
                tx.commit()
            })());
        }
    }
}

#[cfg(test)]
fn memory() -> Db {
    let mut conn = Connection::open_in_memory().unwrap();
    init(&mut conn).unwrap();
    Db::new(Some(conn))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::PAGE;
    use crate::stats::Tally;

    #[test]
    fn flag_or_uses_the_default_only_when_missing() {
        let db = Db::disabled();
        assert!(db.flag_or("voice", true));
        db.set_setting("voice", 0);
        assert!(!db.flag_or("voice", true));
        assert!(db.flag_or("midi", true) && db.flag_or("midi_octave", true));
    }

    fn rec(t: i64, s: Settings, score: i32, finished: bool) -> GameRecord<'static> {
        GameRecord { started_at: t, settings: s, score, finished, answers: &[], elapsed_ms: None, preset_id: None }
    }

    fn temp(name: &str) -> PathBuf { std::env::temp_dir().join(format!("readyboy-{}-{name}.db", std::process::id())) }
    fn cleanup(p: &Path) { for ext in ["", "-journal", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{ext}", p.display())); } }

    fn version(db: &Db) -> i64 {
        db.conn.as_ref().unwrap().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
    }

    fn count(db: &Db, table: &str) -> i64 {
        db.conn.as_ref().unwrap().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn fresh_db_is_version_6() {
        let db = memory();
        assert_eq!(version(&db), 6);
        let presets = db.presets();
        assert_eq!(presets.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), DEFAULT_PRESETS.map(|p| p.0));
        assert_eq!(presets[0].settings, Settings::default());
        let s = presets[7].settings;
        assert_eq!((s.kind, s.clef, s.low, s.high, s.interval, s.duration_ms, s.max_speed), (0, 2, 4, 28, 2, 120_000, 240));
        assert_eq!((s.half, s.eighth), (20, 0));
        assert_eq!((presets[9].name.as_str(), presets[9].settings.half, presets[9].settings.eighth), ("expert G", 10, 30));
        assert!(presets.iter().all(|p| p.settings == p.settings.clamped()));
    }

    /// A database file at an older schema, with one game and one answer.
    fn old_db(name: &str, schema: &[&str]) -> PathBuf {
        let p = temp(name);
        cleanup(&p);
        let c = rusqlite::Connection::open(&p).unwrap();
        for s in schema { c.execute_batch(s).unwrap(); }
        c.execute("INSERT INTO games (started_at, clef, low, high, interval, duration_ms, max_speed, score, finished) VALUES (5, 0, 16, 22, 2, 120000, 240, 37, 1)", []).unwrap();
        c.execute("INSERT INTO answers VALUES (1, 0, 16, 0, 1, 800)", []).unwrap();
        p
    }

    #[test]
    fn migration_from_v2_drops_games() {
        let p = old_db("v2", &[SCHEMA_V1, MIGRATE_V2]);
        let db = Db::open_at(&p);
        assert_eq!((version(&db), db.presets().len(), count(&db, "games"), count(&db, "answers")), (6, 12, 0, 0));
        assert!(db.history(10).unwrap().is_empty());
        drop(db);
        assert_eq!(Db::open_at(&p).presets().len(), 12); // a second open does not migrate again
        cleanup(&p);
    }

    #[test]
    fn migration_from_v1_drops_games() {
        let p = old_db("v1", &[SCHEMA_V1]);
        let db = Db::open_at(&p);
        assert_eq!((version(&db), db.presets().len(), count(&db, "games"), count(&db, "answers")), (6, 12, 0, 0));
        cleanup(&p);
    }

    fn played(t: i64, s: Settings, score: i32, preset_id: Option<i64>) -> GameRecord<'static> {
        GameRecord { preset_id, ..rec(t, s, score, true) }
    }

    #[test]
    fn preset_and_custom_records_stay_apart() {
        let db = memory();
        let s = Settings::default();
        db.save_game(&played(1, s, 30, Some(1)));
        db.save_game(&played(2, s, 50, None));
        assert_eq!(db.best(&s, Some(1)), Some((30, None, None)));
        assert_eq!(db.best(&s, None), Some((50, None, None)));
        let twin = db.add_preset("twin", &s).unwrap();
        assert_eq!(db.best(&s, Some(twin)), None);
    }

    #[test]
    fn overwrite_deletes_only_its_games() {
        let db = memory();
        let s = Settings::default();
        let answer = [Answer { note: 16, key: Some(0), correct: true, response_ms: Some(500) }];
        let mine = db.save_game(&GameRecord { answers: &answer, ..played(1, s, 30, Some(1)) }).unwrap();
        let other = db.save_game(&GameRecord { answers: &answer, ..played(2, db.presets()[1].settings, 20, Some(2)) }).unwrap();
        let new = Settings { interval: 4, ..s };
        db.overwrite_preset(1, &new);
        assert_eq!(db.preset_games(1), Some(0));
        let answers = |id: i64| db.conn.as_ref().unwrap().query_row("SELECT COUNT(*) FROM answers WHERE game_id = ?1", [id], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((answers(mine), answers(other)), (0, 1));
        assert_eq!(db.preset_games(2), Some(1));
        assert_eq!(db.presets()[0].settings, new);
    }

    #[test]
    fn stats_data_lists_every_game_by_local_day() {
        let db = memory();
        let s = Settings::default();
        let noon = 86_400 * 10 + 43_200; // the same local day in any time zone within ±11 h
        db.save_game(&played(noon, s, 40, Some(1)));
        db.save_game(&rec(noon + 60, s, 7, true));
        db.save_game(&GameRecord { elapsed_ms: Some(30_000), preset_id: Some(2), ..rec(noon + 120, s, 3, false) });
        let d = db.stats_data().unwrap();
        assert!(d.today > 20_000);
        let g = |preset, score, finished, elapsed_ms| StatsGame { day: 10, preset, kind: 0, score, finished, elapsed_ms, duration_ms: 120_000, clef: 0, notes: [Tally::default(); NOTES] };
        assert_eq!(d.games, [g(Some(1), 40, true, None), g(None, 7, true, None), g(Some(2), 3, false, Some(30_000))]);
        assert!(Db::disabled().stats_data().is_none());
    }

    #[test]
    fn stats_data_tallies_answers_per_pitch() {
        let db = memory();
        let a = |note, key, correct, response_ms| Answer { note, key, correct, response_ms };
        // Do in two octaves (notes 2 and 9, kept apart), one Re answered wrong, one Do missed.
        let answers = [a(2, Some(0), true, Some(800)), a(9, Some(0), true, Some(1200)), a(3, Some(0), false, Some(500)), a(2, None, false, None)];
        db.save_game(&GameRecord { answers: &answers, ..played(86_400 * 10 + 43_200, Settings::default(), 2, Some(1)) });
        db.save_game(&played(86_400 * 10 + 43_300, Settings::default(), 0, Some(1)));
        let d = db.stats_data().unwrap();
        let n = &d.games[0].notes;
        assert_eq!((n[2], n[9], n[3]), (Tally { seen: 2, wrong: 1, ms_sum: 800, ms_n: 1 }, Tally { seen: 1, wrong: 0, ms_sum: 1200, ms_n: 1 }, Tally { seen: 1, wrong: 1, ms_sum: 500, ms_n: 1 }));
        assert!(n.iter().enumerate().all(|(i, t)| [2, 3, 9].contains(&i) || *t == Tally::default()));
        assert_eq!(d.games[1].notes, [Tally::default(); NOTES]);
    }

    #[test]
    fn played_time_of_an_abandoned_game_changes_no_record() {
        let db = memory();
        let s = Settings::default();
        db.save_game(&played(1, s, 30, Some(1)));
        db.save_game(&GameRecord { elapsed_ms: Some(30_000), ..rec(2, s, 99, false) });
        assert_eq!(db.best(&s, Some(1)), Some((30, None, None)));
        assert_eq!(db.best(&s, None), None);
        assert!(db.history(10).unwrap().iter().filter(|r| r.record).count() == 1);
    }

    #[test]
    fn delete_keeps_games_as_custom() {
        let db = memory();
        let s = Settings::default();
        db.save_game(&played(1, s, 40, Some(1)));
        db.delete_preset(1);
        assert_eq!(db.presets().len(), 11);
        assert!(db.presets().iter().all(|p| p.id != 1));
        assert_eq!(db.best(&s, None), Some((40, None, None)));
        assert_eq!(db.history(10).unwrap()[0].preset, None);
    }

    #[test]
    fn add_rename_count() {
        let p = temp("presets");
        cleanup(&p);
        let db = Db::open_at(&p);
        let s = Settings { interval: 5, ..Settings::default() };
        let id = db.add_preset("mine", &s).unwrap();
        assert_eq!(db.presets().last().map(|p| (p.id, p.name.as_str(), p.settings)), Some((id, "mine", s)));
        db.rename_preset(id, "ours");
        assert_eq!(db.presets().last().unwrap().name, "ours");
        db.save_game(&GameRecord { finished: false, ..played(1, s, 3, Some(id)) });
        assert_eq!(db.preset_games(id), Some(1));
        drop(db);
        let db = Db::open_at(&p);
        assert_eq!(db.presets().last().map(|p| (p.id, p.name.clone(), p.settings)), Some((id, "ours".into(), s)));
        for i in 0..MAX_PRESETS - 13 { assert!(db.add_preset(&format!("p{i}"), &s).is_some()); }
        assert_eq!(db.presets().len(), MAX_PRESETS);
        assert_eq!(db.add_preset("one too many", &s), None);
        cleanup(&p);
    }

    #[test]
    fn restore_adds_back_the_missing_built_ins_up_to_the_cap() {
        for db in [memory(), Db::disabled()] {
            assert!(!db.can_restore_presets());
            let ids: Vec<_> = db.presets().iter().take(2).map(|p| p.id).collect();
            for id in ids { db.delete_preset(id); }
            let mine = db.add_preset("mine", &Settings::default()).unwrap();
            assert!(db.can_restore_presets());
            assert_eq!(db.restore_presets(), 2);
            let names: Vec<_> = db.presets().iter().map(|p| p.name.clone()).collect();
            assert_eq!(names.len(), DEFAULT_PRESETS.len() + 1);
            assert!(names.iter().filter(|n| *n == "easy G").count() == 1 && db.presets().iter().any(|p| p.id == mine));
            assert_eq!(db.restore_presets(), 0);
            // With no room, nothing is added back.
            db.delete_preset(mine);
            db.rename_preset(db.presets()[0].id, "other");
            for i in 0..MAX_PRESETS - DEFAULT_PRESETS.len() { db.add_preset(&format!("p{i}"), &Settings::default()); }
            assert!(!db.can_restore_presets());
            assert_eq!(db.restore_presets(), 0);
        }
    }

    #[test]
    fn preset_ids_are_not_reused() {
        for db in [memory(), Db::disabled()] {
            let s = Settings::default();
            let a = db.add_preset("a", &s).unwrap();
            db.delete_preset(a);
            assert!(db.add_preset("b", &s).unwrap() > a);
        }
    }

    #[test]
    fn cache_and_file_ids_stay_in_step_after_a_failed_write() {
        let p = temp("preset-lock");
        cleanup(&p);
        let db = Db::open_at(&p);
        let s = Settings::default();
        let lock = rusqlite::Connection::open(&p).unwrap();
        lock.execute_batch("BEGIN EXCLUSIVE").unwrap();
        assert_eq!(db.preset_games(1), None); // the count fails: "set" must not take it for 0
        let lost = db.add_preset("lost", &s).unwrap(); // the insert fails: session only
        lock.execute_batch("COMMIT").unwrap();
        let kept = db.add_preset("kept", &s).unwrap();
        assert!(kept > lost);
        assert_eq!(db.preset_games(1), Some(0));
        drop(db);
        let reopened = Db::open_at(&p);
        let kept_row = reopened.presets().into_iter().find(|p| p.name == "kept").unwrap();
        assert_eq!(kept_row.id, kept);
        assert!(reopened.add_preset("next", &s).unwrap() > kept); // never the session-only id either
        cleanup(&p);
    }

    #[test]
    fn presets_work_without_a_database() {
        let db = Db::disabled();
        assert_eq!(db.presets().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), DEFAULT_PRESETS.map(|p| p.0));
        let s = Settings { interval: 6, ..Settings::default() };
        let id = db.add_preset("x", &s).unwrap();
        db.rename_preset(id, "y");
        db.overwrite_preset(1, &s);
        db.delete_preset(2);
        let names: Vec<String> = db.presets().into_iter().map(|p| p.name).collect();
        assert_eq!((names.len(), names[0].as_str(), names.last().unwrap().as_str()), (12, "easy G", "y"));
        assert_eq!(db.presets()[0].settings, s);
        assert_eq!(db.preset_games(1), Some(0));
    }

    #[test]
    fn garbage_presets_load_clamped() {
        let p = temp("garbage-presets");
        cleanup(&p);
        drop(Db::open_at(&p));
        let c = rusqlite::Connection::open(&p).unwrap();
        // NOT NULL forbids a NULL name: a hand-edited file can still hold a blob or a number there.
        c.execute("INSERT INTO presets (name, kind, clef, low, high, interval, duration_ms, max_speed, half, eighth) VALUES (x'00ff', 7, 9, 200, -4, 0, -1, 99999, 250, -5)", []).unwrap();
        c.execute("INSERT INTO presets (name, kind, clef, low, high, interval, duration_ms, max_speed) VALUES (42, 'a', 'b', 'c', 'd', 'e', 'f', 'g')", []).unwrap();
        drop(c);
        let db = Db::open_at(&p);
        let presets = db.presets();
        assert_eq!(presets.len(), 14);
        for g in &presets[12..] { assert_eq!(g.settings, g.settings.clamped()); }
        cleanup(&p);
    }

    #[test]
    fn history_rows_carry_preset_names() {
        let db = memory();
        let s = Settings::default();
        db.save_game(&played(1, s, 30, Some(1)));
        db.save_game(&played(2, s, 20, None));
        let rows: Vec<(Option<String>, bool)> = db.history(10).unwrap().into_iter().map(|r| (r.preset, r.record)).collect();
        assert_eq!(rows, [(None, true), (Some("easy G".into()), true)]);
    }

    #[test]
    fn failed_migration_disables_saving() {
        for v in [1, 2] {
            let p = temp(&format!("v{v}-broken"));
            cleanup(&p);
            rusqlite::Connection::open(&p).unwrap().execute_batch(&format!("PRAGMA user_version = {v}")).unwrap();
            let before = std::fs::read(&p).unwrap();
            assert!(Db::open_at(&p).conn.is_none());
            assert_eq!(std::fs::read(&p).unwrap(), before);
            cleanup(&p);
        }
    }

    fn page(t: i64, s: Settings, score: i32, ms: i64) -> GameRecord<'static> {
        GameRecord { elapsed_ms: Some(ms), ..rec(t, Settings { kind: PAGE, ..s }, score, true) }
    }

    #[test]
    fn page_best_ranks_score_then_time() {
        let db = memory();
        let s = Settings::default();
        let p = Settings { kind: PAGE, ..s };
        db.save_game(&rec(1, s, 30, true));
        db.save_game(&page(2, s, 39, 60_000));
        db.save_game(&page(3, s, 40, 90_000));
        assert_eq!(db.best(&p, None), Some((40, Some(90_000), None)));
        db.save_game(&page(4, s, 40, 80_000));
        assert_eq!(db.best(&p, None), Some((40, Some(80_000), None)));
        assert_eq!(db.best(&s, None), Some((30, None, None)));
        // Duration and speed are hidden in page mode: they do not split page records.
        assert_eq!(db.best(&Settings { duration_ms: 30_000, max_speed: 144, ..p }, None), Some((40, Some(80_000), None)));
        assert_eq!(db.best(&Settings { interval: 3, ..p }, None), None);
    }

    /// A finished melody page of `total` notes, `right` of them right.
    fn save_melody_page(db: &Db, t: i64, right: usize, total: usize, ms: i64) {
        let answers: Vec<Answer> = (0..total).map(|i| Answer { note: 16, key: Some(0), correct: i < right, response_ms: Some(500) }).collect();
        let s = Settings { kind: PAGE, melody: true, ..Settings::default() };
        db.save_game(&GameRecord { started_at: t, settings: s, score: right as i32, finished: true, answers: &answers, elapsed_ms: Some(ms), preset_id: None }).unwrap();
    }

    #[test]
    fn melody_pages_are_ranked_by_ratio_then_time() {
        let db = memory();
        let p = Settings { kind: PAGE, melody: true, ..Settings::default() };
        save_melody_page(&db, 1, 130, 165, 100_000); // 0.79
        assert_eq!(db.best(&p, None), Some((130, Some(100_000), Some(165))));
        save_melody_page(&db, 2, 120, 120, 90_000); // 1.0: fewer right answers, but a better page
        assert_eq!(db.best(&p, None), Some((120, Some(90_000), Some(120))));
        save_melody_page(&db, 3, 100, 100, 80_000); // the same ratio, a shorter time
        assert_eq!(db.best(&p, None), Some((100, Some(80_000), Some(100))));
        let rows = db.history(10).unwrap();
        assert_eq!(rows.iter().map(|r| (r.score, r.total, r.record)).collect::<Vec<_>>(), [(100, 100, true), (120, 120, false), (130, 165, false)]);
        // Random pages keep ranking by right answers, and carry no page length.
        let r = Settings { melody: false, ..p };
        db.save_game(&page(4, r, 40, 90_000));
        assert_eq!(db.best(&r, None), Some((40, Some(90_000), None)));
    }

    #[test]
    fn page_history_rows() {
        let db = memory();
        let s = Settings::default();
        db.save_game(&page(1, s, 40, 90_000)); db.save_game(&page(2, Settings { duration_ms: 60_000, ..s }, 40, 80_000)); db.save_game(&rec(3, s, 40, true));
        let rows: Vec<(usize, Option<i64>, bool)> = db.history(10).unwrap().iter().map(|r| (r.settings.kind, r.elapsed_ms, r.record)).collect();
        assert_eq!(rows, [(0, None, true), (PAGE, Some(80_000), true), (PAGE, Some(90_000), false)]);
    }

    #[test]
    fn settings_default_when_missing_or_garbage() {
        let db = memory();
        assert_eq!(db.load_settings(), Settings::default());
        db.set_setting("interval", 99);
        assert_eq!(db.load_settings().interval, 7);
        db.set_setting("half", 250);
        db.set_setting("eighth", -5);
        let s = db.load_settings();
        assert_eq!((s.half, s.eighth, s.quarter()), (100, 0, 0));
        // Shares that overflow 100 together are cut back, half notes first kept.
        db.set_setting("half", 70);
        db.set_setting("eighth", 60);
        let s = db.load_settings();
        assert_eq!((s.half, s.eighth), (70, 30));
    }

    #[test]
    fn garbage_stored_setting_reads_as_default() {
        let p = temp("garbage-setting");
        drop(Db::open_at(&p));
        rusqlite::Connection::open(&p).unwrap().execute("INSERT INTO settings VALUES ('low', 'abc'), ('high', '30')", []).unwrap();
        let s = Db::open_at(&p).load_settings();
        assert_eq!((s.low, s.high), (Settings::default().low, 30));
        cleanup(&p);
    }

    #[test]
    fn settings_survive_reopen_and_work_without_a_database() {
        let p = temp("reopen");
        Db::open_at(&p).set_setting("mute", 1);
        assert!(Db::open_at(&p).flag("mute"));
        cleanup(&p);
        let off = Db::disabled();
        off.set_setting("mute", 1);
        assert!(off.flag("mute"));
        assert!(!off.flag("mute_duck"));
    }

    #[test]
    fn history_scales_to_thousands_of_games() {
        let db = memory();
        let tx = db.conn.as_ref().unwrap().unchecked_transaction().unwrap();
        {
            let mut ins = tx.prepare("INSERT INTO games (started_at, clef, low, high, interval, duration_ms, max_speed, score, finished) VALUES (?1, 0, 16, 22, 2, 120000, 240, ?2, 1)").unwrap();
            for t in 0..5000 { ins.execute([t, t % 97]).unwrap(); }
        }
        tx.commit().unwrap();
        let t = std::time::Instant::now();
        let rows = db.history(500).unwrap();
        assert_eq!(rows.len(), 500);
        assert!(t.elapsed().as_millis() < 1000, "history took {:?}", t.elapsed());
        assert_eq!(rows.iter().filter(|r| r.record).count(), 0); // the oldest best game (t = 96) is not among the 500 newest
        assert_eq!(db.best(&Settings { half: 0, ..Settings::default() }, None), Some((96, None, None)));
    }

    #[test]
    fn extreme_setting_values_are_tamed() {
        let db = memory();
        for v in [i64::MIN, i64::MAX, -1, 256, 4_294_967_296] {
            for k in ["kind", "clef", "low", "high", "interval", "duration_ms", "max_speed", "half", "eighth", "melody"] { db.set_setting(k, v); }
            let s = db.load_settings();
            assert_eq!(s, s.clamped());
        }
    }

    #[test]
    fn game_roundtrip() {
        let db = memory();
        let answers = [Answer { note: 16, key: Some(0), correct: true, response_ms: Some(812) },
                       Answer { note: 18, key: None, correct: false, response_ms: None }];
        let id = db.save_game(&GameRecord { started_at: 1_764_511_331, settings: Settings::default(), score: 1, finished: true, answers: &answers, elapsed_ms: None, preset_id: None }).unwrap();
        let rows = db.history(10).unwrap();
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!((r.settings, r.score, r.finished, r.record), (Settings::default(), 1, true, true));
        assert!((1..=12).contains(&r.month) && (1..=31).contains(&r.day) && r.time.len() == 5);
        let n: i64 = db.conn.as_ref().unwrap().query_row("SELECT COUNT(*) FROM answers WHERE game_id = ?1", [id], |x| x.get(0)).unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn best_counts_finished_identical_settings_only() {
        let db = memory();
        let s = Settings::default();
        let other = Settings { interval: 3, ..s };
        db.save_game(&rec(1, s, 30, true)); db.save_game(&rec(2, s, 50, false)); db.save_game(&rec(3, other, 40, true));
        assert_eq!(db.best(&s, None), Some((30, None, None)));
        assert_eq!(db.best(&other, None), Some((40, None, None)));
        assert_eq!(db.best(&Settings { duration_ms: 60_000, ..s }, None), None);
        // The note values are part of the game: other shares, other records.
        assert_eq!(db.best(&Settings { eighth: 10, half: 30, ..s }, None), None);
        db.save_game(&rec(4, Settings { eighth: 10, half: 30, ..s }, 20, true));
        assert_eq!(db.best(&Settings { eighth: 10, half: 30, ..s }, None), Some((20, None, None)));
        assert_eq!(db.best(&s, None), Some((30, None, None)));
        let shares: Vec<(u8, u8, bool)> = db.history(10).unwrap().iter().map(|r| (r.settings.half, r.settings.eighth, r.record)).collect();
        assert_eq!(shares[0], (30, 10, true));
    }

    #[test]
    fn melody_round_trips() {
        let p = temp("melody");
        cleanup(&p);
        let s = Settings { melody: true, ..Settings::default() };
        let db = Db::open_at(&p);
        let id = db.add_preset("tunes", &s).unwrap();
        db.save_settings(&s);
        drop(db);
        let db = Db::open_at(&p);
        assert!(db.load_settings().melody);
        assert_eq!(db.presets().iter().find(|x| x.id == id).map(|x| x.settings), Some(s));
        assert!(db.presets().iter().filter(|x| x.id != id).all(|x| !x.settings.melody));
        db.overwrite_preset(id, &Settings::default());
        drop(db);
        assert!(!Db::open_at(&p).presets().iter().any(|x| x.settings.melody));
        cleanup(&p);
    }

    #[test]
    fn best_separates_melody_games() {
        let db = memory();
        let s = Settings::default();
        let m = Settings { melody: true, ..s };
        db.save_game(&rec(1, s, 30, true));
        assert_eq!(db.best(&m, None), None);
        db.save_game(&rec(2, m, 20, true));
        assert_eq!((db.best(&s, None), db.best(&m, None)), (Some((30, None, None)), Some((20, None, None))));
        let rows: Vec<(bool, bool)> = db.history(10).unwrap().iter().map(|r| (r.settings.melody, r.record)).collect();
        assert_eq!(rows, [(true, true), (false, true)]);
    }

    #[test]
    fn upgrade_from_v4_keeps_games_without_melody() {
        let p = old_db("v4", &[SCHEMA_V1, MIGRATE_V2, MIGRATE_V3, MIGRATE_V4]);
        let c = rusqlite::Connection::open(&p).unwrap();
        c.execute("INSERT INTO presets (name, kind, clef, low, high, interval, duration_ms, max_speed) VALUES ('mine', 0, 0, 12, 20, 3, 60000, 192)", []).unwrap();
        c.execute("UPDATE games SET preset_id = 1", []).unwrap();
        drop(c);
        let db = Db::open_at(&p);
        assert_eq!((version(&db), count(&db, "games"), count(&db, "answers")), (6, 1, 1));
        assert!(db.presets().iter().all(|x| !x.settings.melody));
        let rows = db.history(10).unwrap();
        assert_eq!((rows.len(), rows[0].settings.melody, rows[0].score), (1, false, 37));
        drop(db);
        assert_eq!(version(&Db::open_at(&p)), 6); // a second open does not migrate again
        cleanup(&p);
    }

    #[test]
    fn upgrade_from_v5_drops_abandoned_games() {
        let p = old_db("v5", &[SCHEMA_V1, MIGRATE_V2, MIGRATE_V3, MIGRATE_V4, MIGRATE_V5]);
        let c = rusqlite::Connection::open(&p).unwrap();
        c.execute("INSERT INTO games (started_at, clef, low, high, interval, duration_ms, max_speed, score, finished) VALUES (6, 0, 16, 22, 2, 120000, 240, 9, 0)", []).unwrap();
        c.execute("INSERT INTO answers VALUES (2, 0, 16, 0, 1, 800)", []).unwrap();
        drop(c);
        let db = Db::open_at(&p);
        assert_eq!((version(&db), count(&db, "games"), count(&db, "answers")), (6, 1, 1));
        assert!(db.history(10).unwrap().iter().all(|r| r.finished));
        cleanup(&p);
    }

    #[test]
    fn upgrade_from_v3_gives_the_shares() {
        let p = temp("upgrade-v3");
        cleanup(&p);
        let c = rusqlite::Connection::open(&p).unwrap();
        c.execute_batch(&[SCHEMA_V1, MIGRATE_V2, MIGRATE_V3].concat()).unwrap();
        for (i, (name, clef, low, high, _, _)) in DEFAULT_PRESETS[..OLD_PRESETS].iter().enumerate() {
            // A preset the player renamed is not a built-in any more.
            let name = if i == 3 { "my easy F" } else { name };
            // The player narrowed "medium F" by one note: it is still a built-in by name.
            let high = if i == 4 { high - 1 } else { *high };
            c.execute("INSERT INTO presets (name, kind, clef, low, high, interval, duration_ms, max_speed) VALUES (?1, 0, ?2, ?3, ?4, 2, 120000, 240)", params![name, *clef as i64, low, high]).unwrap();
        }
        c.execute("INSERT INTO presets (name, kind, clef, low, high, interval, duration_ms, max_speed) VALUES ('mine', 0, 0, 12, 20, 3, 60000, 192)", []).unwrap();
        c.execute("INSERT INTO games (started_at, clef, low, high, interval, duration_ms, max_speed, score, finished, preset_id) VALUES (5, 0, 16, 22, 2, 120000, 240, 37, 1, 1)", []).unwrap();
        drop(c);
        let db = Db::open_at(&p);
        assert_eq!(version(&db), 6);
        let shares: Vec<(String, u8, u8)> = db.presets().into_iter().map(|p| (p.name, p.settings.half, p.settings.eighth)).collect();
        let want = |n: &str, h, e| (n.to_string(), h, e);
        assert_eq!(shares[0], want("easy G", 40, 0));
        assert_eq!(shares[2], want("hard G", 10, 10));
        assert_eq!(shares[3], want("my easy F", 0, 0));
        assert_eq!(shares[4], want("medium F", 20, 0));
        assert_eq!(shares[9], want("mine", 0, 0));
        assert_eq!(shares[10..], [want("expert G", 10, 30), want("expert F", 10, 30), want("expert G+F", 10, 30)]);
        // The old game stays, as quarter notes only: it no longer counts for the preset's new shares.
        let rows = db.history(10).unwrap();
        assert_eq!((rows.len(), rows[0].settings.half, rows[0].settings.eighth, rows[0].preset.as_deref()), (1, 0, 0, Some("easy G")));
        assert_eq!(db.best(&db.presets()[0].settings, Some(1)), None);
        assert_eq!(db.best(&Settings { half: 0, ..db.presets()[0].settings }, Some(1)), Some((37, None, None)));
        drop(db);
        assert_eq!(Db::open_at(&p).presets().len(), 13); // a second open does not migrate again
        cleanup(&p);
    }

    #[test]
    fn record_flag_marks_oldest_best() {
        let db = memory();
        let s = Settings::default();
        db.save_game(&rec(1, s, 42, true)); db.save_game(&rec(2, s, 42, true)); db.save_game(&rec(3, s, 30, true)); db.save_game(&rec(4, s, 99, false));
        let flags: Vec<(i32, bool)> = db.history(10).unwrap().iter().map(|r| (r.score, r.record)).collect();
        assert_eq!(flags, [(99, false), (30, false), (42, false), (42, true)]);
    }

    #[test]
    fn history_is_limited_newest_first() {
        let db = memory();
        for t in 0..30 { db.save_game(&rec(t, Settings::default(), t as i32, true)); }
        let scores: Vec<i32> = db.history(10).unwrap().iter().map(|r| r.score).collect();
        assert_eq!(scores, (20..30).rev().collect::<Vec<_>>());
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings { kind: PAGE, clef: 2, low: 3, high: 29, interval: 2, duration_ms: 90_000, max_speed: 300, half: 30, eighth: 20, melody: false };
        for db in [memory(), Db::disabled()] {
            assert_ne!(db.load_settings(), s);
            db.save_settings(&s);
            assert_eq!(db.load_settings(), s);
        }
    }

    #[test]
    fn garbage_file_disables_saving() {
        let p = temp("garbage");
        std::fs::write(&p, b"not a database at all, really").unwrap();
        let db = Db::open_at(&p);
        assert!(db.conn.is_none());
        assert_eq!(db.save_game(&rec(1, Settings::default(), 1, true)), None);
        assert!(db.history(10).is_none());
        assert_eq!(std::fs::read(&p).unwrap(), b"not a database at all, really");
        cleanup(&p);
    }

    #[test]
    fn newer_schema_disables_saving() {
        let p = temp("newer");
        rusqlite::Connection::open(&p).unwrap().execute_batch("PRAGMA user_version = 7").unwrap();
        assert!(Db::open_at(&p).conn.is_none());
        cleanup(&p);
    }

    #[test]
    fn locked_db_gives_up_quickly() {
        let p = temp("locked");
        let a = Db::open_at(&p);
        a.conn.as_ref().unwrap().execute_batch("BEGIN EXCLUSIVE").unwrap();
        let t = std::time::Instant::now();
        let b = Db::open_at(&p); // giving up already here (disabled) is also a success
        assert_eq!(b.save_game(&rec(1, Settings::default(), 1, true)), None);
        assert!(t.elapsed().as_secs() < 3);
        cleanup(&p);
    }

    #[test]
    fn old_database_is_moved_once() {
        let root = std::env::temp_dir().join(format!("readyboy-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let old = root.join("solfaread/solfaread.db");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "old").unwrap();
        let new = root.join("readyboy/readyboy.db");
        migrate_from_solfaread(&new);
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "old");
        assert!(!old.exists());
        std::fs::write(&old, "again").unwrap();
        migrate_from_solfaread(&new);
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn data_path_rules() {
        let p = |x: Option<&str>, h: Option<&str>| data_path(x.map(Into::into), h.map(Into::into));
        assert_eq!(p(Some("/x"), Some("/h")), Some("/x/readyboy/readyboy.db".into()));
        assert_eq!(p(Some("rel"), Some("/h")), Some("/h/.local/share/readyboy/readyboy.db".into()));
        assert_eq!(p(Some(""), Some("/h")), Some("/h/.local/share/readyboy/readyboy.db".into()));
        assert_eq!(p(None, Some("")), None);
        assert_eq!(p(None, None), None);
    }
}
