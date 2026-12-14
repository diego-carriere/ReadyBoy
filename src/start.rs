//! The start screen: presets, a collapsible "Game settings" section (game type, clef, note range with draggable
//! ends, three sliders, only the interval for a page game), then the metronome, best score and GO.

use macroquad::prelude::*;

use crate::db::{Best, Db, HISTORY_LIMIT, MAX_PRESETS, Preset};
use crate::game::{CLEF_SPAN, PAGE, SPEEDS, Settings};
use crate::i18n::Tr;
use crate::staff::{ambitus_head, draw_ambitus, note_at_px};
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
}

/// A preset action waiting for confirmation, with the number of games it concerns.
#[derive(Clone, Copy)]
pub enum Confirm {
    Overwrite { id: i64, games: i64 },
    Delete { id: i64, games: i64 },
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
    /// The "Game settings" section is open. Closed at each launch.
    open: bool,
    /// The last click on a preset: (its id, when), to spot a double click.
    last_click: Option<(i64, f64)>,
}

impl Start {
    pub fn new(settings: Settings, metronome: usize, selected: Option<i64>) -> Start {
        Start { settings, selected, drag: None, sound: None, best: None, metronome, editing: None, confirm: None, open: false, last_click: None }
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
        self.editing = Some(Editing { target, text });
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
pub const TEMPOS: [i64; 17] = [40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200];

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
/// Preset blocks per line of the presets row.
pub const PER_LINE: usize = 8;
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

/// Lines the presets row needs: the presets, then the "+" block while there is room for another.
pub fn preset_lines(presets: usize) -> usize {
    let slots = if presets < MAX_PRESETS { presets + 1 } else { presets };
    slots.div_ceil(PER_LINE).clamp(1, 2)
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

enum BlockClick {
    Load,
    Set,
    Delete,
}

/// Width of the strip on the right of a preset block holding "×" (top) and "set" (bottom).
const STRIP: f32 = 30.0;

/// A preset: name, hint ("21 notes · Stream" or "modified"), "×" and "set".
fn preset_block(f: &Fonts, m: Mouse, r: Rect, p: &Preset, look: Look, tr: &Tr, u: f32) -> Option<BlockClick> {
    let strip = Rect::new(r.right() - STRIP * u, r.y, STRIP * u, r.h);
    let body = Rect::new(r.x, r.y, r.w - strip.w, r.h);
    let (del, set) = (Rect::new(strip.x, r.y, strip.w, r.h * 0.46), Rect::new(strip.x, r.y + r.h * 0.46, strip.w, r.h * 0.54));
    let on = look == Look::Active;
    draw_rectangle(r.x, r.y, r.w, r.h, if on { ACCENT } else if r.contains(m.pos) { BUTTON_DOWN } else { BUTTON });
    if look == Look::Modified {
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0 * u, ACCENT);
    }
    let (fg, dim) = if on { (BG, BG) } else { (TEXT, TEXT_DIM) };
    let room = body.w - 16.0 * u;
    text(&f.bold, &fit(&f.bold, &p.name, 16.0 * u, room), body.x + 8.0 * u, body.y + body.h * 0.34, 16.0 * u, fg);
    let s = p.settings;
    let hint = match look {
        Look::Modified => tr.modified.to_owned(),
        _ => format!("{} {} · {}", s.high - s.low + 1, tr.notes_count, tr.kinds[s.kind.min(1)]),
    };
    text(&f.regular, &fit(&f.regular, &hint, 12.0 * u, room), body.x + 8.0 * u, body.y + body.h * 0.72, 12.0 * u, dim);
    let lit = |c: Rect| if c.contains(m.pos) { fg } else { dim };
    centered(&f.bold, "×", del, 16.0 * u, lit(del));
    centered(&f.regular, tr.set, set, 12.0 * u, lit(set));
    if m.clicked(del) {
        Some(BlockClick::Delete)
    } else if m.clicked(set) {
        Some(BlockClick::Set)
    } else {
        m.clicked(body).then_some(BlockClick::Load)
    }
}

/// The name being typed, with a blinking cursor; `taken` outlines it in red and says so.
fn name_field(f: &Fonts, r: Rect, text_: &str, taken: bool, tr: &Tr, u: f32) {
    draw_rectangle(r.x, r.y, r.w, r.h, BUTTON);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0 * u, if taken { WRONG } else { ACCENT });
    let (x, y, fs) = (r.x + 8.0 * u, r.y + r.h * 0.34, 16.0 * u);
    text(&f.bold, text_, x, y, fs, TEXT);
    if get_time().fract() < 0.5 {
        let cx = x + text_width(&f.bold, text_, fs) + 2.0 * u;
        draw_rectangle(cx, y - 0.5 * fs, 2.0 * u, fs, TEXT);
    }
    if taken {
        text(&f.regular, tr.name_taken, x, r.y + r.h * 0.72, 12.0 * u, TEXT);
    }
}

pub fn start_screen(f: &Fonts, tr: &Tr, db: &Db, st: &mut Start, voice: Option<&VoiceState>) -> Option<Screen> {
    let (w, h) = (screen_width(), screen_height());
    let u = unit(w, h);
    // What holds the keyboard is decided once, before anything is drawn (see `key_action`).
    let open = match (&st.sound, &st.confirm, &st.editing, &st.drag) {
        (Some(_), _, _, _) | (_, Some(_), _, _) => Open::Dialog,
        (_, _, Some(_), _) => Open::Field,
        (_, _, _, Some(_)) => Open::Drag,
        _ => Open::Nothing,
    };
    let action = key_action(open, enter_pressed(), is_key_pressed(KeyCode::Escape));
    match action {
        Some(KeyAction::Quit) => macroquad::miniquad::window::order_quit(),
        Some(KeyAction::CancelDrag) => {
            if let Some((_, before)) = st.drag.take() {
                st.settings = before;
            }
        }
        Some(KeyAction::CancelName) => st.editing = None,
        _ => {}
    }
    let m = if matches!(open, Open::Dialog | Open::Field) { Mouse::NONE } else { Mouse::now() };
    let cw = (w - 48.0 * u).min(1232.0 * u);
    let x0 = (w - cw) / 2.0;
    let row = |y: f32, rh: f32| Rect::new(x0, y * u, cw, rh * u);
    let mut next = None;

    let head = row(24.0, 48.0);
    text(&f.bold, "ReadyBoy", head.x, head.y + head.h / 2.0, 36.0 * u, TEXT);
    let mut right = head.right();
    for (label, stats) in [(tr.settings, false), (tr.stats, true)] {
        let lw = text_width(&f.regular, label, 18.0 * u) + 24.0 * u;
        let r = Rect::new(right - lw, head.y, lw, head.h);
        right = r.x - 8.0 * u;
        if link(f, m, r, label, 18.0 * u) {
            if stats {
                let rows = db.history(HISTORY_LIMIT).map(|rows| rows.into_iter().map(|r| (history_columns(tr, &r), r)).collect());
                next = Some(Screen::Stats(Stats { tab: 0, history: History { rows, scroll: 0.0 } }));
            } else {
                let flags = [db.flag("mute"), db.flag("mute_duck"), db.flag_or("voice", true), db.flag_or("midi", true), db.flag_or("midi_octave", true)];
                st.sound = Some((flags, VOLUMES.map(|k| (crate::volume(db, k) * 10.0).round() as usize)));
            }
        }
    }
    let label = |x: f32, y: f32, s: &str| text(&f.regular, &s.to_uppercase(), x, (y + 11.0) * u, 14.0 * u, TEXT_DIM);

    label(x0, 80.0, tr.presets);
    let presets = db.presets();
    let e = if preset_lines(presets.len()) == 2 { 54.0 } else { 0.0 };
    let (gap, bw) = (10.0 * u, (cw - (PER_LINE - 1) as f32 * 10.0 * u) / PER_LINE as f32);
    let slot = |i: usize| Rect::new(x0 + (i % PER_LINE) as f32 * (bw + gap), (100.0 + 54.0 * (i / PER_LINE) as f32) * u, bw, 46.0 * u);
    let current = active(st.selected, &presets, &st.settings);
    let now = crate::now_ms();
    let mut field = None;
    for (i, p) in presets.iter().enumerate() {
        let r = slot(i);
        if st.editing.as_ref().is_some_and(|ed| ed.target == Some(p.id)) {
            field = Some(r);
            continue;
        }
        let look = if current == Some(p.id) { Look::Active } else if st.selected == Some(p.id) { Look::Modified } else { Look::Plain };
        match preset_block(f, m, r, p, look, tr, u) {
            Some(BlockClick::Load) => {
                st.settings = p.settings;
                st.selected = Some(p.id);
                if is_double_click(st.last_click, p.id, now) {
                    st.edit(Some(p.id), p.name.clone());
                    st.last_click = None;
                } else {
                    st.last_click = Some((p.id, now));
                }
            }
            // A count that failed (logged) refuses the action rather than risk deleting games unconfirmed.
            Some(BlockClick::Set) if !p.settings.same_game(&st.settings) => match db.preset_games(p.id) {
                Some(0) => st.overwrite(db, p.id),
                Some(games) => st.confirm = Some(Confirm::Overwrite { id: p.id, games }),
                None => {}
            },
            Some(BlockClick::Delete) => match db.preset_games(p.id) {
                Some(0) => st.delete(db, p.id),
                Some(games) => st.confirm = Some(Confirm::Delete { id: p.id, games }),
                None => {}
            },
            _ => {}
        }
    }
    if presets.len() < MAX_PRESETS {
        let r = slot(presets.len());
        if st.editing.as_ref().is_some_and(|ed| ed.target.is_none()) {
            field = Some(r);
        } else {
            draw_rectangle(r.x, r.y, r.w, r.h, if r.contains(m.pos) { BUTTON_DOWN } else { BUTTON });
            centered(&f.bold, "+", r, 26.0 * u, TEXT);
            if m.clicked(r) {
                st.edit(None, String::new());
            }
        }
    }
    if let (Some(r), Some(ed)) = (field, &mut st.editing) {
        if open == Open::Field {
            edit_text(&mut ed.text, std::iter::from_fn(get_char_pressed), is_key_pressed(KeyCode::Backspace));
        }
        let live = Mouse::now();
        let outside = live.released && !r.contains(live.pos) && !r.contains(live.press);
        let check = check_name(&ed.text, &presets, ed.target);
        name_field(f, r, &ed.text, check == Err(NameError::Taken), tr, u);
        if action == Some(KeyAction::ConfirmName) || outside {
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
                // A name already taken keeps the field open on Enter; a click elsewhere gives up.
                (Err(NameError::Taken), _) if !outside => {}
                _ => st.editing = None,
            }
        }
    }

    // The "Game settings" header; what follows it is shifted down by `d` units.
    let hdr = Rect::new(x0, (154.0 + e) * u, cw, 28.0 * u);
    let hover = hdr.contains(m.pos);
    draw_rectangle(hdr.x, hdr.y, hdr.w, hdr.h, if hover { BUTTON } else { SURFACE });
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
    let d = e + 32.0;
    let page = st.settings.kind == PAGE;
    let colw = (cw - 3.0 * 32.0 * u) / 4.0;
    let col = |i: f32, y: f32| Rect::new(x0 + i * (colw + 32.0 * u), y * u, colw, 70.0 * u);
    if st.open {
        let tw = (cw - 32.0 * u) / 3.0;
        let clef_x = x0 + tw + 32.0 * u;
        label(x0, 154.0 + d, tr.kind_label);
        label(clef_x, 154.0 + d, tr.clef_label);
        segmented(f, m, Rect::new(x0, (174.0 + d) * u, tw, 60.0 * u), &[("", tr.kinds[0]), ("", tr.kinds[1])], &mut st.settings.kind, u);
        let mut clef = st.settings.clef;
        let clefs = [("\u{1D11E}", tr.clefs[0]), ("\u{1D122}", tr.clefs[1]), ("\u{1D11E}\u{1D122}", tr.clefs[2])];
        segmented(f, m, Rect::new(clef_x, (174.0 + d) * u, cw - tw - 32.0 * u, 60.0 * u), &clefs, &mut clef, u);
        if clef != st.settings.clef {
            st.settings = st.settings.with_clef(clef);
        }

        let count = st.settings.high - st.settings.low + 1;
        label(x0, 242.0 + d, tr.notes_label);
        let lw = text_width(&f.regular, &tr.notes_label.to_uppercase(), 14.0 * u);
        text(&f.regular, &format!("— {count} {}", tr.notes_count), x0 + lw + 10.0 * u, (253.0 + d) * u, 14.0 * u, TEXT_DIM);
        let band = row(264.0 + d, 508.0 - 264.0 - d);
        let ratio = band.h * 0.9 / if st.settings.clef == 2 { 200.0 } else { 100.0 };
        if let Some((end, before)) = st.drag {
            if m.down {
                st.settings = drag_to(before, end, note_at_px(band, before.clef, ratio, m.pos.y));
            } else {
                st.drag = None;
            }
        } else if m.pressed {
            let heads = [(End::Low, ambitus_head(band, &st.settings, ratio, false)), (End::High, ambitus_head(band, &st.settings, ratio, true))];
            let grab = heads.into_iter().filter(|(_, p)| p.distance(m.pos) <= 12.0 * u);
            if let Some((end, _)) = grab.min_by(|a, b| a.1.distance(m.pos).total_cmp(&b.1.distance(m.pos))) {
                st.drag = Some((end, st.settings));
            }
        }
        draw_ambitus(f, band, &st.settings, ratio);

        let s = st.settings;
        let mut interval = usize::from(s.interval.clamp(1, 7)) - 1;
        slider(f, m, col(0.0, 516.0), tr.interval_label, interval_name(tr, s.interval), (tr.stepwise, tr.leaps), 7, &mut interval, u);
        let (mut duration, mut speed) = (duration_index(s.duration_ms), speed_index(s.max_speed));
        // A page does not scroll and has no clock: duration and speed are hidden and kept for stream.
        if !page {
            slider(f, m, col(1.0, 516.0), tr.duration_label, &duration_label(s.duration_ms), ("30 s", "5 min"), 10, &mut duration, u);
            slider(f, m, col(2.0, 516.0), tr.speed_label, tr.speeds[speed], (tr.speeds[0], tr.speeds[4]), 5, &mut speed, u);
        }
        st.settings = Settings { interval: interval as u8 + 1, duration_ms: (duration as i32 + 1) * 30_000, max_speed: SPEEDS[speed], ..st.settings };
    }

    // The settings and the presets may have changed above: the active preset is read again.
    let presets = db.presets();
    let current = active(st.selected, &presets, &st.settings);
    // The metronome belongs to neither game type: it sits on the GO row, which rises under the header when closed.
    let go_y = if st.open { 610.0 } else { 202.0 + e };
    slider(f, m, col(0.0, go_y - 4.0), tr.metronome_label, &tempo_label(tr, st.metronome), (tr.off, "200 BPM"), TEMPOS.len() + 1, &mut st.metronome, u);
    let go = Rect::new(x0 + cw - 170.0 * u, go_y * u, 170.0 * u, 62.0 * u);
    let value = best_label(st.best(db, current));
    let (cy, vw) = (go.y + go.h / 2.0, text_width(&f.bold, &value, 30.0 * u));
    let vx = go.x - 24.0 * u - vw;
    text(&f.bold, &value, vx, cy, 30.0 * u, TEXT);
    text_right(&f.regular, tr.best_for_settings, vx - 14.0 * u, cy, 18.0 * u, TEXT_DIM);
    if button_hint(f, m, go, "GO!", tr.enter, 28.0 * u, true) || action == Some(KeyAction::Go) {
        db.save_settings(&st.settings);
        db.set_setting("metronome", st.metronome.checked_sub(1).map_or(0, |k| TEMPOS[k]));
        db.set_setting("preset", st.selected.unwrap_or(0));
        // The finished game may set a new record.
        st.best = None;
        next = Some(start_game(db, st.settings, current));
    }

    // A dialog opened by this frame's click shows from the next frame: that click's release must not cancel it.
    if open == Open::Dialog && let Some(c) = st.confirm {
        let (id, games, ok) = match c {
            Confirm::Overwrite { id, games } => (id, games, tr.overwrite),
            Confirm::Delete { id, games } => (id, games, tr.delete),
        };
        let name = presets.iter().find(|p| p.id == id).map_or("", |p| p.name.as_str());
        let (then, k) = (if matches!(c, Confirm::Overwrite { .. }) { tr.games_deleted } else { tr.games_kept }, usize::from(games != 1));
        let body = format!("{games} {} {}", tr.games_word[k], then[k]);
        let (fs, live) = (20.0 * u, Mouse::now());
        let (area, result) = dialog(f, live, &format!("{ok} \"{name}\"?"), 40.0 * u, fs, u, true, ok, Some(tr.cancel));
        text(&f.regular, &body, area.x, area.y + area.h / 2.0, 18.0 * u, TEXT);
        if result == Some(true) {
            match c {
                Confirm::Overwrite { .. } => st.overwrite(db, id),
                Confirm::Delete { .. } => st.delete(db, id),
            }
        }
        if result.is_some() {
            st.confirm = None;
        }
    }

    if open == Open::Dialog && let Some((flags, volumes)) = &mut st.sound {
        let (fs, row) = (20.0 * u, 48.0 * u);
        let live = Mouse::now();
        let (area, result) = dialog(f, live, tr.settings, row * 5.0 + 140.0 * u, fs, u, true, "OK", None);
        let voice_label = if matches!(voice, Some(VoiceState::Unavailable(_))) { tr.voice_unavailable } else { tr.voice };
        for (i, label) in [tr.mute, tr.mute_duck, voice_label, tr.midi, tr.midi_octave].into_iter().enumerate() {
            checkbox(f, live, Rect::new(area.x, area.y + i as f32 * row, area.w, row), label, &mut flags[i], fs);
        }
        // Mute silences every sound: its volumes are greyed and locked.
        let muted = flags[0];
        for (i, label) in [tr.note_volume, tr.metronome_volume].into_iter().enumerate() {
            let r = Rect::new(area.x, area.y + row * 5.0 + i as f32 * 70.0 * u, area.w, 62.0 * u);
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
    fn preset_line_count() {
        for (n, lines) in [(0, 1), (7, 1), (8, 2), (9, 2), (15, 2), (16, 2)] {
            assert_eq!(preset_lines(n), lines, "{n} presets");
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
        assert_eq!(tempo_index(120), 9);
        assert_eq!(tempo_index(124), 9);
        assert_eq!(tempo_index(126), 10);
        assert_eq!(tempo_index(9999), 17);
        assert!((1..=17).all(|k| tempo_index(TEMPOS[k - 1]) == k));
        assert_eq!(tempo_label(&i18n::EN, 0), "off");
        assert_eq!(tempo_label(&i18n::EN, 9), "120 BPM");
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
