//! The staff, notes and clefs, drawn by code in staff units (a staff is 100 units high, y up from its bottom).

use macroquad::prelude::*;

use crate::game::{CLEF_SPAN, Dur, Game, SOLFEGE, Settings, START_X, VisNote, note_name, placement};
use crate::page::{LINE_X0, MEASURE_W, PAD, TICKS_PER_BAR, PageGame, line_h, lines, note_pos, page_w};
use crate::ui::*;

pub const LINES: [f32; 5] = [35.0, 42.0, 49.0, 56.0, 63.0];
const CLEF_W: f32 = 40.0;
/// How much of the colour of the current note tints the column behind it.
const COLUMN_ALPHA: f32 = 0.22;

/// Radius of the rounded paper, in pixels.
fn paper_radius(ratio: f32) -> f32 {
    (6.0 * ratio).max(12.0)
}

/// The column behind the current note `n`: its colour, see-through.
fn column_color(n: u8) -> Color {
    Color { a: COLUMN_ALPHA, ..NOTE_COLORS[note_name(n)] }
}

/// The same column over the paper, opaque: what a hollow head is filled with.
fn column_on_paper(n: u8) -> Color {
    let c = NOTE_COLORS[note_name(n)];
    let mix = |p: f32, c: f32| p + (c - p) * COLUMN_ALPHA;
    Color::new(mix(PAPER.r, c.r), mix(PAPER.g, c.g), mix(PAPER.b, c.b), 1.0)
}
/// Noto Music clef glyphs: size (em) and baseline, in units. The G curl wraps the 2nd line, the F dots frame the 4th.
const CLEF_EM: f32 = 29.0;
const CLEF_X: f32 = 7.0;
const G_BASELINE: f32 = LINES[1];
const F_BASELINE: f32 = LINES[3] - 18.4;

/// Vertical centre of the head of step `k` (6 = bottom line).
pub fn head_y(k: f32) -> f32 {
    14.0 + 3.5 * k
}

pub fn stem_down(k: f32) -> bool {
    k >= 10.0
}

/// Heights of the ledger lines of step `k`.
pub fn ledgers(k: f32) -> Vec<f32> {
    let h = head_y(k);
    let mut out = Vec::new();
    if h < LINES[0] {
        out.extend((0..).map(|i| 28.0 - 7.0 * i as f32).take_while(|&p| p > h - 3.5));
    } else if h > LINES[4] {
        out.extend((0..).map(|i| 70.0 + 7.0 * i as f32).take_while(|&p| p < h + 1.5));
    }
    out
}

/// Pixel mapping of one staff zone.
struct Staff {
    x0: f32,
    bottom: f32,
    ratio: f32,
}

impl Staff {
    fn x(&self, x: f32) -> f32 {
        self.x0 + x * self.ratio
    }

    fn y(&self, y: f32) -> f32 {
        self.bottom - y * self.ratio
    }

    /// Thin line, at least one pixel thick.
    fn line(&self, (x1, y1): (f32, f32), (x2, y2): (f32, f32), t: f32, color: Color) {
        draw_line(self.x(x1), self.y(y1), self.x(x2), self.y(y2), (t * self.ratio).max(1.0), color);
    }

    fn glyph(&self, f: &Font, s: &str, x: f32, y: f32, color: Color) {
        text_baseline(f, s, self.x(x), self.y(y), CLEF_EM * self.ratio, color);
    }
}

fn staff_lines(s: &Staff, staves: usize, x1: f32, x2: f32) {
    for st in 0..staves {
        for l in LINES {
            s.line((x1, 100.0 * st as f32 + l), (x2, 100.0 * st as f32 + l), 0.9, STAFF_LINE);
        }
    }
}

/// A note to draw: the note, its step on the staff, the bottom of its staff and its colour.
type Item<'a> = (&'a VisNote, f32, f32, Color);

const STEM_LEN: f32 = 25.0;
const BEAM_T: f32 = 3.5;

/// Head, ledger lines, stem and wrong-answer name of one note; `down` is the stem's direction. A half note has a
/// hollow head, filled with the colour behind it so the staff lines do not show through.
fn draw_note(s: &Staff, f: &Fonts, n: &VisNote, k: f32, base: f32, color: Color, down: bool) {
    let hy = base + head_y(k);
    if n.flash > 0.0 {
        let c = RIGHT_HALO;
        draw_circle(s.x(n.x + 5.5), s.y(hy), 13.0 * s.ratio, Color::new(c.r, c.g, c.b, c.a * n.flash));
    }
    for p in ledgers(k) {
        s.line((n.x - 3.0, base + p), (n.x + 14.0, base + p), 0.9, INK);
    }
    let (cx, cy, rx, ry) = (s.x(n.x + 5.5), s.y(hy), 5.5 * s.ratio, 4.0 * s.ratio);
    if n.dur == Dur::Half {
        draw_ellipse(cx, cy, rx, ry, -20.0, if n.current { column_on_paper(n.n) } else { PAPER });
        draw_ellipse_lines(cx, cy, rx, ry, -20.0, (1.6 * s.ratio).max(1.5), color);
    } else {
        draw_ellipse(cx, cy, rx, ry, -20.0, color);
    }
    let (sx, tip) = stem(n.x, hy, down);
    s.line((sx, hy), (sx, tip), 1.0, color);
    if n.bad {
        let name = SOLFEGE[note_name(n.n)];
        let fs = 8.0 * s.ratio;
        let cx = s.x(n.x + 5.5) - text_width(&f.bold, name, fs) / 2.0;
        text(&f.bold, name, cx, s.y(hy + if down { 13.0 } else { -13.0 }), fs, WRONG);
    }
}

/// x of the stem of a note at `x` whose head is at height `hy`, and the height of its tip.
fn stem(x: f32, hy: f32, down: bool) -> (f32, f32) {
    if down { (x + 0.5, hy - STEM_LEN) } else { (x + 10.5, hy + STEM_LEN) }
}

/// Draws the notes left to right. Two eighth notes on one staff share a stem direction and a beam; one alone has a
/// flag.
fn draw_notes(s: &Staff, f: &Fonts, items: &[Item]) {
    let mut i = 0;
    while i < items.len() {
        let (n, k, base, color) = items[i];
        let pair = items.get(i + 1).filter(|&&(m, _, b, _)| n.dur == (Dur::Eighth { first: true }) && m.dur == (Dur::Eighth { first: false }) && b == base);
        let down = pair.map_or(stem_down(k), |&(_, k2, _, _)| stem_down((k + k2) / 2.0));
        draw_note(s, f, n, k, base, color, down);
        match pair {
            Some(&(n2, k2, _, color2)) => {
                draw_note(s, f, n2, k2, base, color2, down);
                let ((x1, t1), (x2, t2)) = (stem(n.x, base + head_y(k), down), stem(n2.x, base + head_y(k2), down));
                let mid = ((x1 + x2) / 2.0, (t1 + t2) / 2.0);
                s.line((x1, t1), mid, BEAM_T, color);
                s.line(mid, (x2, t2), BEAM_T, color2);
                i += 2;
            }
            None => {
                if matches!(n.dur, Dur::Eighth { .. }) {
                    let (x, tip) = stem(n.x, base + head_y(k), down);
                    s.line((x, tip), (x + 7.0, tip + if down { 10.0 } else { -10.0 }), 2.0, color);
                }
                i += 1;
            }
        }
    }
}

/// The staff zone: paper, staff lines, notes, the clef that hides them on the left, then the start bar.
/// `band` is the paper; the staff (100 units, or 200 for G+F) is centred in it.
pub fn draw_zone(f: &Fonts, g: &Game, notes: &[VisNote], band: Rect, ratio: f32) {
    let both = g.settings.clef == 2;
    let staves = if both { 2 } else { 1 };
    let s = zone_staff(band, staves, ratio);
    let rad = paper_radius(ratio);
    rounded_rect(band, rad, PAPER);
    staff_lines(&s, staves, 0.0, band.w / ratio);
    for st in 0..staves {
        let b = 100.0 * st as f32;
        s.line((START_X, b + LINES[0]), (START_X, b + LINES[4]), 1.2, BAR);
    }
    let items: Vec<Item> = notes
        .iter()
        .map(|n| {
            let (k, staff) = placement(g.settings.clef, n.n);
            (n, k, 100.0 * staff as f32, if n.bad { WRONG } else { INK })
        })
        .collect();
    for &(n, _, base, _) in items.iter().filter(|it| it.0.current) {
        draw_rectangle(s.x(n.x - 3.0), s.y(base + 100.0), 17.0 * ratio, 100.0 * ratio, column_color(n.n));
    }
    draw_notes(&s, f, &items);
    // Notes scroll in from beyond the right edge and pass under the clef.
    draw_rectangle(band.right(), band.y, screen_width() - band.right(), band.h, BG);
    corner_fillets(band, [0.0, rad, rad, 0.0], BG);
    rounded_rect_corners(Rect::new(band.x, band.y, CLEF_W * ratio, band.h), [rad, 0.0, 0.0, rad], PAPER);
    staff_lines(&s, staves, 0.0, CLEF_W);
    draw_clef(&s, f, g.settings.clef, 0.0);
}

/// A page game: paper, each line's staves, clef and barlines, then the notes in ink, green when answered right,
/// red when wrong; the cursor note is highlighted. `page` is the page itself, `page_w(m)` x `page_h(clef, m)` units,
/// with `m` measures per line.
pub fn draw_page(f: &Fonts, g: &PageGame, page: Rect, ratio: f32, m: usize) {
    let (clef, pad) = (g.settings.clef, PAD * ratio);
    let (staves, lh) = (staves_of(clef), line_h(clef));
    rounded_rect(Rect::new(page.x - pad, page.y - pad, page.w + 2.0 * pad, page.h + 2.0 * pad), paper_radius(ratio), PAPER);
    let s = Staff { x0: page.x, bottom: page.bottom(), ratio };
    let bars = g.bars();
    for line in 0..lines(bars, m) {
        let base = note_pos(clef, m, bars, (line * m) as u32 * TICKS_PER_BAR).1;
        for st in 0..staves {
            for l in LINES {
                let y = base + 100.0 * st as f32 + l;
                s.line((0.0, y), (page_w(m), y), 0.9, STAFF_LINE);
            }
        }
        draw_clef(&s, f, clef, base);
        let (bottom, top) = (base + LINES[0], base + 100.0 * (staves - 1) as f32 + LINES[4]);
        // The last line may be short: barlines only up to the page's last bar.
        for k in 1..=m.min(bars - line * m) {
            let x = LINE_X0 + k as f32 * MEASURE_W;
            s.line((x, bottom), (x, top), 1.0, INK);
        }
    }
    if let Some(n) = g.current_note() {
        let (x, base) = note_pos(clef, m, bars, g.start(g.cursor));
        draw_rectangle(s.x(x - 3.0), s.y(base + lh), 17.0 * ratio, lh * ratio, column_color(n));
    }
    let owned: Vec<(VisNote, f32, f32, Color)> = (0..g.total())
        .filter_map(|i| {
            let ((n, bad), dur) = (g.note(i)?, g.notes.dur(i as i32)?);
            let ((x, base), (k, staff)) = (note_pos(clef, m, bars, g.start(i)), placement(clef, n));
            let color = if i >= g.cursor { INK } else if bad { WRONG } else { RIGHT };
            Some((VisNote { x, n, dur, bad, current: i == g.cursor, flash: 0.0 }, k, base + 100.0 * staff as f32, color))
        })
        .collect();
    let items: Vec<Item> = owned.iter().map(|(n, k, base, color)| (n, *k, *base, *color)).collect();
    draw_notes(&s, f, &items);
}

/// Height, in staff units, of the grand staff of `draw_grand_staff`: the staves closed up as on paper, so that
/// every note from A1 to E6 is `3.5` above the one before it, and room for the ledger lines either side.
const GRAND_H: f32 = 140.0;
/// Where the upper staff starts when the staves are closed up: its bottom line is four steps above the lower
/// staff's top line, with middle C between them.
const GRAND_UPPER: f32 = 42.0;
const GRAND_W: f32 = 42.0;

/// The width of `draw_grand_staff`'s staff when it is `h` pixels high.
pub fn grand_width(h: f32) -> f32 {
    GRAND_W * h / GRAND_H
}

/// The pixel height of the head of note `n` on the grand staff drawn in `r`.
pub fn grand_head_y(r: Rect, n: u8) -> f32 {
    r.bottom() - head_y(f32::from(n)) * r.h / GRAND_H
}

/// A full grand staff, from A1 to E6, in `r` (`grand_width(r.h)` wide is natural), and a head on every note of
/// `shown`, in the note's colour. Rows of the same notes can then be lined up with `grand_head_y`.
pub fn draw_grand_staff(f: &Fonts, r: Rect, shown: &[bool]) {
    let ratio = r.h / GRAND_H;
    let s = Staff { x0: r.x, bottom: r.bottom(), ratio };
    let rad = paper_radius(ratio);
    rounded_rect_corners(r, [rad, 0.0, 0.0, rad], PAPER);
    for base in [0.0, GRAND_UPPER] {
        for l in LINES {
            s.line((0.0, base + l), (r.w / ratio, base + l), 0.9, STAFF_LINE);
        }
    }
    s.glyph(&f.music, "\u{1D11E}", CLEF_X, GRAND_UPPER + G_BASELINE, INK);
    s.glyph(&f.music, "\u{1D122}", CLEF_X, F_BASELINE, INK);
    let x = 34.0;
    for n in (0..=CLEF_SPAN[2].1).filter(|&n| shown.get(usize::from(n)).copied().unwrap_or(false)) {
        // From middle C up a note is read on the upper staff.
        let (staff, k) = if n >= 16 { (GRAND_UPPER, f32::from(n) - 12.0) } else { (0.0, f32::from(n)) };
        for p in ledgers(k) {
            s.line((x - 6.0, staff + p), (x + 6.0, staff + p), 0.9, INK);
        }
        let (cx, cy) = (s.x(x), s.y(head_y(f32::from(n))));
        draw_ellipse(cx, cy, 3.8 * ratio, 2.8 * ratio, -20.0, NOTE_COLORS[note_name(n)]);
        draw_ellipse_lines(cx, cy, 3.8 * ratio, 2.8 * ratio, -20.0, 1.0, INK);
    }
}

/// The clef glyphs of one line whose bottom staff starts at `base`.
fn draw_clef(s: &Staff, f: &Fonts, clef: usize, base: f32) {
    let (gc, fc) = ("\u{1D11E}", "\u{1D122}");
    match clef {
        0 => s.glyph(&f.music, gc, CLEF_X, base + G_BASELINE, INK),
        1 => s.glyph(&f.music, fc, CLEF_X, base + F_BASELINE, INK),
        _ => {
            s.glyph(&f.music, gc, CLEF_X, base + 100.0 + G_BASELINE, INK);
            s.glyph(&f.music, fc, CLEF_X, base + F_BASELINE, INK);
        }
    }
}

/// Natural note nearest to height `y`, in staff units from the bottom of the band, within the clef's span.
pub fn note_at(clef: usize, y: f32) -> u8 {
    let clef = clef.min(2);
    let n = match clef {
        2 if y >= 100.0 => (((y - 114.0) / 3.5).round() as i32 + 12).max(16),
        2 => (((y - 14.0) / 3.5).round() as i32).min(15),
        0 => ((y - 14.0) / 3.5).round() as i32 + 12,
        _ => ((y - 14.0) / 3.5).round() as i32,
    };
    let (low, high) = CLEF_SPAN[clef];
    n.clamp(low.into(), high.into()) as u8
}

/// The staves are centred in the band, as in `draw_zone`.
fn zone_staff(band: Rect, staves: usize, ratio: f32) -> Staff {
    Staff { x0: band.x, bottom: band.y + (band.h + 100.0 * staves as f32 * ratio) / 2.0, ratio }
}

fn staves_of(clef: usize) -> usize {
    if clef == 2 { 2 } else { 1 }
}

/// The note of the ambitus at pixel height `y`.
pub fn note_at_px(band: Rect, clef: usize, ratio: f32, y: f32) -> u8 {
    note_at(clef, (zone_staff(band, staves_of(clef), ratio).bottom - y) / ratio)
}

/// Notes are spread evenly between the clef and the right edge, so the whole range always fills the band.
fn ambitus_x(band: Rect, ratio: f32, i: usize, count: usize) -> f32 {
    let (a, b) = (band.x + 70.0 * ratio, band.right() - 30.0 * ratio);
    a + (b - a) * i as f32 / count.saturating_sub(1).max(1) as f32
}

fn head_px(s: &Staff, clef: usize, n: u8) -> f32 {
    let (k, staff) = placement(clef, n);
    s.y(100.0 * staff as f32 + head_y(k))
}

/// Centre of the head of the lowest or the highest note of the ambitus.
pub fn ambitus_head(band: Rect, s: &Settings, ratio: f32, high: bool) -> Vec2 {
    let st = zone_staff(band, staves_of(s.clef), ratio);
    let count = usize::from(s.high.saturating_sub(s.low)) + 1;
    let (n, i) = if high { (s.high, count - 1) } else { (s.low, 0) };
    vec2(ambitus_x(band, ratio, i, count), head_px(&st, s.clef, n))
}

/// Every note from `low` to `high` as a rising scale on the clef's staff, each in its own colour; the two ends are
/// bigger and have a brass handle on the band's side.
pub fn draw_ambitus(f: &Fonts, band: Rect, s: &Settings, ratio: f32) {
    let staves = staves_of(s.clef);
    let st = zone_staff(band, staves, ratio);
    rounded_rect(band, paper_radius(ratio), PAPER);
    staff_lines(&st, staves, 0.0, band.w / ratio);
    draw_clef(&st, f, s.clef, 0.0);
    let count = usize::from(s.high.saturating_sub(s.low)) + 1;
    let (first, last) = (ambitus_x(band, ratio, 0, count), ambitus_x(band, ratio, count - 1, count));
    let (top, bottom) = (head_px(&st, s.clef, s.high), head_px(&st, s.clef, s.low));
    let pad = 12.0 * ratio;
    let range = Rect::new(first - pad, top - pad, last - first + 2.0 * pad, bottom - top + 2.0 * pad);
    rounded_rect(range, pad, CURRENT);
    let w = (3.0 * ratio).max(4.0);
    rounded_rect(Rect::new(range.x, range.y, w, range.h), w / 2.0, ACCENT);
    rounded_rect(Rect::new(range.right() - w, range.y, w, range.h), w / 2.0, ACCENT);
    for (i, n) in (s.low..=s.high).enumerate() {
        let (x, y) = (ambitus_x(band, ratio, i, count), head_px(&st, s.clef, n));
        let (k, staff) = placement(s.clef, n);
        for p in ledgers(k) {
            let ly = st.y(100.0 * staff as f32 + p);
            draw_line(x - 9.0 * ratio, ly, x + 9.0 * ratio, ly, (0.9 * ratio).max(1.0), INK);
        }
        let color = NOTE_COLORS[note_name(n)];
        let end = n == s.low || n == s.high;
        let (rx, ry, edge) = if end { (7.5, 5.6, 2.5) } else { (6.5, 4.8, 1.6) };
        draw_ellipse(x, y, rx * ratio, ry * ratio, -20.0, color);
        draw_ellipse_lines(x, y, rx * ratio, ry * ratio, -20.0, (edge * ratio).max(1.5), INK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledgers_follow_original_rule() {
        assert_eq!(ledgers(4.0), vec![28.0]);
        assert_eq!(ledgers(2.0), vec![28.0, 21.0]);
        assert!(ledgers(5.0).is_empty() && ledgers(6.0).is_empty() && ledgers(15.0).is_empty());
        assert_eq!(ledgers(16.0), vec![70.0]);
        assert_eq!(ledgers(20.0), vec![70.0, 77.0, 84.0]);
    }

    #[test]
    fn stems_flip_at_middle_line() {
        assert_eq!(head_y(10.0), 49.0);
        assert!(!stem_down(9.0) && stem_down(10.0));
    }

    #[test]
    fn grand_staff_rows_are_even() {
        let r = Rect::new(0.0, 10.0, 80.0, 280.0);
        // Middle C sits between the two staves; every pitch is 3.5 units above the one below.
        let gap = grand_head_y(r, 0) - grand_head_y(r, 1);
        assert!((gap - 3.5 * r.h / GRAND_H).abs() < 1e-3);
        assert!((grand_head_y(r, 16) - grand_head_y(r, 15) + gap).abs() < 1e-3);
        assert!(grand_head_y(r, 32) > r.y && grand_head_y(r, 0) < r.bottom());
    }

    #[test]
    fn note_at_snaps_and_clamps() {
        assert_eq!(note_at(0, 35.0), 18);      // bottom line in G = E
        assert_eq!(note_at(0, 37.0), 19);
        assert_eq!(note_at(1, 35.0), 6);       // bottom line in F = G
        assert_eq!(note_at(2, 135.0), 18);     // upper staff
        assert_eq!(note_at(2, 49.0), 10);      // middle line of the lower staff
        assert_eq!(note_at(0, 0.0), 12);
        assert_eq!(note_at(0, 500.0), 32);
    }
}
