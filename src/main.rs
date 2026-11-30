mod game;
mod i18n;
mod prefs;

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound, stop_sound};
use macroquad::miniquad::conf::{Icon, Platform};
use macroquad::prelude::*;

use game::{DURATION_MS, Game, START_X, VisNote, note_name, placement};
use i18n::Tr;
use prefs::Prefs;

const BTN: Color = Color::new(0.88, 0.88, 0.88, 1.0);
const BTN_HOVER: Color = Color::new(0.95, 0.95, 0.95, 1.0);
const BTN_DOWN: Color = Color::new(0.72, 0.72, 0.72, 1.0);
const BORDER: Color = Color::new(0.45, 0.45, 0.45, 1.0);
const DIALOG: Color = Color::new(0.16, 0.16, 0.16, 1.0);
const DIM: Color = Color::new(0.0, 0.0, 0.0, 0.6);
const WINDOW: Color = Color::new(0.0, 0.0, 0.5, 0.2);
const LIMIT: Color = Color::new(0.0, 0.0, 0.0, 0.2);
const TIMER_BG: Color = Color::new(0.6, 0.0, 0.0, 1.0);

const SOLFEGE: [&str; 7] = ["Do", "Ré", "Mi", "Fa", "Sol", "La", "Si"];
const LETTERS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];

macro_rules! sounds {
    ($($n:literal)*) => { [$(include_bytes!(concat!("../assets/n", $n, ".ogg")) as &[u8],)* include_bytes!("../assets/coin.wav")] };
}
/// The 33 piano notes (index = note), then the duck heard on a wrong answer.
const SOUNDS: [&[u8]; 34] = sounds!(
    "00" "01" "02" "03" "04" "05" "06" "07" "08" "09" "10" "11" "12" "13" "14" "15" "16"
    "17" "18" "19" "20" "21" "22" "23" "24" "25" "26" "27" "28" "29" "30" "31" "32"
);
const DUCK: usize = 33;

const fn atlas(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

// Sprites of texture.png; one staff unit is one atlas pixel.
const STAVE: Rect = atlas(0.0, 0.0, 330.0, 100.0);
const STAVE2: Rect = atlas(0.0, 0.0, 330.0, 200.0);
/// Clef of each clef index; index 2 (G+F) draws the F clef below and the G clef above instead.
const CLEFS: [Rect; 5] = [
    atlas(331.0, 0.0, 40.0, 100.0),
    atlas(331.0, 100.0, 40.0, 100.0),
    atlas(331.0, 0.0, 40.0, 100.0),
    atlas(454.0, 0.0, 40.0, 100.0),
    atlas(454.0, 100.0, 40.0, 100.0),
];
const CLEF_BG: Rect = atlas(372.0, 0.0, 40.0, 100.0);
const CLEF_BG2: Rect = atlas(372.0, 0.0, 40.0, 200.0);
const LEDGER: Rect = atlas(127.0, 201.0, 17.0, 3.0);
const TIMER: Rect = atlas(146.0, 201.0, 1.0, 10.0);
/// Notes as [stem up, stem down][black, red].
const NOTE: [[Rect; 2]; 2] = [
    [atlas(0.0, 213.0, 11.0, 29.0), atlas(12.0, 213.0, 11.0, 29.0)],
    [atlas(24.0, 213.0, 11.0, 29.0), atlas(36.0, 213.0, 11.0, 29.0)],
];

fn window_conf() -> Conf {
    Conf {
        window_title: "SolfaRead".to_owned(),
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

/// Pixels per inch for a window `h` pixels tall.
// shortcut: hauteur de fenêtre = 65 mm (téléphone en paysage), passer au vrai DPI si on veut des tailles physiques
fn dpi(h: f32) -> f32 {
    h / 65.0 * 25.4
}

/// One Android "dp" in pixels: all interface sizes are taken from the original layouts in dp.
fn dp(h: f32) -> f32 {
    dpi(h) / 160.0
}

/// Game screen geometry in pixels: staff zone (time bar of height `ct` on top) and square note buttons.
struct Layout {
    zone_y: f32,
    zone_h: f32,
    ct: f32,
    btn: f32,
    btn_x0: f32,
}

/// The original sizing code, in millimetres: the staff grows up to 50 mm, then the buttons up to 15 mm.
fn layout(w: f32, h: f32, big: bool, both: bool) -> Layout {
    let (dpi, itm, margin) = (dpi(h), 25.39_f32, 5);
    let px = |mm: i32| mm as f32 * dpi / itm;
    let ct = (0.8 * dpi / itm) as i32;
    let mut bw: i32 = if big { 15 } else { 8 };
    let mut gh: i32 = 200;
    if px(bw * 7) + 40.0 > w {
        bw = ((w - 40.0) * itm / dpi / 7.0) as i32;
    }
    while (gh + 2) as f32 * itm / dpi < 50.0 && (gh + 2 + margin + ct) as f32 + px(bw) < h {
        gh += 2;
    }
    while (gh + margin + ct) as f32 + px(bw + 1) < h && px(bw + 1) * 7.0 < w - (2 * margin) as f32 && bw < 15 {
        bw += 1;
    }
    let btn = (px(bw) as i32).max(1) as f32;
    let zone_h = (if both { gh + ct } else { gh / 2 + ct }) as f32;
    let rest = (h - zone_h - btn).max(0.0);
    Layout { zone_y: 0.4 * rest, zone_h, ct: ct as f32, btn, btn_x0: (w - 7.0 * btn) / 2.0 }
}

struct Assets {
    background: Texture2D,
    atlas: Texture2D,
    sans: Font,
    title: Font,
    sounds: Vec<Sound>,
    last: Option<usize>,
}

impl Assets {
    /// One sound at a time, as the original SoundPool (one stream): a new sound cuts the previous one.
    fn play(&mut self, i: usize) {
        if let Some(last) = self.last {
            stop_sound(&self.sounds[last]);
        }
        play_sound(&self.sounds[i], PlaySoundParams { looped: false, volume: 0.5 });
        self.last = Some(i);
    }
}

enum Screen {
    Start,
    Scores,
    Game(Game),
}

/// State of the start screen: list selections and the settings dialog (doremi, big, mute, duck) when open.
struct Menu {
    clef: usize,
    level: usize,
    clef_open: bool,
    level_open: bool,
    settings: Option<[bool; 4]>,
}

/// Mouse snapshot handed to widgets; `Mouse::NONE` makes a widget inert (it sits under a popup).
#[derive(Clone, Copy)]
struct Mouse {
    pos: Vec2,
    down: bool,
    released: bool,
}

impl Mouse {
    const NONE: Mouse = Mouse { pos: Vec2::new(-1.0e9, -1.0e9), down: false, released: false };

    fn now() -> Mouse {
        Mouse {
            pos: mouse_position().into(),
            down: is_mouse_button_down(MouseButton::Left),
            released: is_mouse_button_released(MouseButton::Left),
        }
    }

    /// Android buttons fire when the finger is lifted over them.
    fn clicked(&self, r: Rect) -> bool {
        self.released && r.contains(self.pos)
    }
}

/// Draws `s` with its left edge at `x`, vertically centred on `y`.
fn text(font: &Font, s: &str, x: f32, y: f32, fs: f32, color: Color) {
    let params = TextParams { font: Some(font), font_size: fs.max(1.0) as u16, color, ..Default::default() };
    draw_text_ex(s, x, y + 0.36 * fs, params);
}

fn text_width(font: &Font, s: &str, fs: f32) -> f32 {
    measure_text(s, Some(font), fs.max(1.0) as u16, 1.0).width
}

fn centered(font: &Font, s: &str, r: Rect, fs: f32, color: Color) {
    text(font, s, r.x + (r.w - text_width(font, s, fs)) / 2.0, r.y + r.h / 2.0, fs, color);
}

fn button(font: &Font, m: Mouse, r: Rect, label: &str, fs: f32) -> bool {
    let hover = r.contains(m.pos);
    let color = if hover && m.down { BTN_DOWN } else if hover { BTN_HOVER } else { BTN };
    draw_rectangle(r.x, r.y, r.w, r.h, color);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, BORDER);
    centered(font, label, r, fs, BLACK);
    m.clicked(r)
}

fn checkbox(font: &Font, m: Mouse, r: Rect, label: &str, value: &mut bool, fs: f32) {
    let s = fs * 1.2;
    let b = Rect::new(r.x, r.y + (r.h - s) / 2.0, s, s);
    draw_rectangle(b.x, b.y, b.w, b.h, WHITE);
    draw_rectangle_lines(b.x, b.y, b.w, b.h, 2.0, BORDER);
    if *value {
        draw_line(b.x + s * 0.2, b.y + s * 0.5, b.x + s * 0.42, b.y + s * 0.75, s * 0.15, DARKGREEN);
        draw_line(b.x + s * 0.42, b.y + s * 0.75, b.x + s * 0.82, b.y + s * 0.22, s * 0.15, DARKGREEN);
    }
    text(font, label, b.x + s * 1.5, r.y + r.h / 2.0, fs, WHITE);
    if m.clicked(r) {
        *value = !*value;
    }
}

/// Android spinner: a box showing the choice; once open, a list below it, moved up as needed to stay on screen.
fn dropdown(font: &Font, m: Mouse, r: Rect, items: &[&str], selected: &mut usize, open: &mut bool, fs: f32) {
    let list_h = r.h * items.len() as f32;
    let list = Rect::new(r.x, (r.y + r.h).min(screen_height() - list_h).max(0.0), r.w, list_h);
    if *open {
        if m.released {
            if list.contains(m.pos) {
                *selected = (((m.pos.y - list.y) / r.h) as usize).min(items.len() - 1);
            }
            *open = false;
        }
    } else if m.clicked(r) {
        *open = true;
    }
    let pad = fs * 0.6;
    let hover = r.contains(m.pos) && !*open;
    draw_rectangle(r.x, r.y, r.w, r.h, if hover { BTN_HOVER } else { BTN });
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, BORDER);
    text(font, items[*selected], r.x + pad, r.y + r.h / 2.0, fs, BLACK);
    text(font, "▼", r.x + r.w - pad - text_width(font, "▼", fs), r.y + r.h / 2.0, fs, BLACK);
    if *open {
        for (i, item) in items.iter().enumerate() {
            let ir = Rect::new(list.x, list.y + i as f32 * r.h, r.w, r.h);
            draw_rectangle(ir.x, ir.y, ir.w, ir.h, if ir.contains(m.pos) { BTN_HOVER } else { WHITE });
            draw_rectangle_lines(ir.x, ir.y, ir.w, ir.h, 1.0, BORDER);
            text(font, item, ir.x + pad, ir.y + ir.h / 2.0, fs, BLACK);
        }
    }
}

/// `Some(true)` on OK, `Some(false)` on cancel: Escape (Android's back key) or, when `outside_cancels`,
/// a click outside the dialog.
fn dialog_result(m: Mouse, ok: Rect, frame: Rect, escape: bool, outside_cancels: bool) -> Option<bool> {
    if m.clicked(ok) {
        Some(true)
    } else if escape || (outside_cancels && m.released && !frame.contains(m.pos)) {
        Some(false)
    } else {
        None
    }
}

/// Modal dialog: dimmed screen, box, title and an OK button. Returns the area left for the content and
/// the outcome (see `dialog_result`).
fn dialog(font: &Font, m: Mouse, title: &str, content_h: f32, fs: f32, dp: f32, outside_cancels: bool) -> (Rect, Option<bool>) {
    let (w, h) = (screen_width(), screen_height());
    draw_rectangle(0.0, 0.0, w, h, DIM);
    let pad = 16.0 * dp;
    let title_h = fs * 2.6;
    let btn = vec2(100.0 * dp, 40.0 * dp);
    let bw = (360.0 * dp).min(w - 2.0 * pad);
    let bh = title_h + content_h + btn.y + 2.0 * pad;
    let b = Rect::new((w - bw) / 2.0, (h - bh) / 2.0, bw, bh);
    draw_rectangle(b.x, b.y, b.w, b.h, DIALOG);
    draw_rectangle_lines(b.x, b.y, b.w, b.h, 1.0, BORDER);
    text(font, title, b.x + pad, b.y + title_h / 2.0, fs * 1.2, WHITE);
    draw_line(b.x, b.y + title_h, b.x + b.w, b.y + title_h, 1.0, BORDER);
    let ok = Rect::new(b.x + b.w - pad - btn.x, b.y + b.h - pad - btn.y, btn.x, btn.y);
    button(font, m, ok, "OK", fs);
    let result = dialog_result(m, ok, b, is_key_pressed(KeyCode::Escape), outside_cancels);
    (Rect::new(b.x + pad, b.y + title_h + pad / 2.0, b.w - 2.0 * pad, content_h), result)
}

fn flag(prefs: &Prefs, key: &str) -> bool {
    prefs.get(key).unwrap_or(0) != 0
}

/// "Do Ré Mi" names; when never set, follow the language (see the plan's only deliberate change).
fn doremi(prefs: &Prefs, tr: &Tr) -> bool {
    prefs.get("notesMode").map_or(tr.fr, |mode| mode == 0)
}

fn save(prefs: &Prefs) {
    if let Err(e) = prefs.save() {
        eprintln!("solfaread: cannot save the settings: {e}");
    }
}

/// Pixels per staff unit; the grand staff (G+F) fits two staves in the zone.
fn staff_ratio(l: &Layout, both: bool) -> f32 {
    (l.zone_h - l.ct) / 100.0 * if both { 0.5 } else { 1.0 }
}

fn new_game(prefs: &Prefs, clef: usize, level: usize) -> Game {
    let (w, h) = (screen_width(), screen_height());
    let ratio = staff_ratio(&layout(w, h, flag(prefs, "bigButtons"), clef == 2), clef == 2);
    let best = prefs.get(&(clef * 10 + level).to_string()).unwrap_or(0);
    Game::new(clef, level, best, w / ratio, get_time() * 1000.0)
}

/// Draws in staff units: x to the right, y up from the bottom of the staff zone.
struct Staff<'a> {
    atlas: &'a Texture2D,
    bottom: f32,
    ratio: f32,
}

impl Staff<'_> {
    fn sprite(&self, src: Rect, x: f32, y: f32) {
        let params = DrawTextureParams { dest_size: Some(vec2(src.w, src.h) * self.ratio), source: Some(src), ..Default::default() };
        draw_texture_ex(self.atlas, x * self.ratio, self.bottom - (y + src.h) * self.ratio, WHITE, params);
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        draw_rectangle(x * self.ratio, self.bottom - (y + h) * self.ratio, w * self.ratio, h * self.ratio, color);
    }
}

/// The staff zone as the original GLRenderer drew it: staff, notes, clef, bar, then the time bar on top.
fn draw_zone(a: &Assets, g: &Game, notes: &[VisNote], l: &Layout, ratio: f32) {
    let w = screen_width();
    let both = g.clef == 2;
    let s = Staff { atlas: &a.atlas, bottom: l.zone_y + l.zone_h, ratio };
    draw_rectangle(0.0, l.zone_y, w, l.zone_h, BLACK);
    let stave = if both { STAVE2 } else { STAVE };
    let params = DrawTextureParams { dest_size: Some(vec2(w, stave.h * ratio)), source: Some(stave), ..Default::default() };
    draw_texture_ex(&a.atlas, 0.0, s.bottom - stave.h * ratio, WHITE, params);
    for n in notes {
        let (k, staff) = placement(g.clef, n.n);
        let base = 100.0 * staff as f32;
        let up = 9.5 + 3.5 * k;
        if up < 35.0 {
            let mut p = 28.0;
            while p > up + 1.0 {
                s.sprite(LEDGER, n.x - 3.0, base + p - 1.0);
                p -= 7.0;
            }
        } else if up > 63.0 {
            let mut p = 70.0;
            while p < up + 6.0 {
                s.sprite(LEDGER, n.x - 3.0, base + p - 1.0);
                p += 7.0;
            }
        }
        let name = atlas(18.0 * note_name(n.n) as f32, 201.0, 18.0, 11.0);
        if k > 17.0 {
            s.sprite(NOTE[1][n.bad as usize], n.x, base + up - 19.0);
            if n.bad {
                s.sprite(name, n.x - 9.0, base + up - 14.0);
            }
        } else {
            s.sprite(NOTE[0][n.bad as usize], n.x, base + up);
            if n.bad {
                s.sprite(name, n.x, base + up + 15.0);
            }
        }
        if n.current {
            s.rect(n.x - 3.0, base, 17.0, 100.0, WINDOW);
        }
    }
    if both {
        s.sprite(CLEF_BG2, 0.0, 0.0);
        s.sprite(CLEFS[1], 0.0, 0.0);
        s.sprite(CLEFS[0], 0.0, 100.0);
        s.rect(START_X, 100.0, 1.0, 100.0, LIMIT);
    } else {
        s.sprite(CLEF_BG, 0.0, 0.0);
        s.sprite(CLEFS[g.clef], 0.0, 0.0);
    }
    s.rect(START_X, 0.0, 1.0, 100.0, LIMIT);
    draw_rectangle(0.0, l.zone_y, w, l.ct, TIMER_BG);
    let shift = (g.elapsed_ms() / DURATION_MS) as f32 * w;
    let params = DrawTextureParams { dest_size: Some(vec2(w, l.ct)), source: Some(TIMER), ..Default::default() };
    draw_texture_ex(&a.atlas, shift, l.zone_y, WHITE, params);
}

fn start_screen(a: &Assets, tr: &Tr, prefs: &mut Prefs, menu: &mut Menu) -> Option<Screen> {
    let (w, h) = (screen_width(), screen_height());
    let dp = dp(h);
    let (fs, pad) = (18.0 * dp, 16.0 * dp);
    let title = Rect::new(pad, pad, w - 2.0 * pad, 52.0 * dp);
    centered(&a.title, "SolfaRead", title, 40.0 * dp, WHITE);

    if let Some(s) = &mut menu.settings {
        let labels = ["Do Ré Mi", tr.big_buttons, tr.mute, tr.mute_duck];
        let row = 44.0 * dp;
        let m = Mouse::now();
        let (area, result) = dialog(&a.sans, m, tr.settings, row * 4.0, fs, dp, true);
        for (i, label) in labels.iter().enumerate() {
            checkbox(&a.sans, m, Rect::new(area.x, area.y + i as f32 * row, area.w, row), label, &mut s[i], fs);
        }
        if result == Some(true) {
            prefs.set("notesMode", if s[0] { 0 } else { 1 });
            prefs.set("bigButtons", s[1] as i32);
            prefs.set("muteSound", s[2] as i32);
            prefs.set("muteDuck", s[3] as i32);
            save(prefs);
        }
        if result.is_some() {
            menu.settings = None;
        }
        return None;
    }

    if is_key_pressed(KeyCode::Escape) {
        if menu.clef_open || menu.level_open {
            menu.clef_open = false;
            menu.level_open = false;
        } else {
            macroquad::miniquad::window::order_quit();
        }
    }
    // The three columns of the original layout: widgets stacked in the middle one, centred vertically.
    let col_w = (w - 2.0 * pad) / 3.0;
    let (row, gap) = (48.0 * dp, 4.0 * dp);
    let free_top = title.y + title.h;
    let top = free_top + (h - pad - free_top - (5.0 * row + 4.0 * gap)) / 2.0;
    let r = |i: f32| Rect::new(pad + col_w, top + i * (row + gap), col_w, row);

    let popup = menu.clef_open || menu.level_open;
    let m = if popup { Mouse::NONE } else { Mouse::now() };
    let mut next = None;
    if button(&a.sans, m, r(2.0), tr.score, fs) {
        next = Some(Screen::Scores);
    }
    if button(&a.sans, m, r(3.0), tr.settings, fs) {
        menu.settings = Some([doremi(prefs, tr), flag(prefs, "bigButtons"), flag(prefs, "muteSound"), flag(prefs, "muteDuck")]);
    }
    if button(&a.sans, m, r(4.0), "GO !", fs) {
        prefs.set("current_mode", menu.clef as i32);
        prefs.set("current_level", menu.level as i32);
        save(prefs);
        next = Some(Screen::Game(new_game(prefs, menu.clef, menu.level)));
    }
    // Drawn bottom-up so that an open list covers the widgets below it.
    let level_m = if menu.level_open { Mouse::now() } else { m };
    dropdown(&a.sans, level_m, r(1.0), &tr.levels, &mut menu.level, &mut menu.level_open, fs);
    let clef_m = if menu.clef_open { Mouse::now() } else { m };
    dropdown(&a.sans, clef_m, r(0.0), &tr.clefs, &mut menu.clef, &mut menu.clef_open, fs);
    next
}

fn scores_screen(a: &Assets, tr: &Tr, prefs: &Prefs) -> Option<Screen> {
    if is_key_pressed(KeyCode::Escape) {
        return Some(Screen::Start);
    }
    let (w, h) = (screen_width(), screen_height());
    let dp = dp(h);
    let (fs, margin, inset) = (18.0 * dp, 1.0 * dp, 8.0 * dp);
    let header_bg = Color::from_rgba(176, 176, 255, 221);
    let score_bg = Color::from_rgba(0, 0, 255, 69);
    // Middle half of the width; the label column fits its longest text, the five level columns share the rest.
    let x0 = w / 4.0;
    let label_w = tr.table_rows.iter().chain([&tr.levels_header]).map(|s| text_width(&a.sans, s, fs)).fold(0.0, f32::max) + 2.0 * inset;
    let cell_w = (w / 2.0 - label_w) / 5.0;
    let row_h = fs * 2.0;
    let y0 = (h - 6.0 * row_h) / 2.0;
    for row in 0..6 {
        for col in 0..6 {
            let (x, cw) = if col == 0 { (x0, label_w) } else { (x0 + label_w + (col - 1) as f32 * cell_w, cell_w) };
            let r = Rect::new(x + margin, y0 + row as f32 * row_h + margin, cw - 2.0 * margin, row_h - 2.0 * margin);
            let (bg, fg) = if row == 0 || col == 0 { (header_bg, BLACK) } else { (score_bg, WHITE) };
            draw_rectangle(r.x, r.y, r.w, r.h, bg);
            let s = match (row, col) {
                (0, 0) => tr.levels_header.to_string(),
                (0, c) => c.to_string(),
                (r, 0) => tr.table_rows[r - 1].to_string(),
                (r, c) => prefs.get(&((r - 1) * 10 + c - 1).to_string()).unwrap_or(0).to_string(),
            };
            if col == 0 {
                text(&a.sans, &s, r.x + inset, r.y + r.h / 2.0, fs, fg);
            } else {
                centered(&a.sans, &s, r, fs, fg);
            }
        }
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

fn game_screen(a: &mut Assets, tr: &Tr, prefs: &mut Prefs, g: &mut Game) -> Option<Screen> {
    if is_key_pressed(KeyCode::Escape) && !g.stopped {
        return Some(Screen::Start);
    }
    if let Some((right, n)) = g.apply_key()
        && let Some(i) = sound_to_play(right, n, flag(prefs, "muteSound"), flag(prefs, "muteDuck"))
    {
        a.play(i);
    }
    let (w, h) = (screen_width(), screen_height());
    let l = layout(w, h, flag(prefs, "bigButtons"), g.clef == 2);
    let ratio = staff_ratio(&l, g.clef == 2);
    let (notes, pos) = g.visible(w / ratio);
    g.tick(pos, get_time() * 1000.0);
    draw_zone(a, g, &notes, &l, ratio);
    let names = if doremi(prefs, tr) { SOLFEGE } else { LETTERS };
    let m = if g.stopped { Mouse::NONE } else { Mouse::now() };
    for (k, name) in names.iter().enumerate() {
        let r = Rect::new(l.btn_x0 + k as f32 * l.btn, h - l.btn, l.btn, l.btn);
        if button(&a.sans, m, r, name, 0.35 * l.btn) {
            g.press(k);
        }
    }
    if g.stopped {
        let dp = dp(h);
        let fs = 18.0 * dp;
        let title = if g.score > g.best { tr.best_score } else { tr.your_score };
        // The original lets clicks outside this dialog fall through to the (now inert) note buttons,
        // so a late note click does not dismiss the score.
        let (area, result) = dialog(&a.sans, Mouse::now(), title, 2.0 * fs, fs, dp, false);
        text(&a.sans, &g.score.to_string(), area.x, area.y + area.h / 2.0, fs, WHITE);
        // OK and cancel both close the game, keeping the score when it beats the best one.
        if result.is_some() {
            let key = g.mode().to_string();
            if g.score > prefs.get(&key).unwrap_or(0) {
                prefs.set(&key, g.score);
                save(prefs);
            }
            return Some(Screen::Start);
        }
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
    let mut a = Assets {
        background: Texture2D::from_file_with_format(include_bytes!("../assets/background.png"), None),
        atlas: Texture2D::from_file_with_format(include_bytes!("../assets/texture.png"), None),
        sans: font(include_bytes!("../assets/DejaVuSans.ttf")),
        title: font(include_bytes!("../assets/DejaVuSerif-BoldItalic.ttf")),
        sounds,
        last: None,
    };
    let tr = i18n::current();
    let mut prefs = Prefs::load();
    let mut menu = Menu {
        clef: prefs.get("current_mode").unwrap_or(0).clamp(0, 4) as usize,
        level: prefs.get("current_level").unwrap_or(0).clamp(0, 4) as usize,
        clef_open: false,
        level_open: false,
        settings: None,
    };
    let mut screen = Screen::Start;
    let mut last_size = vec2(screen_width(), screen_height());
    loop {
        let size = vec2(screen_width(), screen_height());
        // A new window size restarts a running game, as Android's onSurfaceChanged did; a finished one
        // keeps its score dialog.
        if size != last_size {
            if let Screen::Game(g) = &mut screen
                && !g.stopped
            {
                *g = new_game(&prefs, g.clef, g.level);
            }
            last_size = size;
        }
        draw_texture_ex(&a.background, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(size), ..Default::default() });
        let next = match &mut screen {
            Screen::Start => start_screen(&a, tr, &mut prefs, &mut menu),
            Screen::Scores => scores_screen(&a, tr, &prefs),
            Screen::Game(g) => game_screen(&mut a, tr, &mut prefs, g),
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
    fn layout_sane() {
        for (w, h) in [(1.0, 1.0), (30.0, 300.0), (320.0, 200.0), (1280.0, 720.0), (3840.0, 400.0), (800.0, 2000.0)] {
            for big in [false, true] {
                for both in [false, true] {
                    let l = layout(w, h, big, both);
                    assert!(l.btn >= 1.0 && l.zone_y >= 0.0 && l.ct >= 0.0 && l.zone_h > l.ct);
                }
            }
        }
        let l = layout(1280.0, 720.0, false, false);
        assert_eq!((l.btn, l.zone_h, l.ct), (144.0, 285.0, 8.0));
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
    fn end_dialog_ignores_clicks_outside() {
        let frame = Rect::new(100.0, 100.0, 200.0, 100.0);
        let ok = Rect::new(250.0, 170.0, 40.0, 20.0);
        let outside = Mouse { pos: vec2(10.0, 10.0), down: false, released: true };
        assert_eq!(dialog_result(outside, ok, frame, false, false), None);
        assert_eq!(dialog_result(outside, ok, frame, false, true), Some(false));
        assert_eq!(dialog_result(Mouse { pos: vec2(260.0, 180.0), ..outside }, ok, frame, false, false), Some(true));
        assert_eq!(dialog_result(Mouse::NONE, ok, frame, true, false), Some(false));
    }
}
