//! Progress statistics: dates, windows, buckets and aggregation. Pure: no drawing, no database.

use crate::db::Preset;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Period {
    D7,
    D30,
    D90,
    D365,
    All,
}

impl Period {
    pub const ALL: [Period; 5] = [Period::D7, Period::D30, Period::D90, Period::D365, Period::All];
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grain {
    Day,
    Week,
    Month,
}

/// A run of days, both ends included (day numbers since 1970-01-01).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bucket {
    pub first: i64,
    pub last: i64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Window {
    pub grain: Grain,
    pub buckets: Vec<Bucket>,
    /// There are games before the window, so going back shows something.
    pub older: bool,
    /// The window is not the present one.
    pub newer: bool,
}

/// The buckets of `period`, `back` whole windows before the present. Weeks run Monday to Sunday and months are
/// calendar months; the present week or month ends today. `All` ignores `back`.
pub fn window(period: Period, back: u32, today: i64, first_game: Option<i64>) -> Window {
    let back_i = i64::from(back);
    let days = |n: i64| {
        let end = today - n * back_i;
        (Grain::Day, (0..n).map(|i| Bucket { first: end - n + 1 + i, last: end - n + 1 + i }).collect::<Vec<_>>())
    };
    let months = |first: i64, n: i32| {
        let b = (0..n).map(|i| {
            let first = add_months(first, i);
            Bucket { first, last: (add_months(first, 1) - 1).min(today) }
        });
        (Grain::Month, b.collect::<Vec<_>>())
    };
    let (grain, buckets) = match period {
        Period::D7 => days(7),
        Period::D30 => days(30),
        Period::D90 => {
            let last_monday = today - i64::from(weekday(today)) - 91 * back_i;
            let b = (0..13).map(|i| {
                let first = last_monday - 7 * (12 - i);
                Bucket { first, last: (first + 6).min(today) }
            });
            (Grain::Week, b.collect())
        }
        Period::D365 => months(add_months(add_months(today, -12 * back as i32), -11), 12),
        Period::All => {
            let from = month_start(first_game.map_or(today, |d| d.min(today)));
            let (y0, m0, _) = civil_from_days(from);
            let (y1, m1, _) = civil_from_days(today);
            months(from, (y1 - y0) * 12 + m1 as i32 - m0 as i32 + 1)
        }
    };
    let all = period == Period::All;
    let older = !all && first_game.is_some_and(|d| d < buckets[0].first);
    Window { grain, buckets, older, newer: !all && back > 0 }
}

fn day_name(day: i64, months: &[&str; 12]) -> String {
    let (_, m, d) = civil_from_days(day);
    format!("{} {d}", months[m as usize - 1])
}

/// The label under bucket `i`: the day of the month, the date of the week's Monday, or the month's name.
pub fn bucket_label(w: &Window, i: usize, months: &[&str; 12]) -> String {
    let first = w.buckets[i].first;
    let (_, m, d) = civil_from_days(first);
    match w.grain {
        Grain::Day => d.to_string(),
        Grain::Week => day_name(first, months),
        Grain::Month => months[m as usize - 1].to_string(),
    }
}

/// Bucket `i` in full, for a tooltip: "Dec 15", "Dec 8 \u{2013} Dec 14" or "Dec 2026".
pub fn bucket_title(w: &Window, i: usize, months: &[&str; 12]) -> String {
    let b = w.buckets[i];
    match w.grain {
        Grain::Day => day_name(b.first, months),
        Grain::Week => format!("{} \u{2013} {}", day_name(b.first, months), day_name(b.last, months)),
        Grain::Month => {
            let (y, m, _) = civil_from_days(b.first);
            format!("{} {y}", months[m as usize - 1])
        }
    }
}

/// The span of the window: "Nov 16 – Dec 15", or "Jan 2026 – Dec 2026" for months.
pub fn range_label(w: &Window, months: &[&str; 12]) -> String {
    let (first, last) = (w.buckets[0].first, w.buckets[w.buckets.len() - 1]);
    if w.grain == Grain::Month {
        let month = |day| {
            let (y, m, _) = civil_from_days(day);
            format!("{} {y}", months[m as usize - 1])
        };
        return format!("{} \u{2013} {}", month(first), month(last.first));
    }
    format!("{} \u{2013} {}", day_name(first, months), day_name(last.last, months))
}

/// The notes of the game's range: A1 (0) to E6 (32), as everywhere.
pub const NOTES: usize = 33;

/// One game, as the statistics need it.
#[derive(Clone, Debug, PartialEq)]
pub struct StatsGame {
    /// Local day number of the start.
    pub day: i64,
    /// `None` for a custom game.
    pub preset: Option<i64>,
    pub kind: u8,
    pub score: i32,
    pub finished: bool,
    pub elapsed_ms: Option<i64>,
    pub duration_ms: i64,
    /// 0 G, 1 F, 2 G+F.
    pub clef: usize,
    /// The game's answers per note (0 = A1 … 32 = E6, octaves apart).
    pub notes: [Tally; NOTES],
}

/// What one game's answers say about one note name.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tally {
    /// Notes shown: every answer, and every note that passed the bar unanswered.
    pub seen: u32,
    /// Wrong answers and unanswered notes.
    pub wrong: u32,
    /// Sum of the response times of the answers given, ms.
    pub ms_sum: i64,
    /// How many answers have a response time.
    pub ms_n: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatsData {
    /// Local day number of now, from the same clock as the games' days.
    pub today: i64,
    pub games: Vec<StatsGame>,
}

/// The Progress tab's state: what is shown and what the player chose.
pub struct Progress {
    /// `None` when the database is unavailable.
    pub data: Option<StatsData>,
    pub presets: Vec<Preset>,
    /// Index in `presets`.
    pub selected: usize,
    /// Index in `Period::ALL`.
    pub period: usize,
    /// Whole windows before the present.
    pub back: u32,
    /// The preset list is open.
    pub menu: bool,
    pub menu_scroll: crate::ui::ListScroll,
    pub first_day: Option<i64>,
    /// What the Notes chart shows: 0 errors, 1 time.
    pub note_metric: usize,
    /// Drag-to-scroll on a touch screen, when the controls and charts do not fit the height.
    pub scroll: crate::ui::Scroll,
}

impl Progress {
    /// Opens on the preset with id `selected`, else the first; on the last 30 days.
    pub fn new(data: Option<StatsData>, presets: Vec<Preset>, selected: Option<i64>) -> Progress {
        let first_day = data.as_ref().and_then(|d| d.games.iter().map(|g| g.day).min());
        let selected = presets.iter().position(|p| Some(p.id) == selected).unwrap_or(0);
        Progress { data, presets, selected, period: 1, back: 0, menu: false, menu_scroll: Default::default(), first_day, note_metric: 0, scroll: Default::default() }
    }

    pub fn preset(&self) -> Option<&Preset> {
        self.presets.get(self.selected)
    }

    pub fn period(&self) -> Period {
        Period::ALL[self.period.min(Period::ALL.len() - 1)]
    }

    /// A new period always starts at the present.
    pub fn set_period(&mut self, i: usize) {
        if i != self.period {
            self.back = 0;
        }
        self.period = i;
    }

    /// One window back (`older`) or forward, when `w` says there is somewhere to go.
    pub fn go(&mut self, older: bool, w: &Window) {
        if older && w.older {
            self.back += 1;
        } else if !older && w.newer {
            self.back = self.back.saturating_sub(1);
        }
    }

    pub fn window(&self) -> Option<Window> {
        let data = self.data.as_ref()?;
        Some(window(self.period(), self.back, data.today, self.first_day))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Metric {
    /// The game's score.
    Score,
    /// The time a (page) game took; the best is the shortest.
    Time,
}

/// The bucket of `w` holding `day`.
fn bucket_of(w: &Window, day: i64) -> Option<usize> {
    w.buckets.iter().position(|b| (b.first..=b.last).contains(&day))
}

/// Per bucket, (best, mean) of the finished games of `preset`, `None` for a bucket with none. Times are in ms.
pub fn series(games: &[StatsGame], preset: i64, w: &Window, metric: Metric) -> Vec<Option<(f64, f64)>> {
    let mut sums: Vec<Option<(f64, f64, usize)>> = vec![None; w.buckets.len()];
    for g in games.iter().filter(|g| g.finished && g.preset == Some(preset)) {
        let value = match metric {
            Metric::Score => Some(f64::from(g.score)),
            Metric::Time => g.elapsed_ms.map(|ms| ms as f64),
        };
        let (Some(v), Some(i)) = (value, bucket_of(w, g.day)) else { continue };
        let (best, sum, n) = sums[i].unwrap_or((v, 0.0, 0));
        let best = if metric == Metric::Score { best.max(v) } else { best.min(v) };
        sums[i] = Some((best, sum + v, n + 1));
    }
    sums.into_iter().map(|s| s.map(|(best, sum, n)| (best, sum / n as f64))).collect()
}

/// Per note (A1..E6), over the games of `preset` in the whole window: (mean response time in ms, share of errors
/// in 0..=1), `None` for a note never shown. A wrong answer or a note that passed the bar unanswered is an error;
/// only the answers given have a time.
pub fn note_stats(games: &[StatsGame], preset: i64, w: &Window) -> [(Option<f64>, Option<f64>); NOTES] {
    let (first, last) = (w.buckets[0].first, w.buckets[w.buckets.len() - 1].last);
    let mut total = [Tally::default(); NOTES];
    for g in games.iter().filter(|g| g.preset == Some(preset) && (first..=last).contains(&g.day)) {
        for (t, n) in total.iter_mut().zip(&g.notes) {
            (t.seen, t.wrong, t.ms_sum, t.ms_n) = (t.seen + n.seen, t.wrong + n.wrong, t.ms_sum + n.ms_sum, t.ms_n + n.ms_n);
        }
    }
    total.map(|t| ((t.ms_n > 0).then(|| t.ms_sum as f64 / f64::from(t.ms_n)), (t.seen > 0).then(|| f64::from(t.wrong) / f64::from(t.seen))))
}

/// Time played in a game: its own clock (a page), else the full duration.
pub fn time_played_ms(g: &StatsGame) -> i64 {
    g.elapsed_ms.unwrap_or(g.duration_ms)
}

/// Time played per bucket and clef (G, F, G+F), ms, over every game.
pub fn time_played(games: &[StatsGame], w: &Window) -> Vec<[i64; 3]> {
    let mut total = vec![[0; 3]; w.buckets.len()];
    for g in games {
        if let Some(i) = bucket_of(w, g.day) {
            total[i][g.clef.min(2)] += time_played_ms(g);
        }
    }
    total
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian calendar; integer algorithm, no floats).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (i64::from(m) + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date (year, month 1..=12, day 1..=31) of a day number.
pub fn civil_from_days(day: i64) -> (i32, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m, d)
}

/// 0 = Monday … 6 = Sunday (1970-01-01 was a Thursday).
pub fn weekday(day: i64) -> u32 {
    (day + 3).rem_euclid(7) as u32
}

/// The first day of the month containing `day`.
pub fn month_start(day: i64) -> i64 {
    add_months(day, 0)
}

/// The first day of the month `n` months after (or, negative, before) the one containing `day`.
pub fn add_months(day: i64, n: i32) -> i64 {
    let (y, m, _) = civil_from_days(day);
    let total = i64::from(y) * 12 + i64::from(m) - 1 + i64::from(n);
    days_from_civil(total.div_euclid(12) as i32, total.rem_euclid(12) as u32 + 1, 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Settings;

    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

    fn today() -> i64 {
        days_from_civil(2026, 12, 15)
    }

    fn contiguous(w: &Window) {
        for p in w.buckets.windows(2) {
            assert_eq!(p[1].first, p[0].last + 1);
        }
    }

    #[test]
    fn day_windows() {
        let t = today();
        let w = window(Period::D7, 0, t, Some(t - 400));
        assert_eq!((w.grain, w.buckets.len()), (Grain::Day, 7));
        assert_eq!((w.buckets[0].first, w.buckets[6].last), (t - 6, t));
        assert!(w.buckets.iter().all(|b| b.first == b.last));
        assert_eq!((w.newer, w.older), (false, true));
        let w = window(Period::D7, 1, t, Some(t - 400));
        assert_eq!(w.buckets[6].last, t - 7);
        assert!(w.newer);
        assert_eq!(window(Period::D30, 0, t, None).buckets.len(), 30);
        assert!(!window(Period::D30, 0, t, None).older);
        assert!(!window(Period::D30, 0, t, Some(t - 10)).older);
    }

    #[test]
    fn week_windows() {
        let t = today();
        let w = window(Period::D90, 0, t, None);
        assert_eq!((w.grain, w.buckets.len()), (Grain::Week, 13));
        assert!(w.buckets.iter().all(|b| weekday(b.first) == 0));
        assert_eq!(w.buckets[12].first, days_from_civil(2026, 12, 14));
        assert_eq!(w.buckets[12].last, t);
        assert_eq!(w.buckets[11].last, days_from_civil(2026, 12, 13));
        let w = window(Period::D90, 1, t, None);
        let last = w.buckets[12];
        assert_eq!(last.last, last.first + 6);
        assert!(last.first <= t - 91 && t - 91 <= last.last);
        let w = window(Period::D90, 0, days_from_civil(2027, 1, 6), None);
        assert!(w.buckets.iter().any(|b| b.first == days_from_civil(2026, 12, 28)));
        contiguous(&w);
    }

    #[test]
    fn month_windows() {
        let t = today();
        let w = window(Period::D365, 0, t, None);
        assert_eq!((w.grain, w.buckets.len()), (Grain::Month, 12));
        assert_eq!((w.buckets[0].first, w.buckets[0].last), (days_from_civil(2026, 1, 1), days_from_civil(2026, 1, 31)));
        assert_eq!((w.buckets[11].first, w.buckets[11].last), (days_from_civil(2026, 12, 1), t));
        let w = window(Period::D365, 1, t, None);
        assert_eq!((w.buckets[0].first, w.buckets[11].last), (days_from_civil(2025, 1, 1), days_from_civil(2025, 12, 31)));
        let w = window(Period::D365, 0, days_from_civil(2028, 3, 10), None);
        assert_eq!(w.buckets[w.buckets.len() - 2].last, days_from_civil(2028, 2, 29));
        contiguous(&w);
    }

    #[test]
    fn all_window() {
        let t = today();
        let w = window(Period::All, 0, t, Some(days_from_civil(2026, 9, 20)));
        assert_eq!((w.grain, w.buckets.len()), (Grain::Month, 4));
        assert_eq!(w.buckets[0].first, days_from_civil(2026, 9, 1));
        assert_eq!((w.older, w.newer), (false, false));
        assert_eq!(window(Period::All, 3, t, None).buckets.len(), 1);
        assert_eq!(window(Period::All, 0, t, Some(t + 40)).buckets.len(), 1);
    }

    #[test]
    fn windows_are_contiguous() {
        let t = today();
        for p in Period::ALL {
            for back in 0..4 {
                contiguous(&window(p, back, t, Some(t - 500)));
            }
        }
    }

    #[test]
    fn labels() {
        let t = today();
        assert_eq!(bucket_label(&window(Period::D30, 0, t, None), 29, &MONTHS), "15");
        assert_eq!(bucket_label(&window(Period::D90, 0, t, None), 12, &MONTHS), "Dec 14");
        assert_eq!(bucket_label(&window(Period::D365, 0, t, None), 11, &MONTHS), "Dec");
        assert_eq!(bucket_title(&window(Period::D30, 0, t, None), 29, &MONTHS), "Dec 15");
        assert_eq!(bucket_title(&window(Period::D90, 0, t, None), 12, &MONTHS), "Dec 14 \u{2013} Dec 15");
        assert_eq!(bucket_title(&window(Period::D365, 0, t, None), 11, &MONTHS), "Dec 2026");
        assert_eq!(range_label(&window(Period::D30, 0, t, None), &MONTHS), "Nov 16 \u{2013} Dec 15");
        assert_eq!(range_label(&window(Period::D365, 0, t, None), &MONTHS), "Jan 2026 \u{2013} Dec 2026");
    }

    fn preset(id: i64, name: &str) -> Preset {
        Preset { id, name: name.into(), settings: Settings::default() }
    }

    fn data(days: &[i64]) -> Option<StatsData> {
        let g = |day| StatsGame { day, preset: None, kind: 0, score: 1, finished: true, elapsed_ms: None, duration_ms: 1000, clef: 0, notes: [Tally::default(); NOTES] };
        Some(StatsData { today: today(), games: days.iter().map(|&d| g(d)).collect() })
    }

    #[test]
    fn progress_state() {
        let presets = vec![preset(4, "a"), preset(7, "b")];
        assert_eq!(Progress::new(None, presets.clone(), Some(7)).preset().map(|p| p.id), Some(7));
        assert_eq!(Progress::new(None, presets.clone(), Some(99)).preset().map(|p| p.id), Some(4));
        assert_eq!(Progress::new(None, presets, None).preset().map(|p| p.id), Some(4));
        let mut p = Progress::new(data(&[today() - 300, today()]), vec![], None);
        assert!(p.preset().is_none());
        assert_eq!((p.period(), p.first_day), (Period::D30, Some(today() - 300)));
        let w = p.window().unwrap();
        p.go(false, &w);
        assert_eq!(p.back, 0);
        p.go(true, &w);
        assert_eq!(p.back, 1);
        p.set_period(3);
        assert_eq!((p.period(), p.back), (Period::D365, 0));
        let mut q = Progress::new(data(&[today()]), vec![], None);
        let w = q.window().unwrap();
        assert!(!w.older);
        q.go(true, &w);
        assert_eq!(q.back, 0);
        assert!(Progress::new(None, vec![], None).window().is_none());
    }

    #[test]
    fn civil_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1) - days_from_civil(2000, 2, 28), 2);
        assert_eq!(days_from_civil(1900, 3, 1) - days_from_civil(1900, 2, 28), 1);
        for day in -1000..30000 {
            let (y, m, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, m, d), day);
        }
    }

    #[test]
    fn weekdays_and_months() {
        assert_eq!(weekday(0), 3);
        assert_eq!(weekday(days_from_civil(2026, 12, 15)), 1);
        assert_eq!(month_start(days_from_civil(2026, 12, 15)), days_from_civil(2026, 12, 1));
        assert_eq!(add_months(days_from_civil(2026, 12, 15), 1), days_from_civil(2027, 1, 1));
        assert_eq!(add_months(days_from_civil(2026, 1, 31), -2), days_from_civil(2025, 11, 1));
    }

    fn game(day: i64, preset: Option<i64>, score: i32, finished: bool) -> StatsGame {
        StatsGame { day, preset, kind: 0, score, finished, elapsed_ms: None, duration_ms: 120_000, clef: 0, notes: [Tally::default(); NOTES] }
    }

    #[test]
    fn score_series() {
        let t = today();
        let w = window(Period::D7, 0, t, None);
        let games = [
            game(t, Some(1), 40, true),
            game(t, Some(1), 60, true),
            game(t, Some(1), 99, false),
            game(t, Some(2), 99, true),
            game(t - 1, Some(1), 5, false),
            game(t + 3, Some(1), 99, true),
        ];
        let s = series(&games, 1, &w, Metric::Score);
        assert_eq!(s.len(), 7);
        assert_eq!(s[6], Some((60.0, 50.0)));
        assert!(s[..6].iter().all(Option::is_none));
        let zeros = [game(t - 2, Some(1), 0, true)];
        assert_eq!(series(&zeros, 1, &w, Metric::Score)[4], Some((0.0, 0.0)));
    }

    #[test]
    fn time_series_takes_the_shortest() {
        let t = today();
        let w = window(Period::D7, 0, t, None);
        let page = |ms| StatsGame { kind: 1, elapsed_ms: Some(ms), ..game(t, Some(3), 120, true) };
        let games = [page(90_000), page(70_000), game(t, Some(3), 100, true)];
        assert_eq!(series(&games, 3, &w, Metric::Time)[6], Some((70_000.0, 80_000.0)));
    }

    #[test]
    fn time_played() {
        let t = today();
        let w = window(Period::D7, 0, t, None);
        let page = StatsGame { kind: 1, elapsed_ms: Some(30_000), clef: 1, ..game(t, Some(1), 3, true) };
        assert_eq!(time_played_ms(&page), 30_000);
        assert_eq!(time_played_ms(&game(t, None, 3, true)), 120_000);
        let grand = StatsGame { clef: 2, ..game(t, None, 3, true) };
        let games = [page, game(t, Some(2), 3, true), grand, game(t - 1, None, 3, true), game(t + 3, None, 3, true)];
        let total = super::time_played(&games, &w);
        assert_eq!((total[6], total[5]), ([120_000, 30_000, 120_000], [120_000, 0, 0]));
        assert_eq!(total[..5].iter().flatten().sum::<i64>(), 0);
    }

    #[test]
    fn note_stats_follow_preset_and_window() {
        let t = today();
        let w = window(Period::D7, 0, t, None);
        let mut notes = [Tally::default(); NOTES];
        notes[16] = Tally { seen: 4, wrong: 1, ms_sum: 3000, ms_n: 3 }; // one note passed unanswered: an error, no time
        notes[20] = Tally { seen: 1, wrong: 1, ms_sum: 900, ms_n: 1 };
        let g = |day, preset| StatsGame { notes, ..game(day, preset, 0, false) };
        let games = [g(t, Some(1)), g(t - 6, Some(1)), g(t, Some(2)), g(t - 7, Some(1)), g(t + 1, Some(1))];
        let s = note_stats(&games, 1, &w);
        assert_eq!(s[16], (Some(1000.0), Some(0.25)));
        assert_eq!(s[20], (Some(900.0), Some(1.0)));
        assert!(s.iter().enumerate().all(|(i, x)| [16, 20].contains(&i) || *x == (None, None)));
        assert_eq!(note_stats(&games, 9, &w), [(None, None); NOTES]);
        let seen_only = StatsGame { notes: [Tally { seen: 2, wrong: 2, ..Default::default() }; NOTES], ..game(t, Some(5), 0, true) };
        assert_eq!(note_stats(&[seen_only], 5, &w)[3], (None, Some(1.0)));
    }
}
