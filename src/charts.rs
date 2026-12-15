//! The Progress tab's geometry and charts, in screen pixels (`u` = `ui::unit`).

use macroquad::prelude::*;

use std::cell::Cell;

use crate::platform;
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
    draw_rectangle(x, y, w, h, BUTTON_DOWN);
    draw_rectangle_lines(x, y, w, h, 1.0, TEXT_DIM);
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

/// The height the controls and `n` charts of at least `CHART_MIN_H` need, from the top of `area`.
pub fn content_h(area: Rect, n: usize, u: f32) -> f32 {
    let gap = 16.0 * u;
    controls_layout(area, u).bottom - area.y + gap + n as f32 * CHART_MIN_H * u + n.saturating_sub(1) as f32 * gap
}

/// `n` charts of the same height, stacked in `area`.
pub fn chart_rects(area: Rect, n: usize, u: f32) -> Vec<Rect> {
    let gap = 16.0 * u;
    let h = ((area.h - gap * n.saturating_sub(1) as f32) / n.max(1) as f32).max(0.0);
    (0..n).map(|i| Rect::new(area.x, area.y + i as f32 * (h + gap), area.w, h)).collect()
}

/// Frame, title and legend of a chart; returns the plot area, `None` when `r` is too small to hold one.
fn frame(f: &Fonts, r: Rect, title: &str, legend: &[(&str, Color)], u: f32) -> Option<Rect> {
    let pad = 14.0 * u;
    let plot = Rect::new(r.x + pad + 56.0 * u, r.y + 46.0 * u, r.w - 2.0 * pad - 56.0 * u, r.h - 46.0 * u - 32.0 * u);
    if plot.w <= 20.0 * u || plot.h <= 20.0 * u {
        return None;
    }
    draw_rectangle(r.x, r.y, r.w, r.h, SURFACE);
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

/// A best line and a mean line, one point per bucket with games; no line crosses a bucket without any.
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
            if let Some(Some(next)) = series.get(i + 1) {
                let q = at(i + 1, value(next));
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

/// One bar per bucket. All zero: `empty` instead. The column under the pointer shows its `x_tips` entry and value.
#[allow(clippy::too_many_arguments)]
pub fn draw_bars(f: &Fonts, m: Mouse, r: Rect, title: &str, values: &[f64], x_labels: &[String], x_tips: &[String], y_unit: f64, y_label: &dyn Fn(f64) -> String, empty: &str, u: f32) {
    let Some(plot) = frame(f, r, title, &[], u) else { return };
    if values.iter().all(|v| *v <= 0.0) {
        return centered(&f.regular, empty, plot, 18.0 * u, TEXT_DIM);
    }
    let (step, top) = nice_ticks(values.iter().copied().fold(0.0, f64::max) / y_unit, 4);
    axes(f, plot, step, top, y_label, x_labels, u);
    let slot = plot.w / values.len() as f32;
    for (i, v) in values.iter().enumerate() {
        let h = (v / y_unit / top) as f32 * plot.h;
        draw_rectangle(plot.x + i as f32 * slot + slot * 0.15, plot.bottom() - h, slot * 0.7, h, SERIES_TIME);
    }
    let ptr = pointer(m);
    let i = (((ptr.x - plot.x) / slot) as usize).min(values.len() - 1);
    if plot.contains(ptr) && values[i] > 0.0 {
        let top = plot.bottom() - (values[i] / y_unit / top) as f32 * plot.h;
        tooltip(f, r, vec2(plot.x + (i as f32 + 0.5) * slot, top), &[x_tips[i].clone(), y_label(values[i] / y_unit)], u);
    }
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
        let (two, three) = (content_h(area, 2, 1.0), content_h(area, 3, 1.0));
        assert!(three - two >= CHART_MIN_H && two > 2.0 * CHART_MIN_H);
        let c = controls_layout(area, 1.0);
        assert_eq!(content_h(area, 0, 1.0), c.bottom - area.y + 16.0);
    }

    #[test]
    fn charts_share_the_height() {
        let area = Rect::new(10.0, 200.0, 800.0, 400.0);
        for n in 0..4 {
            let r = chart_rects(area, n, 1.0);
            assert_eq!(r.len(), n);
            for (i, a) in r.iter().enumerate() {
                assert!(a.y >= area.y && a.bottom() <= area.bottom() + 0.01 && a.x == area.x && a.w == area.w);
                assert!(r[i + 1..].iter().all(|b| !overlap(*a, *b)));
            }
        }
    }
}
