//! Page game logic: a fixed page of notes answered in order, timed by a chronometer. No drawing here.

use crate::game::{Answer, Notes, PAGE, Settings, note_name};

/// Distance between two notes of a measure, in staff units.
pub const NOTE_DX: f32 = 28.0;
pub const NOTES_PER_MEASURE: usize = 4;
pub const MEASURES: usize = 5;
pub const MEASURE_W: f32 = NOTES_PER_MEASURE as f32 * NOTE_DX;
/// Left edge of the first measure: the clef (40) and a gap.
pub const LINE_X0: f32 = 46.0;
pub const PAGE_W: f32 = LINE_X0 + MEASURES as f32 * MEASURE_W;
/// Paper around the page, in units.
pub const PAD: f32 = 8.0;
/// Offset of a measure's first note from its left barline.
const NOTE_X0: f32 = 9.0;

/// Lines of music on the page: 6 single staves, or 4 G+F systems.
pub fn lines(clef: usize) -> usize {
    if clef == 2 { 4 } else { 6 }
}

pub fn total(clef: usize) -> usize {
    lines(clef) * MEASURES * NOTES_PER_MEASURE
}

/// Height of one line: the notes of a staff reach units 10..88; G+F stacks two staves 100 apart.
pub fn line_h(clef: usize) -> f32 {
    if clef == 2 { 188.0 } else { 88.0 }
}

pub fn page_h(clef: usize) -> f32 {
    lines(clef) as f32 * line_h(clef)
}

/// Left x of note `i` (as `VisNote::x`) and the bottom of its line, y up from the bottom of the page; line 0 on top.
pub fn note_pos(clef: usize, i: usize) -> (f32, f32) {
    let per_line = MEASURES * NOTES_PER_MEASURE;
    let (line, j) = (i / per_line, i % per_line);
    let x = LINE_X0 + (j / NOTES_PER_MEASURE) as f32 * MEASURE_W + NOTE_X0 + (j % NOTES_PER_MEASURE) as f32 * NOTE_DX;
    (x, (lines(clef) - 1 - line.min(lines(clef) - 1)) as f32 * line_h(clef))
}

pub struct PageGame {
    pub settings: Settings,
    pub notes: Notes,
    /// Index of the note waiting for an answer; `total()` once the page is done.
    pub cursor: usize,
    pub score: i32,
    /// Record before this game: (right answers, milliseconds).
    pub best: Option<(i32, i64)>,
    pub answers: Vec<Answer>,
    /// Unix seconds.
    pub started_at: i64,
    start_ms: f64,
    /// When the cursor note became current.
    since_ms: f64,
    end_ms: Option<f64>,
    key: Option<usize>,
}

impl PageGame {
    pub fn new(settings: Settings, best: Option<(i32, i64)>, now_ms: f64, started_at: i64) -> PageGame {
        let settings = Settings { kind: PAGE, ..settings.clamped() };
        let mut notes = Notes::new(&settings);
        for _ in 0..total(settings.clef) {
            notes.next();
        }
        PageGame { settings, notes, cursor: 0, score: 0, best, answers: Vec::new(), started_at, start_ms: now_ms, since_ms: now_ms, end_ms: None, key: None }
    }

    pub fn total(&self) -> usize {
        total(self.settings.clef)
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
            let top = page_h(clef) - line_h(clef);
            assert_eq!(note_pos(clef, 0), (LINE_X0 + 9.0, top));
            assert_eq!(note_pos(clef, 4), (LINE_X0 + 9.0 + MEASURE_W, top));
            assert_eq!(note_pos(clef, 20), (LINE_X0 + 9.0, top - line_h(clef)));
            for i in 0..total(clef) {
                let (x, y) = note_pos(clef, i);
                assert!(x > LINE_X0 && x + 14.0 < PAGE_W && y >= 0.0 && y + line_h(clef) <= page_h(clef), "{clef} {i}");
            }
            assert_eq!(note_pos(clef, total(clef) - 1).1, 0.0);
        }
        assert_eq!(PAGE_W, 606.0);
    }
}
