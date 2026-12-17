# Stats screen: Progress tab with charts (design)

Date: 2026-12-15. Status: approved by the user.

## Context

The Stats screen has one tab, History (the list of games). The 2026-12-03 presets spec built it with a tab
mechanism (`STATS_TABS`, `segmented` bar that shows once there are two tabs) and deferred charts as "a later
data-viz feature". This is that feature. The player is a single person who wants to see **both whether they
improve and how regularly they practise**.

## Goals

- Second tab **"Progress"** beside "History" (my *call* for the name: the screen is already titled "Stats").
- In Progress: a **preset drop-down** (every preset, in `id` order), a **period selector** and **◀ ▶ arrows**,
  then the charts:
  - **Score chart** of the selected preset: max and mean per bucket (finished games only).
    A **page** preset gets **two charts**: right answers (max and mean) and time (best = shortest, and mean).
  - **Time played histogram**: total time per bucket, **all games** (every preset, custom games, finished and
    abandoned). The drop-down does not change it (user's choice: regularity is about all practice).
- Period (user's choice): `7 d | 30 d | 90 d | 365 d | All`, default 30 d. **Grouping is automatic**:
  7 d and 30 d by day, 90 d by week (Monday–Sunday, 13 weeks), 365 d and All by month (12 months; All from
  the month of the first game ever to this month). **◀ ▶ move by one whole window**; ▶ is greyed at the present,
  ◀ greyed once the window reaches the first game; both greyed in All. The date range shows between the
  arrows ("Nov 16 – Dec 15", months as "Jan 2026 – Dec 2026"). Changing the period resets to the present;
  changing the preset keeps period and position.

## Non-goals and anti-goals

- No custom games in the drop-down (mixed settings: a mean would mean nothing). *call*
- No tooltips or hover values (would not work by touch on Android); axis labels carry the values. No
  zoom, no export, no remembered tab/period/preset between launches (the screen opens on History, as today).
- No new dependency, no macroquad built-in UI, no game-rule change.
- Anti-goal: the frame loop querying the database (the data is loaded once when the screen opens).
- Anti-goal: an Escape that closes the drop-down also leaving the screen (decide once at frame start, like
  `start::key_action`).

## Approaches (user picked 1)

1. **Chosen: load once, bucket in Rust.** When the Stats screen opens, one query reads every game's local day,
   preset, kind, score, finished, elapsed and duration. Pure functions bucket and aggregate them. Changing
   preset/period/position never touches the database; bucketing is unit-testable; matches how History is built.
2. One SQL `GROUP BY` per change: less Rust, but database work during the UI and week/month logic in SQL.
3. Dropped: a running totals table updated at each save (too heavy for one player's volume).

## Data

- **Time played of a game:** `elapsed_ms` when present; else `duration_ms` when finished; else 0.
  - Page games: `elapsed_ms` is already saved (finished and abandoned).
  - **Change:** an abandoned **stream** game now saves `elapsed_ms` = the wall-clock time actually played
    (monotonic ms from start to abandon, not `Game::elapsed_ms`, whose clock includes the 3 s penalties),
    capped at `duration_ms`. Finished stream games keep `elapsed_ms` NULL. This is safe: `Db::best` and the
    history record flag only read finished games, and stream history rows never show `elapsed_ms`.
  - Old abandoned stream games (before this change) count 0 (few: the database was reset on 2026-12-03).
- **Query** (`Db::stats_games() -> Option<Vec<StatsGame>>`, `None` when saving is disabled → "Stats
  unavailable", like History): per game the **local day** as an integer day number computed by SQLite
  (`'unixepoch', 'localtime'`, e.g. days since 1970-01-01 of the local date), `preset_id`, `kind`, `score`,
  `finished`, `elapsed_ms`, `duration_ms`. Today's local day number comes from the same query/connection
  (`'now', 'localtime'`), so all dates use SQLite's local time.
- Pure date helpers in Rust: day number → (year, month, day, weekday) (civil-from-days algorithm), week start
  (Monday), month index. No date crate.
- A preset's games all have its kind ("set" deletes them when settings change), so the preset's kind decides
  one or two score charts.

## Screen

```
 Stats                                          [Home]
 [ History | Progress ]
 [easy G        v]   [7 d|30 d|90 d|365 d|All]  < Nov 16 – Dec 15 >
 ┌ Score ────────────────────── ● max  ○ mean ┐
 │      ●──●     ●──●                           │   page preset: two charts,
 │  ○──○   ○   ○    ○                           │   right answers and time
 └─────────────────────────────────────────────┘
 ┌ Time played (all games) ────────────────────┐
 │  ▇  ▃     ▇ ▅                               │
 └─────────────────────────────────────────────┘
```

- **Drop-down** (new widget in `ui.rs`, hand-drawn): a button with the preset name and a drawn ▾; a click
  opens the list under it, drawn last over the charts; a click on an item selects it; a click outside or
  Escape closes it. While open, every other widget gets `Mouse::NONE`. Opens on the start screen's selected
  preset (`Start.selected`, passed when building `Screen::Stats` in `start.rs`), else the first preset. With
  no preset at all, the drop-down is inert and the score area says so. A list too tall for the window uses
  two columns (*call*; 16 presets max).
- **Period**: existing `segmented`. **Arrows**: two small buttons, greyed when inactive.
- **Charts** (drawn by code in `main.rs` or a new `src/charts.rs`, builder's choice): a SURFACE frame with a
  title and a legend; y axis from 0 with 3–5 round gridlines and labels (score units, "m:ss" for page time,
  minutes or hours for time played); a few x labels (day numbers / week starts / month names, never
  overlapping). Score: max line in ACCENT, mean line in a second palette colour distinct on BG, a dot per
  bucket with data; **buckets without games show nothing and the line does not cross them** (gaps visible).
  Histogram: one bar per bucket, zero-height for empty buckets. Empty window: "No games in this period".
- **Layout**: charts share the height left under the controls (two or three charts). Narrow windows (below
  the controls' row width in units) put the drop-down on its own line, per the responsive-layout spec
  (`docs/superpowers/specs/2026-12-14-responsive-layout-design.md`: rearrange by width before shrinking).

## Texts (`i18n.rs`, English)

`stats_tabs: ["History", "Progress"]`, period labels, "Score", "Right answers", "Time", "Time played",
"max", "mean", "best", "No games in this period", "No preset", "Stats unavailable" (wording left to the builder).

## Branch

*call*: the `android` checkout holds uncommitted Android phase work in the same files (`main.rs`, `ui.rs`,
`start.rs`, `db.rs`). Build this on a new branch `stats` from `main` in a separate git worktree, so that work
is never touched; merging into `android` later will conflict in `stats_screen` (expected, resolved then).

## Tests (headless)

- Date helpers: day number ↔ civil date, weekday, leap years, year boundary.
- Bucketing: each period's buckets (count, Monday-aligned weeks, month boundaries), offsets ◀ ▶, arrow
  enablement (present, first game, All), All starting at the first game's month.
- Aggregation: max/mean on finished games only; page best = min time; time played rule (elapsed, duration,
  0); custom and other presets' games count in time played but not in the preset's score.
- Database: `stats_games` returns local day numbers and all fields; disabled database → `None`; an abandoned
  stream game saves `elapsed_ms`, a finished one NULL; best and record flag unchanged.
- Under Xvfb + XTest (CLAUDE.md, scratch `XDG_DATA_HOME` with seeded games): both tabs, drop-down open/select/
  Escape (stays on the screen), each period, arrows, a page preset (three charts), empty preset, 1280×720 and a
  narrow window.

## Notes chart (added later)

A "Notes" chart for any preset (stream or page), under the score (and time) chart and before the time played; from
960 units of width it shares a row with the time played. It follows the tab's filters: the preset and the whole
window (every bucket of the period, `back` windows before the present).

- Seven groups (Do..Si, octaves merged, `game::note_name`), two bars each: the mean response time (left, filled,
  left axis in seconds) and the share of errors (right, outlined with a translucent fill, right axis in %). Both
  axes have the same number of gridlines.
- Errors = wrong answers plus notes that passed the bar unanswered, over the notes shown; the time is the mean over
  the answers given, right or wrong. Abandoned games count. A note never shown has no bars.
- Colour: green to red (through the accent amber), relative to each measure: its best note of the seven is green,
  its worst red; all alike, all green. The legend shows the gradient and which bar is which. The tooltip of a note
  gives both figures.
- Data: `Db::stats_data` tallies `answers` per game and note name (`stats::Tally`); `stats::note_stats` sums them
  over the window; `charts::draw_note_bars` draws.

## Left to the builder

Exact sizes and colours within the palette, axis tick rounding, the drop-down's drawing, file placement of the
chart code and struct names.

## Verification

`cargo test`, `cargo clippy --all-targets` (warning-free), `cargo run --release` with a seeded scratch database
under Xvfb, screenshots of each case above.
