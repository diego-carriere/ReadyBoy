//! Theme, fonts, text and widgets.

use std::cell::Cell;

use macroquad::input::utils::{register_input_subscriber, repeat_all_miniquad_input};
use macroquad::miniquad::{EventHandler, TouchPhase};
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;

use crate::platform;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

pub const BG: Color = rgb(0x0d, 0x2a, 0x21);
pub const SURFACE: Color = rgb(0x15, 0x3a, 0x2e);
pub const BUTTON: Color = rgb(0x1f, 0x4d, 0x3d);
pub const BUTTON_DOWN: Color = rgb(0x2a, 0x63, 0x50);
pub const TEXT: Color = rgb(0xf6, 0xef, 0xd9);
pub const TEXT_DIM: Color = rgb(0xb7, 0xc9, 0xbb);
/// Brass.
pub const ACCENT: Color = rgb(0xe3, 0xb8, 0x5a);
pub const PAPER: Color = rgb(0xf4, 0xee, 0xdd);
pub const INK: Color = rgb(0x16, 0x14, 0x0f);
pub const STAFF_LINE: Color = rgb(0x4a, 0x45, 0x38);
pub const BAR: Color = rgb(0xa7, 0x9c, 0x80);
/// The hairline edge of a card.
pub const EDGE: Color = rgb(0x3f, 0x75, 0x61);
// AA text needs 4.5:1 on PAPER (#d33a3a was 4.46, #d13838 is 4.18 on the new paper).
pub const WRONG: Color = rgb(0xc4, 0x2d, 0x2d);
/// `WRONG` for text on the dark background (the time running out): the paper's red is too dark there.
pub const WRONG_ON_DARK: Color = rgb(0xff, 0x7a, 0x6b);
/// A right answer on the page.
pub const RIGHT: Color = rgb(0x1e, 0x7a, 0x46);
pub const RIGHT_HALO: Color = Color::new(46.0 / 255.0, 157.0 / 255.0, 91.0 / 255.0, 0.35);
pub const CURRENT: Color = Color::new(ACCENT.r, ACCENT.g, ACCENT.b, 0.2);
/// One muted colour per note name (Do ... Si, `note_name`): the rail of a note button, a note on the ambitus, the
/// column behind the current note. Dark text (`INK`) reads on all of them; the name is always written too.
pub const NOTE_COLORS: [Color; 7] = [
    rgb(0xd4, 0x69, 0x4a),
    rgb(0xe0, 0xa4, 0x3a),
    rgb(0xb8, 0xb8, 0x4a),
    rgb(0x4a, 0xa5, 0x7a),
    rgb(0x3f, 0x9b, 0xb0),
    rgb(0x5b, 0x7f, 0xd0),
    rgb(0xc7, 0x5b, 0x86),
];
/// Light colour filters that tell the preset buttons apart: create (green), overwrite (blue), delete (red).
pub const TINT_ADD: Color = Color::new(0.18, 0.62, 0.35, 0.4);
pub const TINT_SET: Color = Color::new(0.25, 0.5, 0.95, 0.4);
pub const TINT_DEL: Color = Color::new(0.85, 0.25, 0.25, 0.4);

/// The brass of the active preset's rail.
pub const ACCENT_LIGHT: Color = rgb(0xf3, 0xd5, 0x8c);

/// A corner radius no rectangle reaches: the shape becomes a pill.
pub const R_PILL: f32 = 999.0;
/// Corners per quarter circle.
const ARC_SEGS: usize = 8;

/// The outline of `r` with a radius per corner (top-left, top-right, bottom-right, bottom-left), clockwise from
/// the top-left arc. A radius is capped at half the shorter side, so `R_PILL` makes a capsule.
fn rounded_points(r: Rect, radii: [f32; 4]) -> Vec<Vec2> {
    let cap = (r.w.min(r.h) / 2.0).max(0.0);
    let rad = radii.map(|v| v.clamp(0.0, cap));
    // (centre, first angle) of each corner's arc, in screen coordinates (y down).
    let arcs = [
        (vec2(r.x + rad[0], r.y + rad[0]), 180.0_f32),
        (vec2(r.right() - rad[1], r.y + rad[1]), 270.0),
        (vec2(r.right() - rad[2], r.bottom() - rad[2]), 0.0),
        (vec2(r.x + rad[3], r.bottom() - rad[3]), 90.0),
    ];
    let mut pts = Vec::with_capacity(4 * (ARC_SEGS + 1));
    for (i, (c, a0)) in arcs.into_iter().enumerate() {
        for k in 0..=ARC_SEGS {
            let a = (a0 + 90.0 * k as f32 / ARC_SEGS as f32).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * rad[i]);
        }
    }
    pts
}

fn vertex(p: Vec2, c: Color) -> Vertex {
    Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, c)
}

/// A filled rectangle with rounded corners, one radius per corner. One mesh, so a see-through colour is not
/// blended twice where shapes would overlap.
pub fn rounded_rect_corners(r: Rect, radii: [f32; 4], color: Color) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let pts = rounded_points(r, radii);
    let n = pts.len() as u16;
    let mut vertices = vec![vertex(r.center(), color)];
    vertices.extend(pts.into_iter().map(|p| vertex(p, color)));
    let indices = (0..n).flat_map(|i| [0, 1 + i, 1 + (i + 1) % n]).collect();
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

/// A filled rectangle, the same radius `radius` (in pixels) on every corner.
pub fn rounded_rect(r: Rect, radius: f32, color: Color) {
    rounded_rect_corners(r, [radius; 4], color);
}

/// The outline of a rounded rectangle, `width` thick, drawn inside `r`.
pub fn rounded_outline(r: Rect, radius: f32, width: f32, color: Color) {
    if r.w <= 2.0 * width || r.h <= 2.0 * width {
        return;
    }
    let inner = Rect::new(r.x + width, r.y + width, r.w - 2.0 * width, r.h - 2.0 * width);
    let (outer, inside) = (rounded_points(r, [radius; 4]), rounded_points(inner, [(radius - width).max(0.0); 4]));
    let n = outer.len();
    let vertices: Vec<Vertex> = outer.iter().chain(&inside).map(|&p| vertex(p, color)).collect();
    let indices = (0..n).flat_map(|i| {
        let j = (i + 1) % n;
        let (a, b, c, d) = (i as u16, j as u16, (n + i) as u16, (n + j) as u16);
        [a, b, c, b, d, c]
    });
    draw_mesh(&Mesh { vertices, indices: indices.collect(), texture: None });
}

/// What a rounded rectangle cuts off at the corners whose radius is not 0, filled with `color`: draw it over
/// whatever spilled past the rounded corners.
pub fn corner_fillets(r: Rect, radii: [f32; 4], color: Color) {
    let pts = rounded_points(r, radii);
    let squares = [vec2(r.x, r.y), vec2(r.right(), r.y), vec2(r.right(), r.bottom()), vec2(r.x, r.bottom())];
    for (i, sq) in squares.into_iter().enumerate() {
        if radii[i] <= 0.0 {
            continue;
        }
        let arc = &pts[i * (ARC_SEGS + 1)..(i + 1) * (ARC_SEGS + 1)];
        let mut vertices = vec![vertex(sq, color)];
        vertices.extend(arc.iter().map(|&p| vertex(p, color)));
        let indices = (0..ARC_SEGS as u16).flat_map(|k| [0, 1 + k, 2 + k]).collect();
        draw_mesh(&Mesh { vertices, indices, texture: None });
    }
}

/// A card: filled, with a hairline edge in `EDGE`.
pub fn card(r: Rect, radius: f32, fill: Color) {
    rounded_rect(r, radius, EDGE);
    rounded_rect(Rect::new(r.x + 1.0, r.y + 1.0, (r.w - 2.0).max(0.0), (r.h - 2.0).max(0.0)), (radius - 1.0).max(0.0), fill);
}

/// Lays a colour filter over a button; a hovered one is stronger.
pub fn tint(r: Rect, radius: f32, c: Color, hover: bool) {
    rounded_rect(r, radius, Color { a: if hover { c.a * 1.5 } else { c.a }, ..c });
}
pub const DIM: Color = Color::new(0.02, 0.07, 0.05, 0.72);
/// The ivory of a note button, held under the pointer, and its key letter (4.5:1 on the ivory).
const KEY: Color = PAPER;
const KEY_HOVER: Color = rgb(0xe6, 0xdf, 0xc8);
const KEY_HINT: Color = rgb(0x6b, 0x62, 0x52);

/// The radius of a button or cell of rectangle `r`, in pixels: a third of its height.
pub fn radius_of(r: Rect) -> f32 {
    r.h * 0.32
}
const ACCENT_DOWN: Color = Color::new(ACCENT.r * 0.8, ACCENT.g * 0.8, ACCENT.b * 0.8, 1.0);
const BUTTON_HOVER: Color = Color::new((BUTTON.r + BUTTON_DOWN.r) / 2.0, (BUTTON.g + BUTTON_DOWN.g) / 2.0, (BUTTON.b + BUTTON_DOWN.b) / 2.0, 1.0);

pub const MIN_TEXT_PX: f32 = 12.0;
/// On a touch screen: the smallest text in dp, the smallest unit in dp (a unit is about a dp at 1.0) and the
/// smallest thing a finger must hit.
pub const MIN_TEXT_DP: f32 = 14.0;
pub const MIN_DP_PER_UNIT: f32 = 1.0;
pub const MIN_TOUCH_DP: f32 = 48.0;

/// The smallest text in pixels.
fn min_text() -> f32 {
    if platform::touch() { MIN_TEXT_DP * platform::density() } else { MIN_TEXT_PX }
}

/// The smallest unit in pixels: none on desktop. On a touch screen a screen that does not fit at this unit
/// scrolls instead of shrinking.
pub fn unit_floor() -> f32 {
    if platform::touch() { MIN_DP_PER_UNIT * platform::density() } else { 0.0 }
}

/// The smallest hit area in pixels: none on desktop.
pub fn touch_min() -> f32 {
    if platform::touch() { MIN_TOUCH_DP * platform::density() } else { 0.0 }
}

pub struct Fonts {
    pub regular: Font,
    pub bold: Font,
    pub music: Font,
}

/// Narrowest window, in units, a game screen lays out in (the end-of-game panel is 480 wide, plus margins).
pub const PLAY_MIN_W: f32 = 528.0;
/// Same for the Stats screen: its history rows need about this much.
pub const STATS_MIN_W: f32 = 980.0;

/// Interface scale: 1.0 is the size of the mock-ups (1280x720). It follows the height; the width only caps it,
/// at `min_w` units, once the window is too narrow for the layout to fit by any other means. Screens change
/// their arrangement with the width before they shrink (see `start::flow`, `game_layout`, `page_layout`).
pub fn unit(w: f32, h: f32, min_w: f32) -> f32 {
    unit_at(w, h, min_w, unit_floor())
}

fn unit_at(w: f32, h: f32, min_w: f32, floor: f32) -> f32 {
    (h / 720.0).min(w / min_w).max(floor)
}

/// Mouse snapshot handed to widgets; `Mouse::NONE` makes a widget inert (it sits under a popup).
#[derive(Clone, Copy)]
pub struct Mouse {
    pub pos: Vec2,
    pub down: bool,
    pub released: bool,
    /// Where the left button was last pressed.
    pub press: Vec2,
    /// The left button went down during this frame.
    pub pressed: bool,
}

thread_local! {
    pub static PRESS: Cell<Vec2> = const { Cell::new(Vec2::ZERO) };
    /// How far the screen is scrolled (px), and whether a scroll gesture owns the finger: `Mouse::now` shifts its
    /// positions by the first and is inert for the second.
    static VIEW: Cell<(f32, bool)> = const { Cell::new((0.0, false)) };
}

pub fn set_view(shift: f32, frozen: bool) {
    VIEW.set((shift, frozen));
}

impl Mouse {
    pub const NONE: Mouse = Mouse { pos: Vec2::new(-1.0e9, -1.0e9), down: false, released: false, press: Vec2::new(-1.0e9, -1.0e9), pressed: false };

    /// The mouse as the window reports it, whatever the screen is scrolled by.
    pub fn raw() -> Mouse {
        let (down, released) = (is_mouse_button_down(MouseButton::Left), is_mouse_button_released(MouseButton::Left));
        Mouse {
            pos: touch_pos(platform::touch(), down, released, mouse_position().into()),
            down,
            released,
            press: PRESS.get(),
            pressed: is_mouse_button_pressed(MouseButton::Left),
        }
    }

    /// The mouse in the coordinates of what is drawn: shifted by the scroll, or inert while a scroll gesture owns it.
    pub fn now() -> Mouse {
        let (shift, frozen) = VIEW.get();
        let m = Mouse::raw();
        if frozen { Mouse::NONE } else { Mouse { pos: m.pos + vec2(0.0, shift), press: m.press + vec2(0.0, shift), ..m } }
    }

    /// Android buttons fire when the finger is lifted over them, if it went down on them too.
    pub fn clicked(&self, r: Rect) -> bool {
        self.released && r.contains(self.pos) && r.contains(self.press)
    }
}

/// How fast a flick loses speed (per second), the slowest flick (px/s) that still coasts and the fastest.
pub const COAST_FRICTION: f32 = 4.0;
pub const COAST_MIN: f32 = 40.0;
pub const COAST_MAX: f32 = 5000.0;

/// Drag-to-scroll for a screen taller than the window. A finger that moves more than `slop` pixels after going
/// down scrolls it; widgets see no mouse during that gesture, its release included, so it never clicks. A lifted
/// finger leaves the content coasting; a finger that catches it stops it and does not click.
#[derive(Default)]
pub struct Scroll {
    pub offset: f32,
    /// Pixels per second, after a drag.
    vel: f32,
    /// Where the finger went down (y) and the offset then.
    grab: Option<(f32, f32)>,
    dragging: bool,
}

impl Scroll {
    /// True while a drag gesture is under way.
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// `m` is the raw mouse; `max` how far the content can go; `dt` the frame's seconds. True while this frame
    /// belongs to a scroll gesture.
    pub fn update(&mut self, m: Mouse, max: f32, slop: f32, dt: f32) -> bool {
        let max = max.max(0.0);
        self.offset = self.offset.clamp(0.0, max);
        if self.grab.is_none() && !m.pressed {
            if self.vel.abs() >= COAST_MIN {
                self.offset = (self.offset + self.vel * dt).clamp(0.0, max);
                self.vel *= (-COAST_FRICTION * dt).exp();
                if self.offset <= 0.0 || self.offset >= max {
                    self.vel = 0.0;
                }
            } else {
                self.vel = 0.0;
            }
        }
        if m.pressed {
            self.grab = Some((m.pos.y, self.offset));
            // A finger that stops a coasting list is already a scroll gesture: its release must not click.
            self.dragging = self.vel != 0.0;
            self.vel = 0.0;
        }
        let Some((y0, o0)) = self.grab else { return false };
        if m.down && max > 0.0 && (m.pos.y - y0).abs() > slop {
            self.dragging = true;
        }
        if self.dragging {
            let o = (o0 + y0 - m.pos.y).clamp(0.0, max);
            // Smoothed, so a pause before the lift does not keep the speed of the swipe that came first.
            self.vel = (0.5 * self.vel + 0.5 * (o - self.offset) / dt.max(1e-3)).clamp(-COAST_MAX, COAST_MAX);
            self.offset = o;
        }
        let owned = self.dragging;
        if !m.down {
            (self.grab, self.dragging) = (None, false);
        }
        owned
    }
}

/// How long a finger rests on something before it counts as a long press.
pub const LONG_PRESS_MS: f64 = 500.0;

/// A finger held in place: fires once after `LONG_PRESS_MS`, unless it moved more than `slop` pixels or lifted.
#[derive(Default)]
pub struct LongPress {
    began: Option<(f64, Vec2)>,
    spent: bool,
}

impl LongPress {
    /// Call every frame with whether a finger is down.
    pub fn held(&mut self, down: bool, pos: Vec2, now_ms: f64, slop: f32) -> bool {
        if !down {
            *self = LongPress::default();
            return false;
        }
        let (t0, p0) = *self.began.get_or_insert((now_ms, pos));
        if pos.distance(p0) > slop {
            self.spent = true;
        }
        let fire = !self.spent && now_ms - t0 >= LONG_PRESS_MS;
        self.spent |= fire;
        fire
    }
}

/// How far above the finger a dragged range handle is held, so that the finger does not hide it.
pub fn handle_lift() -> f32 {
    if platform::touch() { 32.0 * platform::density() } else { 0.0 }
}

/// On a touch screen there is no pointer between touches: the position only counts while a finger is down and on
/// the frame it lifts, so the last widget touched does not stay highlighted.
fn touch_pos(touch: bool, down: bool, released: bool, pos: Vec2) -> Vec2 {
    if touch && !down && !released { Mouse::NONE.pos } else { pos }
}

/// Where fingers went down. The simulated mouse follows one finger only, so a second finger would be lost: on a
/// touch screen this reads the raw touch events; on desktop it is the mouse's press.
pub struct Pointers {
    subscriber: Option<usize>,
    downs: Vec<(u64, Vec2)>,
    /// The app was paused (minimised, screen off) since the last `minimized()`, even if it was restored already.
    minimized: bool,
}

impl Pointers {
    /// Once the window exists.
    pub fn new() -> Pointers {
        Pointers { subscriber: platform::touch().then(register_input_subscriber), downs: Vec::new(), minimized: false }
    }

    /// A finger that goes down is kept even if it lifts within the frame; one the system cancelled is not.
    fn event(&mut self, phase: TouchPhase, id: u64, pos: Vec2) {
        match phase {
            TouchPhase::Started => self.downs.push((id, pos)),
            TouchPhase::Cancelled => self.downs.retain(|d| d.0 != id),
            TouchPhase::Moved | TouchPhase::Ended => {}
        }
    }

    /// Whether the app was paused since the last call. Call once a frame, after `downs`. Touch screens only.
    pub fn minimized(&mut self) -> bool {
        std::mem::take(&mut self.minimized)
    }

    /// The points where a finger went down since the last call, in order. Call once a frame.
    pub fn downs(&mut self, m: Mouse) -> Vec<Vec2> {
        match self.subscriber {
            Some(s) => {
                repeat_all_miniquad_input(self, s);
                std::mem::take(&mut self.downs).into_iter().map(|d| d.1).collect()
            }
            None => m.pressed.then_some(m.pos).into_iter().collect(),
        }
    }
}

impl EventHandler for Pointers {
    fn update(&mut self) {}
    fn draw(&mut self) {}
    fn touch_event(&mut self, phase: TouchPhase, id: u64, x: f32, y: f32) {
        self.event(phase, id, vec2(x, y));
    }
    fn window_minimized_event(&mut self) {
        self.minimized = true;
    }
}

/// Glyph caches are rasterised per integer size: round up to a multiple of 8 and scale down to `fs`.
pub fn font_px(fs: f32) -> (u16, f32) {
    let fs = fs.max(min_text());
    let size = ((fs / 8.0).ceil() * 8.0).clamp(8.0, u16::MAX as f32);
    (size as u16, fs / size)
}

/// Draws `s` with its left edge at `x` and its baseline at `y`.
pub fn text_baseline(font: &Font, s: &str, x: f32, y: f32, fs: f32, color: Color) {
    let (font_size, font_scale) = font_px(fs);
    draw_text_ex(s, x, y, TextParams { font: Some(font), font_size, font_scale, color, ..Default::default() });
}

/// Draws `s` with its left edge at `x`, vertically centred on `y`.
pub fn text(font: &Font, s: &str, x: f32, y: f32, fs: f32, color: Color) {
    text_baseline(font, s, x, y + 0.36 * fs.max(min_text()), fs, color);
}

pub fn text_width(font: &Font, s: &str, fs: f32) -> f32 {
    let (size, scale) = font_px(fs);
    measure_text(s, Some(font), size, scale).width
}

/// Draws `s` with its right edge at `right`, vertically centred on `y`.
pub fn text_right(font: &Font, s: &str, right: f32, y: f32, fs: f32, color: Color) {
    text(font, s, right - text_width(font, s, fs), y, fs, color);
}

pub fn centered(font: &Font, s: &str, r: Rect, fs: f32, color: Color) {
    text(font, s, r.x + (r.w - text_width(font, s, fs)) / 2.0, r.y + r.h / 2.0, fs, color);
}

pub fn draw_button(f: &Fonts, m: Mouse, r: Rect, label: &str, fs: f32, accent: bool) -> bool {
    let hover = r.contains(m.pos);
    let color = match (accent, hover && m.down, hover) {
        (true, true, _) => ACCENT_DOWN,
        (true, _, _) => ACCENT,
        (false, true, _) => BUTTON_DOWN,
        (false, _, true) => BUTTON_HOVER,
        _ => BUTTON,
    };
    rounded_rect(r, radius_of(r), color);
    if !label.is_empty() {
        centered(&f.bold, label, r, fs, if accent { BG } else { TEXT });
    }
    m.clicked(r)
}

/// The main action of a screen or dialog.
pub fn button_accent(f: &Fonts, m: Mouse, r: Rect, label: &str, fs: f32) -> bool {
    draw_button(f, m, r, label, fs, true)
}

/// A button with its keyboard shortcut written small under the label (no keyboard on a touch screen).
pub fn button_hint(f: &Fonts, m: Mouse, r: Rect, label: &str, hint: &str, fs: f32, accent: bool) -> bool {
    if platform::touch() {
        return draw_button(f, m, r, label, fs, accent);
    }
    let clicked = draw_button(f, m, r, "", fs, accent);
    centered(&f.bold, label, Rect::new(r.x, r.y, r.w, r.h * 0.62), fs, if accent { BG } else { TEXT });
    centered(&f.regular, hint, Rect::new(r.x, r.y + r.h * 0.5, r.w, r.h * 0.38), fs * 0.62, if accent { BG } else { TEXT_DIM });
    clicked
}

pub const NOTE_KEYS: [KeyCode; 7] = [KeyCode::S, KeyCode::D, KeyCode::F, KeyCode::G, KeyCode::H, KeyCode::J, KeyCode::K];
pub const KEY_LABELS: [&str; 7] = ["S", "D", "F", "G", "H", "J", "K"];

/// Enter or the keypad's Enter.
pub fn enter_pressed() -> bool {
    is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)
}

/// A score, or a dash when there is none.
pub fn score_or_dash(v: Option<i32>) -> String {
    v.map_or("–".into(), |v| v.to_string())
}

/// Note buttons answer as soon as a finger (or the mouse) goes down on them, not on release.
pub fn pressed_in(downs: &[Vec2], r: Rect) -> bool {
    downs.iter().any(|&p| r.contains(p))
}

/// A note button, a piano key: ivory, with a rail in the colour of note `idx` (0 = Do) along the bottom, and its
/// key letter in the top-left corner (no keys on a touch screen). `lit` (a held key), or a press, fills it with
/// the note's colour.
#[allow(clippy::too_many_arguments)]
pub fn note_button(f: &Fonts, m: Mouse, downs: &[Vec2], r: Rect, idx: usize, name: &str, key: &str, lit: bool, fs: f32) -> bool {
    let hover = r.contains(m.pos);
    let rail = NOTE_COLORS[idx % 7];
    let (top, bottom) = (r.h * 0.09, r.h * 0.2);
    rounded_rect_corners(r, [top, top, bottom, bottom], rail);
    if lit || (hover && m.down) {
        centered(&f.bold, name, r, fs, INK);
    } else {
        let body = Rect::new(r.x, r.y, r.w, r.h - r.h * 0.1);
        rounded_rect_corners(body, [top, top, bottom * 0.5, bottom * 0.5], if hover { KEY_HOVER } else { KEY });
        centered(&f.bold, name, body, fs, INK);
    }
    if !platform::touch() {
        let ks = fs * 0.45;
        text(&f.regular, key, r.x + ks * 0.7, r.y + ks * 0.95, ks, if lit || (hover && m.down) { INK } else { KEY_HINT });
    }
    pressed_in(downs, r)
}

thread_local! {
    /// Animated value of each toggle widget, keyed by kind and top-left corner. A widget seen for the first time
    /// starts at its target, so a screen opens without animation.
    static GLIDE: std::cell::RefCell<std::collections::HashMap<(u8, i32, i32), f32>> = Default::default();
}

/// Moves the value of the widget `kind` at `r` towards `target` (exponentially, about 150 ms) and returns it.
fn glide(kind: u8, r: Rect, target: f32) -> f32 {
    GLIDE.with_borrow_mut(|g| {
        let v = g.entry((kind, r.x.round() as i32, r.y.round() as i32)).or_insert(target);
        *v += (target - *v) * (1.0 - (-get_frame_time() * 18.0).exp());
        if (target - *v).abs() < 0.002 {
            *v = target;
        }
        *v
    })
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

pub fn checkbox(f: &Fonts, m: Mouse, r: Rect, label: &str, value: &mut bool, fs: f32) {
    let s = fs * 1.2;
    let b = Rect::new(r.x, r.y + (r.h - s) / 2.0, s, s);
    let t = glide(0, r, if *value { 1.0 } else { 0.0 });
    rounded_rect(b, s * 0.3, BUTTON);
    rounded_outline(b, s * 0.3, 2.0, mix(TEXT_DIM, ACCENT, t));
    if t > 0.0 {
        // The tick grows from the box's centre as it fades in.
        let (cx, cy, k) = (b.x + s * 0.5, b.y + s * 0.5, 0.5 + 0.5 * t);
        let p = |x: f32, y: f32| (cx + (b.x + s * x - cx) * k, cy + (b.y + s * y - cy) * k);
        let (a, c, d) = (p(0.2, 0.5), p(0.42, 0.75), p(0.82, 0.22));
        let col = Color { a: t, ..ACCENT };
        draw_line(a.0, a.1, c.0, c.1, s * 0.15, col);
        draw_line(c.0, c.1, d.0, d.1, s * 0.15, col);
    }
    text(&f.regular, label, b.x + s * 1.5, r.y + r.h / 2.0, fs, TEXT);
    if m.clicked(r) {
        *value = !*value;
    }
}

/// Index of the step nearest to `x` on a track with `steps` evenly spaced steps (0 left, `steps - 1` right).
pub fn slider_pick(track: Rect, steps: usize, x: f32) -> usize {
    let last = steps.saturating_sub(1);
    (((x - track.x) / track.w * last as f32).round().max(0.0) as usize).min(last)
}

/// Segment of `r` split into `n` equal parts that contains `p`.
pub fn segment_at(r: Rect, n: usize, p: Vec2) -> Option<usize> {
    r.contains(p).then(|| (((p.x - r.x) / r.w * n as f32) as usize).min(n - 1))
}

/// Whether a slider whose hit area is `grab` takes the pointer this frame. A mouse drags it as soon as it is pressed.
/// On a touch screen the finger may be scrolling the screen, so it only drags once it moves sideways past the slop,
/// and a tap that lifts without moving sets it.
pub fn slider_takes(m: Mouse, grab: Rect) -> bool {
    takes(platform::touch(), platform::density(), m, grab)
}

fn takes(touch: bool, density: f32, m: Mouse, grab: Rect) -> bool {
    if !grab.contains(m.press) {
        return false;
    }
    if !touch {
        return m.down;
    }
    let d = m.pos - m.press;
    let slop = 8.0 * density;
    if m.down { d.x.abs() > slop && d.x.abs() >= d.y.abs() } else { m.released && d.length() <= slop }
}

#[cfg(test)]
mod slider_tests {
    use super::*;

    #[test]
    fn a_touch_scroll_does_not_move_a_slider() {
        let grab = Rect::new(0.0, 0.0, 400.0, 40.0);
        let at = |x: f32, y: f32, down: bool, released: bool| Mouse { pos: vec2(x, y), down, released, press: vec2(100.0, 20.0), pressed: false };
        // The press itself, a finger going straight down the screen, then the lift.
        assert!(!takes(true, 1.0, at(100.0, 20.0, true, false), grab));
        assert!(!takes(true, 1.0, at(104.0, 60.0, true, false), grab), "a vertical move is a scroll");
        assert!(!takes(true, 1.0, at(104.0, 60.0, false, true), grab), "a lift after a scroll sets nothing");
        // A sideways drag takes the pointer; a tap sets it on lift.
        assert!(takes(true, 1.0, at(150.0, 22.0, true, false), grab));
        assert!(takes(true, 1.0, at(103.0, 21.0, false, true), grab), "a tap sets it on lift");
        // A mouse drags at once, as before.
        assert!(takes(false, 1.0, at(100.0, 20.0, true, false), grab));
        assert!(!takes(false, 1.0, at(100.0, 20.0, false, false), grab));
    }
}

/// A slider's track: a pill, filled in brass up to `kx`.
fn pill_track(track: Rect, kx: f32) {
    rounded_rect(track, R_PILL, BUTTON);
    rounded_rect(Rect::new(track.x, track.y, (kx - track.x).max(track.h), track.h), R_PILL, ACCENT);
}

/// A slider's knob: a brass ring round a dark centre.
fn knob_at(x: f32, y: f32, knob: f32) {
    draw_circle(x, y, knob, ACCENT);
    draw_circle(x, y, knob * 0.62, BG);
}

/// Label and value above a thin track with a knob, end labels below. Follows the mouse while the button is
/// down and the press started on the track.
#[allow(clippy::too_many_arguments)]
pub fn slider(f: &Fonts, m: Mouse, r: Rect, label: &str, value: &str, ends: (&str, &str), steps: usize, index: &mut usize, u: f32) {
    let (fs, small, knob) = (18.0 * u, 14.0 * u, 10.0 * u);
    let cy = (r.y + fs * 1.2 + r.y + r.h - small * 1.2) / 2.0;
    let track = Rect::new(r.x + knob, cy - 3.0 * u, r.w - 2.0 * knob, 6.0 * u);
    let gh = (28.0 * u).max(touch_min());
    let grab = Rect::new(r.x, cy - gh / 2.0, r.w, gh);
    if slider_takes(m, grab) {
        *index = slider_pick(track, steps, m.pos.x);
    }
    let frac = if steps > 1 { (*index).min(steps - 1) as f32 / (steps - 1) as f32 } else { 0.0 };
    let kx = track.x + track.w * frac;
    text(&f.regular, label, r.x, r.y + fs * 0.6, fs, TEXT);
    text_right(&f.bold, value, r.right(), r.y + fs * 0.6, fs, ACCENT);
    pill_track(track, kx);
    knob_at(kx, cy, knob);
    let ey = r.y + r.h - small * 0.6;
    text(&f.regular, ends.0, r.x, ey, small, TEXT_DIM);
    text_right(&f.regular, ends.1, r.right(), ey, small, TEXT_DIM);
}

/// A one-line slider: label, track, value. `r` is also its hit area, so several can be stacked without a gap.
#[allow(clippy::too_many_arguments)]
pub fn mini_slider(f: &Fonts, m: Mouse, r: Rect, label: &str, value: &str, steps: usize, index: &mut usize, u: f32) {
    let (fs, knob) = (15.0 * u, 7.0 * u);
    let (lw, vw, cy) = (r.w * 0.42, r.w * 0.16, r.y + r.h / 2.0);
    let track = Rect::new(r.x + lw + knob, cy - 2.0 * u, (r.w - lw - vw - 2.0 * knob - 8.0 * u).max(1.0), 4.0 * u);
    if slider_takes(m, r) {
        *index = slider_pick(track, steps, m.pos.x);
    }
    let frac = if steps > 1 { (*index).min(steps - 1) as f32 / (steps - 1) as f32 } else { 0.0 };
    let kx = track.x + track.w * frac;
    text(&f.regular, label, r.x, cy, fs, TEXT);
    pill_track(track, kx);
    knob_at(kx, cy, knob);
    text_right(&f.bold, value, r.right(), cy, fs, ACCENT);
}

/// `r` split into `n` equal cells side by side, each inset by `gap / 2` on both sides.
pub fn cells(r: Rect, n: usize, gap: f32) -> impl Iterator<Item = Rect> {
    let w = r.w / n as f32;
    (0..n).map(move |i| Rect::new(r.x + i as f32 * w + gap / 2.0, r.y, w - gap, r.h))
}

/// Equal buttons side by side, the selected one in amber. Each item is (Noto Music glyph, label); an item with
/// no glyph centres its label.
pub fn segmented(f: &Fonts, m: Mouse, r: Rect, items: &[(&str, &str)], selected: &mut usize, u: f32) {
    let n = items.len();
    if m.released && let Some(i) = segment_at(r, n, m.pos) && segment_at(r, n, m.press) == Some(i) {
        *selected = i;
    }
    card(r, radius_of(r), SURFACE);
    let pad = 5.0 * u;
    let inner = Rect::new(r.x + pad, r.y + pad, (r.w - 2.0 * pad).max(0.0), (r.h - 2.0 * pad).max(0.0));
    // The amber pill slides to the selected cell; each label turns dark as the pill reaches it.
    let pos = glide(1, r, *selected as f32);
    let cells: Vec<Rect> = cells(inner, n, 4.0 * u).collect();
    for (i, s) in cells.iter().enumerate() {
        if i != *selected && s.contains(m.pos) {
            rounded_rect(*s, radius_of(*s), BUTTON_DOWN);
        }
    }
    if let Some(c) = cells.first() {
        let pill = Rect::new(c.x + pos * inner.w / n as f32, c.y, c.w, c.h);
        rounded_rect(pill, radius_of(pill), ACCENT);
    }
    for (i, (s, (glyph, label))) in cells.into_iter().zip(items).enumerate() {
        let fg = mix(TEXT, BG, (1.0 - (pos - i as f32).abs()).clamp(0.0, 1.0));
        if glyph.is_empty() {
            centered(&f.bold, label, s, 18.0 * u, fg);
            continue;
        }
        let gs = s.h * 0.38;
        text_baseline(&f.music, glyph, s.x + (s.w - text_width(&f.music, glyph, gs)) / 2.0, s.y + s.h * 0.56, gs, fg);
        centered(&f.bold, label, Rect::new(s.x, s.y + s.h * 0.66, s.w, s.h * 0.3), 16.0 * u, fg);
    }
}

/// The second line of a chart (the first is `ACCENT`), and the bars of a time histogram.
pub const SERIES_MEAN: Color = rgb(0x5b, 0xa4, 0xf0);
pub const SERIES_TIME: Color = rgb(0x4f, 0xc3, 0xa1);

/// Most rows a drop-down list shows at once; the others scroll.
pub const DROPDOWN_ROWS: usize = 8;
/// How fast the list's scroll closes in on its target (per second), and how see-through its rows are.
const LIST_GLIDE: f32 = 16.0;
const LIST_ALPHA: f32 = 0.92;

/// The frame of a drop-down list: under `button`, `button.w` wide, showing `DROPDOWN_ROWS` rows at most and fewer
/// when `bounds` has no room for them.
pub fn dropdown_view(button: Rect, n: usize, row_h: f32, bounds: Rect) -> Rect {
    let room = ((bounds.bottom() - button.bottom()) / row_h).floor().max(1.0) as usize;
    Rect::new(button.x, button.bottom(), button.w, room.min(n).clamp(1, DROPDOWN_ROWS) as f32 * row_h)
}

/// Where a drop-down list is scrolled. The wheel moves a target that the offset glides to; on a touch screen a
/// drag follows the finger and a flick coasts.
#[derive(Default)]
pub struct ListScroll {
    offset: f32,
    target: f32,
    drag: Scroll,
    placed: bool,
}

impl ListScroll {
    /// Moves by one frame. `view` is the list's frame, `row_h` its rows' height, `selected` the row to bring into
    /// view when the list has just opened. Returns the touch drag's ownership of the mouse.
    fn update(&mut self, view: Rect, n: usize, row_h: f32, selected: usize, wheel: f32, dt: f32) -> bool {
        let max = (n as f32 * row_h - view.h).max(0.0);
        if !self.placed {
            self.placed = true;
            self.offset = ((selected as f32 + 0.5) * row_h - view.h / 2.0).clamp(0.0, max);
            self.target = self.offset;
        }
        self.target = (self.target - wheel * 2.0 * row_h).clamp(0.0, max);
        if !platform::touch() {
            self.offset += (self.target - self.offset) * (1.0 - (-LIST_GLIDE * dt).exp());
            if (self.target - self.offset).abs() < 0.5 {
                self.offset = self.target;
            }
            return false;
        }
        let m = Mouse::raw();
        self.drag.offset = self.offset;
        let inside = view.contains(m.pos) || self.drag.dragging();
        let owned = self.drag.update(if inside { m } else { Mouse::NONE }, max, 8.0 * platform::density(), dt);
        self.offset = self.drag.offset;
        self.target = self.offset;
        owned
    }
}

/// A button showing the chosen item and a small down arrow; true when clicked.
pub fn dropdown_button(f: &Fonts, m: Mouse, r: Rect, label: &str, u: f32) -> bool {
    let clicked = draw_button(f, m, r, label, 18.0 * u, false);
    let (cx, cy) = (r.right() - 16.0 * u, r.y + r.h / 2.0);
    draw_triangle(vec2(cx - 5.0 * u, cy - 3.0 * u), vec2(cx + 5.0 * u, cy - 3.0 * u), vec2(cx, cy + 4.0 * u), TEXT_DIM);
    clicked
}

pub enum Choice {
    Pick(usize),
    Close,
}

/// The open list of a drop-down: a click on an item picks it; Escape or a click anywhere else (the button
/// included) closes it. Call it only when the list was open at the start of the frame, so the click that opened
/// it does not close it. `scroll` starts as `ListScroll::default()` each time the list opens.
#[allow(clippy::too_many_arguments)]
pub fn dropdown_list(f: &Fonts, m: Mouse, button: Rect, items: &[&str], selected: usize, scroll: &mut ListScroll, bounds: Rect, escape: bool, u: f32) -> Option<Choice> {
    let row_h = (36.0 * u).max(touch_min());
    let view = dropdown_view(button, items.len(), row_h, bounds);
    let wheel = if view.contains(m.pos) { mouse_wheel().1 } else { 0.0 };
    let m = if scroll.update(view, items.len(), row_h, selected, wheel, get_frame_time()) { Mouse::NONE } else { m };
    let mut result = None;
    let a = |c: Color| Color { a: LIST_ALPHA, ..c };
    for (i, label) in items.iter().enumerate() {
        // A row cut by the frame is drawn cut; its text only when more than half of it shows.
        let full = Rect::new(view.x, view.y + i as f32 * row_h - scroll.offset, view.w, row_h);
        let Some(r) = full.intersect(view).filter(|r| r.h > 0.5) else { continue };
        let on = i == selected;
        let shown = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, (r.h - 2.0).max(0.0));
        rounded_rect(shown, (6.0 * u).min(shown.h / 2.0), a(if on { ACCENT } else if r.contains(m.pos) { BUTTON_DOWN } else { BUTTON }));
        if r.h > row_h / 2.0 {
            centered(&f.bold, label, full, 16.0 * u, if on { BG } else { TEXT });
        }
        if m.clicked(r) {
            result = Some(Choice::Pick(i));
        }
    }
    if result.is_none() && (escape || (m.released && !view.contains(m.pos))) {
        result = Some(Choice::Close);
    }
    result
}

/// A square button with a triangle pointing left or right; dim and inert when not `enabled`.
pub fn arrow_button(m: Mouse, r: Rect, left: bool, enabled: bool, u: f32) -> bool {
    let hover = enabled && r.contains(m.pos);
    rounded_rect(r, radius_of(r), if hover && m.down { BUTTON_DOWN } else if hover { BUTTON_HOVER } else { BUTTON });
    let (cx, cy, k) = (r.x + r.w / 2.0, r.y + r.h / 2.0, 7.0 * u * if left { -1.0 } else { 1.0 });
    let color = if enabled { TEXT } else { Color::new(TEXT_DIM.r, TEXT_DIM.g, TEXT_DIM.b, 0.35) };
    draw_triangle(vec2(cx + k, cy), vec2(cx - k, cy - 8.0 * u), vec2(cx - k, cy + 8.0 * u), color);
    enabled && m.clicked(r)
}

/// A round, see-through arrow floating over a list's edge: `r` is its square. True when clicked.
pub fn float_arrow(m: Mouse, r: Rect, left: bool, u: f32) -> bool {
    let (c, radius) = (r.center(), r.w / 2.0);
    let hover = r.contains(m.pos);
    // Dark, so the disc shows over a block as well as over the empty screen.
    draw_circle(c.x, c.y, radius, if hover { Color { a: 0.85, ..if m.down { BUTTON_DOWN } else { BUTTON_HOVER } } } else { Color { a: 0.7, ..BG } });
    let k = 6.0 * u * if left { -1.0 } else { 1.0 };
    draw_triangle(vec2(c.x + k, c.y), vec2(c.x - k, c.y - 8.0 * u), vec2(c.x - k, c.y + 8.0 * u), Color { a: 0.85, ..TEXT });
    m.clicked(r)
}

/// `Some(true)` on OK, `Some(false)` on cancel: the Cancel button, Escape (Android's back key) or, when
/// `outside_cancels`, a click outside the dialog.
pub fn dialog_result(m: Mouse, ok: Rect, cancel: Option<Rect>, frame: Rect, escape: bool, outside_cancels: bool) -> Option<bool> {
    if m.clicked(ok) {
        Some(true)
    } else if escape || cancel.is_some_and(|c| m.clicked(c)) || (outside_cancels && m.released && !frame.contains(m.pos) && !frame.contains(m.press)) {
        Some(false)
    } else {
        None
    }
}

/// Dims the screen and draws a box of at most `bw` x `bh` centred on it, `pad` away from the window edges.
pub fn modal_box(bw: f32, bh: f32, pad: f32) -> Rect {
    let (w, h) = (screen_width(), screen_height());
    draw_rectangle(0.0, 0.0, w, h, DIM);
    let bw = bw.min(w - 2.0 * pad);
    let b = Rect::new((w - bw) / 2.0, (h - bh) / 2.0, bw, bh);
    card(b, pad, SURFACE);
    b
}

/// Modal dialog: dimmed screen, box, title, an `ok` button and an optional `cancel` one at its left. Returns the
/// area left for the content and the outcome (see `dialog_result`).
#[allow(clippy::too_many_arguments)]
pub fn dialog(f: &Fonts, m: Mouse, title: &str, content_h: f32, fs: f32, u: f32, outside_cancels: bool, ok: &str, cancel: Option<&str>) -> (Rect, Option<bool>) {
    let pad = 24.0 * u;
    let title_h = fs * 2.6;
    let btn = vec2(140.0 * u, 52.0 * u);
    let b = modal_box(520.0 * u, title_h + content_h + btn.y + 2.0 * pad, pad);
    text(&f.bold, title, b.x + pad, b.y + title_h / 2.0, fs * 1.2, TEXT);
    draw_line(b.x + 1.0, b.y + title_h, b.x + b.w - 1.0, b.y + title_h, 1.0, EDGE);
    let ok_r = Rect::new(b.x + b.w - pad - btn.x, b.y + b.h - pad - btn.y, btn.x, btn.y);
    button_accent(f, m, ok_r, ok, fs);
    let cancel_r = cancel.map(|label| {
        let r = Rect::new(ok_r.x - 12.0 * u - btn.x, ok_r.y, btn.x, btn.y);
        draw_button(f, m, r, label, fs, false);
        r
    });
    let result = dialog_result(m, ok_r, cancel_r, b, crate::platform::escape_pressed(), outside_cancels);
    (Rect::new(b.x + pad, b.y + title_h + pad / 2.0, b.w - 2.0 * pad, content_h), result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_text_reads_on_every_note_colour() {
        for (i, c) in NOTE_COLORS.iter().enumerate() {
            assert!(contrast(INK, *c) >= 4.5, "note {i}: {}", contrast(INK, *c));
        }
    }

    #[test]
    fn rounded_points_stay_in_the_rectangle_and_cap_the_radius() {
        let r = Rect::new(10.0, 20.0, 100.0, 40.0);
        for radii in [[0.0; 4], [10.0; 4], [R_PILL; 4], [4.0, 30.0, 0.0, 99.0]] {
            let pts = rounded_points(r, radii);
            assert_eq!(pts.len(), 4 * (ARC_SEGS + 1));
            assert!(pts.iter().all(|p| p.x >= r.x - 1e-3 && p.x <= r.right() + 1e-3 && p.y >= r.y - 1e-3 && p.y <= r.bottom() + 1e-3));
        }
        // A pill: the leftmost point is on the middle of the left side.
        let pill = rounded_points(r, [R_PILL; 4]);
        let left = pill.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        assert!((left - r.x).abs() < 1e-3);
        assert!(pill.iter().all(|p| p.x > r.x + 1e-3 || (p.y - r.center().y).abs() < 1e-3));
    }

    #[test]
    fn corners_are_independent() {
        let pts = rounded_points(Rect::new(0.0, 0.0, 100.0, 100.0), [0.0, 0.0, 20.0, 0.0]);
        // The top-left corner is square; the bottom-right one is cut.
        assert!(pts.contains(&vec2(0.0, 0.0)));
        assert!(!pts.iter().any(|p| (p.x - 100.0).abs() < 1e-3 && (p.y - 100.0).abs() < 1e-3));
    }

    #[test]
    fn font_sizes_are_quantized() {
        let mut sizes = std::collections::BTreeSet::new();
        for i in 8..=1600 {
            let fs = i as f32 * 0.125;
            let (s, k) = font_px(fs);
            assert!(s % 8 == 0 && s >= 8);
            assert!((s as f32 * k - fs.max(MIN_TEXT_PX)).abs() < 1e-3 && k <= 1.0);
            if fs >= 10.0 { sizes.insert(s); }
        }
        assert!(sizes.len() <= 25);
    }

    #[test]
    fn click_needs_press_inside() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        let m = Mouse { pos: vec2(5.0, 5.0), down: false, released: true, press: vec2(50.0, 50.0), pressed: false };
        assert!(!m.clicked(r));
        assert!(Mouse { press: vec2(1.0, 1.0), ..m }.clicked(r));
    }

    #[test]
    fn end_dialog_ignores_clicks_outside() {
        let frame = Rect::new(100.0, 100.0, 200.0, 100.0);
        let ok = Rect::new(250.0, 170.0, 40.0, 20.0);
        let outside = Mouse { pos: vec2(10.0, 10.0), down: false, released: true, press: vec2(10.0, 10.0), pressed: false };
        assert_eq!(dialog_result(outside, ok, None, frame, false, false), None);
        assert_eq!(dialog_result(outside, ok, None, frame, false, true), Some(false));
        assert_eq!(dialog_result(Mouse { pos: vec2(260.0, 180.0), press: vec2(260.0, 180.0), ..outside }, ok, None, frame, false, false), Some(true));
        assert_eq!(dialog_result(Mouse::NONE, ok, None, frame, true, false), Some(false));
        // A press inside that ends outside (a slider drag) is not a click outside.
        assert_eq!(dialog_result(Mouse { press: vec2(150.0, 120.0), ..outside }, ok, None, frame, false, true), None);
        let cancel = Rect::new(200.0, 170.0, 40.0, 20.0);
        let on_cancel = Mouse { pos: vec2(210.0, 180.0), press: vec2(210.0, 180.0), ..outside };
        assert_eq!(dialog_result(on_cancel, ok, Some(cancel), frame, false, false), Some(false));
        assert_eq!(dialog_result(on_cancel, ok, None, frame, false, false), None);
    }

    #[test]
    fn dropdown_lists_are_capped_and_stay_inside_their_bounds() {
        let bounds = Rect::new(0.0, 0.0, 800.0, 600.0);
        let button = Rect::new(24.0, 100.0, 200.0, 40.0);
        assert_eq!(dropdown_view(button, 3, 36.0, bounds).h, 3.0 * 36.0);
        let many = dropdown_view(button, 16, 36.0, bounds);
        assert_eq!((many.x, many.y, many.w, many.h), (24.0, 140.0, 200.0, DROPDOWN_ROWS as f32 * 36.0));
        // A short window: only the rows that fit, and at least one.
        let tall = Rect::new(0.0, 0.0, 800.0, 220.0);
        assert_eq!(dropdown_view(button, 16, 36.0, tall).h, 2.0 * 36.0);
        assert_eq!(dropdown_view(button, 16, 36.0, Rect::new(0.0, 0.0, 800.0, 100.0)).h, 36.0);
    }

    #[test]
    fn cells_are_inset_and_even() {
        let c: Vec<Rect> = cells(Rect::new(10.0, 0.0, 300.0, 50.0), 3, 4.0).collect();
        assert_eq!((c[0].x, c[0].w, c[2].x, c[2].right()), (12.0, 96.0, 212.0, 308.0));
    }

    #[test]
    fn note_buttons_fire_on_a_down_inside() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(pressed_in(&[vec2(5.0, 5.0)], r));
        assert!(!pressed_in(&[], r));
        assert!(!pressed_in(&[vec2(50.0, 5.0)], r));
        // Two fingers: either may be the one inside.
        assert!(pressed_in(&[vec2(50.0, 5.0), vec2(9.0, 1.0)], r));
    }

    fn pointers() -> Pointers {
        Pointers { subscriber: None, downs: Vec::new(), minimized: false }
    }

    #[test]
    fn a_pause_is_remembered_once_even_if_the_app_came_back() {
        let mut p = pointers();
        assert!(!p.minimized());
        p.window_minimized_event();
        p.window_restored_event();
        assert!(p.minimized() && !p.minimized());
    }

    #[test]
    fn every_finger_that_goes_down_is_kept_in_order() {
        let mut p = pointers();
        p.event(TouchPhase::Started, 1, vec2(1.0, 1.0));
        p.event(TouchPhase::Started, 2, vec2(2.0, 2.0));
        p.event(TouchPhase::Moved, 1, vec2(9.0, 9.0));
        assert_eq!(p.downs.iter().map(|d| d.1).collect::<Vec<_>>(), [vec2(1.0, 1.0), vec2(2.0, 2.0)]);
    }

    #[test]
    fn a_tap_shorter_than_a_frame_is_not_lost() {
        let mut p = pointers();
        p.event(TouchPhase::Started, 7, vec2(3.0, 4.0));
        p.event(TouchPhase::Ended, 7, vec2(3.0, 4.0));
        assert_eq!(p.downs, [(7, vec2(3.0, 4.0))]);
    }

    #[test]
    fn a_cancelled_finger_takes_back_its_down_and_only_its_own() {
        let mut p = pointers();
        p.event(TouchPhase::Started, 1, vec2(1.0, 1.0));
        p.event(TouchPhase::Started, 2, vec2(2.0, 2.0));
        p.event(TouchPhase::Cancelled, 1, vec2(1.0, 1.0));
        assert_eq!(p.downs, [(2, vec2(2.0, 2.0))]);
    }

    #[test]
    fn on_desktop_the_mouse_press_is_the_only_pointer() {
        let mut p = pointers();
        let m = Mouse { pos: vec2(5.0, 5.0), down: true, released: false, press: vec2(5.0, 5.0), pressed: true };
        assert_eq!(p.downs(m), [vec2(5.0, 5.0)]);
        assert!(p.downs(Mouse { pressed: false, ..m }).is_empty());
    }

    fn mouse_at(y: f32, pressed: bool, down: bool) -> Mouse {
        Mouse { pos: vec2(10.0, y), down, released: !down, press: vec2(10.0, y), pressed }
    }

    #[test]
    fn a_drag_scrolls_and_its_release_is_not_a_click() {
        let mut s = Scroll::default();
        assert!(!s.update(mouse_at(500.0, true, true), 300.0, 10.0, 0.016), "going down is not scrolling yet");
        assert!(!s.update(mouse_at(495.0, false, true), 300.0, 10.0, 0.016), "within the slop");
        assert!(s.update(mouse_at(460.0, false, true), 300.0, 10.0, 0.016));
        assert_eq!(s.offset, 40.0, "the content follows the finger");
        assert!(s.update(mouse_at(400.0, false, true), 300.0, 10.0, 0.016));
        assert_eq!(s.offset, 100.0);
        assert!(s.update(mouse_at(400.0, false, false), 300.0, 10.0, 0.016), "the release frame is still the gesture's");
        assert!(!s.update(mouse_at(400.0, false, false), 300.0, 10.0, 0.016));
        assert!(s.offset >= 100.0, "and it coasts on, never back");
    }

    #[test]
    fn scrolling_stops_at_the_ends_and_never_starts_on_a_short_page() {
        let mut s = Scroll::default();
        s.update(mouse_at(500.0, true, true), 50.0, 10.0, 0.016);
        s.update(mouse_at(100.0, false, true), 50.0, 10.0, 0.016);
        assert_eq!(s.offset, 50.0);
        s.update(mouse_at(100.0, false, false), 50.0, 10.0, 0.016);
        s.update(mouse_at(100.0, true, true), 50.0, 10.0, 0.016);
        s.update(mouse_at(900.0, false, true), 50.0, 10.0, 0.016);
        assert_eq!(s.offset, 0.0);
        let mut short = Scroll::default();
        short.update(mouse_at(500.0, true, true), 0.0, 10.0, 0.016);
        assert!(!short.update(mouse_at(100.0, false, true), 0.0, 10.0, 0.016));
    }

    #[test]
    fn a_flick_coasts_and_a_finger_catches_it_without_clicking() {
        let mut s = Scroll::default();
        let (mut y, dt) = (800.0, 0.016);
        s.update(mouse_at(y, true, true), 5000.0, 10.0, dt);
        for _ in 0..5 {
            y -= 16.0;
            s.update(mouse_at(y, false, true), 5000.0, 10.0, dt);
        }
        s.update(mouse_at(y, false, false), 5000.0, 10.0, dt);
        let lifted = s.offset;
        s.update(Mouse::NONE, 5000.0, 10.0, dt);
        assert!(s.offset > lifted, "it keeps going after the lift");
        for _ in 0..600 {
            s.update(Mouse::NONE, 5000.0, 10.0, dt);
        }
        let rest = s.offset;
        s.update(Mouse::NONE, 5000.0, 10.0, dt);
        assert_eq!(s.offset, rest, "and comes to rest");
        s.update(mouse_at(y, false, false), 5000.0, 10.0, dt);
        s.update(Mouse::NONE, 5000.0, 10.0, dt);
        // A finger that lands on a coasting list owns the gesture, release included.
        let mut c = Scroll { offset: 100.0, vel: 900.0, ..Scroll::default() };
        c.update(mouse_at(500.0, true, true), 5000.0, 10.0, dt);
        assert!(c.update(Mouse { released: true, ..mouse_at(500.0, false, false) }, 5000.0, 10.0, dt), "no click");
        assert_eq!(c.vel, 0.0, "stopped");
    }

    #[test]
    fn a_tap_is_not_a_scroll() {
        let mut s = Scroll::default();
        assert!(!s.update(Mouse { released: true, ..mouse_at(500.0, true, false) }, 300.0, 10.0, 0.016), "down and up in one frame");
        assert_eq!(s.offset, 0.0);
    }

    #[test]
    fn a_long_press_fires_once_after_the_delay() {
        let mut l = LongPress::default();
        let p = vec2(5.0, 5.0);
        assert!(!l.held(true, p, 1000.0, 8.0));
        assert!(!l.held(true, p, 1000.0 + LONG_PRESS_MS - 1.0, 8.0));
        assert!(l.held(true, p, 1000.0 + LONG_PRESS_MS, 8.0));
        assert!(!l.held(true, p, 3000.0, 8.0), "once");
        assert!(!l.held(false, p, 3001.0, 8.0));
        assert!(!l.held(true, p, 4000.0, 8.0), "a new press starts again");
        assert!(l.held(true, p, 4000.0 + LONG_PRESS_MS, 8.0));
    }

    #[test]
    fn a_long_press_is_lost_when_the_finger_moves_or_lifts() {
        let mut l = LongPress::default();
        assert!(!l.held(true, vec2(0.0, 0.0), 0.0, 8.0));
        assert!(!l.held(true, vec2(20.0, 0.0), 100.0, 8.0), "moved past the slop");
        assert!(!l.held(true, vec2(0.0, 0.0), 2000.0, 8.0), "and stays lost until the finger lifts");
        let mut l = LongPress::default();
        assert!(!l.held(true, vec2(0.0, 0.0), 0.0, 8.0));
        assert!(!l.held(false, vec2(0.0, 0.0), 300.0, 8.0));
        assert!(!l.held(true, vec2(0.0, 0.0), 600.0, 8.0), "lifted before the delay");
    }

    #[test]
    fn a_touch_screen_has_no_hover() {
        let p = vec2(40.0, 50.0);
        assert_eq!(touch_pos(true, true, false, p), p, "finger down");
        assert_eq!(touch_pos(true, false, true, p), p, "the frame it lifts");
        assert_eq!(touch_pos(true, false, false, p), Mouse::NONE.pos, "no finger");
        assert_eq!(touch_pos(false, false, false, p), p, "a mouse hovers");
    }

    /// WCAG 2 contrast ratio between two opaque colours.
    fn contrast(a: Color, b: Color) -> f32 {
        let lum = |c: Color| {
            let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
        };
        let (la, lb) = (lum(a), lum(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn contrast_meets_aa() {
        for (fg, bg, min) in [(TEXT, BG, 4.5), (TEXT_DIM, BG, 4.5), (TEXT, BUTTON, 4.5), (INK, PAPER, 4.5), (RIGHT, PAPER, 4.5),
                              (WRONG, PAPER, 4.5), (WRONG_ON_DARK, BG, 4.5), (TEXT_DIM, SURFACE, 4.5), (BG, ACCENT, 4.5), (STAFF_LINE, PAPER, 3.0), (ACCENT, BG, 3.0)] {
            assert!(contrast(fg, bg) >= min, "{fg:?} on {bg:?}: {}", contrast(fg, bg));
        }
        assert!((contrast(WHITE, BLACK) - 21.0).abs() < 0.01);
    }

    #[test]
    fn unit_follows_the_height_and_the_width_only_caps_it() {
        assert_eq!(unit(1280.0, 720.0, PLAY_MIN_W), 1.0);
        assert_eq!(unit(1920.0, 1080.0, PLAY_MIN_W), 1.5);
        // A half screen is tall, not narrow: it keeps the height's scale instead of 960/1280.
        assert_eq!(unit(960.0, 1080.0, PLAY_MIN_W), 1.5);
        assert_eq!(unit(264.0, 720.0, PLAY_MIN_W), 0.5);
        assert_eq!(unit(0.0, 0.0, PLAY_MIN_W), 0.0);
    }

    #[test]
    fn a_touch_screen_never_goes_below_a_dp_per_unit() {
        // 360, 411 and 480 dp wide phones at 2.625, 2.625 and 3.0 px per dp, in portrait and landscape.
        for (w_dp, h_dp, density) in [(360.0, 800.0, 3.0), (411.0, 914.0, 2.625), (480.0, 1040.0, 3.0), (914.0, 411.0, 2.625), (800.0, 360.0, 3.0)] {
            let (w, h) = (w_dp * density, h_dp * density);
            let floor = MIN_DP_PER_UNIT * density;
            for min_w in [PLAY_MIN_W, STATS_MIN_W] {
                let u = unit_at(w, h, min_w, floor);
                assert!(u >= floor && u / density >= MIN_DP_PER_UNIT - 1e-4, "{w_dp}x{h_dp} min_w {min_w}: {u}");
            }
        }
        // A big window is as before: the floor only matters when the unit would be smaller.
        assert_eq!(unit_at(1920.0, 1080.0, PLAY_MIN_W, 0.0), 1.5);
        assert_eq!(unit_at(1920.0, 1080.0, PLAY_MIN_W, 1.0), 1.5);
    }

    #[test]
    fn tiny_text_stays_readable() {
        let (s, k) = font_px(3.0);
        assert!(s as f32 * k >= MIN_TEXT_PX - 1e-3);
    }

    #[test]
    fn slider_pick_clamps() {
        let t = Rect::new(100.0, 0.0, 200.0, 10.0);
        assert_eq!(slider_pick(t, 7, 0.0), 0);
        assert_eq!(slider_pick(t, 7, 1000.0), 6);
        assert_eq!(slider_pick(t, 7, 200.0), 3);
    }

    #[test]
    fn segment_at_splits_evenly() {
        let r = Rect::new(0.0, 0.0, 300.0, 50.0);
        assert_eq!(segment_at(r, 3, vec2(10.0, 10.0)), Some(0));
        assert_eq!(segment_at(r, 3, vec2(299.0, 10.0)), Some(2));
        assert_eq!(segment_at(r, 3, vec2(10.0, 60.0)), None);
    }
}
