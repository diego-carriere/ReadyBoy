//! Game logic: note queue and drawing, scrolling and scoring (from the Android app's Chopin, Metronom and GLRenderer, with adjustable settings).
//! No drawing here: main.rs renders what this module computes.

use std::collections::VecDeque;

use macroquad::rand::gen_range;

use crate::melody::Picker;

/// Lowest and highest note each clef can show. Clefs: 0 G, 1 F, 2 G+F. Notes: 0 = A1, 16 = C4, 32 = E6.
pub const CLEF_SPAN: [(u8, u8); 3] = [(12, 32), (0, 20), (0, 32)];
/// Range a clef starts with when it is chosen: the former level 1 of each clef.
pub const DEFAULT_RANGE: [(u8, u8); 3] = [(16, 22), (10, 16), (12, 19)];
/// Maximum scroll speeds; 240 is the normal one.
pub const SPEEDS: [i32; 5] = [144, 192, 240, 300, 360];
/// `Settings::kind` of a page game; 0 is a stream.
pub const PAGE: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Game type: 0 stream, `PAGE` page.
    pub kind: usize,
    pub clef: usize,
    pub low: u8,
    pub high: u8,
    /// Mean distance in steps between two consecutive notes, 1..=7.
    pub interval: u8,
    pub duration_ms: i32,
    pub max_speed: i32,
    /// Share of half notes among the notes drawn, in percent (steps of 10).
    pub half: u8,
    /// Share of eighth notes (they come in pairs), in percent (steps of 10); quarter notes are the rest.
    pub eighth: u8,
    /// Play tunes of the collection instead of random notes.
    pub melody: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { kind: 0, clef: 0, low: 16, high: 22, interval: 2, duration_ms: 120_000, max_speed: 240, half: 40, eighth: 0, melody: false }
    }
}

impl Settings {
    /// Switches clef; the range resets to the clef's default range.
    pub fn with_clef(self, clef: usize) -> Settings {
        let (low, high) = DEFAULT_RANGE[clef.min(2)];
        Settings { clef, low, high, ..self }
    }

    /// Share of quarter notes: what half and eighth notes leave of 100.
    pub fn quarter(&self) -> u8 {
        100u8.saturating_sub(self.half).saturating_sub(self.eighth)
    }

    /// Sets share `i` (0 quarter, 1 half, 2 eighth) to `v` percent; the others give the difference or take it back
    /// (quarter first, then half, then eighth) so the three always make 100.
    pub fn with_share(self, i: usize, v: u8) -> Settings {
        let mut sh = [self.quarter(), self.half, self.eighth].map(i32::from);
        let v = (i32::from(v.min(100)) + 5) / 10 * 10;
        let mut diff = v - sh[i];
        sh[i] = v;
        for j in (0..3).filter(|&j| j != i) {
            let nv = (sh[j] - diff).clamp(0, 100);
            diff -= sh[j] - nv;
            sh[j] = nv;
        }
        Settings { half: sh[1] as u8, eighth: sh[2] as u8, ..self }.clamped()
    }

    /// The same game: equal settings, except duration and speed, which a page game hides and ignores.
    pub fn same_game(&self, other: &Settings) -> bool {
        let (a, b) = (self, other);
        (a.kind, a.clef, a.low, a.high, a.interval, a.half, a.eighth, a.melody) == (b.kind, b.clef, b.low, b.high, b.interval, b.half, b.eighth, b.melody)
            && (a.kind == PAGE || (a.duration_ms, a.max_speed) == (b.duration_ms, b.max_speed))
    }

    pub fn clamped(self) -> Settings {
        let clef = if self.clef > 2 { 0 } else { self.clef };
        let (a, b) = CLEF_SPAN[clef];
        let low = self.low.clamp(a, b - 1);
        let half = ((self.half.min(100) + 5) / 10 * 10).min(100);
        Settings {
            kind: if self.kind == PAGE { PAGE } else { 0 },
            clef,
            low,
            high: self.high.clamp(low + 1, b),
            interval: self.interval.clamp(1, 7),
            duration_ms: (self.duration_ms.clamp(30_000, 300_000) + 15_000) / 30_000 * 30_000,
            max_speed: SPEEDS.iter().copied().min_by_key(|s| s.abs_diff(self.max_speed)).unwrap_or(SPEEDS[2]),
            half,
            eighth: ((self.eighth.min(100) + 5) / 10 * 10).min(100 - half),
            melody: self.melody,
        }
    }
}

pub const SOLFEGE: [&str; 7] = ["Do", "Re", "Mi", "Fa", "Sol", "La", "Si"];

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
        _ => (n, 0),
    }
}

/// Value of a note. Eighth notes come in beamed pairs: `first` tells the two apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dur {
    Quarter,
    Half,
    Eighth { first: bool },
}

impl Dur {
    /// Length in beats (a quarter note is one).
    pub fn beats(self) -> f32 {
        match self {
            Dur::Quarter => 1.0,
            Dur::Half => 2.0,
            Dur::Eighth { .. } => 0.5,
        }
    }

    /// Length in eighth-note ticks: 8 to a 4/4 bar.
    pub fn ticks(self) -> u32 {
        match self {
            Dur::Quarter => 2,
            Dur::Half => 4,
            Dur::Eighth { .. } => 1,
        }
    }
}

/// Durations are drawn two beats at a time: a half note, or two one-beat events, each a quarter or a pair of eighths.
/// Returns (chance that a two-beat slot is a half note, chance that a one-beat event is a pair), which make the
/// shares of notes come out as the settings say.
fn slot_odds(s: &Settings) -> (f32, f32) {
    let (q, h, e) = (f32::from(s.quarter()) / 100.0, f32::from(s.half) / 100.0, f32::from(s.eighth) / 100.0);
    let x = if q + e > 0.0 { e / (2.0 * q + e) } else { 0.0 };
    let k = 2.0 * (1.0 + x); // notes in a slot that is not a half note
    let a = if h > 0.0 { h * k / (1.0 - h + h * k) } else { 0.0 };
    (a, x)
}

/// Queue of random notes (note, answered wrong, value) still on screen; `next()` walks it from `seek`.
pub struct Notes {
    low: i32,
    high: i32,
    interval: i32,
    last: Option<i32>,
    queue: VecDeque<(u8, bool, Dur)>,
    seek: usize,
    /// Values drawn but not given to a note yet.
    pending: VecDeque<Dur>,
    half_odds: f32,
    pair_odds: f32,
    /// Melody games: the tunes to play, the rest of the current one, and where each tune started (absolute index
    /// of its first note, title). `produced` counts the notes handed out, `removed` those that left the queue.
    picker: Option<Picker>,
    tune: VecDeque<(u8, Dur)>,
    starts: Vec<(usize, String)>,
    produced: usize,
    removed: usize,
}

impl Notes {
    pub fn new(s: &Settings) -> Notes {
        let (half_odds, pair_odds) = slot_odds(s);
        Notes {
            low: s.low as i32, high: s.high as i32, interval: s.interval as i32, last: None,
            queue: VecDeque::new(), seek: 0, pending: VecDeque::new(), half_odds, pair_odds,
            picker: if s.melody { Picker::new(s) } else { None }, tune: VecDeque::new(), starts: Vec::new(), produced: 0, removed: 0,
        }
    }

    fn next_dur(&mut self) -> Dur {
        if self.pending.is_empty() {
            if gen_range(0.0f32, 1.0) < self.half_odds {
                self.pending.push_back(Dur::Half);
            }
            for _ in 0..if self.pending.is_empty() { 2 } else { 0 } {
                if gen_range(0.0f32, 1.0) < self.pair_odds {
                    self.pending.extend([Dur::Eighth { first: true }, Dur::Eighth { first: false }]);
                } else {
                    self.pending.push_back(Dur::Quarter);
                }
            }
        }
        self.pending.pop_front().unwrap_or(Dur::Quarter)
    }

    /// The first note is uniform; the next ones move by 0..=2*interval steps (mean: interval), up or down.
    fn generate(&mut self) -> u8 {
        let (low, high) = (self.low, self.high);
        let n = match self.last {
            None => gen_range(low, high + 1),
            Some(p) => {
                let d = gen_range(0, 2 * self.interval + 1);
                let dir = if gen_range(0, 2) == 0 { 1 } else { -1 };
                let fits = |dir: i32| (low..=high).contains(&(p + dir * d));
                if fits(dir) {
                    p + dir * d
                } else if fits(-dir) {
                    p - dir * d
                } else if high - p >= p - low {
                    high
                } else {
                    low
                }
            }
        };
        self.last = Some(n);
        n as u8
    }

    /// The next note and value: the current tune's, or random ones when there is no tune to play.
    fn make(&mut self) -> (u8, Dur) {
        if let Some(p) = &mut self.picker {
            if self.tune.is_empty() {
                let (title, notes) = p.next_tune();
                self.starts.push((self.produced, title));
                self.tune.extend(notes);
            }
            self.produced += 1;
            if let Some(note) = self.tune.pop_front() {
                return note;
            }
        }
        (self.generate(), self.next_dur())
    }

    /// True while the current tune has notes left to hand out (a page finishes its last tune).
    pub fn mid_tune(&self) -> bool {
        !self.tune.is_empty()
    }

    /// Titles of the tunes started by queue index `idx` (as `get`; -1: none yet), in order, each once.
    pub fn titles(&self, idx: i32) -> Vec<&str> {
        let Ok(reached) = usize::try_from(self.removed as i64 + i64::from(idx)) else { return Vec::new() };
        let mut out: Vec<&str> = Vec::new();
        for (_, t) in self.starts.iter().take_while(|(first, _)| *first <= reached) {
            if !out.contains(&t.as_str()) {
                out.push(t);
            }
        }
        out
    }

    pub fn next(&mut self) -> u8 {
        if self.seek == self.queue.len() {
            let (n, d) = self.make();
            self.queue.push_back((n, false, d));
        }
        self.seek += 1;
        self.queue[self.seek - 1].0
    }

    pub fn rewind(&mut self) {
        self.seek = 0;
    }

    pub fn remove_first(&mut self) {
        self.removed += usize::from(self.queue.pop_front().is_some());
        self.seek = 0;
    }

    pub fn index(&self) -> usize {
        self.seek
    }

    pub fn get(&self, idx: i32) -> Option<(u8, bool)> {
        self.queue.get(usize::try_from(idx).ok()?).map(|&(n, bad, _)| (n, bad))
    }

    pub fn dur(&self, idx: i32) -> Option<Dur> {
        self.queue.get(usize::try_from(idx).ok()?).map(|n| n.2)
    }

    pub fn set_dur(&mut self, idx: i32, d: Dur) {
        if let Some(note) = usize::try_from(idx).ok().and_then(|i| self.queue.get_mut(i)) {
            note.2 = d;
        }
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

pub const PENALTY_MS: f64 = 3_000.0;
/// How long the halo of a right answer lasts.
pub const FLASH_MS: f64 = 250.0;
/// Distance between two notes, in staff units.
pub const SPACING: f32 = 45.0;
/// Clef width (40) plus one spacing: the bar where the current note waits for its answer.
pub const START_X: f32 = 85.0;

/// Scrolling of the note stream: the farther the current note is from the bar, the faster it goes.
pub struct Metronom {
    start: f32,
    len: f32,
    spacing: f32,
    max_speed: f32,
    offset: f32,
    time: f64,
}

impl Metronom {
    pub fn new(end: f32, start: f32, spacing: f32, max_speed: f32, now_ms: f64) -> Metronom {
        Metronom { start, len: end - start, spacing, max_speed, offset: end, time: now_ms }
    }

    /// Follows a new view width; the scroll position and the clock stay as they are.
    pub fn resize(&mut self, end: f32) {
        self.len = end - self.start;
    }

    /// Scrolls for the time elapsed since the last call; true when the first note left the screen, whose width
    /// is `first_w`.
    pub fn update(&mut self, pos: f32, now_ms: f64, first_w: f32) -> bool {
        let pos = pos.max(self.start);
        let speed = self.max_speed / self.len * ((pos - self.start) + self.spacing / 4.0);
        let mut dt = (now_ms - self.time) as f32 * self.spacing / 1000.0 * speed / 60.0;
        if pos - dt < self.start {
            dt = pos - self.start;
        }
        self.offset -= dt;
        let wrapped = self.offset < 0.0;
        if wrapped {
            self.offset += first_w;
        }
        self.time = now_ms;
        wrapped
    }
}

/// A note to draw this frame; `x` is in staff units.
pub struct VisNote {
    pub x: f32,
    pub n: u8,
    pub dur: Dur,
    pub bad: bool,
    pub current: bool,
    /// 1.0 just after a right answer on this note, fading to 0.0 over `FLASH_MS`.
    pub flash: f32,
}

/// One answer of the game log; `key` is None for a note that passed the bar unanswered.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Answer {
    pub note: u8,
    pub key: Option<usize>,
    pub correct: bool,
    pub response_ms: Option<i64>,
}

/// One game, `settings.duration_ms` long.
pub struct Game {
    pub notes: Notes,
    pub settings: Settings,
    pub score: i32,
    pub best: Option<i32>,
    pub stopped: bool,
    pub answers: Vec<Answer>,
    /// Unix seconds.
    pub started_at: i64,
    metronom: Metronom,
    start_ms: f64,
    /// Index in `notes` of the note waiting for an answer, -1 when none (as in the original).
    current: i32,
    /// Metronom time when `current` became the current note.
    current_since: f64,
    key: Option<usize>,
    /// (index in `notes`, Metronom time) of the last right answer.
    flash: Option<(i32, f64)>,
}

impl Game {
    pub fn new(settings: Settings, best: Option<i32>, view_w: f32, now_ms: f64, started_at: i64) -> Game {
        let settings = settings.clamped();
        Game {
            notes: Notes::new(&settings),
            settings,
            score: 0,
            best,
            stopped: false,
            answers: Vec::new(),
            started_at,
            metronom: Metronom::new(view_w, START_X, SPACING, settings.max_speed as f32, now_ms),
            start_ms: now_ms,
            current: -1,
            current_since: now_ms,
            key: None,
            flash: None,
        }
    }

    /// Follows a new view width without touching score, notes or clock.
    pub fn resize(&mut self, view_w: f32) {
        self.metronom.resize(view_w);
    }

    /// Remembers a note button press; only the last one before the next frame counts.
    pub fn press(&mut self, key: usize) {
        self.key = Some(key);
    }

    /// Titles of the tunes the game has played a note of (melody games), in order: the note waiting at the bar,
    /// not yet answered or missed, does not count.
    pub fn titles(&self) -> Vec<&str> {
        self.notes.titles(self.current.max(0) - 1)
    }

    /// The note waiting for an answer.
    pub fn current_note(&self) -> Option<u8> {
        self.notes.get(self.current).map(|(n, _)| n)
    }

    /// Applies the remembered press; returns (right answer, note answered) so the caller can play a sound.
    pub fn apply_key(&mut self) -> Option<(bool, u8)> {
        let key = self.key.take()?;
        if self.stopped || self.current < 0 {
            return None;
        }
        let (n, _) = self.notes.get(self.current)?;
        let ok = self.notes.answer(key, self.current)?;
        let response_ms = (self.metronom.time - self.current_since) as i64;
        self.answers.push(Answer { note: n, key: Some(key), correct: ok, response_ms: Some(response_ms.max(0)) });
        self.current_since = self.metronom.time;
        if ok {
            self.score += 1;
            self.flash = Some((self.current, self.metronom.time));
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
        let mut open_pair = false;
        // A pair of eighths is drawn whole, even when its second note is past the right edge.
        while x < view_w || open_pair {
            let idx = self.notes.index() as i32;
            let n = self.notes.next();
            let dur = self.notes.dur(idx).unwrap_or(Dur::Quarter);
            open_pair = dur == (Dur::Eighth { first: true });
            if self.current == -1 {
                self.current = idx;
                self.current_since = self.metronom.time;
            }
            let bad = self.notes.get(idx).is_some_and(|(_, b)| b);
            let mut current = self.current == idx;
            if current {
                if x < START_X {
                    self.notes.set_bad(idx);
                    self.answers.push(Answer { note: n, key: None, correct: false, response_ms: None });
                    self.current = -1;
                    current = false;
                } else {
                    pos = x - 3.0;
                }
            }
            let flash = match self.flash {
                Some((i, t)) if i == idx => (1.0 - (self.metronom.time - t) / FLASH_MS).clamp(0.0, 1.0) as f32,
                _ => 0.0,
            };
            out.push(VisNote { x, n, dur, bad, current, flash });
            x += SPACING * dur.beats();
        }
        (out, pos)
    }

    /// Advances the game clock and the scrolling; true only on the frame the game ends.
    pub fn tick(&mut self, pos: f32, now_ms: f64) -> bool {
        if self.stopped {
            return false;
        }
        if self.elapsed_ms() >= self.settings.duration_ms as f64 {
            self.stopped = true;
            return true;
        }
        let first_w = SPACING * self.notes.dur(0).map_or(1.0, Dur::beats);
        if self.metronom.update(pos, now_ms, first_w) {
            self.notes.remove_first();
            self.current = (self.current - 1).max(-1);
            self.flash = self.flash.and_then(|(i, t)| (i > 0).then_some((i - 1, t)));
        }
        false
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.metronom.time - self.start_ms
    }

    /// Time really played: `elapsed_ms` without the penalty each wrong answer adds to its clock.
    pub fn played_ms(&self) -> f64 {
        let wrong = self.answers.iter().filter(|a| !a.correct && a.key.is_some()).count();
        (self.elapsed_ms() - wrong as f64 * PENALTY_MS).clamp(0.0, self.settings.duration_ms as f64)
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
        assert_eq!(placement(2, 15), (15.0, 0));
        assert_eq!(placement(2, 16), (4.0, 1));
    }

    fn tunes() -> Settings {
        Settings { melody: true, clef: 2, low: 0, high: 32, half: 40, eighth: 30, ..Settings::default() }
    }

    #[test]
    fn melody_notes_follow_a_tune() {
        macroquad::rand::srand(3);
        let mut q = Notes::new(&tunes());
        let got: Vec<(u8, Dur)> = (0..60).map(|i| (q.next(), q.dur(i).unwrap())).collect();
        let first = q.titles(0);
        assert_eq!(first.len(), 1);
        let title = first[0].to_string();
        // Some version of that title, moved by whole octaves, is the start of the stream.
        // (A phrase is the start of the whole tune: the longest match is the tune that was played.)
        let len = crate::melody::collection().iter().filter(|v| v.title == title && v.notes.len() <= got.len()).filter_map(|v| {
            let k = i32::from(got[0].0) - i32::from(v.notes[0].0);
            v.notes.iter().zip(&got).all(|(a, b)| i32::from(b.0) - i32::from(a.0) == k && a.1 == b.1).then_some(v.notes.len())
        }).max();
        let len = len.expect("the stream starts with a tune") as i32;
        assert_eq!((q.titles(len - 1).len(), q.titles(len).len()), (1, 2));
        assert_ne!(q.titles(len)[0], q.titles(len)[1]);
        assert!(!q.mid_tune() || got.len() as i32 > len);
        // Notes leaving the stream do not move the tune boundaries.
        q.remove_first();
        assert_eq!((q.titles(len - 2).len(), q.titles(len - 1).len()), (1, 2));
    }

    #[test]
    fn melody_stream_still_scrolls() {
        macroquad::rand::srand(5);
        let mut g = Game::new(tunes(), None, 1000.0, 0.0, 0);
        g.metronom.offset = 100.0;
        let (v, _) = g.visible(1000.0);
        assert!(v.len() > 5);
        for w in v.windows(2) {
            assert!((w[1].x - w[0].x - SPACING * w[0].dur.beats()).abs() < 1e-3);
        }
        assert_eq!(g.notes.titles(0).len(), 1);
        for i in 0..200 {
            let (_, pos) = g.visible(1000.0);
            g.tick(pos, 16.0 * i as f64);
        }
    }

    #[test]
    fn a_game_names_the_tunes_it_reached() {
        macroquad::rand::srand(7);
        let mut g = Game::new(tunes(), None, 1000.0, 0.0, 0);
        g.metronom.offset = 100.0;
        g.visible(1000.0);
        // A tune counts once one of its notes was dealt with: the note waiting at the bar does not.
        g.current = 0;
        assert!(g.titles().is_empty());
        g.current = 1;
        assert_eq!(g.titles().len(), 1);
        // The note that opens the next tune is still waiting: that tune is not named yet.
        for _ in 0..80 {
            g.notes.next();
        }
        let second = g.notes.starts[1].0 as i32;
        g.current = second;
        assert_eq!(g.titles().len(), 1);
        g.current = second + 1;
        assert_eq!(g.titles().len(), 2);
        let mut random = Game::new(Settings::default(), None, 1000.0, 0.0, 0);
        random.metronom.offset = 100.0;
        random.visible(1000.0);
        assert!(random.titles().is_empty());
    }

    #[test]
    fn a_title_is_named_once() {
        macroquad::rand::srand(5);
        let mut q = Notes::new(&tunes());
        (0..600).for_each(|_| {
            q.next();
        });
        assert!(q.starts.len() > 18, "more tunes than titles, so some repeat");
        let titles = q.titles(599);
        assert_eq!(titles.iter().collect::<std::collections::HashSet<_>>().len(), titles.len());
    }

    #[test]
    fn melody_without_a_fit_is_random() {
        let mut q = Notes::new(&Settings { low: 20, high: 21, ..tunes() });
        assert!((0..50).all(|_| (20..=21).contains(&q.next())));
        assert!(q.titles(10).is_empty());
        assert!(!q.mid_tune());
    }

    #[test]
    fn melody_distinguishes_games() {
        assert!(!Settings::default().melody);
        assert!(!Settings::default().same_game(&Settings { melody: true, ..Settings::default() }));
    }

    #[test]
    fn same_game_rules() {
        let s = Settings::default();
        assert!(s.same_game(&s));
        assert!(!s.same_game(&Settings { duration_ms: 60_000, ..s }));
        assert!(!s.same_game(&Settings { interval: 3, ..s }));
        assert!(!s.same_game(&Settings { half: s.half + 10, ..s }));
        let p = Settings { kind: PAGE, ..s };
        assert!(p.same_game(&Settings { duration_ms: 60_000, max_speed: 144, ..p }));
        assert!(!p.same_game(&Settings { eighth: 10, half: 30, ..p }));
        assert!(!s.same_game(&p));
    }

    #[test]
    fn shares_always_sum_to_100() {
        let s = Settings { half: 250, eighth: 255, ..Settings::default() }.clamped();
        assert_eq!((s.half, s.eighth, s.quarter()), (100, 0, 0));
        let s = Settings { half: 34, eighth: 77, ..Settings::default() }.clamped();
        assert_eq!((s.half, s.eighth, s.quarter()), (30, 70, 0));
    }

    #[test]
    fn a_share_takes_from_the_others_quarter_first() {
        let s = Settings { half: 20, eighth: 10, ..Settings::default() }; // 70/20/10
        let t = s.with_share(1, 50);
        assert_eq!((t.quarter(), t.half, t.eighth), (40, 50, 10));
        let t = s.with_share(2, 90);
        assert_eq!((t.quarter(), t.half, t.eighth), (0, 10, 90));
        let t = s.with_share(0, 100);
        assert_eq!((t.quarter(), t.half, t.eighth), (100, 0, 0));
        let t = s.with_share(0, 50); // quarters give to halves first
        assert_eq!((t.quarter(), t.half, t.eighth), (50, 40, 10));
        let t = s.with_share(1, 0); // halves give to quarters
        assert_eq!((t.quarter(), t.half, t.eighth), (90, 0, 10));
    }

    #[test]
    fn with_clef_resets_the_range() {
        let s = Settings::default();
        assert_eq!((s.with_clef(1).low, s.with_clef(1).high), (10, 16));
        assert_eq!((s.with_clef(2).low, s.with_clef(2).high), (12, 19));
        let custom = Settings { low: 13, high: 30, ..s };
        assert_eq!((custom.with_clef(0).low, custom.with_clef(0).high), (16, 22));
        assert_eq!(Settings { low: 12, high: 18, ..s }.with_clef(1), Settings { clef: 1, low: 10, high: 16, ..s });
        assert!((0..3).all(|c| { let (a, b) = DEFAULT_RANGE[c]; CLEF_SPAN[c].0 <= a && a < b && b <= CLEF_SPAN[c].1 }));
    }

    #[test]
    fn settings_are_clamped() {
        let s = Settings { kind: 9, clef: 9, low: 40, high: 2, interval: 0, duration_ms: 1, max_speed: -5, half: 200, eighth: 9, melody: false };
        assert_eq!(s.clamped(), Settings { kind: 0, clef: 0, low: 31, high: 32, interval: 1, duration_ms: 30_000, max_speed: 144, half: 100, eighth: 0, melody: false });
        assert_eq!(Settings { duration_ms: 104_000, max_speed: 250, ..Settings::default() }.clamped().duration_ms, 90_000);
    }

    #[test]
    fn clef_change_keeps_settings_valid() {
        for clef in 0..3 {
            for (low, high) in [(0, 1), (12, 32), (25, 26), (0, 32)] {
                let s = Settings { clef, low, high, ..Settings::default() }.clamped();
                for to in 0..3 {
                    let t = s.with_clef(to);
                    assert_eq!(t, t.clamped(), "{clef} {low}-{high} -> {to}");
                }
            }
        }
    }

    #[test]
    fn draws_follow_settings() {
        for clef in 0..3 {
            for (low, high) in [DEFAULT_RANGE[clef], CLEF_SPAN[clef]] {
                for interval in 1..=7 {
                    let s = Settings { clef, low, high, interval, ..Settings::default() };
                    let mut q = Notes::new(&s);
                    let v: Vec<u8> = (0..500).map(|_| q.next()).collect();
                    assert!(v.iter().all(|&n| n >= s.low && n <= s.high));
                }
            }
        }
    }

    #[test]
    fn same_note_can_repeat() {
        let s = Settings { interval: 1, ..Settings::default() };
        let mut q = Notes::new(&s);
        let v: Vec<u8> = (0..500).map(|_| q.next()).collect();
        assert!(v.iter().all(|&n| n >= s.low && n <= s.high));
        assert!(v.windows(2).any(|w| w[0] == w[1]));
    }

    #[test]
    fn mean_interval_follows_setting() {
        for m in [1u8, 2, 4] {
            let s = Settings { clef: 2, low: 0, high: 32, interval: m, ..Settings::default() };
            let mut q = Notes::new(&s);
            let v: Vec<i32> = (0..5000).map(|_| q.next() as i32).collect();
            let mean = v.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<i32>() as f32 / 4999.0;
            assert!((mean - m as f32).abs() < 0.35, "m={m} mean={mean}");
        }
    }

    #[test]
    fn grand_staff_no_forced_alternation() {
        let s = Settings { clef: 2, low: 16, high: 30, ..Settings::default() };
        let mut q = Notes::new(&s);
        assert!((0..500).all(|_| q.next() >= 16));
    }

    #[test]
    fn speed_scales_scroll() {
        let mut a = Metronom::new(1000.0, 85.0, 45.0, 240.0, 0.0);
        let mut b = Metronom::new(1000.0, 85.0, 45.0, 480.0, 0.0);
        a.update(1000.0, 10.0, SPACING);
        b.update(1000.0, 10.0, SPACING);
        assert!(((1000.0 - b.offset) - 2.0 * (1000.0 - a.offset)).abs() < 1e-3);
    }

    #[test]
    fn game_ends_after_its_duration() {
        let mut g = Game::new(Settings { duration_ms: 30_000, ..Settings::default() }, None, 1000.0, 0.0, 0);
        let (mut t, mut end) = (0.0, None);
        while t < 40_000.0 {
            t += 16.0;
            let (_, pos) = g.visible(1000.0);
            if g.tick(pos, t) {
                assert!(end.is_none());
                end = Some(t);
            }
        }
        assert!(end.is_some_and(|e| (30_000.0..=30_016.0).contains(&e)));
    }

    #[test]
    fn played_ms_leaves_the_penalties_out() {
        let mut g = Game::new(Settings::default(), None, 1000.0, 0.0, 0);
        let mut t = 0.0;
        while t < 10_000.0 || g.current_note().is_none() {
            t += 16.0;
            let (_, pos) = g.visible(1000.0);
            g.tick(pos, t);
            assert!(t < 60_000.0, "no current note");
        }
        assert_eq!(g.played_ms(), g.elapsed_ms());
        let before = g.elapsed_ms();
        g.press((note_name(g.current_note().unwrap()) + 1) % 7);
        assert!(g.apply_key().is_some_and(|(right, _)| !right));
        assert_eq!(g.elapsed_ms(), before + PENALTY_MS);
        assert_eq!(g.played_ms(), before);
    }

    #[test]
    fn answer_marks_bad() {
        let mut s = Notes::new(&Settings::default());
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
        let mut m = Metronom::new(1000.0, 85.0, 45.0, 240.0, 0.0);
        assert!(!m.update(100.0, 60_000.0, SPACING));
        assert_eq!(m.offset, 985.0);
        assert!(!m.update(85.0, 120_000.0, SPACING));
        assert_eq!(m.offset, 985.0);
    }

    #[test]
    fn wraps() {
        let mut m = Metronom::new(1000.0, 85.0, 45.0, 240.0, 0.0);
        m.offset = 1.0;
        assert!(m.update(1000.0, 10.0, SPACING));
        assert!(m.offset > 44.0 && m.offset < 45.0);
    }

    #[test]
    fn wrap_adds_the_width_of_the_note_that_left() {
        let mut m = Metronom::new(1000.0, 85.0, 45.0, 240.0, 0.0);
        m.offset = 1.0;
        assert!(m.update(1000.0, 10.0, SPACING / 2.0));
        assert!(m.offset > 21.5 && m.offset < 22.5, "{}", m.offset);
    }

    #[test]
    fn durations_follow_the_shares() {
        for (h, e) in [(40, 0), (20, 0), (10, 10), (10, 30), (100, 0), (0, 100), (50, 50), (0, 0)] {
            let s = Settings { half: h, eighth: e, ..Settings::default() };
            let mut q = Notes::new(&s);
            let n = 20_000;
            let durs: Vec<Dur> = (0..n).map(|i| { q.next(); q.dur(i).unwrap() }).collect();
            let share = |f: fn(&Dur) -> bool| durs.iter().filter(|d| f(d)).count() as f32 * 100.0 / n as f32;
            assert!((share(|d| *d == Dur::Half) - h as f32).abs() < 2.0, "{h}/{e}");
            assert!((share(|d| matches!(d, Dur::Eighth { .. })) - e as f32).abs() < 2.0, "{h}/{e}");
            // Pairs: every first eighth is followed by a second one; halves start on beat 1 or 3 of a bar.
            let mut t = 0;
            for w in durs.windows(2) {
                if w[0] == (Dur::Eighth { first: true }) {
                    assert_eq!(w[1], Dur::Eighth { first: false });
                }
                if w[1] == Dur::Half {
                    assert_eq!((t + w[0].ticks()) % 4, 0);
                }
                t += w[0].ticks();
            }
        }
    }

    #[test]
    fn stream_spacing_follows_durations() {
        let mut g = Game::new(Settings { half: 30, eighth: 30, ..Settings::default() }, None, 1000.0, 0.0, 0);
        g.metronom.offset = 100.0;
        let (v, _) = g.visible(1000.0);
        assert!(v.len() > 5);
        for w in v.windows(2) {
            assert!((w[1].x - w[0].x - SPACING * w[0].dur.beats()).abs() < 1e-3);
        }
        assert_ne!(v.last().map(|n| n.dur), Some(Dur::Eighth { first: true }));
    }

    #[test]
    fn a_frame_hitch_does_not_panic() {
        let mut g = Game::new(Settings { half: 0, eighth: 100, ..Settings::default() }, None, 1000.0, 0.0, 0);
        let (_, pos) = g.visible(1000.0);
        g.tick(pos, 16.0);
        let (_, pos) = g.visible(1000.0);
        g.tick(pos, 10_016.0);
        for i in 0..100 {
            let (_, pos) = g.visible(1000.0);
            g.tick(pos, 10_032.0 + 16.0 * i as f64);
            assert!(g.current >= -1);
        }
    }

    fn ready() -> (Game, u8) {
        let mut g = Game::new(Settings::default(), None, 1000.0, 0.0, 0);
        let (_, pos) = g.visible(1000.0);
        g.tick(pos, 16.0);
        let (v, _) = g.visible(1000.0);
        assert!(v[0].current);
        (g, v[0].n)
    }

    #[test]
    fn right_answer_flashes_then_fades() {
        let (mut g, n) = ready();
        g.press(note_name(n)); g.apply_key();
        let (v, pos) = g.visible(1000.0);
        assert_eq!(v[0].flash, 1.0);
        g.tick(pos, 16.0 + FLASH_MS + 50.0);
        let (v, _) = g.visible(1000.0);
        assert!(v.iter().all(|vn| vn.flash == 0.0));
    }

    #[test]
    fn answers_are_logged() {
        let (mut g, n) = ready();
        g.press((note_name(n) + 1) % 7); g.apply_key();
        assert_eq!(g.answers.len(), 1);
        let a = g.answers[0];
        assert_eq!((a.note, a.key, a.correct), (n, Some((note_name(n) + 1) % 7), false));
        assert!(a.response_ms.is_some_and(|ms| ms >= 0));
    }

    #[test]
    fn extreme_speed_does_not_overflow() {
        for v in [i32::MIN, i32::MAX, -1] {
            let s = Settings { max_speed: v, duration_ms: v, ..Settings::default() }.clamped();
            assert!(SPEEDS.contains(&s.max_speed));
        }
    }

    #[test]
    fn resize_keeps_the_game() {
        let (mut g, n) = ready();
        g.press(note_name(n));
        g.apply_key();
        let second = g.notes.get(1);
        g.resize(1500.0);
        assert_eq!(g.score, 1);
        assert_eq!(g.metronom.len, 1500.0 - START_X);
        assert_eq!(g.notes.get(1), second);
        let (v, _) = g.visible(1500.0);
        assert!(v.iter().any(|vn| vn.current));
        g.resize(300.0); // narrower than the notes' position: must not panic
        let (_, pos) = g.visible(300.0);
        g.tick(pos, 32.0);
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
        assert_eq!(g.answers.last().map(|a| a.key), Some(None));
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

    #[test]
    fn current_never_below_minus_one() {
        let (mut g, _) = ready();
        g.current = -1;
        g.metronom.offset = 0.5;
        assert!(!g.tick(1000.0, 32.0));
        assert_eq!(g.current, -1);
    }
}
