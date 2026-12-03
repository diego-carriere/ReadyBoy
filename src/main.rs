mod game;
mod i18n;
mod db;
mod record;
mod staff;
mod start;
mod ui;
mod voice;
mod vosk_engine;

use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound, stop_sound};
use macroquad::miniquad::conf::{Icon, Platform};
use macroquad::prelude::*;

use db::{Db, GameRecord, HistoryRow};
use game::{Answer, Game, SOLFEGE, SPACING, START_X, Settings};
use i18n::Tr;
use staff::draw_zone;
use start::{Start, TEMPOS, start_screen, tempo_index};
use ui::*;
use voice::Voice;

/// The speech engine. To swap it, implement `voice::SpeechEngine` in a new file and point this at its loader.
const ENGINE: voice::MakeEngine = vosk_engine::load;

macro_rules! sounds {
    ($($n:literal)*) => { [$(include_bytes!(concat!("../assets/n", $n, ".ogg")) as &[u8],)* include_bytes!("../assets/coin.wav")] };
}
/// The 33 piano notes (index = note), then the duck heard on a wrong answer.
const SOUNDS: [&[u8]; 34] = sounds!(
    "00" "01" "02" "03" "04" "05" "06" "07" "08" "09" "10" "11" "12" "13" "14" "15" "16"
    "17" "18" "19" "20" "21" "22" "23" "24" "25" "26" "27" "28" "29" "30" "31" "32"
);
const DUCK: usize = 33;

fn window_conf() -> Conf {
    Conf {
        window_title: "ReadyBoy".to_owned(),
        window_width: 1280,
        window_height: 720,
        window_resizable: true,
        high_dpi: true,
        icon: Some(Icon {
            small: *include_bytes!("../assets/icon16.rgba"),
            medium: *include_bytes!("../assets/icon32.rgba"),
            big: *include_bytes!("../assets/icon64.rgba"),
        }),
        platform: Platform {
            swap_interval: Some(1),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Game screen geometry in pixels: top bar, staff band and the row of seven note buttons.
struct GameLayout {
    top: Rect,
    band: Rect,
    keys: Rect,
    /// Pixels per staff unit.
    ratio: f32,
}

fn game_layout(w: f32, h: f32, both: bool) -> GameLayout {
    let u = unit(w, h);
    let (m, gap) = (18.0 * u, 9.0 * u);
    let top = Rect::new(m, m, (w - 2.0 * m).max(0.0), 32.0 * u);
    let kw = (w - 2.0 * m).max(0.0);
    let kh = (0.16 * h).min(0.75 * kw / 7.0);
    let keys = Rect::new(m, (h - m - kh).max(0.0), kw, kh);
    let by = top.bottom() + gap;
    let band = Rect::new(m, by, kw, (keys.y - gap - by).max(1.0));
    // Capped so that a narrow window still shows the start bar and two notes.
    let ratio = (band.h / if both { 200.0 } else { 100.0 }).min(w / (START_X + 2.0 * SPACING));
    GameLayout { top, band, keys, ratio }
}

/// "m:ss", rounded up to the next second.
fn remaining_label(ms: f64) -> String {
    let s = (ms.max(0.0) / 1000.0).ceil() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn time_bar_alarm(remaining_ms: f64) -> bool {
    remaining_ms < 10_000.0
}

struct Assets {
    fonts: Fonts,
    sounds: Vec<Sound>,
    last: Option<usize>,
    /// Volume of the answer sounds (notes and duck).
    volume: f32,
    /// One looped beat per tempo of `TEMPOS`, apart from `sounds` so that no answer cuts it.
    clicks: Vec<Sound>,
    /// The click playing, as an index in `clicks`.
    ticking: Option<usize>,
}

impl Assets {
    /// One sound at a time, as the original SoundPool (one stream): a new sound cuts the previous one.
    fn play(&mut self, i: usize) {
        if let Some(last) = self.last {
            stop_sound(&self.sounds[last]);
        }
        play_sound(&self.sounds[i], PlaySoundParams { looped: false, volume: self.volume });
        self.last = Some(i);
    }
}

enum Screen {
    Start,
    /// Each row with its display columns, built once when the screen opens.
    History { rows: Option<Vec<([String; 5], HistoryRow)>>, scroll: f32 },
    Game(Box<Game>),
}

/// Milliseconds since the first call, from a monotonic clock that never jumps back.
fn now_ms() -> f64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_secs_f64() * 1000.0
}

/// Unix seconds; 0 if the clock is set before 1970.
fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn new_game(db: &Db, s: Settings) -> Game {
    let l = game_layout(screen_width(), screen_height(), s.clef == 2);
    Game::new(s, db.best(&s), view_w(&l), now_ms(), unix_now())
}

/// Width of the note stream in staff units; `max` also drops a NaN from a zero-size window.
fn view_w(l: &GameLayout) -> f32 {
    (l.band.w / l.ratio).max(START_X + 2.0 * SPACING)
}

/// Delay before the mouse can answer: the double-click on GO must not hit a note button underneath.
const MOUSE_GRACE_MS: f64 = 400.0;

fn mouse_enabled(stopped: bool, elapsed_ms: f64) -> bool {
    !stopped && elapsed_ms >= MOUSE_GRACE_MS
}

fn record(db: &Db, g: &Game, finished: bool) {
    db.save_game(&GameRecord { started_at: g.started_at, settings: g.settings, score: g.score, finished, answers: &g.answers });
}

#[derive(Debug, PartialEq)]
enum EndTitle {
    /// The previous record.
    NewBest(Option<i32>),
    /// The current record.
    Best(Option<i32>),
}

/// `best` is the record before this game.
fn end_title(score: i32, best: Option<i32>) -> EndTitle {
    if score > best.unwrap_or(0) { EndTitle::NewBest(best) } else { EndTitle::Best(best) }
}

/// (right answers, wrong answers with a button); missed notes count as neither.
fn tally(answers: &[Answer]) -> (usize, usize) {
    let right = answers.iter().filter(|a| a.correct).count();
    (right, answers.iter().filter(|a| !a.correct && a.key.is_some()).count())
}

fn duration_label(ms: i32) -> String {
    let secs = ms / 1000;
    match (secs / 60, secs % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s:02}"),
    }
}

/// Date, clef and level, duration, score, mark.
fn history_columns(tr: &Tr, r: &HistoryRow) -> [String; 5] {
    let month = tr.months[usize::from(r.month).clamp(1, 12) - 1];
    let date = format!("{month} {} {}", r.day, r.time);
    let s = &r.settings;
    let level = s.preset().map_or(tr.custom.to_string(), |i| format!("{} {}", tr.level, i + 1));
    let mark = if !r.finished { tr.abandoned } else if r.record { tr.record_mark } else { "" };
    [
        date,
        format!("{} · {level}", tr.clefs[s.clef.min(2)]),
        duration_label(s.duration_ms),
        score_or_dash(r.finished.then_some(r.score)),
        mark.into(),
    ]
}

fn clamp_scroll(scroll: f32, content_h: f32, view_h: f32) -> f32 {
    scroll.clamp(0.0, (content_h - view_h).max(0.0))
}

fn draw_star(cx: f32, cy: f32, rad: f32, color: Color) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let tip = |k: usize| {
        let (a, r) = (k as f32 * PI / 5.0 - FRAC_PI_2, if k.is_multiple_of(2) { rad } else { 0.4 * rad });
        vec2(cx + r * a.cos(), cy + r * a.sin())
    };
    for k in 0..10 {
        draw_triangle(vec2(cx, cy), tip(k), tip(k + 1), color);
    }
}

fn history_screen(a: &Assets, tr: &Tr, rows: &Option<Vec<([String; 5], HistoryRow)>>, scroll: &mut f32) -> Option<Screen> {
    let (w, h) = (screen_width(), screen_height());
    let (u, f) = (unit(w, h), &a.fonts);
    let (pad, row_h, fs) = (24.0 * u, 44.0 * u, 18.0 * u);
    let head_h = 64.0 * u;
    let list = Rect::new(pad, head_h + pad, w - 2.0 * pad, (h - head_h - 2.0 * pad).max(0.0));
    let unavailable = rows.is_none();
    let rows = rows.as_deref().unwrap_or_default();
    let content_h = rows.len() as f32 * row_h;
    *scroll = clamp_scroll(*scroll - mouse_wheel().1 * 3.0 * row_h, content_h, list.h);
    // Only the visible rows are measured and drawn.
    let first = (*scroll / row_h) as usize;
    let last = (((*scroll + list.h) / row_h).ceil() as usize).min(rows.len());
    let cols = [0.0, 0.2, 0.56, 0.68];
    let col_x = |c: usize| list.x + list.w * cols[c];
    for (i, (c, r)) in rows.iter().enumerate().take(last).skip(first) {
        let y = list.y + i as f32 * row_h - *scroll;
        if i % 2 == 0 {
            draw_rectangle(list.x, y, list.w, row_h, SURFACE);
        }
        let (mid, dim) = (y + row_h / 2.0, if r.finished { TEXT } else { TEXT_DIM });
        text(&f.regular, &c[0], col_x(0) + pad / 2.0, mid, fs, TEXT_DIM);
        text(&f.regular, &c[1], col_x(1), mid, fs, dim);
        text(&f.regular, &c[2], col_x(2), mid, fs, TEXT_DIM);
        text_right(&f.bold, &c[3], col_x(3) + 3.0 * fs, mid, fs, dim);
        let mark = if r.record { ACCENT } else { TEXT_DIM };
        let mx = list.x + list.w * 0.8;
        // The UI font has no ★: draw it.
        match c[4].strip_prefix('★') {
            Some(rest) => {
                draw_star(mx + 0.5 * fs, mid, 0.5 * fs, mark);
                text(&f.bold, rest.trim_start(), mx + 1.4 * fs, mid, fs, mark);
            }
            None => text(&f.bold, &c[4], mx, mid, fs, mark),
        }
    }
    // Rows are not clipped: cover what spills over the header and the bottom margin.
    draw_rectangle(0.0, 0.0, w, list.y, BG);
    draw_rectangle(0.0, list.bottom(), w, h - list.bottom(), BG);
    if content_h > list.h {
        let bar_h = list.h * list.h / content_h;
        let y = list.y + (list.h - bar_h) * *scroll / (content_h - list.h);
        draw_rectangle(list.right() - 4.0 * u, y, 4.0 * u, bar_h, BUTTON_DOWN);
    }
    text(&f.bold, tr.history, pad, head_h / 2.0 + pad / 2.0, 32.0 * u, TEXT);
    if unavailable {
        centered(&f.regular, tr.history_unavailable, list, 22.0 * u, TEXT_DIM);
    }
    let back = Rect::new(w - pad - 140.0 * u, pad / 2.0 + 4.0 * u, 140.0 * u, head_h - 8.0 * u);
    if button_hint(f, Mouse::now(), back, tr.home, tr.esc, 18.0 * u, false) || is_key_pressed(KeyCode::Escape) {
        return Some(Screen::Start);
    }
    None
}

/// The note heard on a right answer, the duck on a wrong one; "Mute" silences both, "Mute the duck" the duck.
fn sound_to_play(right: bool, n: u8, mute: bool, mute_duck: bool) -> Option<usize> {
    match (mute, right) {
        (true, _) => None,
        (false, true) => Some(n as usize),
        (false, false) => (!mute_duck).then_some(DUCK),
    }
}

/// Sample rate of the click: quad-snd's own, so it plays the beat at its exact length, not resampled.
const CLICK_RATE: u32 = 44_100;

/// One beat at `bpm`: a short decaying 2 kHz tick, then silence. Looped, it ticks at an exact tempo.
fn click_wav(bpm: i64) -> Vec<u8> {
    let len = (f64::from(CLICK_RATE) * 60.0 / bpm.max(1) as f64).round() as usize;
    let pcm: Vec<i16> = (0..len)
        .map(|i| {
            let t = i as f64 / f64::from(CLICK_RATE);
            if t >= 0.04 { return 0; }
            (0.8 * f64::from(i16::MAX) * (std::f64::consts::TAU * 2000.0 * t).sin() * (-t / 0.008).exp()) as i16
        })
        .collect();
    voice::wav_bytes(&pcm, CLICK_RATE)
}

/// Index in `TEMPOS` of the click to loop: only in a running game, with the sound on and a tempo set.
fn metronome_to_play(running: bool, mute: bool, bpm: Option<i64>) -> Option<usize> {
    (running && !mute).then(|| tempo_index(bpm.unwrap_or(0)).checked_sub(1)).flatten()
}

/// A volume setting stored in percent (default 50, today's original 0.5), as 0.0..=1.0.
fn volume(db: &Db, key: &str) -> f32 {
    db.setting(key).unwrap_or(50).clamp(0, 100) as f32 / 100.0
}

/// Score, time bar (red in the last seconds) and remaining time.
fn top_bar(f: &Fonts, tr: &Tr, g: &Game, r: Rect, u: f32) {
    let remaining = g.settings.duration_ms as f64 - g.elapsed_ms();
    let label = remaining_label(remaining);
    let (small, big) = (14.0 * u, 24.0 * u);
    let sw = text_width(&f.regular, tr.score, small);
    text(&f.regular, tr.score, r.x, r.y + r.h / 2.0, small, TEXT_DIM);
    let score_x = r.x + sw + 10.0 * u;
    text(&f.bold, &g.score.to_string(), score_x, r.y + r.h / 2.0, big, TEXT);
    // Room for three digits, and for the widest label, so the bar does not jump.
    let x0 = score_x + text_width(&f.bold, "000", big) + 20.0 * u;
    let x1 = r.right() - text_width(&f.bold, "0:00", big) - 20.0 * u;
    text_right(&f.bold, &label, r.right(), r.y + r.h / 2.0, big, TEXT);
    let (bw, bh) = ((x1 - x0).max(0.0), 6.0 * u);
    let by = r.y + (r.h - bh) / 2.0;
    draw_rectangle(x0, by, bw, bh, SURFACE);
    let left = (remaining / g.settings.duration_ms as f64).clamp(0.0, 1.0) as f32;
    draw_rectangle(x0, by, bw * left, bh, if time_bar_alarm(remaining) { WRONG } else { ACCENT });
}

/// Score panel over the dimmed game. Clicks outside it are ignored: a late click on a note must not close it.
fn end_panel(f: &Fonts, tr: &Tr, db: &Db, g: &Game, u: f32) -> Option<Screen> {
    let pad = 24.0 * u;
    let b = modal_box(480.0 * u, 330.0 * u, pad);
    let row = |y: f32, hh: f32| Rect::new(b.x, b.y + y * u, b.w, hh * u);
    centered(&f.regular, &tr.game_over.to_uppercase(), row(24.0, 20.0), 16.0 * u, TEXT_DIM);
    centered(&f.bold, &g.score.to_string(), row(48.0, 96.0), 88.0 * u, TEXT);
    // A pair of (text, bold, colour) pieces centred as one line.
    let line = |r: Rect, parts: &[(String, bool, Color, f32)]| {
        let gap = 10.0 * u;
        let font = |bold| if bold { &f.bold } else { &f.regular };
        let total: f32 = parts.iter().map(|(t, bold, _, fs)| text_width(font(*bold), t, *fs)).sum::<f32>() + gap * (parts.len() - 1) as f32;
        let mut x = r.x + (r.w - total) / 2.0;
        for (t, bold, color, fs) in parts {
            text(font(*bold), t, x, r.y + r.h / 2.0, *fs, *color);
            x += text_width(font(*bold), t, *fs) + gap;
        }
    };
    let dim = |t: String| (t, false, TEXT_DIM, 16.0 * u);
    let parts = match end_title(g.score, g.best) {
        EndTitle::NewBest(prev) => {
            let mut p = vec![(tr.new_best.to_string(), true, ACCENT, 22.0 * u)];
            p.extend(prev.map(|v| dim(format!("{} {v}", tr.previous))));
            p
        }
        EndTitle::Best(best) => vec![dim(tr.best.to_string()), (score_or_dash(best), true, TEXT, 22.0 * u)],
    };
    line(row(152.0, 30.0), &parts);
    let (right, wrong) = tally(&g.answers);
    centered(&f.regular, &format!("{right} {} · {wrong} {}", tr.right, tr.wrong), row(186.0, 26.0), 18.0 * u, TEXT_DIM);
    let (gap, bh) = (12.0 * u, 60.0 * u);
    let bw = (b.w - 2.0 * pad - gap) / 2.0;
    let by = b.bottom() - pad - bh;
    let m = Mouse::now();
    let home = button_hint(f, m, Rect::new(b.x + pad, by, bw, bh), tr.home, tr.esc, 22.0 * u, false);
    let again = button_hint(f, m, Rect::new(b.x + pad + bw + gap, by, bw, bh), tr.play_again, tr.enter, 22.0 * u, true);
    if again || enter_pressed() {
        return Some(Screen::Game(Box::new(new_game(db, g.settings))));
    }
    (home || is_key_pressed(KeyCode::Escape)).then_some(Screen::Start)
}

/// The microphone is captured only while a game is running.
fn listens(screen: &Screen) -> bool {
    matches!(screen, Screen::Game(g) if !g.stopped)
}

fn game_screen(a: &mut Assets, tr: &Tr, db: &Db, g: &mut Game, voiced: Option<usize>) -> Option<Screen> {
    if is_key_pressed(KeyCode::Escape) && !g.stopped {
        if !g.answers.is_empty() {
            record(db, g, false);
        }
        return Some(Screen::Start);
    }
    if let Some((right, n)) = g.apply_key()
        && let Some(i) = sound_to_play(right, n, db.flag("mute"), db.flag("mute_duck"))
    {
        a.play(i);
    }
    let (w, h) = (screen_width(), screen_height());
    let l = game_layout(w, h, g.settings.clef == 2);
    let (notes, pos) = g.visible(view_w(&l));
    if g.tick(pos, now_ms()) {
        record(db, g, true);
    }
    let u = unit(w, h);
    top_bar(&a.fonts, tr, g, l.top, u);
    draw_zone(&a.fonts, g, &notes, l.band, l.ratio);
    let m = if mouse_enabled(g.stopped, g.elapsed_ms()) { Mouse::now() } else { Mouse::NONE };
    // Several answers in one frame (mouse, keys, voice): the highest note wins.
    let key = if g.stopped { None } else { NOTE_KEYS.iter().rposition(|&k| is_key_pressed(k)) };
    let voiced = voiced.filter(|_| !g.stopped);
    for (k, (r, name)) in cells(l.keys, 7, 8.0 * u).zip(SOLFEGE).enumerate() {
        let lit = !g.stopped && is_key_down(NOTE_KEYS[k]);
        if note_button(&a.fonts, m, r, name, KEY_LABELS[k], lit, 0.35 * l.keys.h) || key == Some(k) || voiced == Some(k) {
            g.press(k);
        }
    }
    if g.stopped {
        // The game was recorded when it ended: the panel only navigates.
        return end_panel(&a.fonts, tr, db, g, u);
    }
    None
}

#[macroquad::main(window_conf)]
async fn main() {
    rand::srand(macroquad::miniquad::date::now() as u64);
    let font = |bytes| load_ttf_font_from_bytes(bytes).expect("embedded font");
    let mut sounds = Vec::new();
    for bytes in SOUNDS {
        sounds.push(load_sound_from_bytes(bytes).await.expect("embedded sound"));
    }
    let mut clicks = Vec::new();
    for bpm in TEMPOS {
        clicks.push(load_sound_from_bytes(&click_wav(bpm)).await.expect("generated click"));
    }
    let mut a = Assets {
        fonts: Fonts {
            regular: font(include_bytes!("../assets/AtkinsonHyperlegible-Regular.ttf")),
            bold: font(include_bytes!("../assets/AtkinsonHyperlegible-Bold.ttf")),
            music: font(include_bytes!("../assets/NotoMusic-Regular.ttf")),
        },
        sounds,
        last: None,
        volume: 0.5,
        clicks,
        ticking: None,
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "record") {
        return record::run(&mut a, &args[1..]).await;
    }
    let tr = i18n::current();
    let db = Db::open();
    let mut start = Start::new(db.load_settings(), tempo_index(db.setting("metronome").unwrap_or(0)));
    let mut screen = Screen::Start;
    let mut last_size = vec2(screen_width(), screen_height());
    let mut voice: Option<Voice> = None;
    loop {
        let want_voice = db.flag_or("voice", true);
        if want_voice != voice.is_some() {
            voice = want_voice.then(|| Voice::start(ENGINE));
        }
        if let Some(v) = &mut voice {
            v.set_listening(listens(&screen));
        }
        let voiced = voice.as_mut().and_then(Voice::update);
        a.volume = volume(&db, "note_volume");
        let tick = metronome_to_play(listens(&screen), db.flag("mute"), db.setting("metronome"));
        if tick != a.ticking {
            if let Some(i) = a.ticking {
                stop_sound(&a.clicks[i]);
            }
            if let Some(i) = tick {
                play_sound(&a.clicks[i], PlaySoundParams { looped: true, volume: volume(&db, "metronome_volume") });
            }
            a.ticking = tick;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            PRESS.set(mouse_position().into());
        }
        let size = vec2(screen_width(), screen_height());
        // A new window size keeps a running game going; a finished one keeps its score dialog.
        if size != last_size {
            if let Screen::Game(g) = &mut screen
                && !g.stopped
            {
                g.resize(view_w(&game_layout(size.x, size.y, g.settings.clef == 2)));
            }
            last_size = size;
        }
        draw_rectangle(0.0, 0.0, size.x, size.y, BG);
        let next = match &mut screen {
            Screen::Start => start_screen(&a.fonts, tr, &db, &mut start, voice.as_ref().map(Voice::state)),
            Screen::History { rows, scroll } => history_screen(&a, tr, rows, scroll),
            Screen::Game(g) => game_screen(&mut a, tr, &db, g, voiced),
        };
        if let Some(next) = next {
            screen = next;
        }
        next_frame().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libvosk_is_linked() {
        vosk::set_log_level(vosk::LogLevel::Error);
    }

    #[test]
    fn game_layout_sane() {
        for (w, h) in [(0.0, 0.0), (0.0, 720.0), (1.0, 1.0), (220.0, 720.0), (320.0, 200.0), (1280.0, 720.0), (3840.0, 2160.0), (3840.0, 400.0), (800.0, 2000.0)] {
            for both in [false, true] {
                let l = game_layout(w, h, both);
                for r in [l.top, l.band, l.keys].into_iter().filter(|_| w >= 1.0 && h >= 1.0) { assert!(r.w >= 0.0 && r.h >= 0.0 && r.x >= 0.0 && r.y >= 0.0 && r.right() <= w + 0.5 && r.bottom() <= h + 0.5); }
                assert!(view_w(&l).is_finite() && view_w(&l) >= START_X + 2.0 * SPACING - 1e-3);
            }
        }
    }

    #[test]
    fn mouse_waits_after_start() {
        assert!(!mouse_enabled(false, 0.0) && !mouse_enabled(false, 399.0));
        assert!(mouse_enabled(false, 400.0) && mouse_enabled(false, 5000.0));
        assert!(!mouse_enabled(true, 5000.0));
    }

    #[test]
    fn mic_listens_only_during_a_running_game() {
        assert!(!listens(&Screen::Start));
        let game = || Box::new(Game::new(Settings::default(), None, 1000.0, 0.0, 0));
        assert!(listens(&Screen::Game(game())));
        let mut stopped = game();
        stopped.stopped = true;
        assert!(!listens(&Screen::Game(stopped)));
    }

    #[test]
    fn time_labels() {
        assert_eq!(remaining_label(120_000.0), "2:00");
        assert_eq!(remaining_label(59_001.0), "1:00");
        assert_eq!(remaining_label(9_500.0), "0:10");
        assert_eq!(remaining_label(0.0), "0:00");
        assert!(time_bar_alarm(9_999.0) && !time_bar_alarm(10_000.0));
    }

    #[test]
    fn now_ms_is_monotonic() {
        let a = now_ms();
        let b = now_ms();
        assert!(a >= 0.0 && b >= a);
    }

    #[test]
    fn mute_settings_pick_the_sound() {
        assert_eq!(sound_to_play(true, 16, false, false), Some(16));
        assert_eq!(sound_to_play(false, 16, false, false), Some(DUCK));
        assert_eq!(sound_to_play(true, 16, false, true), Some(16));
        assert_eq!(sound_to_play(false, 16, false, true), None);
        assert_eq!(sound_to_play(true, 16, true, false), None);
        assert_eq!(sound_to_play(false, 16, true, false), None);
    }

    #[test]
    fn click_is_one_beat_long() {
        let w = click_wav(120);
        assert_eq!((&w[0..4], &w[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 44_100);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 2 * 22_050);
        assert_eq!(w.len(), 44 + 2 * 22_050);
        let sample = |i: usize| i16::from_le_bytes([w[44 + 2 * i], w[45 + 2 * i]]);
        assert!((0..441).any(|i| sample(i).unsigned_abs() > 10_000));
        assert!((22_050 - 4410..22_050).all(|i| sample(i) == 0));
        assert_eq!(click_wav(110).len(), 44 + 2 * 24_055); // 2_646_000 / 110 = 24054.55, rounded
    }

    #[test]
    fn metronome_ticks_only_in_a_running_unmuted_game() {
        assert_eq!(metronome_to_play(true, false, Some(120)), Some(8));
        assert_eq!(metronome_to_play(true, false, Some(0)), None);
        assert_eq!(metronome_to_play(true, false, None), None);
        assert_eq!(metronome_to_play(true, true, Some(120)), None);
        assert_eq!(metronome_to_play(false, false, Some(120)), None);
    }

    #[test]
    fn volume_is_clamped() {
        let db = Db::disabled();
        assert_eq!(volume(&db, "note_volume"), 0.5);
        db.set_setting("note_volume", 30);
        assert_eq!(volume(&db, "note_volume"), 0.3);
        db.set_setting("note_volume", 300);
        assert_eq!(volume(&db, "note_volume"), 1.0);
        db.set_setting("note_volume", -5);
        assert_eq!(volume(&db, "note_volume"), 0.0);
    }

    #[test]
    fn end_title_cases() {
        assert_eq!(end_title(48, Some(42)), EndTitle::NewBest(Some(42)));
        assert_eq!(end_title(10, None), EndTitle::NewBest(None));
        assert_eq!(end_title(0, None), EndTitle::Best(None));
        assert_eq!(end_title(42, Some(42)), EndTitle::Best(Some(42)));
    }

    #[test]
    fn tally_ignores_missed_notes() {
        let a = |key, correct| Answer { note: 16, key, correct, response_ms: None };
        assert_eq!(tally(&[a(Some(0), true), a(Some(1), false), a(None, false), a(Some(0), true)]), (2, 1));
    }

    #[test]
    fn history_labels() {
        let row = HistoryRow { month: 11, day: 30, time: "21:42".into(), settings: Settings::default().with_preset(3),
                               score: 48, finished: true, record: true };
        assert_eq!(history_columns(&i18n::EN, &row), ["Nov 30 21:42", "G clef · Level 4", "2 min", "48", "★ best"].map(String::from));
        let custom = HistoryRow { settings: Settings { clef: 2, low: 1, high: 30, duration_ms: 90_000, ..Settings::default() },
                                  finished: false, record: false, ..row };
        assert_eq!(history_columns(&i18n::EN, &custom)[1..], ["G and F clefs · custom", "1 min 30", "–", "abandoned"].map(String::from));
    }

    #[test]
    fn scroll_is_clamped() {
        assert_eq!(clamp_scroll(-50.0, 1000.0, 400.0), 0.0);
        assert_eq!(clamp_scroll(900.0, 1000.0, 400.0), 600.0);
        assert_eq!(clamp_scroll(100.0, 300.0, 400.0), 0.0);
    }
}
