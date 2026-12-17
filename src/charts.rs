//! The Progress tab's geometry and charts, in screen pixels (`u` = `ui::unit`).

use macroquad::prelude::*;

use std::cell::Cell;

use crate::game::{SOLFEGE, note_name};
use crate::platform;
use crate::staff::{draw_grand_staff, grand_head_y, grand_width};
use crate::stats::NOTES;
use crate::ui::*;

thread_local! {
    /// Where a finger last touched: a touch screen has no hover, so a tap's tooltip stays until the next tap.
    static TAPPED: Cell<Vec2> = const { Cell::new(Vec2::new(-1.0e9, -1.0e9)) };
}

/// Forgets the last tap, when the Stats screen opens.
pub fn clear_tap() {
    TAPPED.set(Vec2::new(-1.0e9, -1.0e9));
}

/// Where the tooltips look: the pointer, or on a touch screen the last touch.
fn pointer(m: Mouse) -> Vec2 {
    // On release only: a scroll gesture's release is inert, so a drag never counts as a tap.
    if platform::touch() && m.released {
        TAPPED.set(m.pos);
    }
    if platform::touch() { TAPPED.get() } else { m.pos }
}

/// A box of `lines` near `at`, above it when it fits, always inside `r`.
fn tooltip(f: &Fonts, r: Rect, at: Vec2, lines: &[String], u: f32) {
    let (fs, line_h, pad) = (14.0 * u, 20.0 * u, 8.0 * u);
    let w = lines.iter().map(|l| text_width(&f.regular, l, fs)).fold(0.0, f32::max) + 2.0 * pad;
    let h = lines.len() as f32 * line_h + pad;
    let x = (at.x - w / 2.0).clamp(r.x, (r.right() - w).max(r.x));
    let above = at.y - h - 10.0 * u;
    let y = if above >= r.y { above } else { at.y + 10.0 * u }.min(r.bottom() - h).max(r.y);
    card(Rect::new(x, y, w, h), 8.0 * u, BUTTON_DOWN);
    for (i, l) in lines.iter().enumerate() {
        text(&f.regular, l, x + pad, y + pad / 2.0 + (i as f32 + 0.5) * line_h, fs, if i == 0 { TEXT } else { TEXT_DIM });
    }
}

/// (step, top) of a value axis: a step of 1, 2 or 5 times a power of ten, never below 1 (the units are chosen so
/// that a step under 1 means nothing), and the first multiple of it at or above `max`, in about `target` steps.
pub fn nice_ticks(max: f64, target: usize) -> (f64, f64) {
    if !max.is_finite() || max <= 0.0 {
        return (1.0, 1.0);
    }
    let raw = max / target.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].iter().map(|k| k * mag).find(|s| *s >= raw).unwrap_or(raw).max(1.0);
    (step, (max / step).ceil() * step)
}

/// Draw one x label out of every `k`, the least `k` that keeps `n` labels `label_w` wide apart over `plot_w`.
pub fn label_stride(n: usize, label_w: f32, plot_w: f32) -> usize {
    if n == 0 || plot_w <= 0.0 {
        return 1;
    }
    ((label_w * 1.25 / (plot_w / n as f32)).ceil() as usize).max(1)
}

/// The unit of the time-played axis: minutes, or hours from 3 h up.
pub fn time_unit(max_ms: f64) -> f64 {
    if max_ms < 3.0 * 3_600_000.0 { 60_000.0 } else { 3_600_000.0 }
}

pub struct ControlsLayout {
    pub menu: Rect,
    pub period: Rect,
    pub prev: Rect,
    pub range: Rect,
    pub next: Rect,
    /// The lowest edge of the controls.
    pub bottom: f32,
}

/// The preset menu, the period selector and the arrows around the date range. In one row from 960 units of
/// width; below, the period selector takes a row of its own; below 524 units the arrows do too.
pub fn controls_layout(area: Rect, u: f32) -> ControlsLayout {
    let (row, gap, arrow, range_w, menu_w) = ((40.0 * u).max(touch_min()), 16.0 * u, (44.0 * u).max(touch_min()), 200.0 * u, 220.0 * u);
    let (wide, narrow) = (area.w >= 960.0 * u, area.w < 524.0 * u);
    let nav = |x0: f32, x1: f32, y: f32| {
        let (prev, next) = (Rect::new(x0, y, arrow, row), Rect::new(x1 - arrow, y, arrow, row));
        (prev, Rect::new(prev.right(), y, (next.x - prev.right()).max(0.0), row), next)
    };
    let menu = Rect::new(area.x, area.y, if narrow { area.w } else { menu_w }, row);
    let block = 2.0 * arrow + range_w;
    let row2 = area.y + row + 8.0 * u;
    let (prev, range, next, nav_bottom) = if narrow {
        let (p, r, n) = nav(area.x, area.right(), row2);
        (p, r, n, row2 + row)
    } else {
        let (p, r, n) = nav(area.right() - block, area.right(), area.y);
        (p, r, n, area.y + row)
    };
    let (period, bottom) = if wide {
        (Rect::new(menu.right() + gap, area.y, (prev.x - gap - menu.right() - gap).min(400.0 * u).max(0.0), row), nav_bottom)
    } else {
        let y = nav_bottom + 8.0 * u;
        (Rect::new(area.x, y, area.w, row), y + row)
    };
    ControlsLayout { menu, period, prev, range, next, bottom }
}

/// The least height of a chart; a touch screen scrolls rather than squeeze them below it.
pub const CHART_MIN_H: f32 = 220.0;

/// The Notes chart is this many times as tall as the least height: its 33 rows need the room to be told apart.
pub const NOTES_WEIGHT: f32 = 2.7;

/// The height the controls and the charts need, from the top of `area`: a chart of weight `w` is at least
/// `w * CHART_MIN_H` high.
pub fn content_h(area: Rect, weights: &[f32], u: f32) -> f32 {
    let gap = 16.0 * u;
    controls_layout(area, u).bottom - area.y + gap + weights.iter().sum::<f32>() * CHART_MIN_H * u + weights.len().saturating_sub(1) as f32 * gap
}

/// Charts stacked in `area`, each as tall as its weight says relative to the others.
pub fn chart_rects(area: Rect, weights: &[f32], u: f32) -> Vec<Rect> {
    let gap = 16.0 * u;
    let unit_h = ((area.h - gap * weights.len().saturating_sub(1) as f32) / weights.iter().sum::<f32>().max(f32::EPSILON)).max(0.0);
    let mut y = area.y;
    weights.iter().map(|w| {
        let r = Rect::new(area.x, y, area.w, w * unit_h);
        y += r.h + gap;
        r
    }).collect()
}

/// Frame, title and legend of a chart; returns the plot area, `None` when `r` is too small to hold one.
fn frame(f: &Fonts, r: Rect, title: &str, legend: &[(&str, Color)], u: f32) -> Option<Rect> {
    let pad = 14.0 * u;
    let plot = Rect::new(r.x + pad + 56.0 * u, r.y + 46.0 * u, r.w - 2.0 * pad - 56.0 * u, r.h - 46.0 * u - 32.0 * u);
    if plot.w <= 20.0 * u || plot.h <= 20.0 * u {
        return None;
    }
    card(r, 20.0 * u, SURFACE);
    text(&f.bold, title, r.x + pad, r.y + 22.0 * u, 18.0 * u, TEXT);
    let mut x = r.right() - pad;
    for (label, color) in legend.iter().rev() {
        x -= text_width(&f.regular, label, 14.0 * u);
        text(&f.regular, label, x, r.y + 22.0 * u, 14.0 * u, TEXT_DIM);
        x -= 14.0 * u;
        draw_circle(x + 5.0 * u, r.y + 22.0 * u, 5.0 * u, *color);
        x -= 10.0 * u;
    }
    Some(plot)
}

/// Gridlines with their labels, then the x labels; the plot's value `top` (in `y_unit`s) is at its upper edge.
#[allow(clippy::too_many_arguments)]
fn axes(f: &Fonts, plot: Rect, step: f64, top: f64, y_label: &dyn Fn(f64) -> String, x_labels: &[String], u: f32) {
    for k in 0..=(top / step).round() as usize {
        let v = k as f64 * step;
        let y = plot.bottom() - (v / top) as f32 * plot.h;
        draw_line(plot.x, y, plot.right(), y, 1.0, if k == 0 { BUTTON_DOWN } else { BUTTON });
        text_right(&f.regular, &y_label(v), plot.x - 8.0 * u, y, 13.0 * u, TEXT_DIM);
    }
    let widest = x_labels.iter().map(|l| text_width(&f.regular, l, 13.0 * u)).fold(0.0, f32::max);
    for i in (0..x_labels.len()).step_by(label_stride(x_labels.len(), widest, plot.w)) {
        let cx = plot.x + (i as f32 + 0.5) / x_labels.len() as f32 * plot.w;
        text(&f.regular, &x_labels[i], cx - text_width(&f.regular, &x_labels[i], 13.0 * u) / 2.0, plot.bottom() + 16.0 * u, 13.0 * u, TEXT_DIM);
    }
}

/// A best line and a mean line, one point per bucket with games, each point joined to the next one with games.
/// Values are divided by `y_unit` for the axis, `y_label` writes a tick. All `None`: `empty` instead.
/// The point nearest to the pointer (within 20 `u`) shows its `x_tips` entry and value.
#[allow(clippy::too_many_arguments)]
pub fn draw_lines(f: &Fonts, m: Mouse, r: Rect, title: &str, legend: [(&str, Color); 2], series: &[Option<(f64, f64)>], x_labels: &[String], x_tips: &[String], y_unit: f64, y_label: &dyn Fn(f64) -> String, empty: &str, u: f32) {
    let Some(plot) = frame(f, r, title, &legend, u) else { return };
    let max = series.iter().flatten().map(|&(a, b)| a.max(b)).fold(0.0, f64::max);
    if series.iter().all(Option::is_none) {
        return centered(&f.regular, empty, plot, 18.0 * u, TEXT_DIM);
    }
    let (step, top) = nice_ticks(max / y_unit, 4);
    axes(f, plot, step, top, y_label, x_labels, u);
    let at = |i: usize, v: f64| vec2(plot.x + (i as f32 + 0.5) / series.len() as f32 * plot.w, plot.bottom() - (v / y_unit / top) as f32 * plot.h);
    for (pick, color) in [(1, legend[1].1), (0, legend[0].1)] {
        let value = |s: &(f64, f64)| if pick == 0 { s.0 } else { s.1 };
        for (i, s) in series.iter().enumerate() {
            let Some(s) = s else { continue };
            let p = at(i, value(s));
            if let Some((j, next)) = series.iter().enumerate().skip(i + 1).find_map(|(j, n)| n.as_ref().map(|n| (j, n))) {
                let q = at(j, value(next));
                draw_line(p.x, p.y, q.x, q.y, 2.0 * u, color);
            }
            draw_circle(p.x, p.y, 3.5 * u, color);
        }
    }
    let ptr = pointer(m);
    let near = (0..series.len()).flat_map(|i| [0, 1].map(|k| (i, k))).filter_map(|(i, k)| {
        let s = series[i]?;
        let v = if k == 0 { s.0 } else { s.1 };
        let d = at(i, v).distance(ptr);
        (d <= 20.0 * u).then_some((d, i, k, v))
    });
    if let Some((_, i, k, v)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
        let p = at(i, v);
        draw_circle_lines(p.x, p.y, 6.0 * u, 2.0, TEXT);
        tooltip(f, r, p, &[x_tips[i].clone(), format!("{}: {}", legend[k].0, y_label(v / y_unit))], u);
    }
}

/// One bar per bucket, stacked by clef (`legend`, bottom to top). All zero: `empty` instead. The column under the
/// pointer shows its `x_tips` entry, each clef played and the `total`.
#[allow(clippy::too_many_arguments)]
pub fn draw_bars(f: &Fonts, m: Mouse, r: Rect, title: &str, legend: [(&str, Color); 3], total: &str, values: &[[f64; 3]], x_labels: &[String], x_tips: &[String], y_unit: f64, y_label: &dyn Fn(f64) -> String, empty: &str, u: f32) {
    let Some(plot) = frame(f, r, title, &legend, u) else { return };
    let sum = |v: &[f64; 3]| v.iter().sum::<f64>();
    if values.iter().all(|v| sum(v) <= 0.0) {
        return centered(&f.regular, empty, plot, 18.0 * u, TEXT_DIM);
    }
    let (step, top) = nice_ticks(values.iter().map(sum).fold(0.0, f64::max) / y_unit, 4);
    axes(f, plot, step, top, y_label, x_labels, u);
    let slot = plot.w / values.len() as f32;
    let height = |v: f64| (v / y_unit / top) as f32 * plot.h;
    for (i, v) in values.iter().enumerate() {
        let mut y = plot.bottom();
        for (part, (_, color)) in v.iter().zip(&legend) {
            let h = height(*part);
            draw_rectangle(plot.x + i as f32 * slot + slot * 0.15, y - h, slot * 0.7, h, *color);
            y -= h;
        }
    }
    let ptr = pointer(m);
    let i = (((ptr.x - plot.x) / slot) as usize).min(values.len() - 1);
    if plot.contains(ptr) && sum(&values[i]) > 0.0 {
        let mut lines = vec![x_tips[i].clone()];
        lines.extend(values[i].iter().zip(&legend).filter(|(v, _)| **v > 0.0).map(|(v, (name, _))| format!("{name}: {}", y_label(v / y_unit))));
        lines.push(format!("{total}: {}", y_label(sum(&values[i]) / y_unit)));
        tooltip(f, r, vec2(plot.x + (i as f32 + 0.5) * slot, plot.bottom() - height(sum(&values[i]))), &lines, u);
    }
}

/// Green, amber, red: `t` 0 is the best, 1 the worst.
pub fn heat(t: f32) -> Color {
    const GREEN: Color = Color::new(46.0 / 255.0, 157.0 / 255.0, 91.0 / 255.0, 1.0);
    let t = t.clamp(0.0, 1.0);
    let (a, b, k) = if t < 0.5 { (GREEN, ACCENT, t * 2.0) } else { (ACCENT, WRONG, t * 2.0 - 1.0) };
    Color::new(a.r + (b.r - a.r) * k, a.g + (b.g - a.g) * k, a.b + (b.b - a.b) * k, 1.0)
}

/// Where `v` stands between the best (`min`, 0) and the worst (`max`, 1) of its measure; all alike: 0.
fn relative(v: f64, min: f64, max: f64) -> f32 {
    if max > min { ((v - min) / (max - min)) as f32 } else { 0.0 }
}

/// The tooltip's rounded figure: one decimal at most.
fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Texts of the Notes chart.
pub struct NoteTexts<'a> {
    pub title: &'a str,
    /// What the switch offers: errors, then time.
    pub metrics: [&'a str; 2],
    pub best: &'a str,
    pub worst: &'a str,
    pub empty: &'a str,
}

/// "Do4": the solfège name and the octave of note `n` (0 = A1, 16 = middle C).
pub fn pitch_name(n: u8) -> String {
    format!("{}{}", SOLFEGE[note_name(n)], (n + 5) / 7 + 1)
}

/// One horizontal bar per note, A1 to E6, each starting at its head on a full grand staff at the left of the chart.
/// `values` is (mean response time in ms, share of errors in 0..=1) per note, `None` when the note was never shown;
/// the switch in the header picks the one drawn (`metric`: 0 errors, 1 time). Each bar goes from green (the best
/// note) to red (the worst). The note under the pointer shows both figures.
#[allow(clippy::too_many_arguments)]
pub fn draw_note_bars(f: &Fonts, m: Mouse, r: Rect, t: &NoteTexts, values: &[(Option<f64>, Option<f64>); NOTES], metric: &mut usize, u: f32) {
    let Some(plot) = frame(f, r, t.title, &[], u) else { return };
    let (pad, fs, y) = (14.0 * u, 14.0 * u, r.y + 22.0 * u);
    let switch = Rect::new(r.right() - pad - 170.0 * u, r.y + 7.0 * u, 170.0 * u, 30.0 * u);
    segmented(f, m, switch, &[("", t.metrics[0]), ("", t.metrics[1])], metric, u);
    *metric = (*metric).min(1);
    // The gradient legend, left of the switch, only when it leaves the title its room.
    let title_end = r.x + pad + text_width(&f.bold, t.title, 18.0 * u) + 24.0 * u;
    let gradient = 60.0 * u;
    let scale_w = text_width(&f.regular, t.best, fs) + text_width(&f.regular, t.worst, fs) + gradient + 12.0 * u;
    let mut x = switch.x - 24.0 * u;
    if x - scale_w >= title_end {
        text_right(&f.regular, t.worst, x, y, fs, TEXT_DIM);
        x -= text_width(&f.regular, t.worst, fs) + 6.0 * u;
        for i in 0..24 {
            let k = i as f32 / 24.0;
            draw_rectangle(x - gradient + k * gradient, y - 5.0 * u, gradient / 24.0 + 0.5, 10.0 * u, heat(k));
        }
        x -= gradient + 6.0 * u;
        text_right(&f.regular, t.best, x, y, fs, TEXT_DIM);
    }
    // Errors in percent, times in tenths of a second (a tick step is never below 1).
    let vals: Vec<Option<f64>> = values.iter().map(|v| if *metric == 0 { v.1.map(|e| e * 100.0) } else { v.0.map(|ms| ms / 100.0) }).collect();
    let staff = Rect::new(r.x + pad, plot.y, grand_width(plot.h), plot.h);
    let bars = Rect::new(staff.right() + 6.0 * u, plot.y, (plot.right() - staff.right() - 6.0 * u - 24.0 * u).max(0.0), plot.h);
    if bars.w <= 20.0 * u {
        return;
    }
    draw_grand_staff(f, staff, &vals.iter().map(Option::is_some).collect::<Vec<_>>());
    if vals.iter().all(Option::is_none) {
        return centered(&f.regular, t.empty, bars, 18.0 * u, TEXT_DIM);
    }
    let (lo, hi) = (vals.iter().flatten().copied().fold(f64::INFINITY, f64::min), vals.iter().flatten().copied().fold(0.0, f64::max));
    let (step, top) = nice_ticks(hi, 4);
    let label = |v: f64| if *metric == 0 { format!("{}%", round1(v)) } else { format!("{} s", round1(v / 10.0)) };
    for k in 0..=(top / step).round() as usize {
        let v = k as f64 * step;
        let gx = bars.x + (v / top) as f32 * bars.w;
        draw_line(gx, plot.y, gx, plot.bottom(), 1.0, if k == 0 { BUTTON_DOWN } else { BUTTON });
        let l = label(v);
        text(&f.regular, &l, gx - text_width(&f.regular, &l, 13.0 * u) / 2.0, plot.bottom() + 16.0 * u, 13.0 * u, TEXT_DIM);
    }
    let row = grand_head_y(staff, 0) - grand_head_y(staff, 1);
    let bar_h = (row * 0.85).max(2.0);
    let bar = |n: usize, v: f64| Rect::new(bars.x, grand_head_y(staff, n as u8) - bar_h / 2.0, ((v / top) as f32 * bars.w).max(2.0), bar_h);
    let ptr = pointer(m);
    let hover = (plot.contains(ptr) || staff.contains(ptr))
        .then(|| vals.iter().enumerate().filter(|(_, v)| v.is_some()).map(|(n, _)| (n, (grand_head_y(staff, n as u8) - ptr.y).abs())).filter(|(_, d)| *d <= 10.0 * u).min_by(|a, b| a.1.total_cmp(&b.1)))
        .flatten();
    if let Some((n, _)) = hover {
        draw_rectangle(bars.x, grand_head_y(staff, n as u8) - row / 2.0, bars.w, row, Color { a: 0.12, ..TEXT });
    }
    for (n, v) in vals.iter().enumerate() {
        if let Some(v) = v {
            let b = bar(n, *v);
            draw_rectangle(b.x, b.y, b.w, b.h, heat(relative(*v, lo, hi)));
        }
    }
    if let Some((n, _)) = hover {
        let figure = |label: &str, v: Option<String>| format!("{label}: {}", v.unwrap_or_else(|| "\u{2013}".into()));
        let lines = [
            pitch_name(n as u8),
            figure(t.metrics[0], values[n].1.map(|e| format!("{}%", round1(e * 100.0)))),
            figure(t.metrics[1], values[n].0.map(|ms| format!("{} s", (ms / 10.0).round() / 100.0))),
        ];
        let at = bar(n, vals[n].unwrap_or(0.0));
        // Under the header line, whatever the chart's height.
        tooltip(f, Rect::new(r.x, r.y + 34.0 * u, r.w, r.h - 34.0 * u), vec2(at.right(), at.y + at.h / 2.0), &lines, u);
    }
}

/// From 960 units of width the last two charts share a row.
pub fn side_by_side(area: Rect, u: f32) -> bool {
    area.w >= 960.0 * u
}

/// The weights of the rows: the last two charts share one, as tall as the taller of them, when `pair_last`.
pub fn row_weights(weights: &[f32], pair_last: bool) -> Vec<f32> {
    let n = weights.len();
    if !pair_last || n < 2 {
        return weights.to_vec();
    }
    let mut rows = weights[..n - 2].to_vec();
    rows.push(weights[n - 2].max(weights[n - 1]));
    rows
}

/// The charts like `chart_rects`, the last two sharing a row (half a width each) when `pair_last`.
pub fn progress_rects(area: Rect, weights: &[f32], pair_last: bool, u: f32) -> Vec<Rect> {
    let n = weights.len();
    if !pair_last || n < 2 {
        return chart_rects(area, weights, u);
    }
    let mut r = chart_rects(area, &row_weights(weights, true), u);
    let last = r.pop().unwrap_or_default();
    let w = ((last.w - 16.0 * u) / 2.0).max(0.0);
    r.push(Rect::new(last.x, last.y, w, last.h));
    r.push(Rect::new(last.x + w + 16.0 * u, last.y, w, last.h));
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.right() - 0.01 && b.x < a.right() - 0.01 && a.y < b.bottom() - 0.01 && b.y < a.bottom() - 0.01
    }

    #[test]
    fn ticks_cover_the_maximum() {
        assert_eq!(nice_ticks(0.0, 4), (1.0, 1.0));
        assert_eq!(nice_ticks(f64::NAN, 4), (1.0, 1.0));
        assert_eq!(nice_ticks(0.3, 4), (1.0, 1.0));
        let (step, top) = nice_ticks(37.0, 4);
        assert!([10.0, 20.0].contains(&step) && top >= 37.0 && top % step == 0.0);
        assert_eq!(nice_ticks(100.0, 4), (50.0, 100.0));
    }

    #[test]
    fn heat_runs_green_to_red() {
        let (best, mid, worst) = (heat(0.0), heat(0.5), heat(1.0));
        assert!(best.g > best.r && worst.r > worst.g && mid.r > best.r && mid.g > worst.g);
        assert_eq!((heat(-1.0), heat(2.0)), (best, worst));
        assert_eq!((relative(5.0, 5.0, 5.0), relative(1.0, 1.0, 3.0), relative(3.0, 1.0, 3.0)), (0.0, 0.0, 1.0));
    }

    #[test]
    fn pitch_names_carry_their_octave() {
        assert_eq!((pitch_name(0).as_str(), pitch_name(16).as_str(), pitch_name(2).as_str(), pitch_name(32).as_str()), ("La1", "Do4", "Do2", "Mi6"));
        assert_eq!(pitch_name(15), "Si3");
    }

    #[test]
    fn the_last_two_charts_can_share_a_row() {
        let area = Rect::new(10.0, 200.0, 1200.0, 500.0);
        assert!(side_by_side(area, 1.0) && !side_by_side(Rect { w: 959.0, ..area }, 1.0));
        for (n, pair) in [(2, false), (2, true), (3, true), (4, true), (4, false)] {
            let mut weights = vec![1.0; n];
            weights[n - 2] = NOTES_WEIGHT;
            let r = progress_rects(area, &weights, pair, 1.0);
            assert_eq!(r.len(), n);
            for (i, a) in r.iter().enumerate() {
                assert!(a.x >= area.x - 0.01 && a.right() <= area.right() + 0.01 && a.y >= area.y && a.bottom() <= area.bottom() + 0.01);
                assert!(r[i + 1..].iter().all(|b| !overlap(*a, *b)), "{n} {pair}");
            }
        }
        let r = progress_rects(area, &[1.0, NOTES_WEIGHT, 1.0], true, 1.0);
        assert_eq!((r[1].y, r[1].h, r[1].w), (r[2].y, r[2].h, r[2].w));
        assert!(r[0].y < r[1].y && r[0].w > r[1].w);
        // The Notes chart is the taller one, whether it stands alone in its row or not.
        assert!((r[1].h / r[0].h - NOTES_WEIGHT).abs() < 1e-3);
        let stacked = progress_rects(area, &[1.0, NOTES_WEIGHT, 1.0], false, 1.0);
        assert!((stacked[1].h / stacked[0].h - NOTES_WEIGHT).abs() < 1e-3 && (stacked[2].h - stacked[0].h).abs() < 1e-3);
    }

    #[test]
    fn labels_do_not_overlap() {
        assert!(label_stride(30, 24.0, 300.0) >= 2);
        assert_eq!(label_stride(7, 24.0, 600.0), 1);
        assert_eq!(label_stride(0, 24.0, 600.0), 1);
    }

    #[test]
    fn time_units() {
        assert_eq!(time_unit(2.0 * 3_600_000.0), 60_000.0);
        assert_eq!(time_unit(5.0 * 3_600_000.0), 3_600_000.0);
    }

    #[test]
    fn controls_wrap_by_width() {
        for w in [300.0, 524.0, 600.0, 959.0, 960.0, 1232.0] {
            let area = Rect::new(24.0, 100.0, w, 600.0);
            let c = controls_layout(area, 1.0);
            let all = [c.menu, c.period, c.prev, c.range, c.next];
            for (i, a) in all.iter().enumerate() {
                assert!(a.x >= area.x - 0.01 && a.right() <= area.right() + 0.01 && a.y >= area.y && a.bottom() <= c.bottom + 0.01, "{w}: {a:?}");
                for b in &all[i + 1..] {
                    assert!(!overlap(*a, *b), "{w}: {a:?} {b:?}");
                }
            }
        }
        let one = controls_layout(Rect::new(0.0, 0.0, 1232.0, 600.0), 1.0);
        assert_eq!(one.menu.y, one.next.y);
        let two = controls_layout(Rect::new(0.0, 0.0, 700.0, 600.0), 1.0);
        assert!(two.period.y > two.menu.y);
    }

    #[test]
    fn content_height_grows_with_the_charts() {
        let area = Rect::new(0.0, 100.0, 400.0, 300.0);
        let (two, three) = (content_h(area, &[1.0; 2], 1.0), content_h(area, &[1.0; 3], 1.0));
        assert!(three - two >= CHART_MIN_H && two > 2.0 * CHART_MIN_H);
        assert!(content_h(area, &[1.0, NOTES_WEIGHT], 1.0) - two >= (NOTES_WEIGHT - 1.0) * CHART_MIN_H - 0.01);
        let c = controls_layout(area, 1.0);
        assert_eq!(content_h(area, &[], 1.0), c.bottom - area.y + 16.0);
    }

    #[test]
    fn charts_share_the_height() {
        let area = Rect::new(10.0, 200.0, 800.0, 400.0);
        for n in 0..4 {
            let r = chart_rects(area, &vec![1.0; n], 1.0);
            assert_eq!(r.len(), n);
            for (i, a) in r.iter().enumerate() {
                assert!(a.y >= area.y && a.bottom() <= area.bottom() + 0.01 && a.x == area.x && a.w == area.w);
                assert!(r[i + 1..].iter().all(|b| !overlap(*a, *b)));
            }
        }
    }
}
