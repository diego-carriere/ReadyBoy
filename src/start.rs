//! The start screen: clef, presets, note range with draggable ends, three sliders, best score and GO.

use macroquad::prelude::*;

use crate::db::{Db, HISTORY_LIMIT};
use crate::game::{CLEF_SPAN, PRESETS, SPEEDS, Settings};
use crate::i18n::Tr;
use crate::staff::{ambitus_head, draw_ambitus, note_at_px};
use crate::ui::*;
use crate::voice::VoiceState;
use crate::{Screen, duration_label, history_columns, new_game};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    Low,
    High,
}

pub struct Start {
    pub settings: Settings,
    /// The end being dragged and the settings before the drag, to restore on Escape.
    drag: Option<(End, Settings)>,
    /// The Sound window when open: (mute, mute the duck, voice answers).
    sound: Option<[bool; 3]>,
    /// Best score for these settings, recomputed only when the settings change.
    best: Option<(Settings, Option<i32>)>,
}

impl Start {
    pub fn new(settings: Settings) -> Start {
        Start { settings, drag: None, sound: None, best: None }
    }

    fn best(&mut self, db: &Db) -> Option<i32> {
        match self.best {
            Some((s, best)) if s == self.settings => best,
            _ => {
                let best = db.best(&self.settings);
                self.best = Some((self.settings, best));
                best
            }
        }
    }
}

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

/// Durations go from 30 s to 5 min by 30 s.
pub fn duration_index(ms: i32) -> usize {
    (ms / 30_000 - 1).clamp(0, 9) as usize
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

pub fn start_screen(f: &Fonts, tr: &Tr, db: &Db, st: &mut Start, voice: Option<&VoiceState>) -> Option<Screen> {
    let (w, h) = (screen_width(), screen_height());
    let u = unit(w, h);
    let sound_open = st.sound.is_some();
    // Escape closes the Sound dialog (which reads the key itself), else cancels a drag, else quits.
    if is_key_pressed(KeyCode::Escape) && !sound_open {
        match st.drag.take() {
            Some((_, before)) => st.settings = before,
            None => macroquad::miniquad::window::order_quit(),
        }
    }
    let m = if sound_open { Mouse::NONE } else { Mouse::now() };
    let cw = (w - 48.0 * u).min(1232.0 * u);
    let x0 = (w - cw) / 2.0;
    let row = |y: f32, rh: f32| Rect::new(x0, y * u, cw, rh * u);
    let mut next = None;

    let head = row(24.0, 48.0);
    text(&f.bold, "ReadyBoy", head.x, head.y + head.h / 2.0, 36.0 * u, TEXT);
    let mut right = head.right();
    for (label, history) in [(tr.sound, false), (tr.history, true)] {
        let lw = text_width(&f.regular, label, 18.0 * u) + 24.0 * u;
        let r = Rect::new(right - lw, head.y, lw, head.h);
        right = r.x - 8.0 * u;
        if link(f, m, r, label, 18.0 * u) {
            if history {
                let rows = db.history(HISTORY_LIMIT).map(|rows| rows.into_iter().map(|r| (history_columns(tr, &r), r)).collect());
                next = Some(Screen::History { rows, scroll: 0.0 });
            } else {
                st.sound = Some([db.flag("mute"), db.flag("mute_duck"), db.flag_or("voice", true)]);
            }
        }
    }
    let label = |y: f32, s: &str| text(&f.regular, &s.to_uppercase(), x0, (y + 11.0) * u, 14.0 * u, TEXT_DIM);

    label(80.0, tr.clef_label);
    let mut clef = st.settings.clef;
    let clefs = [("\u{1D11E}", tr.clefs[0]), ("\u{1D122}", tr.clefs[1]), ("\u{1D11E}\u{1D122}", tr.clefs[2])];
    segmented(f, m, row(106.0, 74.0), &clefs, &mut clef, u);
    if clef != st.settings.clef {
        st.settings = st.settings.with_clef(clef);
    }

    label(190.0, tr.presets);
    let (gap, selected) = (12.0 * u, st.settings.preset());
    let bw = (cw - 4.0 * gap) / 5.0;
    for (i, &(low, high)) in PRESETS[st.settings.clef.min(2)].iter().enumerate() {
        let r = Rect::new(x0 + i as f32 * (bw + gap), 216.0 * u, bw, 60.0 * u);
        let (name, count) = (format!("{} {}", tr.level, i + 1), format!("{} {}", high - low + 1, tr.notes_count));
        if button_hint(f, m, r, &name, &count, 22.0 * u, selected == Some(i)) {
            st.settings = st.settings.with_preset(i);
        }
    }

    let count = st.settings.high - st.settings.low + 1;
    label(286.0, tr.notes_label);
    let lw = text_width(&f.regular, &tr.notes_label.to_uppercase(), 14.0 * u);
    text(&f.regular, &format!("— {count} {}", tr.notes_count), x0 + lw + 10.0 * u, 297.0 * u, 14.0 * u, TEXT_DIM);
    let band = row(312.0, 190.0);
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

    let colw = (cw - 64.0 * u) / 3.0;
    let col = |i: f32| Rect::new(x0 + i * (colw + 32.0 * u), 520.0 * u, colw, 70.0 * u);
    let s = st.settings;
    let mut interval = usize::from(s.interval.clamp(1, 7)) - 1;
    slider(f, m, col(0.0), tr.interval_label, interval_name(tr, s.interval), (tr.stepwise, tr.leaps), 7, &mut interval, u);
    let mut duration = duration_index(s.duration_ms);
    slider(f, m, col(1.0), tr.duration_label, &duration_label(s.duration_ms), ("30 s", "5 min"), 10, &mut duration, u);
    let mut speed = speed_index(s.max_speed);
    slider(f, m, col(2.0), tr.speed_label, tr.speeds[speed], (tr.speeds[0], tr.speeds[4]), 5, &mut speed, u);
    st.settings = Settings { interval: interval as u8 + 1, duration_ms: (duration as i32 + 1) * 30_000, max_speed: SPEEDS[speed], ..st.settings };

    let go = Rect::new(x0 + cw - 170.0 * u, 614.0 * u, 170.0 * u, 62.0 * u);
    let best = st.best(db);
    let value = score_or_dash(best);
    let (cy, vw) = (go.y + go.h / 2.0, text_width(&f.bold, &value, 30.0 * u));
    let vx = go.x - 24.0 * u - vw;
    text(&f.bold, &value, vx, cy, 30.0 * u, TEXT);
    text_right(&f.regular, tr.best_for_settings, vx - 14.0 * u, cy, 18.0 * u, TEXT_DIM);
    let enter = !sound_open && st.drag.is_none() && enter_pressed();
    if button_hint(f, m, go, "GO!", tr.enter, 28.0 * u, true) || enter {
        db.save_settings(&st.settings);
        // The finished game may set a new record.
        st.best = None;
        next = Some(Screen::Game(Box::new(new_game(db, st.settings))));
    }

    if sound_open && let Some(flags) = &mut st.sound {
        let (fs, row) = (20.0 * u, 48.0 * u);
        let live = Mouse::now();
        let (area, result) = dialog(f, live, tr.sound, row * 3.0, fs, u, true);
        let voice_label = if matches!(voice, Some(VoiceState::Unavailable(_))) { tr.voice_unavailable } else { tr.voice };
        for (i, label) in [tr.mute, tr.mute_duck, voice_label].into_iter().enumerate() {
            checkbox(f, live, Rect::new(area.x, area.y + i as f32 * row, area.w, row), label, &mut flags[i], fs);
        }
        if result == Some(true) {
            db.set_setting("mute", flags[0].into());
            db.set_setting("mute_duck", flags[1].into());
            db.set_setting("voice", flags[2].into());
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
        let s = Settings::default();                               // Sol 16–22
        assert_eq!(drag_to(s, End::Low, 30), Settings { low: 21, ..s });
        assert_eq!(drag_to(s, End::High, 10), Settings { high: 17, ..s });
        assert_eq!(drag_to(s, End::High, 40), Settings { high: 32, ..s });
        assert_eq!(drag_to(s, End::Low, 13).preset(), None);
        assert_eq!(drag_to(Settings { low: 13, ..s }, End::Low, 16).preset(), Some(0));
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
