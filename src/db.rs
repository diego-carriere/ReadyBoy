//! SQLite storage: settings, finished or abandoned games and their answers.
//! Any failure disables saving and is reported on stderr; the game stays playable.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior, params};

use crate::game::{Answer, Settings};

pub const HISTORY_LIMIT: usize = 500;

/// A record: (score, time in ms, page games only).
pub type Best = (i32, Option<i64>);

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

/// `conn` is `None` when nothing is saved. Settings are read from `cache`, loaded once and written through,
/// so the frame loop never queries the database (and still works with saving disabled).
pub struct Db {
    conn: Option<Connection>,
    cache: RefCell<HashMap<String, i64>>,
}

pub struct GameRecord<'a> {
    pub started_at: i64,
    pub settings: Settings,
    pub score: i32,
    pub finished: bool,
    pub answers: &'a [Answer],
    /// Time a page game took; `None` for a stream game.
    pub elapsed_ms: Option<i64>,
}

pub struct HistoryRow {
    pub month: u8,
    pub day: u8,
    pub time: String,
    pub settings: Settings,
    pub score: i32,
    pub finished: bool,
    pub elapsed_ms: Option<i64>,
    /// The oldest of the best finished games at these settings.
    pub record: bool,
}

pub(crate) fn warn(msg: impl std::fmt::Display) {
    let _ = writeln!(std::io::stderr(), "readyboy: {msg}");
}

/// Warns on an error, so a failed query reads as "no data".
fn logged<T>(r: rusqlite::Result<T>) -> Option<T> {
    r.map_err(|e| warn(format!("database error: {e}"))).ok()
}

/// `$XDG_DATA_HOME/readyboy/readyboy.db` when that is absolute, else under `$HOME/.local/share`.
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

fn settings_from([kind, clef, low, high, interval, duration_ms, max_speed]: [Option<i64>; 7]) -> Settings {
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
    }
    .clamped()
}

fn init(conn: &mut Connection) -> Result<(), Box<dyn std::error::Error>> {
    conn.busy_timeout(Duration::from_millis(1000))?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
        0 => {
            tx.execute_batch(SCHEMA_V1)?;
            tx.execute_batch(MIGRATE_V2)?;
        }
        1 => tx.execute_batch(MIGRATE_V2)?,
        2 => {}
        v => return Err(format!("schema version {v} is newer than this game").into()),
    }
    Ok(tx.commit()?)
}

impl Db {
    fn new(conn: Option<Connection>) -> Db {
        let load = |c: &Connection| -> rusqlite::Result<Vec<(String, String)>> {
            c.prepare("SELECT key, value FROM settings")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
        };
        let rows = conn.as_ref().and_then(|c| logged(load(c))).unwrap_or_default();
        let cache = rows.into_iter().filter_map(|(k, v)| Some((k, v.trim().parse().ok()?))).collect();
        Db { conn, cache: RefCell::new(cache) }
    }

    pub fn open() -> Db {
        match data_path(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME")) {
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
        settings_from(["kind", "clef", "low", "high", "interval", "duration_ms", "max_speed"].map(|k| self.setting(k)))
    }

    /// One transaction: a single commit instead of seven.
    pub fn save_settings(&self, s: &Settings) {
        let rows = [("kind", s.kind as i64), ("clef", s.clef as i64), ("low", s.low.into()), ("high", s.high.into()), ("interval", s.interval.into()), ("duration_ms", s.duration_ms.into()), ("max_speed", s.max_speed.into())];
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
                "INSERT INTO games (started_at, clef, low, high, interval, duration_ms, max_speed, score, finished, kind, elapsed_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![g.started_at, s.clef as i64, s.low, s.high, s.interval, s.duration_ms, s.max_speed, g.score, g.finished, s.kind as i64, g.elapsed_ms],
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

    /// Best (score, time) among finished games of the same kind at exactly these settings; page games ignore
    /// duration and speed (hidden in page mode). Ties on score go to the shorter time (always NULL in stream).
    pub fn best(&self, s: &Settings) -> Option<Best> {
        let q = "SELECT score, elapsed_ms FROM games WHERE finished = 1 AND kind = ?7 AND clef = ?1 AND low = ?2 AND high = ?3
                 AND interval = ?4 AND (kind = 1 OR (duration_ms = ?5 AND max_speed = ?6)) ORDER BY score DESC, elapsed_ms ASC LIMIT 1";
        let params = params![s.clef as i64, s.low, s.high, s.interval, s.duration_ms, s.max_speed, s.kind as i64];
        let row = self.conn.as_ref()?.query_row(q, params, |r| Ok((r.get(0)?, r.get(1)?)));
        logged(match row {
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            r => r.map(Some),
        })?
    }

    /// Newest first; `None` when the database is unavailable.
    pub fn history(&self, limit: usize) -> Option<Vec<HistoryRow>> {
        // Record ids are computed in one pass over the finished games, then matched with the newest rows.
        let q = "WITH best AS (
                    SELECT id FROM (SELECT id, ROW_NUMBER() OVER (
                        PARTITION BY kind, clef, low, high, interval,
                            CASE kind WHEN 0 THEN duration_ms END, CASE kind WHEN 0 THEN max_speed END
                        ORDER BY score DESC, elapsed_ms ASC, started_at ASC, id ASC) AS rn
                        FROM games WHERE finished = 1) WHERE rn = 1),
                 recent AS (SELECT * FROM games ORDER BY started_at DESC, id DESC LIMIT ?1)
                 SELECT CAST(strftime('%m', g.started_at, 'unixepoch', 'localtime') AS INTEGER),
                    CAST(strftime('%d', g.started_at, 'unixepoch', 'localtime') AS INTEGER),
                    strftime('%H:%M', g.started_at, 'unixepoch', 'localtime'),
                    g.kind, g.clef, g.low, g.high, g.interval, g.duration_ms, g.max_speed, g.score, g.finished,
                    g.id IN (SELECT id FROM best), g.elapsed_ms
                 FROM recent g ORDER BY g.started_at DESC, g.id DESC";
        let conn = self.conn.as_ref()?;
        let read = || -> rusqlite::Result<Vec<HistoryRow>> {
            conn.prepare(q)?
                .query_map([limit.min(HISTORY_LIMIT) as i64], |r| {
                    let int = |i| r.get::<_, Option<i64>>(i);
                    Ok(HistoryRow {
                        month: narrow(int(0)?, 0, 255, 0),
                        day: narrow(int(1)?, 0, 255, 0),
                        time: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        settings: settings_from([int(3)?, int(4)?, int(5)?, int(6)?, int(7)?, int(8)?, int(9)?]),
                        score: narrow(int(10)?, i64::from(i32::MIN), i64::from(i32::MAX), 0),
                        finished: int(11)? == Some(1),
                        record: int(12)? == Some(1),
                        elapsed_ms: int(13)?,
                    })
                })?
                .collect()
        };
        logged(read())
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

    #[test]
    fn flag_or_uses_the_default_only_when_missing() {
        let db = Db::disabled();
        assert!(db.flag_or("voice", true));
        db.set_setting("voice", 0);
        assert!(!db.flag_or("voice", true));
    }

    fn rec(t: i64, s: Settings, score: i32, finished: bool) -> GameRecord<'static> {
        GameRecord { started_at: t, settings: s, score, finished, answers: &[], elapsed_ms: None }
    }

    fn temp(name: &str) -> PathBuf { std::env::temp_dir().join(format!("readyboy-{}-{name}.db", std::process::id())) }
    fn cleanup(p: &Path) { for ext in ["", "-journal", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{ext}", p.display())); } }

    #[test]
    fn fresh_db_is_version_2() {
        let db = memory();
        let c = db.conn.as_ref().unwrap();
        assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('settings', 'games', 'answers')", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 3);
    }

    #[test]
    fn migration_from_v1_keeps_stream_games() {
        let p = temp("v1");
        let c = rusqlite::Connection::open(&p).unwrap();
        c.execute_batch(SCHEMA_V1).unwrap();
        c.execute("INSERT INTO games (started_at, clef, low, high, interval, duration_ms, max_speed, score, finished) VALUES (5, 0, 16, 22, 2, 120000, 240, 37, 1)", []).unwrap();
        drop(c);
        let db = Db::open_at(&p);
        let v: i64 = db.conn.as_ref().unwrap().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 2);
        let rows = db.history(10).unwrap();
        assert_eq!((rows[0].settings.kind, rows[0].elapsed_ms, rows[0].record), (0, None, true));
        assert_eq!(db.best(&Settings::default()), Some((37, None)));
        assert_eq!(db.best(&Settings { kind: PAGE, ..Settings::default() }), None);
        drop(db);
        assert_eq!(Db::open_at(&p).history(10).unwrap().len(), 1); // a second open does not migrate again
        cleanup(&p);
    }

    #[test]
    fn failed_migration_disables_saving() {
        let p = temp("v1-broken");
        rusqlite::Connection::open(&p).unwrap().execute_batch("PRAGMA user_version = 1").unwrap();
        assert!(Db::open_at(&p).conn.is_none());
        cleanup(&p);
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
        assert_eq!(db.best(&p), Some((40, Some(90_000))));
        db.save_game(&page(4, s, 40, 80_000));
        assert_eq!(db.best(&p), Some((40, Some(80_000))));
        assert_eq!(db.best(&s), Some((30, None)));
        // Duration and speed are hidden in page mode: they do not split page records.
        assert_eq!(db.best(&Settings { duration_ms: 30_000, max_speed: 144, ..p }), Some((40, Some(80_000))));
        assert_eq!(db.best(&Settings { interval: 3, ..p }), None);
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
        assert_eq!(db.best(&Settings::default()), Some((96, None)));
    }

    #[test]
    fn extreme_setting_values_are_tamed() {
        let db = memory();
        for v in [i64::MIN, i64::MAX, -1, 256, 4_294_967_296] {
            for k in ["kind", "clef", "low", "high", "interval", "duration_ms", "max_speed"] { db.set_setting(k, v); }
            let s = db.load_settings();
            assert_eq!(s, s.clamped());
        }
    }

    #[test]
    fn game_roundtrip() {
        let db = memory();
        let answers = [Answer { note: 16, key: Some(0), correct: true, response_ms: Some(812) },
                       Answer { note: 18, key: None, correct: false, response_ms: None }];
        let id = db.save_game(&GameRecord { started_at: 1_764_511_331, settings: Settings::default(), score: 1, finished: true, answers: &answers, elapsed_ms: None }).unwrap();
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
        assert_eq!(db.best(&s), Some((30, None)));
        assert_eq!(db.best(&other), Some((40, None)));
        assert_eq!(db.best(&Settings { duration_ms: 60_000, ..s }), None);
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
        let s = Settings { kind: PAGE, clef: 2, low: 3, high: 29, interval: 2, duration_ms: 90_000, max_speed: 300 };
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
        rusqlite::Connection::open(&p).unwrap().execute_batch("PRAGMA user_version = 99").unwrap();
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
