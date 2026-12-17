mod game;
mod melody;
mod page;
mod i18n;
mod charts;
mod db;
mod platform;
mod record;
mod staff;
mod stats;
mod start;
mod ui;
mod midi;
mod voice;
#[cfg(not(target_os = "android"))]
mod vosk_engine;

use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound, stop_sound};
use macroquad::miniquad::conf::{Icon, Platform};
use macroquad::prelude::*;

use db::{Best, Db, GameRecord, HistoryRow};
use game::{Answer, Game, PAGE, SOLFEGE, SPACING, START_X, Settings};
use i18n::Tr;
use page::PageGame;
use charts::{NoteTexts, controls_layout, draw_bars, draw_lines, draw_note_bars, progress_rects, side_by_side, time_unit};
use staff::{draw_page, draw_zone};
use stats::{Metric, Progress, bucket_label, bucket_title, note_stats, range_label, series, time_played};
use start::{Start, TEMPOS, start_screen, tempo_index};
use ui::*;
use midi::Midi;
use voice::Voice;

/// The speech engine. To swap it, implement `voice::SpeechEngine` in a new file and point this at its loader.
#[cfg(not(target_os = "android"))]
const ENGINE: voice::MakeEngine = vosk_engine::load;
#[cfg(target_os = "android")]
const ENGINE: voice::MakeEngine = || Err("voice answers are not available on Android".into());

/// The collection of tunes a melody game plays (`melody::parse` reads it).
const MELODIES: &str = include_str!("../assets/melodies.txt");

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

/// Game screen geometry in pixels: the header and the staff band (one sheet of paper) and the row of seven note
/// buttons, which has no room when a MIDI keyboard answers instead. The three sit together, centred in height.
struct GameLayout {
    top: Rect,
    band: Rect,
    keys: Rect,
    /// Pixels per staff unit.
    ratio: f32,
}

/// Margin around a game screen: none on a touch screen, where every pixel counts.
fn play_margin(u: f32) -> f32 {
    if platform::touch() { 0.0 } else { 18.0 * u }
}

/// Height of the score and time line on the paper, in units.
const HEADER_H: f32 = 32.0;

/// Width of the note stream a game always shows, in staff units: the start bar and three notes ahead, as a 16:9
/// window does. A narrower window shrinks the staff to keep it, a wider one has room to spare.
const LOOKAHEAD: f32 = START_X + 3.3 * SPACING;

/// Height of the row of seven note buttons under the staff or the page. On a touch screen held upright (`h > 1.5 w`)
/// it is a band a thumb finds; otherwise a thin row, as on the desktop at any shape.
fn key_row_h(w: f32, h: f32, row_w: f32, touch: bool) -> f32 {
    if touch && h > 1.5 * w { (0.3 * h).min(2.4 * row_w / 7.0) } else { (0.16 * h).min(0.75 * row_w / 7.0) }
}

fn game_layout(w: f32, h: f32, both: bool, buttons: bool) -> GameLayout {
    let u = unit(w, h, PLAY_MIN_W);
    let touch = platform::touch();
    let (m, gap) = (play_margin(u), 9.0 * u);
    let kw = (w - 2.0 * m).max(0.0);
    let kh = if buttons { key_row_h(w, h, kw, touch) } else { 0.0 };
    let below = if buttons { gap + kh } else { 0.0 };
    let (units, head) = (if both { 200.0 } else { 100.0 }, HEADER_H * u);
    // The staff takes the height or the width, whichever runs out first; the rest is dark space above and below.
    let ratio = ((h - 2.0 * m - head - below).max(1.0) / units).min(kw / LOOKAHEAD);
    // On a touch screen the paper takes all the height left (the staff stays centred on it): no dark gap.
    let (band_h, y) = if touch { (h - head - below, 0.0) } else { (units * ratio, ((h - head - units * ratio - below) / 2.0).max(0.0)) };
    let top = Rect::new(m, y, kw, head);
    let band = Rect::new(m, top.bottom(), kw, band_h.max(units * ratio));
    let keys = Rect::new(m, band.bottom() + if buttons { gap } else { 0.0 }, kw, kh);
    GameLayout { top, band, keys, ratio }
}

/// Page screen geometry in pixels: the header and the page (one sheet of paper, centred) and, unless a MIDI
/// keyboard answers, the note buttons: a column on the right, or a row under the sheet, whichever gives the
/// bigger page.
struct PageLayout {
    top: Rect,
    page: Rect,
    keys: Rect,
    /// The room left for the sheet, header included.
    free: Rect,
    /// Pixels per staff unit.
    ratio: f32,
    /// The buttons are a row under the sheet, not a column beside it.
    row: bool,
    /// Measures per line.
    measures: usize,
    /// Where the paper shows, header excluded. `page` is taller than it when the page scrolls.
    view: Rect,
    /// How far the page can scroll, in pixels: 0 when the whole page fits (always, on the desktop).
    max_scroll: f32,
}

/// Legible page on a touch screen: 8 dp between staff lines (7 units).
const PAGE_MIN_DP_RATIO: f32 = 8.0 / 7.0;

/// `touch` is the screen density on a touch screen, `None` on the desktop: there the page is always 5 measures
/// per line, all in view; on a touch screen it takes as many measures per line as keep the staff lines
/// `PAGE_MIN_DP_RATIO` apart and scrolls vertically (`page_scroll`).
fn page_layout(w: f32, h: f32, clef: usize, bars: usize, buttons: bool, touch: Option<f32>) -> PageLayout {
    let column = page_fit(w, h, clef, bars, buttons, false, touch);
    let row = page_fit(w, h, clef, bars, buttons, true, touch);
    let row_wins = if touch.is_some() { h > w } else { row.ratio > column.ratio };
    if buttons && row_wins { row } else { column }
}

fn page_fit(w: f32, h: f32, clef: usize, bars: usize, buttons: bool, row: bool, touch: Option<f32>) -> PageLayout {
    let u = unit(w, h, PLAY_MIN_W);
    let (m, gap) = (play_margin(u), 9.0 * u);
    let (iw, ih) = ((w - 2.0 * m).max(0.0), (h - 2.0 * m).max(0.0));
    // On the desktop the notes and time sit in a panel left of the sheet, so the sheet gets the whole height.
    let (hdr, pad) = (if touch.is_some() { HEADER_H * u } else { 0.0 }, 2.0 * page::PAD);
    let side = if touch.is_some() { 0.0 } else { 130.0 * u + m };
    // `below` is the height the row of buttons takes under the sheet.
    let (kw, kh) = (if buttons && !row { 130.0 * u } else { 0.0 }, if buttons && row { key_row_h(w, h, iw, platform::touch()) } else { 0.0 });
    let below = if row && buttons { gap + kh } else { 0.0 };
    let free = Rect::new(m + side, m, (iw - side - if kw > 0.0 { kw + m } else { 0.0 }).max(0.0), (ih - below).max(0.0));
    let fit = |ms: usize| (free.w / (page::page_w(ms) + pad)).min((free.h - hdr) / (page::page_h(clef, ms, bars) + pad)).max(0.0);
    let (measures, ratio) = match touch {
        None => (page::MEASURES, fit(page::MEASURES)),
        Some(density) => {
            let (min_px, by_width) = (PAGE_MIN_DP_RATIO * density, |ms: usize| free.w / (page::page_w(ms) + pad));
            let ms = (1..=page::MEASURES).rev().find(|&ms| by_width(ms) >= min_px).unwrap_or(1);
            // Never smaller than legible: what does not fit in height scrolls, on a page as wide as the screen.
            let all_in_view = fit(ms) >= min_px;
            (ms, if all_in_view { by_width(ms).min(fit(ms)) } else { by_width(ms) }.max(0.0))
        }
    };
    let (pw, ph, pad) = (page::page_w(measures) * ratio, page::page_h(clef, measures, bars) * ratio, page::PAD * ratio);
    // On a touch screen the sheet takes all the room (the page stays centred on it): no dark gap.
    let sheet_h = if touch.is_some() { free.h } else { (ph + 2.0 * pad + hdr).min(free.h) };
    let sheet_top = if touch.is_some() { free.y } else { m + ((ih - sheet_h - below) / 2.0).max(0.0) };
    let x = free.x + (free.w - pw) / 2.0;
    let (sx, sw) = if touch.is_some() { (free.x, free.w) } else { (x - pad, pw + 2.0 * pad) };
    let top = if touch.is_some() { Rect::new(sx, sheet_top, sw, hdr) } else { Rect::new(m, sheet_top, side - m, sheet_h) };
    let view = Rect::new(sx, sheet_top + hdr, sw, (sheet_h - hdr).max(0.0));
    let page = Rect::new(x, view.y + ((view.h - ph) / 2.0).max(pad), pw, ph);
    let max_scroll = (ph + 2.0 * pad - view.h).max(0.0);
    let max_scroll = if max_scroll < 0.5 { 0.0 } else { max_scroll };
    let keys = if row { Rect::new(m, sheet_top + sheet_h + gap, iw, kh) } else { Rect::new((w - m - kw).max(0.0), m, kw, ih) };
    PageLayout { top, page, keys, free, ratio, row, measures, view, max_scroll }
}

/// How far the page is scrolled (pixels) to keep the cursor's `line` in view: that line sits at the top of the view,
/// or second when three lines fit. shortcut: it jumps a line at a time, easing needs a frame state.
fn page_scroll(line: usize, line_px: f32, view_h: f32, max_scroll: f32) -> f32 {
    if max_scroll <= 0.0 || line_px <= 0.0 {
        return 0.0;
    }
    let lead = usize::from(view_h >= 3.0 * line_px);
    (line.saturating_sub(lead) as f32 * line_px).clamp(0.0, max_scroll)
}

/// Legible page: 10 px between staff lines (7 units).
const PAGE_MIN_RATIO: f32 = 10.0 / 7.0;

/// A window size at least `w` x `h` whose page reaches `PAGE_MIN_RATIO`; `None` when this one already does.
/// The margins and the header grow with the window, so the missing room is added again until it fits.
fn page_window_size(clef: usize, bars: usize, w: f32, h: f32) -> Option<(f32, f32)> {
    let (mut tw, mut th) = (w.max(1.0), h.max(1.0));
    for _ in 0..16 {
        let l = page_layout(tw, th, clef, bars, true, None);
        if l.ratio >= PAGE_MIN_RATIO {
            break;
        }
        let pad = 2.0 * page::PAD;
        tw += ((page::page_w(page::MEASURES) + pad) * PAGE_MIN_RATIO - l.free.w).max(0.0);
        th += ((page::page_h(clef, page::MEASURES, bars) + pad) * PAGE_MIN_RATIO - l.free.h).max(0.0);
    }
    (tw > w || th > h).then(|| (tw.ceil(), th.ceil()))
}

/// One decimal at most, for a mean in a tooltip.
fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// "m:ss" counting up, whole seconds.
fn chrono_label(ms: f64) -> String {
    let s = (ms.max(0.0) / 1000.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// "m:ss.t", tenths floored.
fn time_label(ms: f64) -> String {
    let t = (ms.max(0.0) / 100.0) as i64;
    format!("{}:{:02}.{}", t / 600, t / 10 % 60, t % 10)
}

/// A best score, with its time for a page game and the length of a melody page.
fn best_label(best: Option<Best>) -> String {
    match best {
        Some((score, Some(ms), Some(total))) => format!("{score}/{total} · {}", time_label(ms as f64)),
        Some((score, Some(ms), None)) => format!("{score} · {}", time_label(ms as f64)),
        b => score_or_dash(b.map(|b| b.0)),
    }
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
    Stats(Stats),
    /// A game and its preset (`None`: custom), kept for saving and for the replay.
    Game(Box<Game>, Option<i64>),
    Page(Box<PageGame>, Option<i64>),
}

struct Stats {
    history: History,
    progress: Progress,
}

struct History {
    /// Each row with its display columns, built once when the screen opens; `None` when the database is unavailable.
    rows: Option<Vec<([String; 5], HistoryRow)>>,
    scroll: f32,
    /// Drag-to-scroll with a finger (touch only); `scroll` stays the position the wheel and the drawing use.
    drag: ui::Scroll,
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

/// A game of the type in `s`, in `preset` (`None`: custom), against that preset's record. A page game first asks
/// for a window big enough to read the page.
fn start_game(db: &Db, s: Settings, preset: Option<i64>) -> Screen {
    let best = db.best(&s, preset);
    if s.kind != PAGE {
        let l = game_layout(screen_width(), screen_height(), s.clef == 2, true);
        return Screen::Game(Box::new(Game::new(s, best.map(|b| b.0), view_w(&l), now_ms(), unix_now())), preset);
    }
    let best = best.and_then(|(score, ms, total)| Some((score, ms?, total)));
    let game = PageGame::new(s, best, now_ms(), unix_now());
    if let Some((w, h)) = page_window_size(s.clef, game.bars(), screen_width(), screen_height()) {
        request_new_screen_size(w, h);
    }
    Screen::Page(Box::new(game), preset)
}

/// Width of the note stream in staff units; `max` also drops a NaN from a zero-size window.
fn view_w(l: &GameLayout) -> f32 {
    (l.band.w / l.ratio).max(LOOKAHEAD)
}

/// Delay before the mouse can answer: the double-click on GO must not hit a note button underneath.
const MOUSE_GRACE_MS: f64 = 400.0;

fn mouse_enabled(stopped: bool, elapsed_ms: f64) -> bool {
    !stopped && elapsed_ms >= MOUSE_GRACE_MS
}

fn record(db: &Db, g: &Game, preset_id: Option<i64>, finished: bool) {
    db.save_game(&GameRecord { started_at: g.started_at, settings: g.settings, score: g.score, finished, answers: &g.answers, elapsed_ms: (!finished).then(|| g.played_ms() as i64), preset_id });
}

fn record_page(db: &Db, g: &PageGame, preset_id: Option<i64>, finished: bool, now_ms: f64) {
    let elapsed_ms = Some(g.elapsed_ms(now_ms) as i64);
    db.save_game(&GameRecord { started_at: g.started_at, settings: g.settings, score: g.score, finished, answers: &g.answers, elapsed_ms, preset_id });
}

#[derive(Debug, PartialEq)]
enum EndTitle {
    /// The previous record.
    NewBest(Option<String>),
    /// The current record.
    Best(Option<String>),
}

/// `best` is the record before this game.
fn end_title(score: i32, best: Option<i32>) -> EndTitle {
    let label = best.map(|b| b.to_string());
    if score > best.unwrap_or(0) { EndTitle::NewBest(label) } else { EndTitle::Best(label) }
}

/// Page ranking: more right answers first, then the shorter time. A melody page (its record has a length) is
/// ranked by the share of right answers over its `total` notes, since those pages differ in length.
fn page_end_title(score: i32, total: i32, ms: i64, best: Option<(i32, i64, Option<i32>)>) -> EndTitle {
    let label = best.map(|(s, t, n)| best_label(Some((s, Some(t), n))));
    let beats = best.map_or(score > 0, |(s, t, n)| {
        // Shares compared by cross-multiplying (the lengths are positive).
        let (mine, theirs) = n.map_or((score, s), |n| (score * n, s * total));
        mine > theirs || (mine == theirs && ms < t)
    });
    if beats { EndTitle::NewBest(label) } else { EndTitle::Best(label) }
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

/// Date, clef and preset, duration (time spent for a page), score (out of the page's notes), mark.
fn history_columns(tr: &Tr, r: &HistoryRow) -> [String; 5] {
    let month = tr.months[usize::from(r.month).clamp(1, 12) - 1];
    let date = format!("{month} {} {}", r.day, r.time);
    let s = &r.settings;
    let level = r.preset.clone().unwrap_or_else(|| tr.custom.into());
    // Tunes are named in the game column, so two otherwise identical games (the records are separate) can be told apart.
    let level = if s.melody { format!("{} · {level}", tr.sources[1]) } else { level };
    let mark = if !r.finished { tr.abandoned } else if r.record { tr.record_mark } else { "" };
    if s.kind == PAGE {
        return [
            date,
            format!("{} · {} · {level}", tr.kinds[1], tr.clefs[s.clef.min(2)]),
            r.elapsed_ms.map_or("–".into(), |ms| time_label(ms as f64)),
            match (r.finished, s.melody) {
                (false, _) => "–".into(),
                (true, true) => format!("{}/{}", r.score, r.total), // a melody page ends on a tune: its length varies
                (true, false) => format!("{}/{}", r.score, page::total(s.clef)),
            },
            mark.into(),
        ];
    }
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

/// Header (title, Home), then the Progress page: controls, charts and the history of what they show.
fn stats_screen(a: &Assets, tr: &Tr, st: &mut Stats) -> Option<Screen> {
    let (w, h) = (screen_width(), screen_height());
    let (u, f) = (unit(w, h, STATS_MIN_W), &a.fonts);
    let (pad, head_h) = (24.0 * u, 64.0 * u);
    let top = head_h + pad;
    let area = Rect::new(pad, top, w - 2.0 * pad, (h - top - pad).max(0.0));
    // Decided once, at the start of the frame: the click or Escape that closes the list does nothing else.
    let menu_open = st.progress.menu;
    // The charts keep a least height and the history a fixed one: the page scrolls (wheel, or a drag on touch) when they do not fit.
    let need = if st.progress.data.is_some() { charts::content_h(area, progress_rows(&st.progress, area, u), u) + 16.0 * u + HISTORY_H * u } else { 0.0 };
    let tall = Rect { h: area.h.max(need), ..area };
    let mut offset = 0.0;
    if need > area.h {
        let raw = Mouse::raw();
        let on_list = history_rect(tall, u).contains(raw.pos + vec2(0.0, st.progress.scroll.offset));
        let touch = platform::touch();
        // Only a finger drags the page, and not from the history, which scrolls itself.
        let feed = if !touch || menu_open || raw.pressed && (!area.contains(raw.pos) || on_list) { Mouse::NONE } else { raw };
        let owned = st.progress.scroll.update(feed, need - area.h, 8.0 * platform::density(), get_frame_time());
        if !touch && !on_list && !menu_open {
            let s = &mut st.progress.scroll;
            s.offset = (s.offset - mouse_wheel().1 * 100.0 * u).clamp(0.0, need - area.h);
        }
        offset = st.progress.scroll.offset;
        set_view(offset, owned || menu_open);
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, offset, w, h));
        cam.zoom.y = -cam.zoom.y; // made for y up; the screen is y down
        set_camera(&cam);
    }
    let m = if menu_open { Mouse::NONE } else { Mouse::now() };
    progress_tab(a, tr, &mut st.progress, &mut st.history, tall, m, offset);
    set_default_camera();
    set_view(0.0, false);
    // The page is not clipped: cover what spills over the header and the bottom margin.
    draw_rectangle(0.0, 0.0, w, area.y, BG);
    draw_rectangle(0.0, area.bottom(), w, h - area.bottom(), BG);
    text(&f.bold, tr.stats, pad, head_h / 2.0 + pad / 2.0, 32.0 * u, TEXT);
    let m = if menu_open { Mouse::NONE } else { Mouse::now() };
    let back = Rect::new(w - pad - 140.0 * u, pad / 2.0 + 4.0 * u, 140.0 * u, head_h - 8.0 * u);
    if button_hint(f, m, back, tr.home, tr.esc, 18.0 * u, false) || (platform::escape_pressed() && !menu_open) {
        return Some(Screen::Start);
    }
    if menu_open {
        progress_list(a, &mut st.progress, Rect { y: area.y - offset, ..area });
    }
    None
}

/// Height of the history list, in units: about seven rows.
const HISTORY_H: f32 = 330.0;

/// The history list: the bottom of the page.
fn history_rect(page: Rect, u: f32) -> Rect {
    Rect::new(page.x, page.bottom() - HISTORY_H * u, page.w, HISTORY_H * u)
}

/// How many charts the Progress tab shows now.
fn progress_charts(p: &Progress) -> usize {
    match (&p.data, p.preset()) {
        (None, _) => 0,
        (_, Some(x)) if x.settings.kind == PAGE => 4,
        (_, Some(_)) => 3,
        _ => 2,
    }
}

/// The rows the charts take: the Notes chart and the time played share one when the width allows.
fn progress_rows(p: &Progress, area: Rect, u: f32) -> usize {
    let n = progress_charts(p);
    if side_by_side(area, u) && p.preset().is_some() { n.saturating_sub(1) } else { n }
}

/// The Progress page: controls, then the score chart(s) of the chosen preset, the time played by every game and
/// the history of the games the preset and the period select.
fn progress_tab(a: &Assets, tr: &Tr, p: &mut Progress, hist: &mut History, area: Rect, m: Mouse, shift: f32) {
    let (u, f) = (unit(screen_width(), screen_height(), STATS_MIN_W), &a.fonts);
    if p.data.is_none() {
        return centered(&f.regular, tr.progress_unavailable, area, 22.0 * u, TEXT_DIM);
    }
    let c = controls_layout(area, u);
    let name = p.preset().map_or(tr.no_preset.to_string(), |x| x.name.clone());
    if dropdown_button(f, m, c.menu, &name, u) && !p.presets.is_empty() {
        (p.menu, p.menu_scroll) = (true, Default::default());
    }
    let names: Vec<(&str, &str)> = tr.periods.iter().map(|n| ("", *n)).collect();
    let mut period = p.period;
    segmented(f, m, c.period, &names, &mut period, u);
    p.set_period(period);
    if let Some(w) = p.window() {
        if arrow_button(m, c.prev, true, w.older, u) {
            p.go(true, &w);
        }
        if arrow_button(m, c.next, false, w.newer, u) {
            p.go(false, &w);
        }
    }
    let (Some(w), Some(data)) = (p.window(), p.data.as_ref()) else { return };
    centered(&f.bold, &range_label(&w, &tr.months), c.range, 16.0 * u, TEXT);
    let x_labels: Vec<String> = (0..w.buckets.len()).map(|i| bucket_label(&w, i, &tr.months)).collect();
    let x_tips: Vec<String> = (0..w.buckets.len()).map(|i| bucket_title(&w, i, &tr.months)).collect();
    let preset = p.preset();
    let page = preset.is_some_and(|x| x.settings.kind == PAGE);
    let list = history_rect(area, u);
    let below = Rect::new(area.x, c.bottom + 16.0 * u, area.w, (list.y - 16.0 * u - c.bottom - 16.0 * u).max(0.0));
    let rects = progress_rects(below, progress_charts(p), side_by_side(area, u) && preset.is_some(), u);
    let mean = |a| [(a, ACCENT), (tr.legend_mean, SERIES_MEAN)];
    match preset {
        None => {
            card(rects[0], 20.0 * u, SURFACE);
            centered(&f.regular, tr.no_preset, rects[0], 18.0 * u, TEXT_DIM);
        }
        Some(x) => {
            let title = if page { tr.right_answers } else { tr.score_title };
            let s = series(&data.games, x.id, &w, Metric::Score);
            draw_lines(f, m, rects[0], title, mean(tr.legend_max), &s, &x_labels, &x_tips, 1.0, &|v| round1(v).to_string(), tr.no_games, u);
            if page {
                let s = series(&data.games, x.id, &w, Metric::Time);
                draw_lines(f, m, rects[1], tr.time_title, mean(tr.legend_best), &s, &x_labels, &x_tips, 1000.0, &|v| chrono_label(v * 1000.0), tr.no_games, u);
            }
            let texts = NoteTexts {
                title: tr.notes_title,
                mean_time: tr.legend_mean_time,
                errors: tr.legend_errors,
                best: tr.legend_best,
                worst: tr.legend_worst,
                empty: tr.no_games,
                notes: SOLFEGE,
            };
            draw_note_bars(f, m, rects[rects.len() - 2], &texts, &note_stats(&data.games, x.id, &w), u);
        }
    }
    let played: Vec<f64> = time_played(&data.games, &w).into_iter().map(|ms| ms as f64).collect();
    let unit_ms = time_unit(played.iter().copied().fold(0.0, f64::max));
    let label = |v: f64| if unit_ms < 3_600_000.0 { format!("{} min", round1(v)) } else { format!("{} h", round1(v)) };
    draw_bars(f, m, rects[rects.len() - 1], tr.time_played, &played, &x_labels, &x_tips, unit_ms, &label, tr.no_games, u);
    let (first, last) = (w.buckets.first().map_or(i64::MIN, |b| b.first), w.buckets.last().map_or(i64::MAX, |b| b.last));
    let id = preset.map(|x| x.id);
    history_tab(a, tr, hist, list, &|r| r.preset_id == id && (first..=last).contains(&r.epoch_day), m, shift);
}

/// The open preset list, drawn last so it covers the charts.
fn progress_list(a: &Assets, p: &mut Progress, area: Rect) {
    let u = unit(screen_width(), screen_height(), STATS_MIN_W);
    let names: Vec<&str> = p.presets.iter().map(|x| x.name.as_str()).collect();
    let bounds = Rect::new(0.0, 0.0, screen_width(), screen_height());
    let button = controls_layout(area, u).menu;
    match dropdown_list(&a.fonts, Mouse::now(), button, &names, p.selected, &mut p.menu_scroll, bounds, platform::escape_pressed(), u) {
        Some(Choice::Pick(i)) => (p.selected, p.menu) = (i, false),
        Some(Choice::Close) => p.menu = false,
        None => {}
    }
}

/// The games `keep` selects, newest first, in a list of a fixed size that scrolls with the wheel or a finger.
/// `shift` is how far the page is scrolled, for the raw touch position.
fn history_tab(a: &Assets, tr: &Tr, hist: &mut History, list: Rect, keep: &dyn Fn(&HistoryRow) -> bool, m: Mouse, shift: f32) {
    let (u, f) = (unit(screen_width(), screen_height(), STATS_MIN_W), &a.fonts);
    // On a narrow screen (a phone held upright: the unit is at its floor there) a row takes two lines.
    let narrow = list.w < 700.0 * u;
    let (pad, row_h, fs) = (24.0 * u, if narrow { 64.0 * u } else { 44.0 * u }, if narrow { 16.0 * u } else { 18.0 * u });
    let unavailable = hist.rows.is_none();
    let rows: Vec<_> = hist.rows.as_deref().unwrap_or_default().iter().filter(|(_, r)| keep(r)).collect();
    let scroll = &mut hist.scroll;
    let content_h = rows.len() as f32 * row_h;
    draw_rectangle(list.x, list.y, list.w, list.h, BG);
    let wheel = if list.contains(m.pos) { mouse_wheel().1 } else { 0.0 };
    *scroll = clamp_scroll(*scroll - wheel * 3.0 * row_h, content_h, list.h);
    if platform::touch() {
        hist.drag.offset = *scroll;
        let raw = Mouse::raw();
        let inside = list.contains(raw.pos + vec2(0.0, shift)) || hist.drag.dragging();
        hist.drag.update(if inside { raw } else { Mouse::NONE }, content_h - list.h, 8.0 * platform::density(), get_frame_time());
        *scroll = hist.drag.offset;
    }
    // Only the visible rows are measured and drawn.
    let first = (*scroll / row_h) as usize;
    let last = (((*scroll + list.h) / row_h).ceil() as usize).min(rows.len());
    let cols = [0.0, 0.2, 0.56, 0.68];
    let col_x = |c: usize| list.x + list.w * cols[c];
    for (i, (c, r)) in rows.iter().enumerate().take(last).skip(first) {
        let y = list.y + i as f32 * row_h - *scroll;
        if i % 2 == 0 {
            let (top, bottom) = (y.max(list.y), (y + row_h).min(list.bottom()));
            rounded_rect(Rect::new(list.x, top, list.w, bottom - top), (8.0 * u).min((bottom - top) / 2.0), SURFACE);
        }
        // The list is not clipped: a row's text shows once the row is whole.
        if y < list.y || y + row_h > list.bottom() {
            continue;
        }
        let (mid, dim) = (y + row_h / 2.0, if r.finished { TEXT } else { TEXT_DIM });
        let mark = if r.record { ACCENT } else { TEXT_DIM };
        if narrow {
            // Line 1: date, then score and record mark on the right; line 2: what was played and for how long.
            let (l1, l2, right) = (y + 0.32 * row_h, y + 0.72 * row_h, list.right() - pad / 2.0);
            text(&f.regular, &c[0], list.x + pad / 2.0, l1, fs, TEXT_DIM);
            let (star, rest) = c[4].strip_prefix('★').map_or((false, c[4].as_str()), |r| (true, r.trim_start()));
            let mut x = right - text_width(&f.bold, rest, fs);
            text(&f.bold, rest, x, l1, fs, mark);
            if star {
                x -= 1.4 * fs;
                draw_star(x + 0.5 * fs, l1, 0.5 * fs, mark);
            }
            text_right(&f.bold, &c[3], x - 0.6 * fs, l1, fs, dim);
            text(&f.regular, &c[1], list.x + pad / 2.0, l2, 0.9 * fs, dim);
            text_right(&f.regular, &c[2], right, l2, 0.9 * fs, TEXT_DIM);
            continue;
        }
        text(&f.regular, &c[0], col_x(0) + pad / 2.0, mid, fs, TEXT_DIM);
        // The game column shrinks rather than run into the next one (a tune's page in a narrow window).
        let room = list.w * (cols[2] - cols[1]) - 0.5 * fs;
        text(&f.regular, &c[1], col_x(1), mid, fs * (room / text_width(&f.regular, &c[1], fs)).min(1.0), dim);
        text(&f.regular, &c[2], col_x(2), mid, fs, TEXT_DIM);
        text_right(&f.bold, &c[3], col_x(3) + 3.0 * fs, mid, fs, dim);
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
    if content_h > list.h {
        let bar_h = list.h * list.h / content_h;
        let y = list.y + (list.h - bar_h) * *scroll / (content_h - list.h);
        rounded_rect(Rect::new(list.right() - 4.0 * u, y, 4.0 * u, bar_h), R_PILL, BUTTON_DOWN);
    }
    if unavailable {
        centered(&f.regular, tr.history_unavailable, list, 22.0 * u, TEXT_DIM);
    } else if rows.is_empty() {
        centered(&f.regular, tr.no_games, list, 22.0 * u, TEXT_DIM);
    }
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

/// The line above the staff: caption and value on the left and on the right; the right value turns red when
/// `alarm`. The right value has room for `widest`, so its caption does not jump.
fn header(f: &Fonts, r: Rect, left: (&str, &str), right: (&str, &str), widest: &str, alarm: bool, u: f32) {
    let (small, big, y, pad, gap) = (16.0 * u, 26.0 * u, r.y + r.h / 2.0, 12.0 * u, 10.0 * u);
    text(&f.regular, left.0, r.x + pad, y, small, TEXT_DIM);
    text(&f.bold, left.1, r.x + pad + text_width(&f.regular, left.0, small) + gap, y, big, TEXT);
    text_right(&f.bold, right.1, r.right() - pad, y, big, if alarm { WRONG_ON_DARK } else { TEXT });
    text_right(&f.regular, right.0, r.right() - pad - text_width(&f.bold, widest, big) - gap, y, small, TEXT_DIM);
}

/// Two captioned values stacked in a left panel, centred and spread evenly over its height.
fn side_stats(f: &Fonts, r: Rect, items: [(&str, &str); 2], u: f32) {
    for (i, (caption, value)) in items.into_iter().enumerate() {
        let y = r.y + r.h * (i + 1) as f32 / 3.0;
        centered(&f.regular, caption, Rect::new(r.x, y - 26.0 * u, r.w, 20.0 * u), 16.0 * u, TEXT_DIM);
        centered(&f.bold, value, Rect::new(r.x, y - 4.0 * u, r.w, 34.0 * u), 26.0 * u, TEXT);
    }
}

/// "Melodies: A, B, C" for the end panel: as many titles as `fits`, then an ellipsis; empty without titles.
fn melodies_line(label: &str, titles: &[&str], fits: impl Fn(&str) -> bool) -> String {
    if titles.is_empty() {
        return String::new();
    }
    let full = format!("{label}: {}", titles.join(", "));
    if fits(&full) {
        return full;
    }
    (1..titles.len()).rev().map(|k| format!("{label}: {}…", titles[..k].join(", "))).find(|l| fits(l)).unwrap_or_else(|| format!("{label}: …"))
}

/// Score panel over the dimmed game: `big` result, record line, `detail` line. Clicks outside it are ignored: a
/// late click on a note must not close it. `Some(true)` plays again, `Some(false)` goes home.
fn end_panel(f: &Fonts, tr: &Tr, u: f32, big: &str, title: EndTitle, detail: &str, tunes: &[&str]) -> Option<bool> {
    let pad = 24.0 * u;
    let b = modal_box(480.0 * u, 330.0 * u, pad);
    let row = |y: f32, hh: f32| Rect::new(b.x, b.y + y * u, b.w, hh * u);
    centered(&f.regular, &tr.game_over.to_uppercase(), row(24.0, 20.0), 16.0 * u, TEXT_DIM);
    centered(&f.bold, big, row(48.0, 96.0), 88.0 * u, TEXT);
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
    let parts = match title {
        EndTitle::NewBest(prev) => {
            let mut p = vec![(tr.new_best.to_string(), true, ACCENT, 22.0 * u)];
            p.extend(prev.map(|v| dim(format!("{} {v}", tr.previous))));
            p
        }
        EndTitle::Best(best) => vec![dim(tr.best.to_string()), (best.unwrap_or_else(|| score_or_dash(None)), true, TEXT, 22.0 * u)],
    };
    line(row(152.0, 30.0), &parts);
    centered(&f.regular, detail, row(186.0, 26.0), 18.0 * u, TEXT_DIM);
    let played = melodies_line(tr.melodies_played, tunes, |t| text_width(&f.regular, t, 15.0 * u) <= b.w - 2.0 * pad);
    centered(&f.regular, &played, row(214.0, 22.0), 15.0 * u, TEXT_DIM);
    let (gap, bh) = (12.0 * u, 60.0 * u);
    let bw = (b.w - 2.0 * pad - gap) / 2.0;
    let by = b.bottom() - pad - bh;
    let m = Mouse::now();
    let home = button_hint(f, m, Rect::new(b.x + pad, by, bw, bh), tr.home, tr.esc, 22.0 * u, false);
    let again = button_hint(f, m, Rect::new(b.x + pad + bw + gap, by, bw, bh), tr.play_again, tr.enter, 22.0 * u, true);
    if again || enter_pressed() {
        return Some(true);
    }
    (home || platform::escape_pressed()).then_some(false)
}

/// A game (stream or page) is running: the microphone listens and the metronome ticks only then.
/// The app was paused during a game: it is abandoned like Escape does (saved only with answers). Pausing is not a
/// frame: the game clock would have run on, a stream game would end by itself and a page chronometer would count it.
fn abandon_on_pause(db: &Db, screen: &mut Screen, paused: bool) {
    if !paused {
        return;
    }
    match screen {
        Screen::Game(g, preset) if !g.stopped => {
            if !g.answers.is_empty() {
                record(db, g, *preset, false);
            }
        }
        Screen::Page(g, preset) if !g.finished() => {
            if !g.answers.is_empty() {
                record_page(db, g, *preset, false, now_ms());
            }
        }
        _ => return,
    }
    *screen = Screen::Start;
}

fn listens(screen: &Screen) -> bool {
    match screen {
        Screen::Game(g, _) => !g.stopped,
        Screen::Page(g, _) => !g.finished(),
        _ => false,
    }
}

/// Answers that come from beside the mouse and the keys this frame: the voice, the MIDI keyboard's note, and
/// whether a keyboard is connected (the note buttons then give way to the staff).
#[derive(Clone, Copy)]
struct Remote {
    voiced: Option<usize>,
    played: Option<u8>,
    piano: bool,
}

fn game_screen(a: &mut Assets, tr: &Tr, db: &Db, g: &mut Game, preset: Option<i64>, remote: Remote, downs: &[Vec2]) -> Option<Screen> {
    if platform::escape_pressed() && !g.stopped {
        if !g.answers.is_empty() {
            record(db, g, preset, false);
        }
        return Some(Screen::Start);
    }
    if let Some((right, n)) = g.apply_key()
        && let Some(i) = sound_to_play(right, n, db.flag("mute"), db.flag("mute_duck"))
    {
        a.play(i);
    }
    let (w, h) = (screen_width(), screen_height());
    let l = game_layout(w, h, g.settings.clef == 2, !remote.piano);
    // A new window size keeps a running game going; so does the row of buttons showing or hiding.
    if !g.stopped {
        g.resize(view_w(&l));
    }
    let (notes, pos) = g.visible(view_w(&l));
    if g.tick(pos, now_ms()) {
        record(db, g, preset, true);
    }
    let u = unit(w, h, PLAY_MIN_W);
    let remaining = g.settings.duration_ms as f64 - g.elapsed_ms();
    let (score, time) = (g.score.to_string(), remaining_label(remaining));
    header(&a.fonts, l.top, (tr.score, &score), (tr.time, &time), "0:00", time_bar_alarm(remaining), u);
    draw_zone(&a.fonts, g, &notes, l.band, l.ratio);
    let enabled = mouse_enabled(g.stopped, g.elapsed_ms());
    let (m, downs) = if enabled { (Mouse::now(), downs) } else { (Mouse::NONE, &[][..]) };
    // Several answers in one frame (mouse, keys, voice, MIDI): the highest note wins.
    let key = if g.stopped { None } else { NOTE_KEYS.iter().rposition(|&k| is_key_pressed(k)) };
    let voiced = remote.voiced.filter(|_| !g.stopped);
    let keyboard = remote.played.filter(|_| !g.stopped).map(|n| midi::answer(n, g.current_note(), db.flag_or("midi_octave", true)));
    for (k, (k_rect, name)) in cells(l.keys, 7, 8.0 * u).zip(SOLFEGE).enumerate() {
        let lit = !g.stopped && is_key_down(NOTE_KEYS[k]);
        if !remote.piano && note_button(&a.fonts, m, downs, k_rect, k, name, KEY_LABELS[k], lit, 0.35 * k_rect.h.min(k_rect.w)) || key == Some(k) || voiced == Some(k) || keyboard == Some(k) {
            g.press(k);
        }
    }
    if g.stopped {
        // The game was recorded when it ended: the panel only navigates.
        let (right, wrong) = tally(&g.answers);
        let detail = format!("{right} {} · {wrong} {}", tr.right, tr.wrong);
        let again = end_panel(&a.fonts, tr, u, &g.score.to_string(), end_title(g.score, g.best), &detail, &g.titles())?;
        return Some(if again { start_game(db, g.settings, preset) } else { Screen::Start });
    }
    None
}

/// Same frame order as `game_screen`: the answer remembered from the last frame, drawing, then the note buttons.
fn page_screen(a: &mut Assets, tr: &Tr, db: &Db, g: &mut PageGame, preset: Option<i64>, remote: Remote, downs: &[Vec2]) -> Option<Screen> {
    let now = now_ms();
    let quit = |g: &PageGame| {
        if !g.answers.is_empty() {
            record_page(db, g, preset, false, now);
        }
        Some(Screen::Start)
    };
    if platform::escape_pressed() && !g.finished() {
        return quit(g);
    }
    if let Some((right, n)) = g.apply_key(now) {
        if let Some(i) = sound_to_play(right, n, db.flag("mute"), db.flag("mute_duck")) {
            a.play(i);
        }
        if g.finished() {
            record_page(db, g, preset, true, now);
        }
    }
    let (w, h) = (screen_width(), screen_height());
    let (u, l, f) = (unit(w, h, PLAY_MIN_W), page_layout(w, h, g.settings.clef, g.bars(), !remote.piano, platform::touch().then(platform::density)), &a.fonts);
    let done = g.finished();
    let enabled = mouse_enabled(done, g.elapsed_ms(now));
    let (m, downs) = if enabled { (Mouse::now(), downs) } else { (Mouse::NONE, &[][..]) };
    let (notes, time) = (format!("{}/{}", g.cursor, g.total()), chrono_label(g.elapsed_ms(now)));
    let clef = g.settings.clef;
    let scroll = page_scroll(g.line_of(g.cursor.min(g.total().saturating_sub(1)), l.measures), page::line_h(clef) * l.ratio, l.view.h, l.max_scroll);
    if platform::touch() {
        draw_rectangle(l.top.x, l.top.y, l.top.w, l.view.bottom() - l.top.y, ui::PAPER);
    }
    draw_page(f, g, Rect { y: l.page.y - scroll, ..l.page }, l.ratio, l.measures);
    if l.max_scroll > 0.0 {
        // The page is not clipped: cover what spills over the header and under the view.
        draw_rectangle(0.0, 0.0, w, l.view.y, BG);
        draw_rectangle(0.0, l.view.bottom(), w, h - l.view.bottom(), BG);
    }
    if platform::touch() {
        header(f, l.top, (tr.notes_label, &notes), (tr.time, &time), "00:00", false, u);
    } else {
        side_stats(f, l.top, [(tr.notes_label, &notes), (tr.time, &time)], u);
    }
    // Several answers in one frame (mouse, keys, voice, MIDI): the highest note wins.
    let key = if done { None } else { NOTE_KEYS.iter().rposition(|&k| is_key_pressed(k)) };
    let voiced = remote.voiced.filter(|_| !done);
    let keyboard = remote.played.filter(|_| !done).map(|n| midi::answer(n, g.current_note(), db.flag_or("midi_octave", true)));
    let bh = l.keys.h / 7.0;
    for (k, name) in SOLFEGE.iter().enumerate() {
        let r = if l.row {
            cells(l.keys, 7, 8.0 * u).nth(k).unwrap_or_default()
        } else {
            Rect::new(l.keys.x, l.keys.y + k as f32 * bh + 4.0 * u, l.keys.w, (bh - 8.0 * u).max(0.0))
        };
        let lit = !done && is_key_down(NOTE_KEYS[k]);
        if !remote.piano && note_button(f, m, downs, r, k, name, KEY_LABELS[k], lit, 0.35 * r.h.min(r.w)) || key == Some(k) || voiced == Some(k) || keyboard == Some(k) {
            g.press(k);
        }
    }
    if done {
        let elapsed = g.elapsed_ms(now);
        let wrong = g.answers.iter().filter(|a| !a.correct).count();
        let detail = format!("{} · {wrong} {}", time_label(elapsed), tr.wrong);
        let title = page_end_title(g.score, g.total() as i32, elapsed as i64, g.best);
        let again = end_panel(f, tr, u, &format!("{}/{}", g.score, g.total()), title, &detail, &g.titles())?;
        return Some(if again { start_game(db, g.settings, preset) } else { Screen::Start });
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
    let settings = db.load_settings();
    let selected = start::initial_selection(db.setting("preset"), &db.presets(), &settings);
    let mut start = Start::new(settings, tempo_index(db.setting("metronome").unwrap_or(0)), selected);
    let mut screen = Screen::Start;
    let mut voice: Option<Voice> = None;
    let mut midi: Option<Midi> = None;
    let mut pointers = Pointers::new();
    platform::init();
    let mut game_screen_on = false;
    loop {
        if listens(&screen) != game_screen_on {
            game_screen_on = !game_screen_on;
            platform::set_game_screen(game_screen_on);
        }
        let want_voice = db.flag_or("voice", true);
        if want_voice != voice.is_some() {
            voice = want_voice.then(|| Voice::start(ENGINE));
        }
        if let Some(v) = &mut voice {
            v.set_listening(listens(&screen));
        }
        let voiced = voice.as_mut().and_then(Voice::update);
        if db.flag_or("midi", true) != midi.is_some() {
            midi = midi.is_none().then(Midi::default);
        }
        if let Some(m) = &mut midi {
            m.set_listening(listens(&screen));
        }
        let played = midi.as_mut().and_then(Midi::update);
        let remote = Remote { voiced, played, piano: midi.as_ref().is_some_and(Midi::keyboard) };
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
        draw_rectangle(0.0, 0.0, size.x, size.y, BG);
        let downs = pointers.downs(Mouse::now());
        abandon_on_pause(&db, &mut screen, pointers.minimized());
        let next = match &mut screen {
            Screen::Start => start_screen(&a.fonts, tr, &db, &mut start, voice.as_ref().map(Voice::state)),
            Screen::Stats(st) => stats_screen(&a, tr, st),
            Screen::Game(g, preset) => game_screen(&mut a, tr, &db, g, *preset, remote, &downs),
            Screen::Page(g, preset) => page_screen(&mut a, tr, &db, g, *preset, remote, &downs),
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

    #[cfg(not(target_os = "android"))]
    #[test]
    fn libvosk_is_linked() {
        vosk::set_log_level(vosk::LogLevel::Error);
    }

    #[test]
    fn game_layout_sane() {
        for (w, h) in [(0.0, 0.0), (0.0, 720.0), (1.0, 1.0), (220.0, 720.0), (320.0, 200.0), (1280.0, 720.0), (3840.0, 2160.0), (3840.0, 400.0), (800.0, 2000.0), (1080.0, 2272.0), (2272.0, 1080.0), (945.0, 2100.0)] {
            for (both, buttons) in [(false, false), (false, true), (true, false), (true, true)] {
                let l = game_layout(w, h, both, buttons);
                assert!(buttons || l.keys.h == 0.0);
                for r in [l.top, l.band, l.keys].into_iter().filter(|_| w >= 1.0 && h >= 1.0) { assert!(r.w >= 0.0 && r.h >= 0.0 && r.x >= 0.0 && r.y >= 0.0 && r.right() <= w + 0.5 && r.bottom() <= h + 0.5); }
                assert!(view_w(&l).is_finite() && view_w(&l) >= LOOKAHEAD - 1e-3);
            }
        }
    }

    #[test]
    fn a_phone_held_upright_gets_thumb_sized_note_buttons() {
        // 411 x 914 dp at 2.625 px per dp: the seven buttons are at least 48 dp wide and tall.
        let d = 2.625;
        let kw = 411.0 * d - 2.0 * 18.0 * d;
        let h = key_row_h(411.0 * d, 914.0 * d, kw, true);
        assert!(h >= 48.0 * d && kw / 7.0 >= 48.0 * d, "{:?}", (kw / 7.0 / d, h / d));
        // Sideways it is a thin row, still tall enough for a finger.
        assert!(key_row_h(914.0 * d, 411.0 * d, 700.0 * d, true) >= 48.0 * d);
        // The desktop never gets the tall band, whatever the shape.
        assert_eq!(key_row_h(400.0, 1000.0, 360.0, false), (0.16f32 * 1000.0).min(0.75 * 360.0 / 7.0));
    }

    #[test]
    fn game_layout_keeps_16_9_and_centres_a_tall_window() {
        // The 16:9 sizes are what the single scaled layout gave: the band fills the height between the buttons.
        for (w, h) in [(1280.0, 720.0), (1366.0, 768.0), (1920.0, 1080.0)] {
            let l = game_layout(w, h, false, true);
            let u = h / 720.0;
            assert!((l.top.y - 18.0 * u).abs() < 0.01 && (l.keys.bottom() - (h - 18.0 * u)).abs() < 0.01, "{w}x{h}");
            assert!((view_w(&l) - 235.7).abs() < 0.2, "{w}x{h}: {}", view_w(&l));
        }
        // A half screen keeps the same look-ahead, so the staff is smaller than the height allows, and the
        // header, staff and buttons sit together in the middle.
        let l = game_layout(960.0, 1080.0, false, true);
        assert!((view_w(&l) - 906.0 / l.ratio).abs() < 0.01 && view_w(&l) < 236.0);
        let (above, below) = (l.top.y, 1080.0 - l.keys.bottom());
        assert!(above > 100.0 && (above - below).abs() < 0.01, "{above} {below}");
        // Without the buttons the staff alone is centred.
        let l = game_layout(960.0, 1080.0, false, false);
        assert!((l.top.y - (1080.0 - l.band.bottom())).abs() < 0.01);
    }

    #[test]
    fn page_layout_sane() {
        for (w, h) in [(0.0, 0.0), (0.0, 720.0), (1.0, 1.0), (220.0, 720.0), (320.0, 200.0), (1280.0, 720.0), (3840.0, 2160.0), (3840.0, 400.0), (800.0, 2000.0)] {
            for (clef, buttons, bars) in (0..3).flat_map(|c| [(c, false, page::total(c) / 4), (c, true, page::total(c) / 2), (c, true, 60)]) {
                let l = page_layout(w, h, clef, bars, buttons, None);
                assert!(l.ratio.is_finite() && l.ratio >= 0.0, "{w}x{h} {clef}");
                assert!((l.page.w - page::page_w(5) * l.ratio).abs() < 0.01 && (l.page.h - page::page_h(clef, 5, bars) * l.ratio).abs() < 0.01 && l.measures == 5 && l.max_scroll == 0.0);
                for r in [l.top, l.page, l.keys, l.free].into_iter().filter(|_| w >= 100.0 && h >= 100.0) { assert!(r.w >= 0.0 && r.h >= 0.0 && r.x >= 0.0 && r.y >= 0.0 && r.right() <= w + 0.5 && r.bottom() <= h + 0.5, "{w}x{h} {clef} {r:?}"); }
                // The header sits on the page's paper, and the sheet stays clear of the buttons.
                let clear = if l.row { l.page.bottom() + page::PAD * l.ratio <= l.keys.y + 0.5 } else { l.page.right() <= l.keys.x + 0.5 };
                assert!(w < 1.0 || (l.free.w == 0.0 || l.top.right() <= l.free.x + 0.5 && clear), "{w}x{h} {clef}");
                assert!(buttons || !l.row);
            }
        }
    }

    #[test]
    fn page_buttons_go_where_the_page_is_bigger() {
        for clef in 0..3 {
            // 16:9: a column beside the sheet, as before.
            let bars = page::total(clef) / 4;
            assert!(!page_layout(1280.0, 720.0, clef, bars, true, None).row, "{clef}");
            assert!(!page_layout(1920.0, 1080.0, clef, bars, true, None).row, "{clef}");
        }
        // A half screen: the row under the sheet gives a bigger page than a column squeezing it.
        let l = page_layout(960.0, 1080.0, 0, 30, true, None);
        assert!(l.row && l.ratio > 1.0 && l.ratio > page_fit(960.0, 1080.0, 0, 30, true, false, None).ratio);
        assert!(l.keys.w > l.keys.h * 7.0 && !page_layout(960.0, 1080.0, 0, 30, false, None).row);
    }

    #[test]
    fn a_phone_page_is_legible_and_scrolls() {
        let d = 2.625;
        for clef in 0..3 {
            // 411 x 914 dp upright: fewer measures per line, the buttons in a row, staff lines at least 8 dp apart.
            let bars = page::total(clef) / 4;
            let l = page_layout(411.0 * d, 914.0 * d, clef, bars, true, Some(d));
            assert!(l.row && l.measures < 5 && l.ratio * 7.0 >= 8.0 * d - 0.01, "{clef} {} {}", l.measures, l.ratio * 7.0 / d);
            assert!(l.max_scroll > 0.0 && l.page.w <= 411.0 * d && l.view.bottom() <= l.keys.y + 0.5 && l.view.h > 0.0);
            // Sideways: the buttons in a column, still legible.
            let l = page_layout(914.0 * d, 411.0 * d, clef, bars, true, Some(d));
            assert!(!l.row && l.ratio * 7.0 >= 8.0 * d - 0.01 && l.view.right() <= l.keys.x + 0.5, "{clef}");
            assert!(l.max_scroll > 0.0 && l.view.bottom() <= 411.0 * d + 0.5);
        }
        // A 384 dp wide phone (1080 px at 450 dpi) still gets two measures a line, not one.
        assert_eq!(page_layout(1080.0, 2340.0, 0, 30, true, Some(450.0 / 160.0)).measures, 2);
    }

    #[test]
    fn the_page_scrolls_with_the_cursor() {
        // 8 lines of 100 px, 450 px of view (4 lines + a bit), 800 px of page to scroll through, 16 notes a line.
        let at = |cursor: usize| page_scroll(cursor / 16, 100.0, 450.0, 350.0);
        assert_eq!([at(0), at(15), at(16), at(32), at(48)], [0.0, 0.0, 0.0, 100.0, 200.0]);
        assert_eq!([at(112), at(119), at(120)], [350.0, 350.0, 350.0]);
        // Two lines or less in view: the current line sits at the top.
        assert_eq!(page_scroll(2, 200.0, 250.0, 1000.0), 400.0);
        // Nothing to scroll: still.
        assert_eq!(page_scroll(5, 100.0, 450.0, 0.0), 0.0);
    }

    #[test]
    fn page_window_grows_to_a_legible_size() {
        for clef in 0..3 {
            for (w, h) in [(1280.0, 720.0), (800.0, 600.0), (2000.0, 300.0)] {
                let bars = page::total(clef) / 4;
                let (tw, th) = page_window_size(clef, bars, w, h).unwrap();
                assert!(tw >= w && th >= h);
                assert!(page_layout(tw, th, clef, bars, true, None).ratio >= PAGE_MIN_RATIO - 1e-3, "{clef} {w}x{h} -> {tw}x{th}");
            }
            assert_eq!(page_window_size(clef, page::total(clef) / 4, 3840.0, 2160.0), None);
        }
    }

    #[test]
    fn page_ranking() {
        assert_eq!(page_end_title(40, 120, 90_000, Some((39, 60_000, None))), EndTitle::NewBest(Some("39 · 1:00.0".into())));
        assert_eq!(page_end_title(40, 120, 80_000, Some((40, 90_000, None))), EndTitle::NewBest(Some("40 · 1:30.0".into())));
        assert_eq!(page_end_title(40, 120, 90_000, Some((40, 90_000, None))), EndTitle::Best(Some("40 · 1:30.0".into())));
        assert_eq!(page_end_title(39, 120, 10_000, Some((40, 90_000, None))), EndTitle::Best(Some("40 · 1:30.0".into())));
        assert_eq!(page_end_title(0, 120, 10_000, None), EndTitle::Best(None));
        assert_eq!(page_end_title(1, 120, 10_000, None), EndTitle::NewBest(None));
        // A melody page counts right answers over the notes of its page.
        let best = Some((130, 100_000, Some(165)));
        assert_eq!(page_end_title(120, 120, 90_000, best), EndTitle::NewBest(Some("130/165 · 1:40.0".into())));
        assert_eq!(page_end_title(140, 190, 90_000, best), EndTitle::Best(Some("130/165 · 1:40.0".into())));
        assert_eq!(page_end_title(130, 165, 90_000, best), EndTitle::NewBest(Some("130/165 · 1:40.0".into())));
        assert_eq!(page_end_title(130, 165, 100_000, best), EndTitle::Best(Some("130/165 · 1:40.0".into())));
        assert_eq!(page_end_title(0, 165, 10_000, None), EndTitle::Best(None));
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
        assert!(listens(&Screen::Game(game(), None)));
        let mut stopped = game();
        stopped.stopped = true;
        assert!(!listens(&Screen::Game(stopped, None)));
        let mut p = Box::new(PageGame::new(Settings::default(), None, 0.0, 0));
        assert!(listens(&Screen::Page(p, None)));
        p = Box::new(PageGame::new(Settings::default(), None, 0.0, 0));
        p.cursor = p.total();
        assert!(!listens(&Screen::Page(p, Some(1))));
    }

    #[test]
    fn a_pause_abandons_a_running_game_only() {
        let db = Db::disabled();
        let game = || Screen::Game(Box::new(Game::new(Settings::default(), None, 1000.0, 0.0, 0)), None);
        let page = || Screen::Page(Box::new(PageGame::new(Settings::default(), None, 0.0, 0)), None);
        for mut s in [game(), page()] {
            abandon_on_pause(&db, &mut s, false);
            assert!(listens(&s), "no pause, no change");
            abandon_on_pause(&db, &mut s, true);
            assert!(matches!(s, Screen::Start));
        }
        let mut done = Box::new(PageGame::new(Settings::default(), None, 0.0, 0));
        done.cursor = done.total();
        let mut s = Screen::Page(done, None);
        abandon_on_pause(&db, &mut s, true);
        assert!(matches!(s, Screen::Page(..)), "a finished page keeps its end panel");
    }

    #[test]
    fn time_labels() {
        assert_eq!(remaining_label(120_000.0), "2:00");
        assert_eq!(remaining_label(59_001.0), "1:00");
        assert_eq!(remaining_label(9_500.0), "0:10");
        assert_eq!(remaining_label(0.0), "0:00");
        assert!(time_bar_alarm(9_999.0) && !time_bar_alarm(10_000.0));
        assert_eq!(chrono_label(59_999.0), "0:59");
        assert_eq!(chrono_label(125_000.0), "2:05");
        assert_eq!(time_label(65_349.0), "1:05.3");
        assert_eq!(time_label(0.0), "0:00.0");
        assert_eq!(best_label(None), "–");
        assert_eq!(best_label(Some((42, None, None))), "42");
        assert_eq!(best_label(Some((42, Some(65_349), None))), "42 · 1:05.3");
        assert_eq!(best_label(Some((71, Some(185_400), Some(131)))), "71/131 · 3:05.4");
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
        assert_eq!(metronome_to_play(true, false, Some(120)), Some(16));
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
        assert_eq!(end_title(48, Some(42)), EndTitle::NewBest(Some("42".into())));
        assert_eq!(end_title(10, None), EndTitle::NewBest(None));
        assert_eq!(end_title(0, None), EndTitle::Best(None));
        assert_eq!(end_title(42, Some(42)), EndTitle::Best(Some("42".into())));
    }

    #[test]
    fn tally_ignores_missed_notes() {
        let a = |key, correct| Answer { note: 16, key, correct, response_ms: None };
        assert_eq!(tally(&[a(Some(0), true), a(Some(1), false), a(None, false), a(Some(0), true)]), (2, 1));
    }

    #[test]
    fn the_melodies_line_fits_or_is_cut_at_a_title() {
        let titles = ["Frère Jacques", "Au clair de la lune", "Ode to Joy"];
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(melodies_line("Melodies", &[], fits(99)), "");
        assert_eq!(melodies_line("Melodies", &titles, fits(99)), "Melodies: Frère Jacques, Au clair de la lune, Ode to Joy");
        assert_eq!(melodies_line("Melodies", &titles, fits(50)), "Melodies: Frère Jacques, Au clair de la lune…");
        assert_eq!(melodies_line("Melodies", &titles, fits(30)), "Melodies: Frère Jacques…");
        assert_eq!(melodies_line("Melodies", &titles, fits(5)), "Melodies: …");
    }

    #[test]
    fn history_labels() {
        let row = HistoryRow { epoch_day: 0, preset_id: None, total: 0, month: 11, day: 30, time: "21:42".into(), settings: Settings::default(),
                               score: 48, finished: true, elapsed_ms: None, record: true, preset: Some("easy G".into()) };
        assert_eq!(history_columns(&i18n::EN, &row), ["Nov 30 21:42", "G clef · easy G", "2 min", "48", "★ best"].map(String::from));
        let custom = HistoryRow { epoch_day: 0, preset_id: None, settings: Settings { clef: 2, low: 1, high: 30, duration_ms: 90_000, ..Settings::default() },
                                  finished: false, record: false, time: row.time.clone(), preset: None, ..row };
        assert_eq!(history_columns(&i18n::EN, &custom)[1..], ["G and F clefs · custom", "1 min 30", "–", "abandoned"].map(String::from));
        let page = HistoryRow { epoch_day: 0, preset_id: None, settings: Settings { kind: game::PAGE, ..Settings::default().with_clef(2) }, elapsed_ms: Some(185_400), score: 71,
                                preset: Some("easy G+F".into()), ..row };
        assert_eq!(history_columns(&i18n::EN, &page)[1..], ["Page · G and F clefs · easy G+F", "3:05.4", "71/80", "★ best"].map(String::from));
        // A melody page ends on a tune: its length is not the page's nominal count.
        let tunes = HistoryRow { settings: Settings { melody: true, ..page.settings }, ..page };
        assert_eq!(history_columns(&i18n::EN, &tunes)[1], "Page · G and F clefs · Melodies · easy G+F");
        assert_eq!(history_columns(&i18n::EN, &HistoryRow { total: 131, ..tunes })[3], "71/131");
        let stream = HistoryRow { epoch_day: 0, preset_id: None, total: 0, month: 11, day: 30, time: "21:42".into(), settings: Settings { melody: true, ..Settings::default() },
                                  score: 48, finished: true, elapsed_ms: None, record: true, preset: Some("easy G".into()) };
        assert_eq!(history_columns(&i18n::EN, &stream)[1], "G clef · Melodies · easy G");
    }

    #[test]
    fn scroll_is_clamped() {
        assert_eq!(clamp_scroll(-50.0, 1000.0, 400.0), 0.0);
        assert_eq!(clamp_scroll(900.0, 1000.0, 400.0), 600.0);
        assert_eq!(clamp_scroll(100.0, 300.0, 400.0), 0.0);
    }
}
