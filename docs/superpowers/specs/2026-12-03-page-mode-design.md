# Page mode (design)

Date: 2026-12-03. Status: awaiting the user's approval.

## Intent

Today every game is a *stream*: notes scroll along one staff for a set time. The user wants a second game **type**, *page*: a fixed page of sheet music fills the screen, no scrolling, no countdown. The player answers the notes in order; each answered note turns green (right) or red (wrong). The game ends when the last note is answered. The goal is to read a whole page of music, not to survive a clock.

## Goals

- A **Type** setting (`Stream` | `Page`) on the start screen, in its own row just above **Clef**. `Stream` stays the default and behaves exactly as today.
- A `Page` game: a fixed page, notes in order, green/red feedback, a live chronometer, a progress counter, a quit button.
- Results that fit a page game (right answers first, then time), stored in the database, shown in the end panel and in the history.
- Records kept per type: a page game never competes with a stream game.

## Non-goals and anti-goals

- No change to the stream rules, to `Game`, `Metronom` or the game rules the user already fixed (the standing rule: ask before changing game rules).
- No time penalty, no retry on a wrong note, no countdown in page mode.
- No per-window-size records: the page is the same for every window size.
- No other language, no new dependency, no macroquad built-in UI (see CLAUDE.md).
- Anti-goal: a page too small to read. Making the window big enough is part of the feature.

## Rules (all decided by the user unless marked "call")

- **Page size, fixed.** Clef G or F: 6 lines × 5 measures × 4 notes = **120 notes**. Clef G+F: 4 lines × 5 measures × 4 notes = **80 notes**; each G+F line holds two staves (G above F), a note goes on the staff it belongs to, as in stream.
- **Notes.** Generated with the same random walk as stream (`Notes::generate`), from the same settings: clef, note range (`low..=high`), interval. The whole page is generated when the game starts.
- **Answer.** A cursor sits on the first note and moves one note per answer. Right: the note turns green. Wrong: the note turns red at once and the cursor moves on (call, from "the note is red straight away": the cursor does not wait for the right key). No penalty. The cursor note keeps the stream's "current" highlight until answered.
- **Input.** Same as stream: mouse, keys `S D F G H J K`, voice. The mouse is ignored for the first 400 ms of a game; keys and voice are not. The sound plays as in stream (right: the note; wrong: the duck).
- **End.** After the last answer the game stops and the end panel shows. It looks like the stream's panel plus the time spent. Replay (Enter or button) starts a new page; Escape goes back to the start screen. Escape during a game abandons it, as today.
- **Chronometer.** Starts when the game starts, stops at the last answer, counts up, shown live as `m:ss` (call: tenths only in the end panel).
- **Score and best result.** Score = number of right answers. Ranking for "best for these settings": most right answers first, then shortest time. Best is among finished page games at exactly the same settings.
- **Settings hidden for page:** duration, speed and metronome (call: with no scrolling a tempo click has no role; the stored metronome setting is kept for stream, and no click plays in page mode). Interval, clef, level presets and the note range stay.

## Screens

Start screen: a **Type** segmented control (two segments, same widget as the clef row) above Clef. The rows below shift down or tighten (builder's call: the 1280×720 mock-up is full today, header ends at y = 72 and the Clef label starts at y = 80). In page mode the sliders row shows only Interval; the sound dialog is unchanged.

Page game screen (portrait-style, everything on the sides):

```
┌────────┬──────────────────────────┬────────┐
│ ‹ Quit │ 𝄞 ─ ● ● ● ●│● ● ● ●│…   │ [ Do ] │
│        │ 𝄞 ─ ● ● ● ●│● ● ● ●│…   │ [ Re ] │
│ 37/120 │ 𝄞 ─ …  (6 lines)        │ [ Mi ] │
│ 0:52   │ 𝄞 ─ …                    │  …     │
│        │ 𝄞 ─ …                    │ [ Si ] │
└────────┴──────────────────────────┴────────┘
```

- Left panel: quit button, progress `answered / total`, chronometer.
- Right column: the seven note buttons stacked, Do at the top to Si at the bottom (call), same `note_button` widget, same key hints.
- Centre: the page, barlines every 4 notes, one clef at the start of each line, bar at the end of the line.
- End panel: reuse the stream's, add the time; it also shows right answers out of the total and the best result.

## Window size

The page needs a much taller area than stream. On starting a page game, if the window is too small to show the page legibly, **request a bigger size or maximise the window**; the window stays that size afterwards (decided: "you find it at that size"). The target size comes from the minimum staff-line spacing wanted (builder's call; measure it on the real layout: at 1280×720 the 6 lines get about 6 to 8 px between staff lines, against about 36 px in stream), bounded by the monitor. If the monitor cannot give it, keep the largest possible size: the page stays playable, only smaller (call). Resizing during a game keeps the game (as in stream); the layout is a pure function of the window size.

## Data

- `Settings` gains the type (call: a small enum or a `u8`, `0` stream, `1` page, like `clef`). `Settings::clamped`, `Default`, `db::load_settings/save_settings` and the best-score queries take it into account. Records are per type.
- Schema: bump `PRAGMA user_version` to 2 with a migration, never destructive: add `kind INTEGER NOT NULL DEFAULT 0` and `elapsed_ms INTEGER` (NULL for stream) to `games`, and rebuild `games_by_settings` with `kind`. Old games are stream games. A failed migration disables saving, never crashes (existing rule in `db.rs`).
- Page games save every answer into `answers`, as stream does.
- `best` for page: order by `score DESC, elapsed_ms ASC`; for stream: unchanged. `history` rows carry the type and the time; the history screen shows both (builder's call on columns; the record flag follows the same ranking).

## Code shape (approach 3, chosen)

A separate `PageGame` that reuses the common parts and leaves `Game` untouched.

- `src/page.rs` (new, pure logic, no drawing, headless tests): `PageGame` with the fixed note list, the cursor, `press` / `apply_key` returning `(right, note)` like `Game::apply_key`, the answer log (`game::Answer`), the chronometer from `now_ms`, `finished`, and the page geometry in staff units (lines, measures, positions of the notes). `Notes` needs a way to produce `n` notes in order (builder's call: a small method, not a new generator).
- `src/staff.rs`: `draw_page` (staff lines, barlines, clefs, notes in green/red, the cursor highlight), in staff units like the rest.
- `src/main.rs`: `Screen::Page(Box<PageGame>)`, `page_screen()` following the same frame order as `game_screen` (apply the key, draw, then note buttons for mouse, keys and voice), `listens()` true while a page game runs, the end panel shared where possible, window resize request, the page layout function (like `game_layout`, with the side panels).
- `src/start.rs`: the Type row, the page variant of the sliders row and GO. Start launches `Screen::Game` or `Screen::Page` from `settings.kind`.
- `src/db.rs`, `src/i18n.rs` (English texts: type names, progress, time, end panel), `src/ui.rs` (reuse `segmented`, `note_button`).
- Docs: update `CLAUDE.md` (architecture, frame order, rules), `README.md`, the modernisation spec and its mock-ups; add the page mode to the rules section.

## Approaches considered

1. A fully separate module with nothing shared: stream untouched, but the end panel, the saving and the history get duplicated.
2. One `Game` with a mode flag: maximum reuse, but `visible()`, `tick()` and `Metronom` (the original's tested rules) fill with special cases, and a stream regression becomes likely.
3. **Chosen:** a separate `PageGame` reusing `Notes`, `Answer`, `Db::save_game`, the end panel and the widgets. Smallest change that keeps stream safe.

## Tests (headless, `cargo test`)

- `PageGame`: 120 notes for G and F, 80 for G+F; notes inside `low..=high` and on the right staff; right and wrong answers colour and advance the cursor; the game finishes exactly on the last answer; nothing is accepted after the end; the chronometer stops at the last answer.
- Ranking: more right answers beats a faster time; equal score, the shorter time wins; stream records unchanged.
- Database: migration from version 1 keeps old games as stream; page best and history; a newer or corrupt database still never crashes.
- Layout: the page layout stays finite and inside the window for odd sizes (like `game_layout_sane`).
- `cargo clippy --all-targets` stays warning-free; the stream behaviour stays as before.

## Left to the builder

The target window size and how to request it in macroquad; the start-screen row spacing; the page geometry constants (spacing between notes, measures and lines); the history columns; the exact end-panel layout; wording of the English texts; how the shared end panel is factored.

## Risks

- A page this dense may stay small on a small monitor; the user accepted that.
- The new layout is on the sides, unlike every other screen; check it on a resize and at several sizes with the Xvfb setup of CLAUDE.md.
- The schema migration is the only data-touching step: test it on a copy of a real database.
