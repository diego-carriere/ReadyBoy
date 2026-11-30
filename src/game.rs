//! Game logic ported from the Android app (classes Chopin, Metronom and the rules of GLRenderer).
//! No drawing here: main.rs renders what this module computes.

use std::collections::VecDeque;

use macroquad::rand::gen_range;

/// Lowest note per [clef][level]. Clefs: 0 G, 1 F, 2 G+F, 3 C3, 4 C4. Notes: 0 = A1, 16 = C4, 32 = E6.
const BASES: [[u8; 5]; 5] = [[16, 23, 26, 12, 12], [10, 3, 14, 0, 0], [12, 8, 4, 0, 0], [10, 17, 20, 6, 6], [8, 15, 18, 4, 4]];
/// How many consecutive notes each [clef][level] draws from.
const RANGES: [[u8; 5]; 5] = [[7, 7, 7, 7, 21], [7, 7, 7, 7, 21], [8, 16, 24, 33, 33], [7, 7, 7, 7, 21], [7, 7, 7, 7, 21]];

/// Name of note `n`: 0 = Do … 6 = Si.
pub fn note_name(n: u8) -> usize {
    ((n % 7 + 5) % 7) as usize
}

/// Step `k` of note `n` on its staff (6 = bottom line) and which staff it sits on (1 = upper one in G+F).
pub fn placement(clef: usize, n: u8) -> (f32, usize) {
    let n = n as f32;
    match clef {
        0 => (n - 12.0, 0),
        2 if n >= 16.0 => (n - 12.0, 1),
        3 => (n - 6.0, 0),
        4 => (n - 4.0, 0),
        _ => (n, 0),
    }
}

/// Queue of random notes (note, answered wrong) still on screen; `next()` walks it from `seek`.
pub struct Notes {
    clef: usize,
    level: usize,
    queue: VecDeque<(u8, bool)>,
    seek: usize,
    drawn: u32,
}

impl Notes {
    pub fn new(clef: usize, level: usize) -> Notes {
        Notes { clef, level, queue: VecDeque::new(), seek: 0, drawn: 0 }
    }

    fn generate(&mut self) -> u8 {
        let (b, r) = (BASES[self.clef][self.level], RANGES[self.clef][self.level]);
        let n = if self.clef != 2 {
            b + gen_range(0, r)
        } else if self.drawn % 2 == 1 {
            b + gen_range(0, 16 - b)
        } else {
            16 + gen_range(0, b + r - 16)
        };
        self.drawn += 1;
        n
    }

    pub fn next(&mut self) -> u8 {
        if self.seek == self.queue.len() {
            let n = self.generate();
            self.queue.push_back((n, false));
        }
        self.seek += 1;
        self.queue[self.seek - 1].0
    }

    pub fn rewind(&mut self) {
        self.seek = 0;
    }

    pub fn remove_first(&mut self) {
        self.queue.pop_front();
        self.seek = 0;
    }

    pub fn index(&self) -> usize {
        self.seek
    }

    pub fn get(&self, idx: i32) -> Option<(u8, bool)> {
        self.queue.get(usize::try_from(idx).ok()?).copied()
    }

    pub fn set_bad(&mut self, idx: i32) {
        if let Some(note) = usize::try_from(idx).ok().and_then(|i| self.queue.get_mut(i)) {
            note.1 = true;
        }
    }

    /// `None` if there is no note at `idx`; otherwise whether `key` names it (a wrong key marks it bad).
    pub fn answer(&mut self, key: usize, idx: i32) -> Option<bool> {
        let (n, _) = self.get(idx)?;
        let ok = note_name(n) == key;
        if !ok {
            self.set_bad(idx);
        }
        Some(ok)
    }
}

pub const DURATION_MS: f64 = 120_000.0;
pub const PENALTY_MS: f64 = 3_000.0;
/// Distance between two notes, in staff units.
pub const SPACING: f32 = 45.0;
/// Clef width (40) plus one spacing: the bar where the current note waits for its answer.
pub const START_X: f32 = 85.0;
const MAX_SPEED: f32 = 240.0;

/// Scrolling of the note stream: the farther the current note is from the bar, the faster it goes.
pub struct Metronom {
    start: f32,
    len: f32,
    spacing: f32,
    offset: f32,
    time: f64,
}

impl Metronom {
    pub fn new(end: f32, start: f32, spacing: f32, now_ms: f64) -> Metronom {
        Metronom { start, len: end - start, spacing, offset: end, time: now_ms }
    }

    /// Scrolls for the time elapsed since the last call; true when the first note left the screen.
    pub fn update(&mut self, pos: f32, now_ms: f64) -> bool {
        let pos = pos.max(self.start);
        let speed = MAX_SPEED / self.len * ((pos - self.start) + self.spacing / 4.0);
        let mut dt = (now_ms - self.time) as f32 * self.spacing / 1000.0 * speed / 60.0;
        if pos - dt < self.start {
            dt = pos - self.start;
        }
        self.offset -= dt;
        let wrapped = self.offset < 0.0;
        if wrapped {
            self.offset += self.spacing;
        }
        self.time = now_ms;
        wrapped
    }
}

/// A note to draw this frame; `x` is in staff units.
pub struct VisNote {
    pub x: f32,
    pub n: u8,
    pub bad: bool,
    pub current: bool,
}

/// One two-minute game.
pub struct Game {
    pub notes: Notes,
    pub clef: usize,
    pub level: usize,
    pub score: i32,
    pub best: i32,
    pub stopped: bool,
    metronom: Metronom,
    start_ms: f64,
    /// Index in `notes` of the note waiting for an answer, -1 when none (as in the original).
    current: i32,
    key: Option<usize>,
}

impl Game {
    pub fn new(clef: usize, level: usize, best: i32, view_w: f32, now_ms: f64) -> Game {
        Game {
            notes: Notes::new(clef, level),
            clef,
            level,
            score: 0,
            best,
            stopped: false,
            metronom: Metronom::new(view_w, START_X, SPACING, now_ms),
            start_ms: now_ms,
            current: -1,
            key: None,
        }
    }

    /// Key of this clef and level in the best-score table.
    pub fn mode(&self) -> usize {
        self.clef * 10 + self.level
    }

    /// Remembers a note button press; only the last one before the next frame counts.
    pub fn press(&mut self, key: usize) {
        self.key = Some(key);
    }

    /// Applies the remembered press; returns (right answer, note answered) so the caller can play a sound.
    pub fn apply_key(&mut self) -> Option<(bool, u8)> {
        let key = self.key.take()?;
        if self.stopped || self.current < 0 {
            return None;
        }
        let (n, _) = self.notes.get(self.current)?;
        let ok = self.notes.answer(key, self.current)?;
        if ok {
            self.score += 1;
        } else {
            self.start_ms -= PENALTY_MS;
        }
        self.current += 1;
        Some((ok, n))
    }

    /// Places the notes from the scroll offset up to `view_w`; also returns where the current note is.
    pub fn visible(&mut self, view_w: f32) -> (Vec<VisNote>, f32) {
        let mut out = Vec::new();
        let mut pos = view_w;
        let mut x = self.metronom.offset;
        self.notes.rewind();
        while x < view_w {
            let idx = self.notes.index() as i32;
            let n = self.notes.next();
            if self.current == -1 {
                self.current = idx;
            }
            let bad = self.notes.get(idx).is_some_and(|(_, b)| b);
            let mut current = self.current == idx;
            if current {
                if x < START_X {
                    self.notes.set_bad(idx);
                    self.current = -1;
                    current = false;
                } else {
                    pos = x - 3.0;
                }
            }
            out.push(VisNote { x, n, bad, current });
            x += SPACING;
        }
        (out, pos)
    }

    /// Advances the game clock and the scrolling; true only on the frame the game ends.
    pub fn tick(&mut self, pos: f32, now_ms: f64) -> bool {
        if self.stopped {
            return false;
        }
        if self.elapsed_ms() >= DURATION_MS {
            self.stopped = true;
            return true;
        }
        if self.metronom.update(pos, now_ms) {
            self.notes.remove_first();
            self.current -= 1;
        }
        false
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.metronom.time - self.start_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(note_name(0), 5);
        assert_eq!(note_name(16), 0);
        assert_eq!(note_name(32), 2);
    }

    #[test]
    fn bottom_line() {
        assert_eq!(placement(0, 18), (6.0, 0));
        assert_eq!(placement(1, 6), (6.0, 0));
        assert_eq!(placement(3, 12), (6.0, 0));
        assert_eq!(placement(4, 10), (6.0, 0));
        assert_eq!(placement(2, 15), (15.0, 0));
        assert_eq!(placement(2, 16), (4.0, 1));
    }

    #[test]
    fn ranges() {
        for clef in [0, 1, 3, 4] {
            for level in 0..5 {
                let (b, r) = (BASES[clef][level], RANGES[clef][level]);
                let mut s = Notes::new(clef, level);
                let v: Vec<u8> = (0..2000).map(|_| s.next()).collect();
                assert!(v.iter().all(|&n| n >= b && n < b + r));
                assert_eq!(*v.iter().min().unwrap(), b);
                assert_eq!(*v.iter().max().unwrap(), b + r - 1);
            }
        }
    }

    #[test]
    fn grand_staff_alternates() {
        for level in 0..5 {
            let (b, r) = (BASES[2][level], RANGES[2][level]);
            let mut s = Notes::new(2, level);
            for i in 0..2000 {
                let n = s.next();
                if i % 2 == 0 {
                    assert!(n >= 16 && n < b + r)
                } else {
                    assert!(n >= b && n < 16)
                }
            }
        }
    }

    #[test]
    fn answer_marks_bad() {
        let mut s = Notes::new(0, 0);
        let n = s.next();
        assert_eq!(s.answer(note_name(n), 0), Some(true));
        assert_eq!(s.get(0), Some((n, false)));
        assert_eq!(s.answer((note_name(n) + 1) % 7, 0), Some(false));
        assert_eq!(s.get(0), Some((n, true)));
        assert_eq!(s.answer(0, 5), None);
        assert_eq!(s.answer(0, -1), None);
    }

    #[test]
    fn stops_at_bar() {
        let mut m = Metronom::new(1000.0, 85.0, 45.0, 0.0);
        assert!(!m.update(100.0, 60_000.0));
        assert_eq!(m.offset, 985.0);
        assert!(!m.update(85.0, 120_000.0));
        assert_eq!(m.offset, 985.0);
    }

    #[test]
    fn wraps() {
        let mut m = Metronom::new(1000.0, 85.0, 45.0, 0.0);
        m.offset = 1.0;
        assert!(m.update(1000.0, 10.0));
        assert!(m.offset > 44.0 && m.offset < 45.0);
    }

    fn ready() -> (Game, u8) {
        let mut g = Game::new(0, 0, 0, 1000.0, 0.0);
        let (_, pos) = g.visible(1000.0);
        g.tick(pos, 16.0);
        let (v, _) = g.visible(1000.0);
        assert!(v[0].current);
        (g, v[0].n)
    }

    #[test]
    fn correct_answer_scores() {
        let (mut g, n) = ready();
        let e = g.elapsed_ms();
        g.press(note_name(n));
        assert_eq!(g.apply_key(), Some((true, n)));
        assert_eq!(g.score, 1);
        assert_eq!(g.elapsed_ms(), e);
    }

    #[test]
    fn wrong_answer_costs_3s() {
        let (mut g, n) = ready();
        let e = g.elapsed_ms();
        g.press((note_name(n) + 1) % 7);
        assert_eq!(g.apply_key(), Some((false, n)));
        assert_eq!(g.score, 0);
        assert_eq!(g.elapsed_ms(), e + 3000.0);
        assert_eq!(g.notes.get(0), Some((n, true)));
    }

    #[test]
    fn one_answer_per_frame() {
        let (mut g, n) = ready();
        g.press((note_name(n) + 1) % 7);
        g.press(note_name(n));
        assert_eq!(g.apply_key(), Some((true, n)));
        assert_eq!(g.apply_key(), None);
        assert_eq!(g.score, 1);
    }

    #[test]
    fn missed_note_moves_on() {
        let (mut g, n) = ready();
        g.metronom.offset = 80.0;
        let (v, _) = g.visible(1000.0);
        assert_eq!(g.notes.get(0), Some((n, true)));
        assert!(!v[0].current && v[1].current);
    }

    #[test]
    fn ends_after_two_minutes() {
        let (mut g, _) = ready();
        let (mut ended, mut t) = (0, 16.0);
        while t < 130_000.0 {
            t += 16.0;
            let (_, pos) = g.visible(1000.0);
            if g.tick(pos, t) {
                ended += 1
            }
        }
        assert_eq!(ended, 1);
        assert!(g.stopped);
        g.press(0);
        assert_eq!(g.apply_key(), None);
    }
}
