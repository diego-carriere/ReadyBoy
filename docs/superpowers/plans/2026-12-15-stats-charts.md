# Stats screen: Progress tab with charts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a "Progress" tab to the Stats screen: a preset drop-down, a period selector with ◀ ▶ arrows, a max/mean score chart for the preset (two charts for a page preset) and a time-played histogram for all games.

**Architecture:** Pure logic (dates, windows, buckets, aggregation, `Progress` state) in a new headless-tested `src/stats.rs`; chart geometry helpers and drawing in a new `src/charts.rs`; a hand-drawn drop-down in `src/ui.rs`; one new `Db::stats_data` query read once when the Stats screen opens; the tab itself (`progress_tab`) in `src/main.rs` next to `history_tab`. An abandoned stream game starts saving its played time in `games.elapsed_ms`.

**Tech Stack:** Rust, macroquad 0.4.16 (hand-drawn widgets, no built-in UI), rusqlite (bundled). No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-15-stats-charts-design.md` (also read `docs/superpowers/specs/2026-12-03-presets-stats-design.md` for the Stats/tab mechanism and `docs/superpowers/specs/2026-12-14-responsive-layout-design.md` for layout by width).

## Global Constraints

- Everything in the project (code, comments, texts, docs, file names, commit messages) is English. Reply to the user in French.
- No new dependency; no macroquad built-in UI; no game-rule change; `Game`/`PageGame`/`Metronom` rules untouched (Task 4 only adds an accessor).
- Dates are SQLite's local days: no date crate, no `chrono`.
- The frame loop never queries the database: data is read once when the Stats screen opens.
- Period `7 d | 30 d | 90 d | 365 d | All`, default 30 d; grouping 7 d and 30 d by day, 90 d by week (Monday–Sunday, 13 weeks), 365 d and All by month (12 months; All from the first game's month to the current month).
- The drop-down lists presets only (no custom games), in `id` order; time played counts all games (every preset, custom, finished and abandoned).
- Time played of a game = `elapsed_ms` if present, else `duration_ms` if finished, else 0.
- Run `cargo` as `export PATH="$HOME/.cargo/bin:$PATH" &&` if it is not found. `cargo test` and `cargo clippy --all-targets` must stay warning-free.
- **No commit unless the user asks** (standing rule; the user commits). Each task therefore ends with a checkpoint, not a commit.
- Work in a separate worktree on branch `stats` created from `main` (Task 0). `main` reads Escape with `is_key_pressed(KeyCode::Escape)`; the `android` branch wraps it as `platform::escape_pressed()`: use `is_key_pressed(KeyCode::Escape)` here (the merge turns it into the wrapper).
- Interface sizes in `unit()` units (1.0 = 1280×720 mock-up); text through `ui::text*` helpers (minimum `MIN_TEXT_PX`).

## Review Focus

1. A value of 0 everywhere (every finished game scored 0, or no time played): `nice_ticks` must not divide by zero or draw NaN; the chart shows "No games in this period" when no bucket has data. Tests in Tasks 3 and 5.
2. A game dated after today (clock or time zone changed): ignored by every window, no panic, not counted. Test in Task 2.
3. A window straddling a month end, a year end or a leap day (weeks across 2026-12/2027-01, 365 d on 2028-02-29): buckets stay contiguous and aligned. Tests in Task 2.
4. No preset at all (all deleted): drop-down inert, score area says "No preset", the time-played chart still draws. Test in Task 2 (`Progress`), check in Task 7.
5. Narrow window (below 960 units of content width): the controls wrap onto two rows without overlap, at any width down to 300 units. Test in Task 5.

---

### Task 0: Worktree and baseline

**Files:** none (environment).

- [ ] **Step 1:** From the main checkout run `git worktree add ../ReadyBoy-stats -b stats main`; copy `docs/superpowers/specs/2026-12-15-stats-charts-design.md` and this plan into the same paths of the worktree (they are untracked in the `android` checkout).
- [ ] **Step 2:** In the worktree run `export VOSK_LIB_DIR=/home/mokou/projects/perso/ReadyBoy/vendor/libvosk` (git-ignored static library; the worktree has none) then `cargo test`. Expected: all tests pass (baseline). All later commands run in the worktree with that variable set.

### Task 1: Date helpers (`src/stats.rs`, new)

**Files:**
- Create: `src/stats.rs` (add `mod stats;` in `src/main.rs`)
- Test: `#[cfg(test)] mod tests` in `src/stats.rs`

**Interfaces:**
- Produces (all `pub`, pure; a "day" is an `i64` count of days since 1970-01-01):
  - `fn days_from_civil(y: i32, m: u32, d: u32) -> i64`
  - `fn civil_from_days(day: i64) -> (i32, u32, u32)`
  - `fn weekday(day: i64) -> u32` (0 = Monday … 6 = Sunday)
  - `fn month_start(day: i64) -> i64` (first day of the month containing `day`)
  - `fn add_months(day: i64, n: i32) -> i64` (first day of the month `n` months from `day`'s month, `n` may be negative)

- [ ] **Step 1: Write the failing tests** in `stats.rs`: `days_from_civil(1970,1,1) == 0`; `days_from_civil(2000,3,1) - days_from_civil(2000,2,28) == 2` (leap) and `days_from_civil(1900,3,1) - days_from_civil(1900,2,28) == 1`; round trip `civil_from_days(days_from_civil(y,m,d))` for every day from -1000 to 30000; `weekday(0) == 3` (a Thursday); `weekday(days_from_civil(2026,12,15)) == 1` (Tuesday); `month_start(days_from_civil(2026,12,15)) == days_from_civil(2026,12,1)`; `add_months(days_from_civil(2026,12,15), 1) == days_from_civil(2027,1,1)`; `add_months(days_from_civil(2026,1,31), -2) == days_from_civil(2025,11,1)`.
- [ ] **Step 2:** `cargo test stats::` → fails to compile (functions missing).
- [ ] **Step 3:** Implement with the civil-from-days / days-from-civil integer algorithm (Howard Hinnant's), no floating point.
- [ ] **Step 4:** `cargo test stats::` → pass.
- [ ] **Step 5 (checkpoint):** `cargo test && cargo clippy --all-targets` clean.

### Task 2: Periods, windows, labels and `Progress` state (`src/stats.rs`)

**Files:**
- Modify: `src/stats.rs`
- Test: `src/stats.rs` tests

**Interfaces:**
- Consumes: Task 1 helpers; `crate::db::Preset` (`id: i64`, `name: String`, `settings: Settings`, `Clone`), `crate::game::PAGE`.
- Produces:
  - `#[derive(Clone, Copy, PartialEq, Debug)] enum Period { D7, D30, D90, D365, All }` with `const ALL: [Period; 5]` (in that order).
  - `#[derive(Clone, Copy, PartialEq, Debug)] enum Grain { Day, Week, Month }`.
  - `struct Bucket { first: i64, last: i64 }` (inclusive days). `struct Window { grain: Grain, buckets: Vec<Bucket>, older: bool, newer: bool }`.
  - `fn window(period: Period, back: u32, today: i64, first_game: Option<i64>) -> Window`. `back` = number of whole windows before the present. Day grains: `n` consecutive one-day buckets ending at `today - n*back` (`n` = 7 or 30). D90: 13 Monday-aligned weekly buckets whose last bucket is the week of `today - 91*back`, ending `min(monday+6, today)`. D365: 12 monthly buckets, last = the month of `add_months(today, -12*back)`, ending `min(month end, today)`. All: months from `first_game`'s month (current month if `None`) to today's month; `back` ignored. `newer = back > 0` (false for All); `older = first_game < first bucket's first` (false for All and for `None`). Buckets are contiguous.
  - `fn bucket_label(w: &Window, i: usize, months: &[&str; 12]) -> String`: Day → day of month ("15"); Week → month and day of its Monday ("Dec 14"); Month → month name ("Dec").
  - `fn range_label(w: &Window, months: &[&str; 12]) -> String`: Day/Week → "Nov 16 – Dec 15" (first and last day of the window); Month → "Jan 2026 – Dec 2026".
  - `struct StatsGame { day: i64, preset: Option<i64>, kind: u8, score: i32, finished: bool, elapsed_ms: Option<i64>, duration_ms: i64 }`; `struct StatsData { today: i64, games: Vec<StatsGame> }` (Task 3 fills them).
  - `struct Progress { data: Option<StatsData>, presets: Vec<Preset>, selected: usize, period: usize, back: u32, menu: bool, first_day: Option<i64> }` with `fn new(data: Option<StatsData>, presets: Vec<Preset>, selected: Option<i64>) -> Progress` (picks the preset with that id, else the first; period index 1 = 30 d, `back` 0, `menu` false, `first_day` = smallest game day), `fn preset(&self) -> Option<&Preset>`, `fn period(&self) -> Period`, `fn set_period(&mut self, i: usize)` (resets `back` to 0), `fn go(&mut self, older: bool, w: &Window)` (moves `back` by one only when `w.older` / `w.newer` allows), `fn window(&self) -> Option<Window>` (`None` without data).

- [ ] **Step 1: Write the failing tests** with `today = days_from_civil(2026,12,15)` (a Tuesday) and `first = Some(today - 400)`:
  - D7/back 0: 7 one-day buckets, `buckets[0].first == today-6`, `last().last == today`, `newer == false`, `older == true`; back 1: last bucket day `today-7`, `newer == true`. D30: 30 buckets.
  - D90/back 0: 13 buckets, every `first` is a Monday (`weekday == 0`), last bucket `{Monday 2026-12-14, today}`, previous `{2026-12-07, 2026-12-13}`; back 1: last bucket is the full week of `today-91` (`last == first + 6`). Across the year end: with `today = 2027-01-06`, buckets stay contiguous and one has `first == 2026-12-28`.
  - D365/back 0: 12 buckets, first `2026-01-01..2026-01-31`, last `2026-12-01..today`; back 1: `2025-01` … `2025-12` ending `2025-12-31`. With `today = 2028-03-10`, the February bucket ends `2028-02-29`.
  - All: months from the first game's month to today's; `first_game == None` → one bucket; `older == newer == false`.
  - For every period and `back` 0..3, buckets are contiguous (`b[i+1].first == b[i].last + 1`) except that the last may be clipped to today.
  - `older == false` when `first_game` lies inside the window.
  - Labels: `bucket_label` Day "15", Week "Dec 14", Month "Dec"; `range_label` D30/back 0 `"Nov 16 – Dec 15"`; D365/back 0 `"Jan 2026 – Dec 2026"`.
  - `Progress`: `new` with `Some(id)` selects it; unknown id or `None` selects index 0; empty `presets` → `preset() == None` and no panic; `set_period` resets `back`; `go(true, &w)` does nothing when `w.older == false`; `go(false, &w)` does nothing at `back == 0`; `first_day` is the plain minimum of the game days.
- [ ] **Step 2:** `cargo test stats::` → fails.
- [ ] **Step 3:** Implement the signatures above. Week alignment: `monday = day - weekday(day)`.
- [ ] **Step 4:** `cargo test stats::` → pass.
- [ ] **Step 5 (checkpoint):** `cargo test && cargo clippy --all-targets` clean (`#[allow(dead_code)]` is not needed once Task 6 uses everything; if clippy flags unused items before then, wait for Task 6 to judge).

### Task 3: Aggregation (`src/stats.rs`)

**Files:**
- Modify: `src/stats.rs`
- Test: `src/stats.rs` tests

**Interfaces:**
- Consumes: Task 2 types.
- Produces:
  - `#[derive(Clone, Copy, PartialEq, Debug)] enum Metric { Score, Time }`.
  - `fn series(games: &[StatsGame], preset: i64, w: &Window, metric: Metric) -> Vec<Option<(f64, f64)>>`: one entry per bucket, `(best, mean)`, `None` when no qualifying game. Only finished games of that preset qualify. `Score`: best = max score, mean = mean score. `Time`: best = shortest `elapsed_ms`, mean = mean `elapsed_ms` (games without `elapsed_ms` skipped), in milliseconds.
  - `fn time_played_ms(g: &StatsGame) -> i64` (rule in Global Constraints).
  - `fn time_played(games: &[StatsGame], w: &Window) -> Vec<i64>`: total ms per bucket, all games.

- [ ] **Step 1: Write the failing tests** (small hand-built `Vec<StatsGame>` over a D7 window): max and mean over two finished games of preset 1 on the same day (e.g. scores 40 and 60 → `Some((60.0, 50.0))`); an abandoned game and a game of preset 2 do not change preset 1's series; a bucket with only abandoned games is `None`; every finished game scoring 0 gives `Some((0.0, 0.0))`; page Time series picks the minimum; `time_played_ms`: `Some(90_000)` elapsed → 90 000, finished stream with `None` elapsed → its `duration_ms`, abandoned with `None` → 0; `time_played` sums preset 1, preset 2 and custom (`preset: None`) games, finished and abandoned, in the same bucket; a game with `day = today + 3` is counted nowhere (`time_played` all zeros, `series` all `None`).
- [ ] **Step 2:** `cargo test stats::` → fails.
- [ ] **Step 3:** Implement; locate a game's bucket with a private `fn bucket_of(w: &Window, day: i64) -> Option<usize>`.
- [ ] **Step 4:** `cargo test stats::` → pass.
- [ ] **Step 5 (checkpoint):** `cargo test && cargo clippy --all-targets` clean.

### Task 4: Data source: `Db::stats_data` and played time of abandoned stream games

**Files:**
- Modify: `src/db.rs` (new method + tests), `src/game.rs` (`Game::played_ms` + test), `src/main.rs:322` (`record`)
- Test: `src/db.rs` and `src/game.rs` test modules

**Interfaces:**
- Consumes: `StatsGame`, `StatsData` (Task 2).
- Produces:
  - `Db::stats_data(&self) -> Option<StatsData>`: `None` when saving is disabled or the query fails (use the existing `logged`). Query: per game, ordered by `started_at, id`, `CAST(strftime('%s', date(started_at, 'unixepoch', 'localtime')) AS INTEGER) / 86400` as `day`, plus `preset_id, kind, score, finished, elapsed_ms, duration_ms`; `today` from `CAST(strftime('%s', date('now', 'localtime')) AS INTEGER) / 86400` on the same connection.
  - `Game::played_ms(&self) -> f64`: real time played = `elapsed_ms() - wrong * PENALTY_MS` where `wrong` counts answers with `!correct && key.is_some()` (the clock `elapsed_ms()` includes the 3 s penalties), clamped to `0..=settings.duration_ms`.

- [ ] **Step 1: Write the failing tests.** `db.rs` (use the existing `memory()`, `rec`/`played` helpers): save games at `started_at = 86400*10 + 43200` (noon UTC: the same local day in any time zone within ±11 h) with preset 1, a custom one and an abandoned one with `elapsed_ms: Some(30_000)` → `stats_data()` returns them in order with `day == 10`, the right `preset`, `kind`, `score`, `finished`, `elapsed_ms`, `duration_ms`, and `today > 20_000`; `Db::disabled().stats_data()` is `None`; saving an abandoned stream game with `elapsed_ms: Some(..)` leaves `db.best(..)` and `db.history(..)` record flags unchanged. `game.rs` (use the helpers of the existing tests that drive a game with a wrong answer): after ticking to 10 s with one wrong answer, `elapsed_ms() == 13_000.0` and `played_ms() == 10_000.0`; with no answer they are equal.
- [ ] **Step 2:** `cargo test db:: game::` → fails.
- [ ] **Step 3:** Implement `Db::stats_data` and `Game::played_ms`. In `main.rs` `record`, set `elapsed_ms: (!finished).then(|| g.played_ms() as i64)` (finished stream games keep `NULL`, as the spec says).
- [ ] **Step 4:** `cargo test` → pass.
- [ ] **Step 5 (checkpoint):** `cargo clippy --all-targets` clean.

### Task 5: Chart geometry and drawing (`src/charts.rs`, new) and the drop-down (`src/ui.rs`)

**Files:**
- Create: `src/charts.rs` (add `mod charts;` in `src/main.rs`)
- Modify: `src/ui.rs` (drop-down widget, two series colours)
- Test: tests in both files (pure functions only; drawing is checked in Task 7)

**Interfaces:**
- Produces in `charts.rs`:
  - `fn nice_ticks(max: f64, target: usize) -> (f64, f64)`: `(step, top)` with `step` in {1, 2, 5}×10ⁿ, `top` a multiple of `step` ≥ `max`, about `target` steps; `max <= 0` → `(1.0, 1.0)`.
  - `fn label_stride(n: usize, label_w: f32, plot_w: f32) -> usize`: every k-th x label so none overlap (≥ 1).
  - `fn time_unit(max_ms: f64) -> f64`: 60 000 below 3 h, else 3 600 000.
  - `struct ControlsLayout { menu: Rect, period: Rect, prev: Rect, range: Rect, next: Rect, bottom: f32 }` and `fn controls_layout(area: Rect, u: f32) -> ControlsLayout`: one row (menu 220u, period selector 5×80u, arrows 44u around a 200u range label, gaps 16u) when `area.w / u >= 960.0`; otherwise two rows (menu + arrows/range on the first, period selector full width on the second). `bottom` = lowest edge of the controls. Rows 40u high.
  - `fn chart_rects(area: Rect, n: usize, u: f32) -> Vec<Rect>`: `n` equal-height charts stacked in `area`, 16u apart.
  - `fn draw_lines(f: &Fonts, r: Rect, title: &str, legend: [(&str, Color); 2], series: &[Option<(f64, f64)>], x_labels: &[String], y_unit: f64, y_label: &dyn Fn(f64) -> String, empty: &str, u: f32)`: SURFACE frame, title, legend; y axis from 0 with `nice_ticks(max / y_unit, 4)` gridlines and labels (`y_label` receives the tick in `y_unit`s); x labels every `label_stride`; best line in `ACCENT`, mean line in `SERIES_MEAN`; a dot per bucket with data; **no line segment across a `None` bucket**; all `None` → `empty` centred.
  - `fn draw_bars(f: &Fonts, r: Rect, title: &str, values: &[f64], x_labels: &[String], y_unit: f64, y_label: &dyn Fn(f64) -> String, empty: &str, u: f32)`: same frame and axes, one bar per bucket in `SERIES_TIME` (zero-height for 0), all zero → `empty`.
- Produces in `ui.rs`:
  - `const SERIES_MEAN: Color = rgb(0x5b, 0xa4, 0xf0)`, `const SERIES_TIME: Color = rgb(0x4f, 0xc3, 0xa1)` (readable on `BG`/`SURFACE`; adjust only for contrast).
  - `fn dropdown_rects(button: Rect, n: usize, row_h: f32, bounds: Rect) -> Vec<Rect>`: the list opens under `button`, one column of `n` rows `button.w` wide; when it would pass `bounds.bottom()` it uses several side-by-side columns, shifted left so it stays inside `bounds`.
  - `fn dropdown_button(f: &Fonts, m: Mouse, r: Rect, label: &str, u: f32) -> bool` (draws the label and a drawn ▾ triangle; true on click, fires on release like the other widgets).
  - `enum Drop { Pick(usize), Close }` and `fn dropdown_list(f: &Fonts, m: Mouse, button: Rect, items: &[&str], selected: usize, bounds: Rect, escape: bool, u: f32) -> Option<Drop>`: draws the list; a release on an item → `Pick`; Escape or a release elsewhere (the button included) → `Close`. The caller only calls it when the list was open **at the start of the frame**, so the click that opened it never closes it.

- [ ] **Step 1: Write the failing tests.** `nice_ticks(0.0, 4) == (1.0, 1.0)`; `nice_ticks(37.0, 4)` gives a step in {10, 20} with `top >= 37`; `nice_ticks(100.0, 4).1 >= 100.0`; `label_stride(30, 24.0, 300.0) >= 2` and `label_stride(7, 24.0, 600.0) == 1`; `time_unit(2.0 * 3_600_000.0) == 60_000.0`, `time_unit(5.0 * 3_600_000.0) == 3_600_000.0`; `controls_layout` for `area.w / u` in 300, 600, 959, 960, 1232 (u = 1): every rect inside `area`, none overlapping another, `period` as wide as five 80u segments fit or shrinks to the width, `bottom` ≥ every rect's bottom; `chart_rects` returns `n` rects inside `area` that do not overlap (n = 0, 1, 3); `dropdown_rects`: 9 items under a button with room → one column, all inside `bounds`, none overlapping; 16 items with little room below → several columns, count 16, all inside `bounds`.
- [ ] **Step 2:** `cargo test charts:: ui::` → fails.
- [ ] **Step 3:** Implement the pure functions first, then the drawing functions and the widget (text through `ui::text*`, rectangles with `draw_rectangle`, lines with `draw_line`).
- [ ] **Step 4:** `cargo test` → pass.
- [ ] **Step 5 (checkpoint):** `cargo clippy --all-targets` clean (unused-item warnings are judged after Task 6).

### Task 6: The Progress tab

**Files:**
- Modify: `src/main.rs` (`StatsTab`, `STATS_TABS`, `Stats`, `stats_screen`, new `progress_tab`/`progress_list`), `src/start.rs:485` (build `Screen::Stats`), `src/i18n.rs`
- Test: `cargo test` (existing tests keep passing; `history_columns` unchanged) plus Task 7's run

**Interfaces:**
- Consumes: everything from Tasks 2–5; `Db::presets()`, `Db::stats_data()`, `start.selected`.
- Produces: `StatsTab::{History, Progress}`, `STATS_TABS: [StatsTab; 2]`, `Stats { tab: usize, history: History, progress: Progress }`; `Tr` fields `stats_tabs: [&'static str; 2]` (`["History", "Progress"]`), `periods: [&'static str; 5]` (`["7 d", "30 d", "90 d", "365 d", "All"]`), `score_title: "Score"`, `right_answers: "Right answers"`, `time_title: "Time"`, `time_played: "Time played (all games)"`, `legend_max: "max"`, `legend_mean: "mean"`, `legend_best: "best"`, `no_games: "No games in this period"`, `no_preset: "No preset"`, `progress_unavailable: "Stats unavailable"`.

- [ ] **Step 1:** `i18n.rs`: add the fields above (type of `stats_tabs` becomes `[&str; 2]`). `start.rs`: where `Screen::Stats(...)` is built, add `progress: Progress::new(db.stats_data(), db.presets(), st.selected)`.
- [ ] **Step 2:** `stats_screen`: at the start of the frame compute `menu_open = tab is Progress && st.progress.menu`; use `m = if menu_open { Mouse::NONE } else { Mouse::now() }` for the tab bar, the Home button and the tab content; Escape goes Home only when `!menu_open` (an Escape that closes the list never leaves the screen). Draw the content, then the existing background covers, **then** `progress_list` last so the list sits over the charts and the covers.
- [ ] **Step 3:** `fn progress_tab(a: &Assets, tr: &Tr, p: &mut Progress, area: Rect, m: Mouse)`: `controls_layout(area, u)`; the drop-down button (label = preset name, or `tr.no_preset` and inert when there is no preset) toggles `p.menu`; `segmented` over `tr.periods` → `p.set_period`; two arrow buttons "◀" "▶" (drawn dim and inert when `w.older` / `w.newer` is false; the UI font has no such glyphs: draw them as triangles like `draw_star`) → `p.go(..)`; the range label from `range_label`. Charts in `chart_rects` below `controls.bottom`: a stream preset → `[score (Metric::Score, y_unit 1.0), time played]`; a page preset (`settings.kind == PAGE`) → `[right answers (Metric::Score), time (Metric::Time, y_unit 1000.0, labels via the existing `time_label(v * 1000.0)`), time played]`; no preset → "No preset" in place of the score charts, time played still drawn; `data == None` → `progress_unavailable` centred in `area`. Time played uses `time_unit(max)` and labels "{v} min" / "{v} h". X labels come from `bucket_label`.
- [ ] **Step 4:** `fn progress_list(...)`: only when `menu_open`; `dropdown_list` with the preset names; `Pick(i)` sets `p.selected = i` and closes (period and `back` kept), `Close` closes; the list is anchored on the same `controls_layout(area, u).menu` rect.
- [ ] **Step 5:** `cargo test && cargo clippy --all-targets` → clean (all Task 2–5 items are now used).
- [ ] **Step 6 (checkpoint):** `cargo build --release`.

### Task 7: Check in the real app, then document

**Files:**
- Modify: `CLAUDE.md` (surgical `Edit`s only), nothing else.

- [ ] **Step 1:** Prepare a scratch data directory (never the real database): `export XDG_DATA_HOME=<scratchpad>/xdg`, run `target/release/readyboy` once under Xvfb so the schema exists, quit, then seed games with a `python3 -I` script using `sqlite3`: ~120 days of games over presets 1 and 4, some days empty, some abandoned (with and without `elapsed_ms`), some custom, a page preset (insert one with `kind = 1`) with finished games having `elapsed_ms`, and one game dated tomorrow. Follow the Xvfb + XTest recipe in `CLAUDE.md`.
- [ ] **Step 2:** Screenshot each case at 1280×720 and check against the spec: History and Progress tabs; the drop-down opens, picks, and closes with a click outside and with Escape (Escape then **stays** on Stats; a second Escape returns Home); each period (7 d, 30 d, 90 d by week, 365 d and All by month); ◀ ▶ moving by one window and greying at both ends (and in All); a page preset shows three charts; a preset without games shows "No games in this period" in the score chart while time played still draws; no preset (delete all presets on the scratch database) shows "No preset"; a window around 700×500 wraps the controls onto two rows without overlap; the future-dated game appears nowhere.
- [ ] **Step 3:** Fix what the screenshots show (sizes, colours, label overlap) and re-run `cargo test && cargo clippy --all-targets`.
- [ ] **Step 4:** `CLAUDE.md`, by `Edit`: in the architecture list add `src/stats.rs` (pure dates, windows, aggregation, `Progress`) and `src/charts.rs` (geometry helpers and chart drawing); extend the `src/main.rs` Stats screen sentence (two tabs `History` and `Progress`), the `src/db.rs` line (`Db::stats_data`, abandoned stream games now save `elapsed_ms`) and the `src/ui.rs` widget list (`dropdown_*`). Keep it English.
- [ ] **Step 5 (checkpoint):** report to the user (in French): what was built, the screenshots, the commands run, and that nothing is committed.
