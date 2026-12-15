//! Page game logic: a fixed page of notes answered in order, timed by a chronometer. No drawing here.

use crate::game::{Answer, Dur, Notes, PAGE, Settings, note_name};

/// Distance between two beats, in staff units.
pub const NOTE_DX: f32 = 26.0;
/// Eighth-note ticks in a 4/4 bar.
pub const TICKS_PER_BAR: u32 = 8;
/// Measures per line on the desktop; a narrow touch screen uses fewer (see `main::page_fit`), the notes stay the same.
pub const MEASURES: usize = 5;
/// Width of a bar: four beats and the room before the barline.
pub const MEASURE_W: f32 = 112.0;
/// Left edge of the first measure: the clef (40) and a gap.
pub const LINE_X0: f32 = 46.0;

/// Width of a line of `m` measures.
pub fn page_w(m: usize) -> f32 {
    LINE_X0 + m as f32 * MEASURE_W
}
/// Paper around the page, in units.
pub const PAD: f32 = 8.0;
/// Offset of a bar's first note from its left barline.
const NOTE_X0: f32 = 6.0;

/// Notes on a page: 120, or 80 in G+F. The bars they fill depend on their values (`PageGame::bars`).
pub fn total(clef: usize) -> usize {
    if clef == 2 { 80 } else { 120 }
}

/// Lines of music for `bars` bars with `m` measures per line; the last one may be short.
pub fn lines(bars: usize, m: usize) -> usize {
    bars.div_ceil(m.max(1))
}

/// Height of one line: the notes of a staff reach units 10..88; G+F stacks two staves 100 apart.
pub fn line_h(clef: usize) -> f32 {
    if clef == 2 { 188.0 } else { 88.0 }
}

pub fn page_h(clef: usize, m: usize, bars: usize) -> f32 {
    lines(bars, m) as f32 * line_h(clef)
}

/// Left x of a note starting at eighth-note `tick` (as `VisNote::x`) and the bottom of its line, y up from the bottom
/// of the page; line 0 on top.
pub fn note_pos(clef: usize, m: usize, bars: usize, tick: u32) -> (f32, f32) {
    let m = m.max(1);
    let bar = (tick / TICKS_PER_BAR) as usize;
    let (line, col) = (bar / m, bar % m);
    let n = lines(bars, m).max(1);
    let x = LINE_X0 + col as f32 * MEASURE_W + NOTE_X0 + (tick % TICKS_PER_BAR) as f32 * NOTE_DX / 2.0;
    (x, (n - 1 - line.min(n - 1)) as f32 * line_h(clef))
}

pub struct PageGame {
    pub settings: Settings,
    pub notes: Notes,
    /// Index of the note waiting for an answer; `total()` once the page is done.
    pub cursor: usize,
    pub score: i32,
    /// Record before this game: (right answers, milliseconds).
    pub best: Option<(i32, i64, Option<i32>)>,
    pub answers: Vec<Answer>,
    /// Unix seconds.
    pub started_at: i64,
    start_ms: f64,
    /// Eighth-note tick at which each note starts, and where the last one ends.
    starts: Vec<u32>,
    end_tick: u32,
    /// Notes on the page: `total(clef)`, or a little more when the last tune ends after it.
    count: usize,
    /// When the cursor note became current.
    since_ms: f64,
    end_ms: Option<f64>,
    key: Option<usize>,
}

impl PageGame {
    pub fn new(settings: Settings, best: Option<(i32, i64, Option<i32>)>, now_ms: f64, started_at: i64) -> PageGame {
        let settings = Settings { kind: PAGE, ..settings.clamped() };
        let mut notes = Notes::new(&settings);
        // A melody page is finished with the tune that reaches the nominal count: a tune is never cut.
        let mut count = 0;
        while count < total(settings.clef) || notes.mid_tune() {
            notes.next();
            count += 1;
        }
        // A pair of eighths is never cut by the end of the page.
        let last = count as i32 - 1;
        if notes.dur(last) == Some(Dur::Eighth { first: true }) {
            notes.set_dur(last, Dur::Quarter);
        }
        let mut end_tick = 0;
        let starts = (0..count as i32)
            .map(|i| {
                let start = end_tick;
                end_tick += notes.dur(i).map_or(2, Dur::ticks);
                start
            })
            .collect();
        PageGame { settings, notes, cursor: 0, score: 0, best, answers: Vec::new(), started_at, starts, end_tick, count, start_ms: now_ms, since_ms: now_ms, end_ms: None, key: None }
    }

    /// Eighth-note tick where note `i` starts.
    pub fn start(&self, i: usize) -> u32 {
        self.starts.get(i).copied().unwrap_or(0)
    }

    /// Bars the page fills; the last one may be incomplete.
    pub fn bars(&self) -> usize {
        self.end_tick.div_ceil(TICKS_PER_BAR) as usize
    }

    /// Line of note `i` with `m` measures per line.
    pub fn line_of(&self, i: usize, m: usize) -> usize {
        (self.start(i) / TICKS_PER_BAR) as usize / m.max(1)
    }

    pub fn total(&self) -> usize {
        self.count
    }

    /// Titles of the tunes the cursor has reached (melody pages), in order.
    pub fn titles(&self) -> Vec<&str> {
        self.notes.titles(self.cursor.min(self.count.saturating_sub(1)) as i32)
    }

    pub fn finished(&self) -> bool {
        self.cursor >= self.total()
    }

    /// (note, answered wrong) of note `i`.
    pub fn note(&self, i: usize) -> Option<(u8, bool)> {
        self.notes.get(i32::try_from(i).ok()?)
    }

    /// The note waiting for an answer, `None` once the page is done.
    pub fn current_note(&self) -> Option<u8> {
        self.note(self.cursor).map(|(n, _)| n)
    }

    /// Remembers a note button press; only the last one before the next frame counts.
    pub fn press(&mut self, key: usize) {
        self.key = Some(key);
    }

    /// Applies the remembered press to the cursor note, right or wrong, and moves on; returns (right, note).
    pub fn apply_key(&mut self, now_ms: f64) -> Option<(bool, u8)> {
        let key = self.key.take()?;
        if self.finished() {
            return None;
        }
        let idx = self.cursor as i32;
        let (n, _) = self.notes.get(idx)?;
        let ok = self.notes.answer(key, idx)?;
        self.answers.push(Answer { note: n, key: Some(key), correct: ok, response_ms: Some(((now_ms - self.since_ms) as i64).max(0)) });
        self.score += i32::from(ok);
        self.cursor += 1;
        self.since_ms = now_ms;
        if self.finished() {
            self.end_ms = Some(now_ms);
        }
        debug_assert_eq!(ok, note_name(n) == key);
        Some((ok, n))
    }

    /// Time since the start, frozen at the last answer.
    pub fn elapsed_ms(&self, now_ms: f64) -> f64 {
        (self.end_ms.unwrap_or(now_ms) - self.start_ms).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{CLEF_SPAN, DEFAULT_RANGE};

    fn game(clef: usize) -> PageGame {
        PageGame::new(Settings::default().with_clef(clef), None, 1000.0, 0)
    }

    fn right(g: &PageGame) -> usize {
        note_name(g.note(g.cursor).unwrap().0)
    }

    #[test]
    fn page_sizes() {
        assert_eq!([0, 1, 2].map(|c| game(c).total()), [120, 120, 80]);
        for clef in 0..3 {
            for (low, high) in [DEFAULT_RANGE[clef], CLEF_SPAN[clef]] {
                let s = Settings { clef, low, high, ..Settings::default() };
                let (g, (low, high)) = (PageGame::new(s, None, 0.0, 0), (s.low, s.high));
                assert_eq!(g.settings.kind, PAGE);
                assert!((0..g.total()).all(|i| g.note(i).is_some_and(|(n, bad)| (low..=high).contains(&n) && !bad)));
                assert_eq!(g.note(g.total()), None);
            }
        }
    }

    #[test]
    fn right_and_wrong_advance() {
        let mut g = game(0);
        let (n0, k) = (g.note(0).unwrap().0, right(&g));
        g.press(k);
        assert_eq!(g.apply_key(1500.0), Some((true, n0)));
        assert_eq!((g.cursor, g.score, g.note(0)), (1, 1, Some((n0, false))));
        let n1 = g.note(1).unwrap().0;
        g.press((right(&g) + 1) % 7);
        assert_eq!(g.apply_key(1600.0), Some((false, n1)));
        assert_eq!((g.cursor, g.score, g.note(1)), (2, 1, Some((n1, true))));
    }

    #[test]
    fn one_answer_per_frame() {
        let mut g = game(1);
        let k = right(&g);
        g.press((k + 1) % 7);
        g.press(k);
        assert!(g.apply_key(1100.0).is_some_and(|(ok, _)| ok));
        assert_eq!(g.apply_key(1100.0), None);
        assert_eq!(g.cursor, 1);
    }

    #[test]
    fn finishes_on_the_last_answer() {
        let mut g = game(2);
        for i in 0..80 {
            assert!(!g.finished());
            g.press(if i % 3 == 0 { (right(&g) + 1) % 7 } else { right(&g) });
            assert!(g.apply_key(1000.0 + i as f64).is_some());
        }
        assert!(g.finished());
        g.press(0);
        assert_eq!(g.apply_key(5000.0), None);
        assert_eq!((g.answers.len(), g.score), (80, 53));
    }

    #[test]
    fn chronometer_stops_at_the_last_answer() {
        let mut g = game(0);
        assert_eq!(g.elapsed_ms(3500.0), 2500.0);
        for i in 0..120 {
            g.press(right(&g));
            g.apply_key(2000.0 + i as f64 * 100.0);
        }
        assert_eq!(g.elapsed_ms(99_000.0), 2000.0 + 119.0 * 100.0 - 1000.0);
    }

    #[test]
    fn answers_are_logged() {
        let mut g = game(0);
        g.press(right(&g));
        g.apply_key(1800.0);
        g.press((right(&g) + 2) % 7);
        g.apply_key(2100.0);
        let log: Vec<(bool, Option<i64>)> = g.answers.iter().map(|a| (a.correct, a.response_ms)).collect();
        assert_eq!(log, [(true, Some(800)), (false, Some(300))]);
    }

    #[test]
    fn geometry() {
        for clef in 0..3 {
            for m in 1..=MEASURES {
                for bars in [30, 42, 60] {
                    let top = page_h(clef, m, bars) - line_h(clef);
                    assert_eq!(note_pos(clef, m, bars, 0), (LINE_X0 + 6.0, top));
                    assert_eq!(note_pos(clef, m, bars, 8 * m as u32), (LINE_X0 + 6.0, top - line_h(clef)), "{clef} {m}");
                    if m > 1 {
                        assert_eq!(note_pos(clef, m, bars, 8), (LINE_X0 + 6.0 + MEASURE_W, top));
                    }
                    for tick in 0..bars as u32 * TICKS_PER_BAR {
                        let (x, y) = note_pos(clef, m, bars, tick);
                        let barline = LINE_X0 + ((tick / TICKS_PER_BAR) as usize % m + 1) as f32 * MEASURE_W;
                        assert!(x > LINE_X0 && x + 11.0 < barline && x + 14.0 < page_w(m), "{clef} {m} {bars} {tick}");
                        assert!(y >= 0.0 && y + line_h(clef) <= page_h(clef, m, bars), "{clef} {m} {bars} {tick}");
                    }
                    assert_eq!(note_pos(clef, m, bars, bars as u32 * TICKS_PER_BAR - 1).1, 0.0);
                    assert!(lines(bars, m) * m >= bars);
                }
            }
        }
        // The desktop page: 5 measures, 6 lines for 30 bars (4 systems for 20 in G+F), 606 x 528 units.
        assert_eq!(page_w(MEASURES), 606.0);
        assert_eq!([lines(30, MEASURES), lines(20, MEASURES)], [6, 4]);
        assert_eq!(page_h(0, MEASURES, 30), 528.0);
        assert_eq!([lines(30, 2), lines(20, 2)], [15, 10]);
    }

    #[test]
    fn a_page_never_ends_on_half_a_pair() {
        for (half, eighth) in [(0, 100), (0, 50), (10, 30)] {
            for seed in 0..200 {
                macroquad::rand::srand(seed);
                for clef in [0, 2] {
                    let g = PageGame::new(Settings { half, eighth, ..Settings::default().with_clef(clef) }, None, 0.0, 0);
                    assert_eq!(g.total(), total(clef));
                    assert_ne!(g.notes.dur(g.total() as i32 - 1), Some(Dur::Eighth { first: true }), "{half}/{eighth} seed {seed}");
                }
            }
        }
    }

    #[test]
    fn melody_page_ends_on_a_tune() {
        for (clef, &(low, high)) in CLEF_SPAN.iter().enumerate() {
            for seed in 0..30 {
                macroquad::rand::srand(seed);
                let s = Settings { melody: true, low, high, half: 40, eighth: 30, ..Settings::default().with_clef(clef) };
                let mut g = PageGame::new(s, None, 0.0, 0);
                assert!(g.total() >= total(clef) && g.total() < total(clef) + 80, "{clef} seed {seed}: {}", g.total());
                // Whole bars: the last note ends on a barline.
                let end = g.start(g.total() - 1) + g.notes.dur(g.total() as i32 - 1).unwrap().ticks();
                assert_eq!(end % TICKS_PER_BAR, 0);
                assert_eq!(g.bars() as u32 * TICKS_PER_BAR, end);
                assert!(!g.notes.mid_tune());
                assert!(g.notes.titles(g.total() as i32 - 1).len() >= 2);
                for i in 0..g.total() {
                    assert!(!g.finished());
                    g.press(right(&g));
                    g.apply_key(i as f64);
                }
                assert!(g.finished());
            }
        }
    }

    #[test]
    fn a_page_names_its_tunes() {
        macroquad::rand::srand(2);
        let s = Settings { melody: true, low: 0, high: 32, half: 40, eighth: 30, ..Settings::default() };
        let mut g = PageGame::new(s, None, 0.0, 0);
        assert_eq!(g.titles().len(), 1);
        g.cursor = g.total();
        assert!(g.titles().len() >= 2);
        assert!(game(0).titles().is_empty());
    }

    #[test]
    fn a_random_page_keeps_its_count() {
        assert_eq!([0, 1, 2].map(|c| game(c).total()), [120, 120, 80]);
    }

    #[test]
    fn bars_follow_the_durations() {
        let page = |half, eighth| PageGame::new(Settings { half, eighth, ..Settings::default() }, None, 0.0, 0);
        assert_eq!(page(0, 0).bars(), 30);
        assert_eq!(page(100, 0).bars(), 60);
        let g = page(30, 30);
        for i in 1..g.total() {
            assert_eq!(g.start(i), g.start(i - 1) + g.notes.dur(i as i32 - 1).unwrap().ticks());
        }
        // The cursor's line follows its bar.
        assert_eq!((g.line_of(0, 5), g.line_of(g.total() - 1, 5)), (0, (g.bars() - 1) / 5));
    }
}
