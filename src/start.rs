//! The start screen: presets, a collapsible "Game settings" section (game type, clef, note range with draggable
//! ends, a note source (random or tunes), sliders: no duration or speed for a page, no interval for tunes), then the metronome, best score and GO.

use macroquad::prelude::*;

use crate::db::{Best, Db, HISTORY_LIMIT, MAX_PRESETS, Preset};
use crate::game::{CLEF_SPAN, PAGE, SPEEDS, Settings};
use crate::i18n::Tr;
use crate::staff::{ambitus_head, draw_ambitus, note_at_px};
use crate::stats::Progress;
use crate::ui::*;
use crate::voice::VoiceState;
use crate::{History, Screen, Stats, best_label, duration_label, history_columns, start_game};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    Low,
    High,
}

/// The inline name field: a new preset (`target` `None`) or a rename.
pub struct Editing {
    pub target: Option<i64>,
    pub text: String,
    /// A long press opened the field: the finger's release, outside the field, is not a click away from it.
    pub held: bool,
}

/// A preset action waiting for confirmation, with the number of games it concerns.
#[derive(Clone, Copy)]
pub enum Confirm {
    Overwrite { id: i64, games: i64 },
    Delete { id: i64, games: i64 },
    /// Adds the missing built-in presets back (from the Settings dialog, which hides meanwhile).
    Restore,
}

pub struct Start {
    pub settings: Settings,
    /// The preset last loaded; it is active while the settings are still its game (see `active`).
    selected: Option<i64>,
    /// The end being dragged and the settings before the drag, to restore on Escape.
    drag: Option<(End, Settings)>,
    /// The Settings window when open: (mute, mute the duck, voice answers, MIDI keyboard, exact octave), then the note and metronome volumes
    /// as slider steps 0..=10.
    sound: Option<([bool; 5], [usize; 2])>,
    /// Best score for these settings and preset, recomputed only when they change.
    best: Option<(Settings, Option<i64>, Option<Best>)>,
    /// Metronome slider step: 0 = off, `k` = `TEMPOS[k - 1]`. Not part of `Settings`: best scores ignore it.
    metronome: usize,
    editing: Option<Editing>,
    confirm: Option<Confirm>,
    /// The "⋯" menu of the preset bar when open (its scroll state).
    menu: Option<ListScroll>,
    /// The "Game settings" section is open. Closed at each launch.
    open: bool,
    /// The last click on a preset: (its id, when), to spot a double click.
    last_click: Option<(i64, f64)>,
    /// How far the screen is scrolled (a touch screen only: a window always fits it on desktop).
    scroll: Scroll,
    /// A finger resting on a preset renames it on a touch screen, where there is no double click.
    long: LongPress,
    /// The soft keyboard was asked to show (it follows the name field).
    keyboard: bool,
    /// Where the preset list is, and the preset it last scrolled to show.
    car: Carousel,
    shown: Option<i64>,
}

impl Start {
    pub fn new(settings: Settings, metronome: usize, selected: Option<i64>) -> Start {
        Start { settings, selected, drag: None, sound: None, best: None, metronome, editing: None, confirm: None, menu: None, open: false, last_click: None, scroll: Scroll::default(), long: LongPress::default(), keyboard: false, car: Carousel::default(), shown: None }
    }

    fn best(&mut self, db: &Db, preset: Option<i64>) -> Option<Best> {
        match self.best {
            Some((s, p, best)) if s == self.settings && p == preset => best,
            _ => {
                let best = db.best(&self.settings, preset);
                self.best = Some((self.settings, preset, best));
                best
            }
        }
    }

    /// Opens the name field. macroquad never empties its character queue: drop what was typed before (the note
    /// keys of every game).
    fn edit(&mut self, target: Option<i64>, text: String) {
        while get_char_pressed().is_some() {}
        self.editing = Some(Editing { target, text, held: false });
    }

    fn delete(&mut self, db: &Db, id: i64) {
        db.delete_preset(id);
        if self.selected == Some(id) {
            self.selected = None;
            db.set_setting("preset", 0);
        }
        self.best = None;
    }

    fn overwrite(&mut self, db: &Db, id: i64) {
        db.overwrite_preset(id, &self.settings);
        self.selected = Some(id);
        self.best = None;
    }
}

/// Setting keys of the note and metronome volumes, in percent.
const VOLUMES: [&str; 2] = ["note_volume", "metronome_volume"];

/// Moves one end of the range to note `n`, keeping `low < high` inside the clef's span.
pub fn drag_to(s: Settings, end: End, n: u8) -> Settings {
    let (lo, hi) = CLEF_SPAN[s.clef.min(2)];
    match end {
        End::Low => Settings { low: n.min(s.high.saturating_sub(1)).max(lo), ..s },
        End::High => Settings { high: n.max(s.low.saturating_add(1)).min(hi), ..s },
    }
}

/// Name of an interval of 1..=7 steps.
pub fn interval_name(tr: &Tr, interval: u8) -> &'static str {
    tr.intervals[usize::from(interval.clamp(1, 7)) - 1]
}

/// Index in `SPEEDS` of the speed nearest to `max_speed`.
pub fn speed_index(max_speed: i32) -> usize {
    (0..SPEEDS.len()).min_by_key(|&i| SPEEDS[i].abs_diff(max_speed)).unwrap_or(2)
}

/// Metronome tempos in BPM; the slider's step 0 is "off", step `k` is `TEMPOS[k - 1]`.
pub const TEMPOS: [i64; 33] = {
    let mut t = [0; 33];
    let mut i = 0;
    while i < 33 {
        t[i] = 40 + 5 * i as i64;
        i += 1;
    }
    t
};

/// Slider step of a stored tempo: 0 (off) for 0 or less, else the nearest tempo.
pub fn tempo_index(bpm: i64) -> usize {
    if bpm <= 0 {
        return 0;
    }
    1 + (0..TEMPOS.len()).min_by_key(|&i| TEMPOS[i].abs_diff(bpm)).unwrap_or(0)
}

pub fn tempo_label(tr: &Tr, index: usize) -> String {
    match index.checked_sub(1).and_then(|k| TEMPOS.get(k)) {
        Some(bpm) => format!("{bpm} BPM"),
        None => tr.off.into(),
    }
}

/// Durations go from 30 s to 5 min by 30 s.
pub fn duration_index(ms: i32) -> usize {
    (ms / 30_000 - 1).clamp(0, 9) as usize
}

/// Longest preset name, in characters.
pub const NAME_MAX: usize = 12;
/// Narrowest slider column, in units, and the gap between columns.
const SLIDER_MIN: f32 = 284.0;
const COL_GAP: f32 = 32.0;
/// Widest content and the margin either side of it, in units.
const CONTENT_MAX: f32 = 1232.0;
const MARGIN: f32 = 24.0;
/// Narrowest window, in units, the screen can still arrange: best score and GO fit on one row.
const START_MIN_W: f32 = 680.0;
/// Height of the notes band, in units: at least the height that fits a clef, at most the mock-up's with one line of presets.
const BAND_MIN: f32 = 158.0;
const BAND_MAX: f32 = 260.0;
/// Two clicks on the same preset within this time rename it.
pub const DOUBLE_CLICK_MS: f64 = 400.0;

/// Backspace removes the last character, then the typed characters are added (control characters dropped)
/// up to `NAME_MAX`.
pub fn edit_text(text: &mut String, typed: impl IntoIterator<Item = char>, backspace: bool) {
    if backspace {
        text.pop();
    }
    for c in typed.into_iter().filter(|c| !c.is_control()) {
        if text.chars().count() < NAME_MAX {
            text.push(c);
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum NameError {
    Empty,
    Taken,
}

/// The trimmed name, unless it is empty or another preset (not `target`) has it, case aside.
pub fn check_name(text: &str, presets: &[Preset], target: Option<i64>) -> Result<String, NameError> {
    let name = text.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    let lower = name.to_lowercase();
    match presets.iter().any(|p| Some(p.id) != target && p.name.to_lowercase() == lower) {
        true => Err(NameError::Taken),
        false => Ok(name.to_owned()),
    }
}

/// What the "⋯" menu offers.
#[derive(Clone, Copy)]
enum Item {
    Rename,
    Delete,
}

/// A preset block's height in units: 46; on a touch screen two 48 dp strips tall, or one when the screen is `compact`.
const BLOCK_H: f32 = 46.0;

fn block_h(u: f32, compact: bool) -> f32 {
    BLOCK_H.max(if compact { 1.0 } else { 2.0 } * crate::ui::touch_min() / u.max(1e-3))
}

/// How fast a glide closes in on its target (the flick's constants are `ui::COAST_*`).
const GLIDE_RATE: f32 = 14.0;

/// The preset list's position. `x` is how far, in pixels, the list is scrolled: the content's x at the view's left
/// edge. The blocks (`(left, right)` in content pixels, as many as there are presets) are as wide as their text, so
/// the geometry comes with each call. A drag moves it with the pointer and a release coasts; arrows, the wheel and a
/// new selection glide to a target. Where it stops it stays: nothing centres a block.
#[derive(Default)]
pub struct Carousel {
    pub x: f32,
    /// Pixels per second, after a drag.
    vel: f32,
    target: Option<f32>,
    /// A gesture under way: pointer x and `x` where it began, and whether it is a drag (moved past the slop, or caught
    /// a list that was moving: then it must not click a block).
    grab: Option<(f32, f32, bool)>,
    wheel: f32,
    /// `update` has run once: the first selection to show jumps instead of gliding.
    placed: bool,
}

/// The furthest `Carousel::x` can go for blocks in a view `view` wide: the last block at the right edge (blocks that
/// all fit: no move, the first block on the left).
pub fn carousel_max(blocks: &[(f32, f32)], view: f32) -> f32 {
    (blocks.last().map_or(0.0, |b| b.1) - view).max(0.0)
}

impl Carousel {
    fn moving(&self) -> bool {
        self.vel != 0.0 || self.target.is_some()
    }

    /// The list can still go to the left (or the right).
    pub fn can_go(&self, left: bool, max: f32) -> bool {
        if left { self.x > 0.5 } else { self.x < max - 0.5 }
    }

    /// Glides so that the block next to the one at the centre, on the left or on the right, is the one at the centre
    /// (as far as the ends allow), from where it is going.
    pub fn step(&mut self, left: bool, blocks: &[(f32, f32)], view: f32) {
        let centre = self.target.unwrap_or(self.x) + view / 2.0;
        let mid = |b: &(f32, f32)| (b.0 + b.1) / 2.0;
        let next = if left { blocks.iter().rev().find(|b| mid(b) < centre - 1.0) } else { blocks.iter().find(|b| mid(b) > centre + 1.0) };
        if let Some(b) = next {
            self.target = Some((mid(b) - view / 2.0).clamp(0.0, carousel_max(blocks, view)));
            self.vel = 0.0;
        }
    }

    /// Wheel (or touch pad) movement, positive towards the left: one block per unit, one at most per call.
    pub fn wheel(&mut self, v: f32, blocks: &[(f32, f32)], view: f32) {
        self.wheel += v;
        if self.wheel.abs() >= 1.0 {
            self.step(self.wheel > 0.0, blocks, view);
            self.wheel = 0.0;
        }
    }

    /// Brings block `i` fully into view, gliding (or jumping): nothing moves when it already is.
    pub fn show(&mut self, i: usize, blocks: &[(f32, f32)], view: f32, jump: bool) {
        let (Some(&(l, r)), at) = (blocks.get(i), self.target.unwrap_or(self.x)) else { return };
        let t = if l < at { l } else if r > at + view { r - view } else { return };
        let t = t.clamp(0.0, carousel_max(blocks, view));
        if jump {
            (self.x, self.target, self.vel) = (t, None, 0.0);
        } else {
            (self.target, self.vel) = (Some(t), 0.0);
        }
    }

    /// One frame of pointer input. `over`: a press that began now began on the list. True while the gesture is a drag:
    /// the blocks must see no mouse, its release included.
    pub fn pointer(&mut self, m: Mouse, over: bool, slop: f32, dt: f32, max: f32) -> bool {
        if m.pressed && over {
            self.grab = Some((m.pos.x, self.x, self.moving()));
            (self.vel, self.target) = (0.0, None);
        }
        let Some((p0, x0, mut moved)) = self.grab else { return false };
        moved |= m.down && (m.pos.x - p0).abs() > slop;
        if moved && m.down {
            let x = (x0 - (m.pos.x - p0)).clamp(0.0, max);
            // Smoothed, so a pause before the release does not keep the speed of the swipe that came first.
            self.vel = (0.5 * self.vel + 0.5 * (x - self.x) / dt.max(1e-3)).clamp(-COAST_MAX, COAST_MAX);
            self.x = x;
        }
        self.grab = m.down.then_some((p0, x0, moved));
        if !m.down && !moved {
            self.vel = 0.0;
        }
        moved
    }

    /// Moves by `dt` seconds (no gesture under way): a glide or a coast.
    pub fn update(&mut self, dt: f32, blocks: &[(f32, f32)], view: f32) {
        let max = carousel_max(blocks, view);
        self.x = self.x.clamp(0.0, max);
        self.placed = true;
        if self.grab.is_some() {
            return;
        }
        if let Some(t) = self.target {
            let t = t.clamp(0.0, max);
            self.x += (t - self.x) * (1.0 - (-GLIDE_RATE * dt).exp());
            self.target = if (t - self.x).abs() < 0.5 { self.x = t; None } else { Some(t) };
        } else if self.vel.abs() >= COAST_MIN {
            self.x += self.vel * dt;
            self.vel *= (-COAST_FRICTION * dt).exp();
            if self.x <= 0.0 || self.x >= max {
                (self.x, self.vel) = (self.x.clamp(0.0, max), 0.0);
            }
        } else {
            self.vel = 0.0;
        }
    }
}

/// Content width in pixels' units: the window's, less the margins, up to `CONTENT_MAX`.
fn content_w(w: f32, u: f32) -> f32 {
    (w / u - 2.0 * MARGIN).clamp(0.0, CONTENT_MAX)
}

/// Content width, in units, under which the type, the note source and the clef go one above the other.
const STACK_BELOW: f32 = 700.0;

/// A slider cell of the settings section.
#[derive(Clone, Copy, Debug)]
pub enum Cell {
    Interval,
    Duration,
    Speed,
    Values,
}

/// Position of `cell` among the section's slider cells, `None` when the game does not show it: a page has no
/// duration or speed, a melody game no interval (the tune sets the notes). The cells shown are packed first.
pub fn cell_slot(page: bool, melody: bool, cell: Cell) -> Option<usize> {
    let shown = [!melody, !page, !page, true];
    let i = cell as usize;
    shown[i].then(|| shown[..i].iter().filter(|&&b| b).count())
}

/// How many slider cells the game shows (see `cell_slot`).
pub fn cell_count(page: bool, melody: bool) -> usize {
    [!melody, !page, !page, true].iter().filter(|&&b| b).count()
}

/// GO needs a tune that fits when the game plays tunes.
pub fn go_enabled(s: &Settings) -> bool {
    !s.melody || crate::melody::any_fits(s)
}

/// How the start screen is arranged for a content width, in units (the 1280x720 mock-up is 1232 wide). A narrower
/// window first gets fewer presets and sliders per row, the type above the clef, the best score and GO under the
/// metronome; only when even that does not fit does everything shrink (`start_unit`).
pub struct Flow {
    /// Tops of the title row and of the preset strip.
    pub head_y: f32,
    pub strip_y: f32,
    /// Margin under GO.
    pub bottom: f32,
    /// Width of the metronome slider: narrower than a column when the best score and GO share its row.
    pub metro_w: f32,
    /// Top of the "Game settings" header.
    pub hdr_y: f32,
    /// The type is above the clef, not beside it.
    pub stacked: bool,
    /// Slider columns, and the width of one.
    pub cols: usize,
    pub colw: f32,
    pub notes_y: f32,
    pub band_y: f32,
    pub band_h: f32,
    pub slider_y: f32,
    /// The metronome, the best score and GO share one row.
    pub wide: bool,
    /// Height the screen needs with the section open, its slider cells and the notes band at `BAND_MIN`.
    pub min_h: f32,
    metro_open: f32,
}

/// `free_h` is the window's height in units: what the section does not need goes to the notes band. `compact` (a
/// touch screen too short for the closed screen): the title higher, a smaller margin under GO, and the metronome,
/// the best score and GO on one row from 650 units of content.
pub fn flow(cw: f32, free_h: f32, block_h: f32, compact: bool) -> Flow {
    flow_for(cw, free_h, block_h, compact, 4)
}

/// `flow` for a game that shows `cells` slider cells (at most 4): fewer cells make fewer rows when the screen is
/// narrow, and the metronome and GO rise under the last one instead of leaving a hole.
pub fn flow_for(cw: f32, free_h: f32, block_h: f32, compact: bool, cells: usize) -> Flow {
    let cw = cw.max(0.0);
    let (head_y, bottom) = if compact { (8.0, 16.0) } else { (24.0, 48.0) };
    let strip_y = head_y + 76.0;
    // The carousel line, then the actions.
    let hdr_y = strip_y + (block_h + 8.0) * 2.0;
    let stacked = cw < STACK_BELOW;
    let notes_y = hdr_y + 32.0 + if stacked { 264.0 } else { 88.0 };
    let band_y = notes_y + 22.0;
    let cols = (((cw + COL_GAP) / (SLIDER_MIN + COL_GAP)).floor() as usize).clamp(1, 4);
    let rows = cells.clamp(1, 4).div_ceil(cols) as f32;
    let wide = cw >= 960.0 || compact && cw >= 650.0;
    // Under the band: a gap, the slider rows, then the metronome with GO beside it or under it, and the margin.
    let tail = 8.0 + 90.0 * rows + if wide { 4.0 + 62.0 } else { 78.0 + 62.0 } + bottom;
    let min_h = band_y + BAND_MIN + tail;
    let band_h = (free_h - (min_h - BAND_MIN)).clamp(BAND_MIN, BAND_MAX);
    let slider_y = band_y + band_h + 8.0;
    let colw = (cw - COL_GAP * (cols - 1) as f32) / cols as f32;
    // What is left of the row, less GO (170), the gaps and the best score's label and value (about 240).
    let metro_w = if wide { colw.min(cw - 170.0 - 24.0 - 16.0 - 240.0) } else { colw };
    Flow {
        head_y, strip_y, bottom, metro_w,
        hdr_y, stacked, cols, colw,
        notes_y, band_y, band_h, slider_y, wide, min_h, metro_open: slider_y + 90.0 * rows,
    }
}

impl Flow {
    /// Height of the closed screen, in units.
    pub fn closed_h(&self) -> f32 {
        self.go_row(false).1 + 62.0 + self.bottom
    }

    /// Tops of the metronome slider and of GO (with the best score): the closed section lifts both under its header.
    pub fn go_row(&self, open: bool) -> (f32, f32) {
        let metro = if open { self.metro_open } else { self.hdr_y + 44.0 };
        (metro, metro + if self.wide { 4.0 } else { 78.0 })
    }
}

/// The interface scale of the start screen: the height's (`unit`), brought down just enough that the arrangement
/// for the width that is left fits the height.
pub fn start_unit(w: f32, h: f32) -> f32 {
    start_unit_at(w, h, crate::ui::unit_floor())
}

/// `floor` is the smallest unit a touch screen allows: below it the screen scrolls instead of shrinking.
fn start_unit_at(w: f32, h: f32, floor: f32) -> f32 {
    let mut u = (h / 720.0).min(w / START_MIN_W);
    // A smaller scale leaves more units of width: as many columns and no taller a screen, so this ends.
    for _ in 0..400 {
        if u <= 0.0 || flow(content_w(w, u), 0.0, block_h(u, false), false).min_h * u <= h + 0.5 {
            break;
        }
        u *= 0.98;
    }
    u.max(floor)
}

/// The selected preset when the settings are still its game; their games then count for it.
pub fn active(selected: Option<i64>, presets: &[Preset], s: &Settings) -> Option<i64> {
    presets.iter().find(|p| Some(p.id) == selected && p.settings.same_game(s)).map(|p| p.id)
}

/// The stored preset if it still exists, else the first one that is the same game as `s`.
pub fn initial_selection(stored: Option<i64>, presets: &[Preset], s: &Settings) -> Option<i64> {
    let stored = presets.iter().find(|p| Some(p.id) == stored);
    stored.or_else(|| presets.iter().find(|p| p.settings.same_game(s))).map(|p| p.id)
}

/// `last` is the previous click on a preset: (its id, when).
pub fn is_double_click(last: Option<(i64, f64)>, id: i64, now_ms: f64) -> bool {
    last.is_some_and(|(i, t)| i == id && now_ms - t <= DOUBLE_CLICK_MS)
}

/// What holds the keyboard on the start screen this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Open {
    Dialog,
    Field,
    Drag,
    Nothing,
}

#[derive(Debug, PartialEq)]
pub enum KeyAction {
    ConfirmName,
    CancelName,
    CancelDrag,
    Quit,
    Go,
}

/// Enter and Escape go to what is open, decided once at the start of the frame, so the key that closes a name
/// field never also starts a game or quits. A dialog reads Escape itself. Escape wins over Enter.
pub fn key_action(open: Open, enter: bool, escape: bool) -> Option<KeyAction> {
    match (open, escape, enter) {
        (Open::Dialog, _, _) => None,
        (Open::Field, true, _) => Some(KeyAction::CancelName),
        (Open::Field, false, true) => Some(KeyAction::ConfirmName),
        (Open::Drag, true, _) => Some(KeyAction::CancelDrag),
        (Open::Nothing, true, _) => Some(KeyAction::Quit),
        (Open::Nothing, false, true) => Some(KeyAction::Go),
        _ => None,
    }
}

/// A text link: dim, bright and underlined under the mouse.
fn link(f: &Fonts, m: Mouse, r: Rect, label: &str, fs: f32) -> bool {
    let hover = r.contains(m.pos);
    let (tw, y) = (text_width(&f.regular, label, fs), r.y + r.h / 2.0);
    let x = r.x + (r.w - tw) / 2.0;
    text(&f.regular, label, x, y, fs, if hover { TEXT } else { TEXT_DIM });
    if hover {
        draw_line(x, y + 0.7 * fs, x + tw, y + 0.7 * fs, 1.0, TEXT);
    }
    m.clicked(r)
}

/// `s` cut to `max_w`, ending with "…" when it does not fit.
fn fit(font: &Font, s: &str, fs: f32, max_w: f32) -> String {
    if text_width(font, s, fs) <= max_w {
        return s.to_owned();
    }
    let mut t: String = s.to_owned();
    while t.pop().is_some() && text_width(font, &format!("{t}…"), fs) > max_w {}
    format!("{t}…")
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Active,
    Modified,
    Plain,
}

/// The scroll offset that brings the span `top..bottom` (screen coordinates, scrolled) into a window of height `h`,
/// `margin` clear of its edges; `offset` itself when it already shows.
fn scroll_to_show(offset: f32, top: f32, bottom: f32, h: f32, margin: f32) -> f32 {
    if top < offset + margin {
        (top - margin).max(0.0)
    } else if bottom > offset + h - margin {
        bottom + margin - h
    } else {
        offset
    }
}

/// "Save to" (`set`) or "Delete…" on a preset. A count that failed (logged) refuses the action rather than risk deleting
/// games unconfirmed.
fn preset_action(st: &mut Start, db: &Db, p: &Preset, set: bool) {
    if set && p.settings.same_game(&st.settings) {
        return;
    }
    match (db.preset_games(p.id), set) {
        (Some(0), true) => st.overwrite(db, p.id),
        (Some(games), true) => st.confirm = Some(Confirm::Overwrite { id: p.id, games }),
        (Some(games), false) => st.confirm = Some(Confirm::Delete { id: p.id, games }),
        (None, _) => {}
    }
}

/// The preset's hint when it is not "modified": "21 notes · Stream".
fn preset_hint(p: &Preset, tr: &Tr) -> String {
    let s = p.settings;
    format!("{} {} · {}", s.high - s.low + 1, tr.notes_count, tr.kinds[s.kind.min(1)])
}

/// Space between a block's text and its edge, in units.
const BLOCK_PAD: f32 = 12.0;

/// A preset block's width: its text (name or hint, whichever look it has) and a little padding, never wider than `max`.
fn preset_width(f: &Fonts, p: &Preset, tr: &Tr, u: f32, max: f32, hint: bool) -> f32 {
    let name = text_width(&f.bold, &p.name, 16.0 * u);
    let text = if hint { name.max(text_width(&f.regular, &preset_hint(p, tr), 12.0 * u)).max(text_width(&f.regular, tr.modified, 12.0 * u)) } else { name };
    (text + 2.0 * BLOCK_PAD * u).max(touch_min()).min(max)
}

/// A preset: name and hint ("21 notes · Stream" or "modified"), centred. True when clicked.
#[allow(clippy::too_many_arguments)]
fn preset_block(f: &Fonts, m: Mouse, r: Rect, idx: usize, p: &Preset, look: Look, tr: &Tr, u: f32, hint: bool) -> bool {
    let on = look == Look::Active;
    // A rail along the bottom in the colour of the preset's place in the list, as on the note buttons.
    let (rad, rail) = (radius_of(r), r.h * 0.09);
    rounded_rect(r, rad, if on { ACCENT_LIGHT } else { NOTE_COLORS[idx % 7] });
    let body = Rect::new(r.x, r.y, r.w, r.h - rail);
    rounded_rect_corners(body, [rad, rad, rad * 0.5, rad * 0.5], if on { ACCENT } else if r.contains(m.pos) { BUTTON_DOWN } else { BUTTON });
    if look == Look::Modified {
        rounded_outline(r, rad, 2.0 * u, ACCENT);
    }
    let (fg, dim) = if on { (BG, BG) } else { (TEXT, TEXT_DIM) };
    // Half the padding is enough to draw the text in: the block was measured to fit it, to the pixel.
    let room = r.w - BLOCK_PAD * u;
    let name = fit(&f.bold, &p.name, 16.0 * u, room);
    text(&f.bold, &name, r.x + (r.w - text_width(&f.bold, &name, 16.0 * u)) / 2.0, r.y + r.h * if hint { 0.34 } else { 0.5 }, 16.0 * u, fg);
    if hint {
        let hint = if look == Look::Modified { tr.modified.to_owned() } else { preset_hint(p, tr) };
        let hint = fit(&f.regular, &hint, 12.0 * u, room);
        text(&f.regular, &hint, r.x + (r.w - text_width(&f.regular, &hint, 12.0 * u)) / 2.0, r.y + r.h * 0.72, 12.0 * u, dim);
    }
    m.clicked(r)
}

/// The name being typed: a placeholder when empty, a blinking cursor, the count of characters and the OK (`Some(true)`,
/// inert unless `valid`) and × (`Some(false)`) buttons; `taken` outlines it in red and says so.
#[allow(clippy::too_many_arguments)]
fn name_field(f: &Fonts, m: Mouse, r: Rect, text_: &str, taken: bool, valid: bool, tr: &Tr, u: f32) -> Option<bool> {
    rounded_rect(r, radius_of(r), BUTTON);
    rounded_outline(r, radius_of(r), 2.0 * u, if taken { WRONG_ON_DARK } else { ACCENT });
    let (side, pad) = (r.h - 8.0 * u, 4.0 * u);
    let no = Rect::new(r.right() - pad - side, r.y + pad, side, side);
    let ok = Rect::new(no.x - pad - side * 1.5, no.y, side * 1.5, side);
    let (x, y, fs) = (r.x + 8.0 * u, r.y + r.h / 2.0, 16.0 * u);
    if text_.is_empty() {
        text(&f.regular, tr.name_hint, x, y, fs, TEXT_DIM);
    }
    text(&f.bold, text_, x, y, fs, TEXT);
    if get_time().fract() < 0.5 {
        let cx = x + text_width(&f.bold, text_, fs) + 2.0 * u;
        draw_rectangle(cx, y - 0.5 * fs, 2.0 * u, fs, TEXT);
    }
    // The count, or why the name cannot be used, left of the buttons.
    let note = if taken { tr.name_taken.to_owned() } else { format!("{}/{NAME_MAX}", text_.chars().count()) };
    text_right(&f.regular, &note, ok.x - 8.0 * u, y, 12.0 * u, if taken { WRONG_ON_DARK } else { TEXT_DIM });
    let hit_ok = button_accent(f, if valid { m } else { Mouse::NONE }, ok, "OK", 14.0 * u);
    if !valid {
        rounded_rect(ok, radius_of(ok), Color { a: 0.6, ..BUTTON });
    }
    let hit_no = draw_button(f, m, no, "×", 18.0 * u, false);
    if hit_ok { Some(true) } else if hit_no { Some(false) } else { None }
}

pub fn start_screen(f: &Fonts, tr: &Tr, db: &Db, st: &mut Start, voice: Option<&VoiceState>) -> Option<Screen> {
    let (w, h) = (screen_width(), screen_height());
    let presets = db.presets();
    let u = start_unit(w, h).max(1e-3);
    // A touch screen too short for the closed screen gets the compact arrangement (no preset hints, one row of 48 dp).
    let compact = crate::platform::touch() && flow(content_w(w, u), h / u, block_h(u, false), false).closed_h() > h / u + 0.5;
    let fl = flow_for(content_w(w, u), h / u, block_h(u, compact), compact, cell_count(st.settings.kind == PAGE, st.settings.melody));
    // What holds the keyboard is decided once, before anything is drawn (see `key_action`).
    // The "⋯" menu, like a dialog, reads Escape itself.
    let open = match (&st.sound, &st.confirm, &st.menu, &st.editing, &st.drag) {
        (Some(_), ..) | (_, Some(_), ..) | (_, _, Some(_), ..) => Open::Dialog,
        (.., Some(_), _) => Open::Field,
        (.., Some(_)) => Open::Drag,
        _ => Open::Nothing,
    };
    // A confirmation opened this frame (from the menu) shows from the next: the click's release must not cancel it.
    let confirming = st.confirm.is_some();
    let action = key_action(open, enter_pressed(), crate::platform::escape_pressed());
    match action {
        Some(KeyAction::Quit) => crate::platform::quit(),
        Some(KeyAction::CancelDrag) => {
            if let Some((_, before)) = st.drag.take() {
                st.settings = before;
            }
        }
        Some(KeyAction::CancelName) => st.editing = None,
        _ => {}
    }
    let cw = content_w(w, u) * u;
    // A touch screen scrolls what does not fit (a desktop window always fits it: `start_unit`). Under a dialog
    // the screen stays where it is; the camera shows the part of the screen the scroll has reached.
    let content_h = if st.open { fl.min_h } else { fl.closed_h() };
    let max_scroll = Some((content_h * u - h).max(0.0)).filter(|&s| s > 1.0).unwrap_or(0.0);
    let owned = open != Open::Dialog && st.drag.is_none() && st.scroll.update(Mouse::raw(), max_scroll, 8.0 * crate::platform::density(), get_frame_time());
    // What fits is spread over the height: the title row stays on top, GO and the best score at the bottom, and
    // the presets and settings are centred between them (a scrolled screen moves as one).
    let spare = if max_scroll > 0.0 { 0.0 } else { (h - content_h * u).max(0.0) };
    let scrolled = if max_scroll > 0.0 { st.scroll.offset } else { 0.0 };
    // Looks at the screen from `shift` down: the camera, and the mouse in what is drawn.
    let place = |shift: f32| {
        set_view(shift, owned);
        if shift != 0.0 {
            let mut cam = Camera2D::from_display_rect(Rect::new(0.0, shift, w, h));
            cam.zoom.y = -cam.zoom.y; // it is made for y up; the screen is y down
            set_camera(&cam);
        } else {
            set_default_camera();
        }
        if matches!(open, Open::Dialog | Open::Field) { Mouse::NONE } else { Mouse::now() }
    };
    let m = place(scrolled);
    let x0 = (w - cw) / 2.0;
    let row = |y: f32, rh: f32| Rect::new(x0, y * u, cw, rh * u);
    let mut next = None;

    let head = row(fl.head_y, 48.0);
    text(&f.bold, "ReadyBoy", head.x, head.y + head.h / 2.0, 36.0 * u, TEXT);
    let mut right = head.right();
    for (label, stats) in [(tr.settings, false), (tr.stats, true)] {
        let lw = text_width(&f.regular, label, 18.0 * u) + 24.0 * u;
        let r = Rect::new(right - lw, head.y, lw, head.h);
        right = r.x - 8.0 * u;
        if link(f, m, r, label, 18.0 * u) {
            if stats {
                let rows = db.history(HISTORY_LIMIT).map(|rows| rows.into_iter().map(|r| (history_columns(tr, &r), r)).collect());
                crate::charts::clear_tap();
                next = Some(Screen::Stats(Stats { history: History { rows, scroll: 0.0, drag: Default::default() }, progress: Progress::new(db.stats_data(), db.presets(), st.selected) }));
            } else {
                let flags = [db.flag("mute"), db.flag("mute_duck"), db.flag_or("voice", true), db.flag_or("midi", true), db.flag_or("midi_octave", true)];
                st.sound = Some((flags, VOLUMES.map(|k| (crate::volume(db, k) * 10.0).round() as usize)));
            }
        }
    }
    let label = |x: f32, y: f32, s: &str| text(&f.regular, &s.to_uppercase(), x, (y + 11.0) * u, 14.0 * u, TEXT_DIM);

    let m = place(scrolled - spare / 2.0);
    label(x0, fl.strip_y - 20.0, tr.presets);
    // One line of presets that scrolls smoothly (drag, wheel, floating arrows), and under it the actions on the selected preset.
    let (gap, bh) = (10.0 * u, block_h(u, compact));
    let strip = Rect::new(x0, fl.strip_y * u, cw, bh * u);
    // Blocks scroll across the whole window width, not only the content's: the list's ends still rest on the content's edges.
    let wide = Rect::new(0.0, strip.y, w, strip.h);
    // Each block is as wide as its text; `blocks` are their (left, right) in the list's own pixels.
    let blocks: Vec<(f32, f32)> = presets.iter().scan(0.0, |left, p| {
        let l = *left;
        *left += preset_width(f, p, tr, u, cw, !compact) + gap;
        Some((l, *left - gap))
    }).collect();
    let max = carousel_max(&blocks, cw);
    let current = active(st.selected, &presets, &st.settings);
    let now = crate::now_ms();
    let held = crate::platform::touch() && st.long.held(m.down, m.pos, now, 8.0 * crate::platform::density());
    let mut field = None;
    if let Some(i) = presets.iter().position(|p| Some(p.id) == st.selected).filter(|_| st.shown != st.selected) {
        st.car.show(i, &blocks, cw, !st.car.placed);
    }
    st.shown = st.selected;
    // The arrows float over the list's ends, and only where it can still go.
    let ar = (18.0 * u).max(touch_min() / 2.0);
    let arrow = |left: bool| Rect::new(if left { (strip.x - 16.0 * u).max(4.0 * u) } else { (strip.right() + 16.0 * u).min(w - 4.0 * u) - 2.0 * ar }, strip.y + strip.h / 2.0 - ar, 2.0 * ar, 2.0 * ar);
    let shown = [true, false].map(|left| st.car.can_go(left, max).then(|| arrow(left)));
    let dt = get_frame_time().min(0.05);
    if wide.contains(m.pos) {
        let (wx, wy) = mouse_wheel();
        st.car.wheel(wx + wy, &blocks, cw);
    }
    let on_arrow = |p: Vec2| shown.iter().flatten().any(|r| r.contains(p));
    let over = wide.contains(m.press) && !on_arrow(m.press);
    // A drag along the list: blocks see no mouse during that gesture, its release included.
    let dragged = st.car.pointer(m, over, 8.0 * crate::platform::density(), dt, max);
    st.car.update(dt, &blocks, cw);
    // Blocks reach past the strip while they scroll: they see the mouse only inside it, and not under an arrow.
    let bm = if dragged || !wide.contains(m.pos) || !wide.contains(m.press) || on_arrow(m.pos) || on_arrow(m.press) { Mouse::NONE } else { m };
    if presets.is_empty() {
        centered(&f.regular, tr.no_preset, strip, 18.0 * u, TEXT_DIM);
    }
    for (i, p) in presets.iter().enumerate() {
        let r = Rect::new(strip.x + blocks[i].0 - st.car.x, strip.y, blocks[i].1 - blocks[i].0, strip.h);
        if r.right() <= 0.0 || r.x >= w {
            continue;
        }
        if held && r.contains(m.press) && over && !dragged {
            st.edit(Some(p.id), p.name.clone());
            if let Some(ed) = &mut st.editing {
                ed.held = true;
            }
        }
        let look = if current == Some(p.id) { Look::Active } else if st.selected == Some(p.id) { Look::Modified } else { Look::Plain };
        if preset_block(f, bm, r, i, p, look, tr, u, !compact) {
            st.settings = p.settings;
            st.selected = Some(p.id);
            if !crate::platform::touch() && is_double_click(st.last_click, p.id, now) {
                st.edit(Some(p.id), p.name.clone());
                st.last_click = None;
            } else {
                st.last_click = Some((p.id, now));
            }
        }
    }
    // The arrows float over the blocks.
    for (left, r) in [true, false].into_iter().zip(shown) {
        if r.is_some_and(|r| float_arrow(m, r, left, u)) {
            st.car.step(left, &blocks, cw);
        }
    }
    // The actions, all on the left: "+ New", then "Save" and "Revert" once the preset is modified, and a "⋯" menu at the right end
    // (Rename, Delete…) after them; the name field replaces them while one is open.
    let bar = Rect::new(x0, (fl.strip_y + bh + 8.0) * u, cw, bh * u);
    let chosen = presets.iter().find(|p| Some(p.id) == st.selected);
    let modified = chosen.filter(|p| !p.settings.same_game(&st.settings));
    let mut items = Vec::new();
    if chosen.is_some() {
        items.extend([(Item::Rename, tr.rename.to_owned()), (Item::Delete, format!("{}…", tr.delete))]);
    }
    let mut menu_button = None;
    let (gap, fs, pad, bt_h) = (8.0 * u, 14.0 * u, 28.0 * u, (32.0 * u).max(touch_min()).min(bar.h));
    let y = bar.y + (bar.h - bt_h) / 2.0;
    if st.editing.is_some() {
        // As tall as the buttons it replaces, not as the bar.
        field = Some(Rect::new(bar.x, y, bar.w, bt_h));
    } else {
        let width = |label: &str| (text_width(&f.bold, label, fs) + pad).max(touch_min());
        let full = presets.len() >= MAX_PRESETS;
        let new_label = if full { format!("{MAX_PRESETS} {}", tr.presets_max) } else { format!("+ {}", tr.new_preset) };
        let menu_w = bt_h.max(touch_min());
        let mut x = bar.x;
        let mut button = |label: &str, enabled: bool, color: Option<Color>| {
            let r = Rect::new(x, y, width(label), bt_h);
            x = r.right() + gap;
            let hit = draw_button(f, if enabled { m } else { Mouse::NONE }, r, label, fs, false);
            if let Some(c) = color {
                tint(r, radius_of(r), c, enabled && r.contains(m.pos));
            }
            if !enabled {
                rounded_rect(r, radius_of(r), Color { a: 0.6, ..SURFACE });
            }
            hit
        };
        if button(&new_label, !full, Some(TINT_ADD)) {
            st.edit(None, String::new());
        }
        if let Some(p) = modified {
            if button(tr.save, true, Some(TINT_SET)) {
                preset_action(st, db, p, true);
            }
            if button(tr.revert, true, None) {
                st.settings = p.settings;
            }
        }
        // All the buttons sit on the left, the menu's last: no gap in the middle of the bar.
        let r = Rect::new(x, y, menu_w, bt_h);
        let enabled = !items.is_empty();
        if draw_button(f, if enabled { m } else { Mouse::NONE }, r, "…", 22.0 * u, false) {
            st.menu = Some(ListScroll::default());
        }
        if !enabled {
            rounded_rect(r, radius_of(r), Color { a: 0.6, ..SURFACE });
        }
        // The menu is drawn on the window, not on the scrolled screen: its button in window coordinates, and as wide as its longest item.
        let list_w = (items.iter().map(|(_, l)| text_width(&f.bold, l, 16.0 * u)).fold(0.0, f32::max) + 2.0 * pad).max(r.w);
        menu_button = Some(Rect::new(r.x.min(w - list_w).max(0.0), r.y - (scrolled - spare / 2.0), list_w, r.h));
    }
    // The soft keyboard follows the name field, and the field stays in view above it.
    if crate::platform::touch() {
        if st.keyboard != field.is_some() {
            macroquad::miniquad::window::show_keyboard(field.is_some());
            st.keyboard = field.is_some();
        }
        if let Some(r) = field {
            st.scroll.offset = scroll_to_show(st.scroll.offset, r.y, r.bottom(), h, 12.0 * u);
        }
    }
    if let (Some(r), Some(ed)) = (field, &mut st.editing) {
        if open == Open::Field {
            edit_text(&mut ed.text, std::iter::from_fn(get_char_pressed), is_key_pressed(KeyCode::Backspace));
        }
        let live = Mouse::now();
        let outside = live.released && !r.contains(live.pos) && !r.contains(live.press) && !ed.held;
        if live.released {
            ed.held = false;
        }
        let check = check_name(&ed.text, &presets, ed.target);
        let hit = name_field(f, live, r, &ed.text, check == Err(NameError::Taken), check.is_ok(), tr, u);
        // The keyboard can be hidden (Back) while the field stays: a tap on the field brings it back.
        if hit.is_none() && crate::platform::touch() && live.clicked(r) {
            macroquad::miniquad::window::show_keyboard(true);
        }
        if action == Some(KeyAction::ConfirmName) || hit == Some(true) {
            match (check, ed.target) {
                (Ok(name), None) => {
                    if let Some(id) = db.add_preset(&name, &st.settings) {
                        st.selected = Some(id);
                    }
                    st.editing = None;
                }
                (Ok(name), Some(id)) => {
                    db.rename_preset(id, &name);
                    st.editing = None;
                }
                // A name already taken keeps the field open; an empty one gives up.
                (Err(NameError::Taken), _) => {}
                _ => st.editing = None,
            }
        } else if hit == Some(false) || outside {
            st.editing = None;
        }
    }

    // The "Game settings" header.
    let hdr = Rect::new(x0, fl.hdr_y * u, cw, 28.0 * u);
    let hover = hdr.contains(m.pos);
    rounded_rect(hdr, radius_of(hdr), if hover { BUTTON } else { SURFACE });
    let (cy, fg) = (hdr.y + hdr.h / 2.0, if hover { TEXT } else { TEXT_DIM });
    let (tx, ty) = (hdr.x + 12.0 * u, 5.0 * u);
    if st.open {
        draw_triangle(vec2(tx - ty, cy - 0.6 * ty), vec2(tx + ty, cy - 0.6 * ty), vec2(tx, cy + 0.8 * ty), fg);
    } else {
        draw_triangle(vec2(tx - 0.6 * ty, cy - ty), vec2(tx - 0.6 * ty, cy + ty), vec2(tx + 0.8 * ty, cy), fg);
    }
    text(&f.regular, &tr.game_settings.to_uppercase(), tx + 16.0 * u, cy, 14.0 * u, fg);
    // A drag is over before the section can close under it.
    if m.clicked(hdr) && st.drag.is_none() {
        st.open = !st.open;
    }
    let page = st.settings.kind == PAGE;
    // Slider `i` of the section goes left to right, then down.
    let cell = |i: usize| Rect::new(x0 + (i % fl.cols) as f32 * (fl.colw + COL_GAP) * u, (fl.slider_y + 90.0 * (i / fl.cols) as f32) * u, fl.colw * u, 70.0 * u);
    if st.open {
        let s0 = fl.hdr_y + 32.0;
        // Type, note source and clef side by side (a quarter, a quarter and a half), or one above the other when the
        // window is too narrow.
        let gap = 32.0 * u;
        let tw = if fl.stacked { cw } else { (cw - 2.0 * gap) / 4.0 };
        let (src_x, src_y) = if fl.stacked { (x0, s0 + 88.0) } else { (x0 + tw + gap, s0) };
        let (clef_x, clef_y, clef_w) = if fl.stacked { (x0, s0 + 176.0, cw) } else { (x0 + 2.0 * (tw + gap), s0, cw - 2.0 * (tw + gap)) };
        label(x0, s0, tr.kind_label);
        label(src_x, src_y, tr.source_label);
        label(clef_x, clef_y, tr.clef_label);
        segmented(f, m, Rect::new(x0, (s0 + 20.0) * u, tw, 60.0 * u), &[("", tr.kinds[0]), ("", tr.kinds[1])], &mut st.settings.kind, u);
        let mut source = usize::from(st.settings.melody);
        segmented(f, m, Rect::new(src_x, (src_y + 20.0) * u, tw, 60.0 * u), &[("", tr.sources[0]), ("", tr.sources[1])], &mut source, u);
        st.settings.melody = source == 1;
        let mut clef = st.settings.clef;
        let clefs = [("\u{1D11E}", tr.clefs[0]), ("\u{1D122}", tr.clefs[1]), ("\u{1D11E}\u{1D122}", tr.clefs[2])];
        segmented(f, m, Rect::new(clef_x, (clef_y + 20.0) * u, clef_w, 60.0 * u), &clefs, &mut clef, u);
        if clef != st.settings.clef {
            st.settings = st.settings.with_clef(clef);
        }

        let count = st.settings.high - st.settings.low + 1;
        label(x0, fl.notes_y, tr.notes_label);
        let lw = text_width(&f.regular, &tr.notes_label.to_uppercase(), 14.0 * u);
        text(&f.regular, &format!("— {count} {}", tr.notes_count), x0 + lw + 10.0 * u, (fl.notes_y + 11.0) * u, 14.0 * u, TEXT_DIM);
        let band = row(fl.band_y, fl.band_h);
        let ratio = band.h * 0.9 / if st.settings.clef == 2 { 200.0 } else { 100.0 };
        if let Some((end, before)) = st.drag {
            if m.down {
                st.settings = drag_to(before, end, note_at_px(band, before.clef, ratio, m.pos.y - handle_lift()));
            } else {
                st.drag = None;
            }
        } else if m.pressed {
            let heads = [(End::Low, ambitus_head(band, &st.settings, ratio, false)), (End::High, ambitus_head(band, &st.settings, ratio, true))];
            // Only a press near a head grabs it (a click elsewhere in the band, or a scroll that starts there on a
            // touch screen, is not a drag); a mouse gets a wider reach than a finger needs.
            let reach = (if crate::platform::touch() { 12.0 } else { 20.0 } * u).max(touch_min() / 2.0);
            let grab = heads.into_iter().filter(|(_, p)| p.distance(m.pos) <= reach);
            if let Some((end, _)) = grab.min_by(|a, b| a.1.distance(m.pos).total_cmp(&b.1.distance(m.pos))) {
                st.drag = Some((end, st.settings));
            }
        }
        draw_ambitus(f, band, &st.settings, ratio);

        let s = st.settings;
        let mut interval = usize::from(s.interval.clamp(1, 7)) - 1;
        // A melody game has no interval: the tune sets the notes.
        if let Some(i) = cell_slot(page, s.melody, Cell::Interval) {
            slider(f, m, cell(i), tr.interval_label, interval_name(tr, s.interval), (tr.stepwise, tr.leaps), 7, &mut interval, u);
        }
        let (mut duration, mut speed) = (duration_index(s.duration_ms), speed_index(s.max_speed));
        // A page does not scroll and has no clock: duration and speed are hidden and kept for stream.
        if let (Some(i), Some(j)) = (cell_slot(page, s.melody, Cell::Duration), cell_slot(page, s.melody, Cell::Speed)) {
            slider(f, m, cell(i), tr.duration_label, &duration_label(s.duration_ms), ("30 s", "5 min"), 10, &mut duration, u);
            slider(f, m, cell(j), tr.speed_label, tr.speeds[speed], (tr.speeds[0], tr.speeds[4]), 5, &mut speed, u);
        }
        st.settings = Settings { interval: interval as u8 + 1, duration_ms: (duration as i32 + 1) * 30_000, max_speed: SPEEDS[speed], ..st.settings };
        // The note values share one cell: three linked sliders, each taking from or giving to the others.
        let values = cell(cell_slot(page, s.melody, Cell::Values).unwrap_or(0));
        for i in 0..3 {
            let share = [st.settings.quarter(), st.settings.half, st.settings.eighth][i];
            let row = Rect::new(values.x, values.y + values.h * i as f32 / 3.0, values.w, values.h / 3.0);
            let mut idx = usize::from(share / 10);
            mini_slider(f, m, row, tr.note_values[i], &format!("{share}%"), 11, &mut idx, u);
            if idx != usize::from(share / 10) {
                st.settings = st.settings.with_share(i, idx as u8 * 10);
            }
        }
    }

    // The settings and the presets may have changed above: the active preset is read again.
    let presets = db.presets();
    let current = active(st.selected, &presets, &st.settings);
    // The metronome belongs to neither game type: it sits on the GO row, which rises under the header when closed.
    let (metro_y, go_y) = fl.go_row(st.open);
    let m = place(scrolled - spare);
    slider(f, m, Rect::new(x0, metro_y * u, fl.metro_w * u, 70.0 * u), tr.metronome_label, &tempo_label(tr, st.metronome), (tr.off, "200 BPM"), TEMPOS.len() + 1, &mut st.metronome, u);
    let go = Rect::new(x0 + cw - 170.0 * u, go_y * u, 170.0 * u, 62.0 * u);
    let playable = go_enabled(&st.settings);
    let value = if playable { best_label(st.best(db, current)) } else { String::new() };
    let (cy, vw) = (go.y + go.h / 2.0, text_width(&f.bold, &value, 30.0 * u));
    let vx = go.x - 24.0 * u - vw;
    let label_w = text_width(&f.regular, tr.best_for_settings, 18.0 * u);
    // The best score starts where the row's metronome ends.
    let left = if fl.wide { x0 + (fl.metro_w + 16.0) * u } else { x0 };
    if !playable {
        // No tune fits the range: GO waits for a wider one.
        let room = go.x - 24.0 * u - left;
        let fs = if text_width(&f.regular, tr.no_melody, 18.0 * u) > room { 14.0 * u } else { 18.0 * u };
        text_right(&f.regular, tr.no_melody, go.x - 24.0 * u, cy, fs, ACCENT);
    } else if vx - 14.0 * u - label_w >= left {
        text(&f.bold, &value, vx, cy, 30.0 * u, TEXT);
        text_right(&f.regular, tr.best_for_settings, vx - 14.0 * u, cy, 18.0 * u, TEXT_DIM);
    } else {
        // Too narrow for both side by side: the label above the score, right-aligned with it.
        text(&f.bold, &value, vx, cy + 12.0 * u, 30.0 * u, TEXT);
        text_right(&f.regular, tr.best_for_settings, vx + vw, cy - 22.0 * u, 14.0 * u, TEXT_DIM);
    }
    let go_clicked = button_hint(f, if playable { m } else { Mouse::NONE }, go, "GO!", tr.enter, 28.0 * u, true);
    if !playable {
        rounded_rect(go, radius_of(go), Color { a: 0.6, ..BG });
    }
    if playable && (go_clicked || action == Some(KeyAction::Go)) {
        db.save_settings(&st.settings);
        db.set_setting("metronome", st.metronome.checked_sub(1).map_or(0, |k| TEMPOS[k]));
        db.set_setting("preset", st.selected.unwrap_or(0));
        // The finished game may set a new record.
        st.best = None;
        next = Some(start_game(db, st.settings, current));
    }

    // Dialogs are drawn on the window, not on the scrolled screen.
    set_default_camera();
    set_view(0.0, false);
    // A menu or dialog opened by this frame's click shows from the next frame: that click's release must not cancel it.
    if open == Open::Dialog && let Some(mut scroll) = st.menu.take() {
        let labels: Vec<&str> = items.iter().map(|(_, l)| l.as_str()).collect();
        let bounds = Rect::new(0.0, 0.0, w, h);
        let result = menu_button.and_then(|b| dropdown_list(f, Mouse::now(), b, &labels, usize::MAX, &mut scroll, bounds, crate::platform::escape_pressed(), u));
        match (result, chosen) {
            (Some(Choice::Pick(i)), _) => match (items[i].0, chosen) {
                (Item::Rename, Some(p)) => st.edit(Some(p.id), p.name.clone()),
                (Item::Delete, Some(p)) => preset_action(st, db, p, false),
                _ => {}
            },
            (None, _) if menu_button.is_some() => st.menu = Some(scroll),
            _ => {}
        }
    }
    if open == Open::Dialog && confirming && let Some(Confirm::Restore) = st.confirm {
        let (fs, live) = (20.0 * u, Mouse::now());
        let (area, result) = dialog(f, live, &format!("{}?", tr.restore_presets), 40.0 * u, fs, u, true, tr.restore, Some(tr.cancel));
        text(&f.regular, tr.restore_body, area.x, area.y + area.h / 2.0, 18.0 * u, TEXT);
        if result == Some(true) {
            db.restore_presets();
        }
        if result.is_some() {
            st.confirm = None;
        }
    } else if open == Open::Dialog && confirming && let Some(c) = st.confirm {
        let (id, games, ok) = match c {
            Confirm::Overwrite { id, games } => (id, games, tr.overwrite),
            Confirm::Delete { id, games } => (id, games, tr.delete),
            Confirm::Restore => unreachable!("handled above"),
        };
        let name = presets.iter().find(|p| p.id == id).map_or("", |p| p.name.as_str());
        let (then, k) = (if matches!(c, Confirm::Overwrite { .. }) { tr.games_deleted } else { tr.games_kept }, usize::from(games != 1));
        let body = if games == 0 { tr.preset_unplayed.to_owned() } else { format!("{games} {} {}", tr.games_word[k], then[k]) };
        let (fs, live) = (20.0 * u, Mouse::now());
        let (area, result) = dialog(f, live, &format!("{ok} \"{name}\"?"), 40.0 * u, fs, u, true, ok, Some(tr.cancel));
        text(&f.regular, &body, area.x, area.y + area.h / 2.0, 18.0 * u, TEXT);
        if result == Some(true) {
            match c {
                Confirm::Overwrite { .. } => st.overwrite(db, id),
                Confirm::Delete { .. } => st.delete(db, id),
                Confirm::Restore => {}
            }
        }
        if result.is_some() {
            st.confirm = None;
        }
    }

    // The confirmation hides the Settings dialog while it is up; the ticks wait in `st.sound`.
    if open == Open::Dialog && !confirming && let Some((flags, volumes)) = &mut st.sound {
        // The Settings window is about 560 units tall: on a phone held sideways it shrinks to fit.
        let u = if crate::platform::touch() { u.min(h / 640.0) } else { u };
        let (fs, row) = (20.0 * u, 48.0 * u);
        let live = Mouse::now();
        let gap = 16.0 * u;
        let (area, result) = dialog(f, live, tr.settings, row * 4.0 + 140.0 * u + 2.0 * gap, fs, u, true, "OK", None);
        let voice_label = if matches!(voice, Some(VoiceState::Unavailable(_))) { tr.voice_unavailable } else { tr.voice };
        // Groups: sound (two checkboxes on a line, then the volumes), then the answer sources (voice; MIDI and its octave on a line).
        let half = area.w / 2.0;
        let cell = |x: f32, y: f32, w: f32| Rect::new(area.x + x, area.y + y, w, row);
        let sound_end = row + 140.0 * u;
        let cells = [(tr.mute, 0, cell(0.0, 0.0, half)), (tr.mute_duck, 1, cell(half, 0.0, half)),
            (voice_label, 2, cell(0.0, sound_end + gap, area.w)),
            (tr.midi, 3, cell(0.0, sound_end + gap + row, half)), (tr.midi_octave, 4, cell(half, sound_end + gap + row, half))];
        // A line of two shrinks its text until both labels fit their half (a narrow portrait screen).
        let fit = |a: &str, b: &str| (half - 24.0 * u) / (1.8 * fs + text_width(&f.regular, a, fs).max(text_width(&f.regular, b, fs)));
        let pair = [fit(tr.mute, tr.mute_duck).min(1.0) * fs, fit(tr.midi, tr.midi_octave).min(1.0) * fs];
        for (label, i, r) in cells {
            checkbox(f, live, r, label, &mut flags[i], if i == 2 { fs } else { pair[usize::from(i > 2)] });
        }
        // Built-in presets: a button, greyed while none is missing or there is no room.
        let restore = Rect::new(area.x, area.y + sound_end + 2.0 * gap + 2.0 * row, area.w, row);
        let can = db.can_restore_presets();
        if draw_button(f, if can { live } else { Mouse::NONE }, restore, tr.restore_presets, fs, false) {
            st.confirm = Some(Confirm::Restore);
        }
        if !can {
            rounded_rect(restore, radius_of(restore), Color { a: 0.6, ..SURFACE });
        }
        draw_line(area.x, area.y + sound_end + gap / 2.0, area.x + area.w, area.y + sound_end + gap / 2.0, 1.0, BUTTON_DOWN);
        // Mute silences every sound: its volumes are greyed and locked.
        let muted = flags[0];
        for (i, label) in [tr.note_volume, tr.metronome_volume].into_iter().enumerate() {
            let r = Rect::new(area.x, area.y + row + i as f32 * 70.0 * u, area.w, 62.0 * u);
            let v = &mut volumes[i];
            slider(f, if muted { Mouse::NONE } else { live }, r, label, &format!("{}%", *v * 10), ("0%", "100%"), 11, v, u);
            if muted {
                draw_rectangle(r.x, r.y, r.w, r.h, Color { a: 0.6, ..SURFACE });
            }
        }
        if result == Some(true) {
            db.set_setting("mute", flags[0].into());
            db.set_setting("mute_duck", flags[1].into());
            db.set_setting("voice", flags[2].into());
            db.set_setting("midi", flags[3].into());
            db.set_setting("midi_octave", flags[4].into());
            for (k, v) in VOLUMES.into_iter().zip(*volumes) {
                db.set_setting(k, v as i64 * 10);
            }
        }
        if result.is_some() {
            st.sound = None;
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n;

    #[test]
    fn drag_keeps_a_valid_range() {
        let s = Settings::default();                               // G clef 16–22
        assert_eq!(drag_to(s, End::Low, 30), Settings { low: 21, ..s });
        assert_eq!(drag_to(s, End::High, 10), Settings { high: 17, ..s });
        assert_eq!(drag_to(s, End::High, 40), Settings { high: 32, ..s });
    }

    fn defaults() -> Vec<Preset> {
        Db::disabled().presets()
    }

    #[test]
    fn the_name_field_is_scrolled_into_view() {
        // Window 400 high, field 500..550, margin 10.
        assert_eq!(scroll_to_show(0.0, 500.0, 550.0, 400.0, 10.0), 160.0, "below: bring its bottom up");
        assert_eq!(scroll_to_show(300.0, 100.0, 150.0, 400.0, 10.0), 90.0, "above: bring its top down");
        assert_eq!(scroll_to_show(200.0, 300.0, 350.0, 400.0, 10.0), 200.0, "visible: stay");
        assert_eq!(scroll_to_show(50.0, 5.0, 40.0, 400.0, 10.0), 0.0, "never before the top");
    }

    #[test]
    fn edit_text_rules() {
        let mut t = String::from("ab");
        edit_text(&mut t, ['c', '\u{8}', '\n'], false);
        assert_eq!(t, "abc");
        let mut full = String::from("abcdefghijkl");
        edit_text(&mut full, ['m'], false);
        assert_eq!(full, "abcdefghijkl");
        let mut accents = String::new();
        edit_text(&mut accents, std::iter::repeat_n('é', 13), false);
        assert_eq!(accents.chars().count(), NAME_MAX);
        let mut t = String::from("abé");
        edit_text(&mut t, [], true);
        assert_eq!(t, "ab");
        edit_text(&mut t, ['x'], true);
        assert_eq!(t, "ax");
    }

    #[test]
    fn check_name_rules() {
        let p = defaults();
        assert_eq!(check_name("  ", &p, None), Err(NameError::Empty));
        assert_eq!(check_name(" Mine ", &p, None), Ok("Mine".into()));
        assert_eq!(check_name("EASY g", &p, None), Err(NameError::Taken));
        assert_eq!(check_name("Easy G", &p, Some(1)), Ok("Easy G".into()));
        assert_eq!(check_name("hard G", &p, Some(1)), Err(NameError::Taken));
    }

    #[test]
    fn the_carousel_goes_from_the_first_block_on_the_left_to_the_last_on_the_right() {
        assert_eq!(carousel_max(&row(10, 100.0), 320.0), 770.0);
        assert_eq!(carousel_max(&row(2, 100.0), 320.0), 0.0, "blocks that all fit: one position");
        assert_eq!(carousel_max(&[], 320.0), 0.0);
    }

    /// `n` blocks `w` wide, 10 apart, from 0.
    fn row(n: usize, w: f32) -> Vec<(f32, f32)> {
        (0..n).map(|i| (i as f32 * (w + 10.0), i as f32 * (w + 10.0) + w)).collect()
    }

    const VIEW: f32 = 320.0;

    fn at(x: f32) -> Carousel {
        Carousel { x, placed: true, ..Carousel::default() }
    }

    /// A press at `x0`, a drag to `x1` over `frames` frames, then the release (one frame each, 16 ms).
    fn swipe(car: &mut Carousel, x0: f32, x1: f32, frames: usize, max: f32) {
        let m = |x: f32, down: bool, pressed: bool| Mouse { pos: vec2(x, 0.0), down, released: !down, press: vec2(x0, 0.0), pressed };
        car.pointer(m(x0, true, true), true, 8.0, 0.016, max);
        for f in 1..=frames {
            car.pointer(m(x0 + (x1 - x0) * f as f32 / frames as f32, true, false), true, 8.0, 0.016, max);
        }
        car.pointer(m(x1, false, false), true, 8.0, 0.016, max);
    }

    fn settle(car: &mut Carousel, blocks: &[(f32, f32)]) {
        for _ in 0..600 {
            car.update(0.016, blocks, VIEW);
        }
    }

    #[test]
    fn the_carousel_stays_where_it_stops_even_next_to_a_block_centre() {
        // Block 4 (440..540) is centred when x = 330.
        let blocks = row(10, 100.0);
        for x in [330.0, 340.0, 350.0, 310.0] {
            let mut car = at(x);
            settle(&mut car, &blocks);
            assert_eq!(car.x, x);
        }
    }

    #[test]
    fn the_carousel_stays_in_range_and_never_moves_when_everything_fits() {
        let blocks = row(10, 100.0);
        let max = carousel_max(&blocks, VIEW);
        let mut car = at(200.0);
        swipe(&mut car, 100.0, 5000.0, 5, max);
        settle(&mut car, &blocks);
        assert_eq!(car.x, 0.0, "dragged right past the start");
        swipe(&mut car, 5000.0, 0.0, 5, max);
        settle(&mut car, &blocks);
        assert_eq!(car.x, max, "flicked left past the end");
        let few = row(2, 100.0);
        let mut car = at(0.0);
        swipe(&mut car, 400.0, 100.0, 4, 0.0);
        settle(&mut car, &few);
        assert_eq!(car.x, 0.0);
        assert!(!car.can_go(true, 0.0) && !car.can_go(false, 0.0));
    }

    #[test]
    fn a_drag_follows_the_pointer_and_a_flick_goes_further() {
        let blocks = row(16, 100.0);
        let max = carousel_max(&blocks, VIEW);
        let mut slow = at(500.0);
        let m = |x: f32, down: bool, pressed: bool| Mouse { pos: vec2(x, 0.0), down, released: !down, press: vec2(600.0, 0.0), pressed };
        slow.pointer(m(600.0, true, true), true, 8.0, 0.016, max);
        slow.pointer(m(450.0, true, false), true, 8.0, 0.016, max);
        assert!((slow.x - 650.0).abs() < 1e-3, "the list follows the pointer pixel for pixel: {}", slow.x);
        let (mut a, mut b) = (at(500.0), at(500.0));
        swipe(&mut a, 600.0, 300.0, 40, max); // a slow drag
        swipe(&mut b, 600.0, 300.0, 3, max); // a flick
        settle(&mut a, &blocks);
        settle(&mut b, &blocks);
        assert!(b.x > a.x + 100.0, "a flick coasts: {} vs {}", b.x, a.x);
        assert!(b.vel == 0.0 && b.target.is_none(), "and stops");
    }

    #[test]
    fn a_press_on_a_moving_list_is_a_drag_and_a_tap_is_not() {
        let blocks = row(16, 100.0);
        let max = carousel_max(&blocks, VIEW);
        let mut car = at(500.0);
        car.step(false, &blocks, VIEW);
        car.update(0.016, &blocks, VIEW);
        let press = Mouse { pos: vec2(10.0, 0.0), down: true, released: false, press: vec2(10.0, 0.0), pressed: true };
        assert!(car.pointer(press, true, 8.0, 0.016, max), "caught the glide: no click");
        let mut still = at(500.0);
        assert!(!still.pointer(press, true, 8.0, 0.016, max), "a tap on a resting list");
        assert!(!still.pointer(Mouse { down: false, released: true, pressed: false, ..press }, true, 8.0, 0.016, max));
    }

    #[test]
    fn arrows_the_wheel_and_the_selection_glide_block_by_block() {
        // Block i is 110 i .. 110 i + 100, its centre 110 i + 50; the view's centre is x + 160.
        let blocks = row(10, 100.0);
        let mut car = at(0.0);
        car.step(false, &blocks, VIEW);
        car.step(false, &blocks, VIEW);
        settle(&mut car, &blocks);
        assert_eq!(car.x, 220.0, "two clicks in a row: block 3 (centre 380) is at the centre");
        car.step(true, &blocks, VIEW);
        settle(&mut car, &blocks);
        assert_eq!(car.x, 110.0, "back to block 2");
        let mut w = at(110.0);
        w.wheel(0.4, &blocks, VIEW);
        w.wheel(0.4, &blocks, VIEW);
        settle(&mut w, &blocks);
        assert_eq!(w.x, 110.0, "a touch pad's small movements add up before they step");
        w.wheel(1.0, &blocks, VIEW);
        settle(&mut w, &blocks);
        assert_eq!(w.x, 0.0, "a positive wheel goes left (to the first block: the end stops it)");
        let mut s = at(0.0);
        s.show(2, &blocks, VIEW, false);
        assert!(s.target.is_none(), "already in view: no move");
        s.show(9, &blocks, VIEW, false);
        settle(&mut s, &blocks);
        assert_eq!(s.x, carousel_max(&blocks, VIEW), "the last block at the right edge");
        s.show(0, &blocks, VIEW, true);
        assert_eq!(s.x, 0.0, "a jump needs no glide");
    }

    #[test]
    fn the_mock_up_width_gives_the_mock_up_layout() {
        for (n, hdr_y, band_h) in [(9, 208.0, 158.0), (3, 208.0, 158.0), (16, 208.0, 158.0)] {
            let fl = flow(1232.0, 720.0, BLOCK_H, false);
            assert_eq!((fl.cols, fl.wide, fl.stacked), (4, true, false), "{n} presets");
            assert_eq!((fl.hdr_y, fl.band_h, fl.slider_y), (hdr_y, band_h, hdr_y + 142.0 + band_h + 8.0), "{n} presets");
            assert_eq!(fl.go_row(true), (fl.slider_y + 90.0, fl.slider_y + 94.0));
            // The presets are one line and the actions another: the closed section's GO row sits under its header.
            assert_eq!(fl.go_row(false).1, fl.hdr_y + 48.0);
        }
        assert_eq!(flow(1232.0, 720.0, BLOCK_H, false).go_row(true), (606.0, 610.0));
        assert_eq!(flow(1232.0, 720.0, BLOCK_H, false).min_h, 720.0);
    }

    #[test]
    fn the_note_source_gets_its_own_row_when_stacked() {
        let (wide, narrow) = (flow(1232.0, 720.0, BLOCK_H, false), flow(560.0, 2000.0, BLOCK_H, false));
        assert_eq!((wide.notes_y - wide.hdr_y, narrow.notes_y - narrow.hdr_y), (32.0 + 88.0, 32.0 + 264.0));
        assert!(flow(STACK_BELOW - 1.0, 0.0, BLOCK_H, false).stacked && !flow(STACK_BELOW, 0.0, BLOCK_H, false).stacked);
    }

    #[test]
    fn sliders_move_up_when_melodies_hide_some() {
        use Cell::*;
        let cells = [Interval, Duration, Speed, Values];
        assert_eq!(cells.map(|c| cell_slot(false, false, c)), [Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!(cells.map(|c| cell_slot(true, false, c)), [Some(0), None, None, Some(1)]);
        assert_eq!(cells.map(|c| cell_slot(false, true, c)), [None, Some(0), Some(1), Some(2)]);
        assert_eq!(cells.map(|c| cell_slot(true, true, c)), [None, None, None, Some(0)]);
    }

    #[test]
    fn go_needs_a_tune_that_fits() {
        assert!(go_enabled(&Settings::default()));
        let tunes = Settings { melody: true, ..Settings::default() };
        assert!(go_enabled(&tunes));
        assert!(!go_enabled(&Settings { low: 20, high: 21, ..tunes }));
        // Random notes never need a tune.
        assert!(go_enabled(&Settings { low: 20, high: 21, ..Settings::default() }));
    }

    #[test]
    fn the_note_values_cell_adds_a_row_when_there_are_fewer_than_four_columns() {
        let fl = flow(1000.0, 0.0, BLOCK_H, false);
        assert_eq!(fl.cols, 3);
        assert_eq!(fl.go_row(true).0, fl.slider_y + 180.0);
        assert_eq!(flow(560.0, 2000.0, BLOCK_H, false).go_row(true).0, flow(560.0, 2000.0, BLOCK_H, false).slider_y + 360.0);
    }

    #[test]
    fn a_narrower_content_rearranges_before_anything_shrinks() {
        // Half screen at the height's scale (1.18): 760 units of content.
        let fl = flow(760.0 - 0.0, 1080.0 / 1.18, BLOCK_H, false);
        assert_eq!((fl.cols, fl.wide, fl.stacked), (2, false, false));
        // Narrower: the type goes above the clef, one slider per row.
        let fl = flow(560.0, 2000.0, BLOCK_H, false);
        assert_eq!((fl.cols, fl.stacked), (1, true));
        assert_eq!(fl.go_row(true).1, fl.go_row(true).0 + 78.0);
        // The notes band takes what the rest leaves, within its bounds.
        assert_eq!(flow(1232.0, 10_000.0, BLOCK_H, false).band_h, BAND_MAX);
        assert_eq!(flow(1232.0, 0.0, BLOCK_H, false).band_h, BAND_MIN);
        // More width never needs more height.
        let heights: Vec<f32> = (470..=1232).step_by(4).map(|cw| flow(cw as f32, 0.0, BLOCK_H, false).min_h).collect();
        assert!(heights.windows(2).all(|p| p[1] <= p[0]));
    }

    #[test]
    fn the_presets_are_always_one_line() {
        let hdr = flow(1232.0, 720.0, BLOCK_H, false).hdr_y;
        assert_eq!(hdr, 100.0 + 2.0 * (BLOCK_H + 8.0));
        for cw in [1232.0, 760.0, 455.0, 312.0, 100.0] {
            let fl = flow(cw, 2000.0, BLOCK_H, false);
            assert!(fl.hdr_y == hdr, "{cw}");
        }
    }

    #[test]
    fn the_start_scale_follows_the_height_while_the_arrangement_fits() {
        for (w, h) in [(1280.0, 720.0), (1366.0, 768.0), (1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0)] {
            assert!((start_unit(w, h) - h / 720.0).abs() < 1e-4, "{w}x{h}");
        }
        // A half screen (tall and narrow) rearranges instead of scaling by 960/1280 = 0.75.
        let u = start_unit(960.0, 1080.0);
        assert!(u > 1.1 && u < 1.5, "{u}");
        let fl = flow(content_w(960.0, u), 1080.0 / u, BLOCK_H, false);
        assert_eq!((fl.cols, fl.wide), (2, false));
    }

    #[test]
    fn the_start_screen_always_fits_its_window() {
        for (w, h) in [(1.0, 1.0), (320.0, 200.0), (600.0, 1080.0), (800.0, 600.0), (960.0, 1080.0), (1280.0, 960.0), (1280.0, 720.0), (3840.0, 400.0), (800.0, 2000.0), (3840.0, 2160.0)] {
            for presets in [0, 1, 7, 8, 9, 15, 16] {
                let u = start_unit(w, h);
                assert!(u.is_finite() && u > 0.0, "{w}x{h} {presets}: {u}");
                let fl = flow(content_w(w, u), h / u, BLOCK_H, false);
                assert!(fl.min_h * u <= h + 0.5, "{w}x{h} {presets}: {} * {u}", fl.min_h);
                // The sliders and the buttons stay inside the width.
                assert!(fl.colw > 0.0 && fl.band_h >= BAND_MIN);
            }
        }
        assert_eq!(start_unit(0.0, 0.0), 0.0);
    }

    #[test]
    fn a_landscape_phone_fits_closed() {
        // About 750 x 350 dp: the normal closed screen is 540 units tall, the compact one fits.
        let (normal, compact) = (flow(702.0, 350.0, 96.0, false), flow(702.0, 350.0, 48.0, true));
        assert!(normal.closed_h() > 350.0, "{}", normal.closed_h());
        assert!(compact.closed_h() <= 350.0 && compact.wide && compact.metro_w >= 200.0, "{}", compact.closed_h());
        // The best score and GO fit beside the metronome.
        assert!(compact.metro_w + 16.0 + 240.0 + 24.0 + 170.0 <= 702.0);
        // Wide windows keep a column's width for the metronome.
        for cw in (960..=1232).step_by(8) {
            let fl = flow(cw as f32, 720.0, BLOCK_H, false);
            assert_eq!(fl.metro_w, fl.colw, "{cw}");
        }
    }

    #[test]
    fn initial_selection_rules() {
        let p = defaults();
        let s = Settings::default();
        assert_eq!(initial_selection(Some(3), &p, &s), Some(3));
        assert_eq!(initial_selection(Some(99), &p, &s), Some(1));
        assert_eq!(initial_selection(Some(0), &p, &s), Some(1));
        assert_eq!(initial_selection(None, &p, &Settings { interval: 6, ..s }), None);
    }

    #[test]
    fn active_needs_the_same_game() {
        let p = defaults();
        let s = Settings::default();
        assert_eq!(active(Some(1), &p, &s), Some(1));
        assert_eq!(active(Some(1), &p, &Settings { interval: 4, ..s }), None);
        assert_eq!(active(None, &p, &s), None);
        assert_eq!(active(Some(99), &p, &s), None);
    }

    #[test]
    fn fewer_slider_cells_leave_no_hole_above_the_metronome() {
        assert_eq!((cell_count(false, false), cell_count(true, false), cell_count(false, true), cell_count(true, true)), (4, 2, 3, 1));
        let narrow = |cells| flow_for(560.0, 2000.0, BLOCK_H, false, cells);
        for cells in 1..=4 {
            assert_eq!(narrow(cells).go_row(true).0, narrow(cells).slider_y + 90.0 * cells as f32, "{cells} cells");
        }
        assert!(narrow(1).min_h < narrow(4).min_h);
        // Four columns: one row whatever the cells.
        assert_eq!(flow_for(1232.0, 720.0, BLOCK_H, false, 1).go_row(true), flow(1232.0, 720.0, BLOCK_H, false).go_row(true));
    }

    #[test]
    fn double_click_window() {
        assert!(is_double_click(Some((2, 1000.0)), 2, 1400.0));
        assert!(!is_double_click(Some((2, 1000.0)), 2, 1401.0));
        assert!(!is_double_click(Some((3, 1000.0)), 2, 1100.0));
        assert!(!is_double_click(None, 2, 1100.0));
    }

    #[test]
    fn key_action_precedence() {
        use KeyAction::*;
        let cases = [
            (Open::Dialog, true, false, None), (Open::Dialog, false, true, None), (Open::Dialog, true, true, None),
            (Open::Field, true, false, Some(ConfirmName)), (Open::Field, false, true, Some(CancelName)), (Open::Field, true, true, Some(CancelName)),
            (Open::Drag, true, false, None), (Open::Drag, false, true, Some(CancelDrag)),
            (Open::Nothing, true, false, Some(Go)), (Open::Nothing, false, true, Some(Quit)), (Open::Nothing, true, true, Some(Quit)),
            (Open::Nothing, false, false, None),
        ];
        for (open, enter, escape, want) in cases {
            assert_eq!(key_action(open, enter, escape), want, "{open:?} enter {enter} escape {escape}");
        }
    }

    #[test]
    fn tempo_index_snaps() {
        assert_eq!(tempo_index(0), 0);
        assert_eq!(tempo_index(-3), 0);
        assert_eq!(tempo_index(120), 17);
        assert_eq!(tempo_index(122), 17);
        assert_eq!(tempo_index(123), 18);
        assert_eq!(tempo_index(9999), 33);
        assert!((1..=33).all(|k| tempo_index(TEMPOS[k - 1]) == k));
        assert_eq!(tempo_label(&i18n::EN, 0), "off");
        assert_eq!(tempo_label(&i18n::EN, 17), "120 BPM");
    }

    #[test]
    fn slider_indices() {
        assert_eq!(interval_name(&i18n::EN, 2), "third");
        assert_eq!(interval_name(&i18n::EN, 7), "octave");
        assert_eq!(speed_index(240), 2);
        assert_eq!(duration_index(120_000), 3);
        assert_eq!(duration_index(300_000), 9);
    }
}
