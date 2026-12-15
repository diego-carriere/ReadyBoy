# Note Values (half and eighth notes) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Games draw half notes and beamed eighth-note pairs besides quarter notes, in shares set by three linked sliders (always 100 %), with new default shares for the built-in presets and three new "expert" presets.

**Architecture:** `Settings` gains `half` and `eighth` (percent, steps of 10; quarters are the rest). `Notes` draws a duration with each note, by half-bar slots so a half never crosses a barline and the shares are exact in expectation. The stream spaces notes by duration; the page places notes by beat in real 4/4 bars (120 notes kept, so the number of bars and lines varies). `staff.rs` draws hollow heads, flags and beams. Schema v4 stores the shares.

**Tech Stack:** Rust, macroquad 0.4.16, rusqlite. No new dependency.

**Spec:** this plan (no separate spec). Decisions taken with the user on 2026-12-15:
- Note values: quarter, half, eighth. Eighths always come in pairs (beamed); no dotted notes, no rests.
- Shares count notes (a pair = 2 notes), multiples of 10, total 100. Three linked sliders (quarter, half, eighth): moving one takes the difference from (or gives it to) the others, quarter first, then half, then eighth.
- The sliders sit in ONE compact cell ("Note values", three small one-line sliders stacked) in the 4th slider column, so the 16:9 start screen keeps its layout. In a page game the cell takes cell index 1 (duration and speed are hidden).
- Stream: spacing proportional to duration (quarter `SPACING` = 45, half 90, eighth 22.5).
- Page: still 120 notes (80 in G+F); notes placed by beat in 4/4 bars; as many lines as needed; the last bar may be incomplete; a pair is never cut (a last note that would open a pair becomes a quarter).
- Presets: easy 40 % half; medium 20 % half; hard 10 % half + 10 % eighth; new "expert G/F/G+F" = hard's range, 10 % half + 30 % eighth. Old records of updated presets may be lost (user OK).
- Scoring is unchanged: one answer per note, whatever its value.

## Global Constraints

- Everything written into the project is English (code, comments, UI, docs, commit messages).
- No new dependency.
- `cargo clippy --all-targets` stays warning-free; all tests stay headless.
- A corrupt or garbage database value must never crash: read through `narrow` and `Settings::clamped`.
- At 1280x720, 1366x768, 1920x1080 the start screen keeps today's arrangement (`start_unit == h / 720`, `flow(1232, 720).min_h == 720`).
- Commands need `export PATH="$HOME/.cargo/bin:$PATH" &&` if `cargo` is missing; `vendor/libvosk/libvosk.a` must exist (`tools/build_libvosk.sh`).

## Review Focus

1. 120th page note drawn as the first eighth of a pair → it must become a quarter (no dangling beam). Test in Task 3.
2. Extreme shares (100 % half, 100 % eighth, 0/50/50): the draw must still terminate and hit the shares; a 100 %-half page has 60 bars (12 lines) and its layout must stay sane. Tests in Tasks 2 and 3.
3. Garbage in the database (`half = 250`, `eighth = -5`, `half + eighth > 100`) → clamped settings whose shares sum to 100. Tests in Tasks 1 and 5.
4. Upgrade of a real v3 database: custom presets kept as quarter-only, renamed built-ins left alone, the three experts appended even past `MAX_PRESETS` (then "+" is simply disabled). Test in Task 5.
5. Stream frame hitch: the first note leaves the screen by more than its width → no panic, the offset catches up on the next frames. Test in Task 2.

---

### Task 1: Settings shares

**Files:**
- Modify: `src/game.rs` (`Settings`, `Default`, `same_game`, `clamped`, tests)
- Modify: `src/db.rs` tests only where a full `Settings { .. }` literal no longer compiles (`settings_round_trip`): add `half: 0, eighth: 0`

**Interfaces:**
- Produces: `Settings.half: u8`, `Settings.eighth: u8` (percent); `Settings::quarter(&self) -> u8` (= 100 − half − eighth); `Settings::with_share(self, i: usize, v: u8) -> Settings` (i: 0 quarter, 1 half, 2 eighth).

- [ ] **Step 1: Failing tests in `game.rs`**

```rust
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
```
Also extend `same_game_rules`: `!s.same_game(&Settings { half: s.half + 10, ..s })`, and the same for a page `p` (`eighth` differs). Update `settings_are_clamped`'s literals with `half`/`eighth` (input `half: 200, eighth: 9` → `half: 100, eighth: 0`).

- [ ] **Step 2: Run** `cargo test game::tests` → FAIL (no field `half`).

- [ ] **Step 3: Implement.** `Default`: `half: 40, eighth: 0` (the default settings are "easy G"). `clamped`: round each to the nearest 10 (`(v + 5) / 10 * 10`, saturating), `half ≤ 100`, `eighth ≤ 100 − half`. `same_game`: compare `half` and `eighth` for both kinds. `with_share`: set share `i` to `v.min(100)` (rounded to 10), then remove the excess (or add the deficit) to the other shares in the order quarter, half, eighth (skipping `i`), each kept within 0..=100; return `.clamped()`.

- [ ] **Step 4: Run** `cargo test` → PASS.

- [ ] **Step 5: Commit** `git commit -am "Add half and eighth note shares to the settings"`

---

### Task 2: Durations in the note queue and the stream

**Files:**
- Modify: `src/game.rs` (`Dur`, `Notes`, `Metronom::update`, `Game::visible`, `Game::tick`, `VisNote`, tests)

**Interfaces:**
- Consumes: `Settings.half`, `Settings.eighth`, `Settings::quarter()`.
- Produces:
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Dur { Quarter, Half, Eighth { first: bool } }` with `pub fn beats(self) -> f32` (1.0, 2.0, 0.5) and `pub fn ticks(self) -> u32` (eighths: 2, 4, 1).
  - `Notes::dur(&self, idx: i32) -> Option<Dur>`, `Notes::set_dur(&mut self, idx: i32, d: Dur)`. `Notes::get` keeps returning `(u8, bool)` (queue becomes `VecDeque<(u8, bool, Dur)>`).
  - `fn slot_odds(s: &Settings) -> (f32, f32)`: (probability a 2-beat slot is a half, probability a 1-beat event is an eighth pair).
  - `VisNote.dur: Dur`.
  - `Metronom::update(&mut self, pos: f32, now_ms: f64, first_w: f32) -> bool` (adds `first_w` instead of `spacing` on a wrap).

- [ ] **Step 1: Failing tests**

```rust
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
            if w[0] == (Dur::Eighth { first: true }) { assert_eq!(w[1], Dur::Eighth { first: false }); }
            if w[0] == Dur::Half { assert_eq!(t % 4, 0); }
            t += w[0].ticks();
        }
    }
}
```
Plus: `stream_spacing_follows_durations` (in `visible()`, `x[i+1] - x[i] == SPACING * dur[i].beats()`; and the last visible note is never a first eighth whose partner is missing: `visible` keeps going while the last pushed note is `Eighth { first: true }`); `wraps` and `stops_at_bar`/`speed_scales_scroll` updated to pass `45.0` as `first_w`; `wrap_adds_the_width_of_the_note_that_left` (`offset = 1.0`, `first_w = 22.5` → offset in (21.5, 22.5)); `hitch_does_not_panic` (one `tick` with `now_ms` + 10 s on an all-eighths game, then normal frames: no panic, `current` ≥ −1).

- [ ] **Step 2: Run** `cargo test game::tests` → FAIL.

- [ ] **Step 3: Implement.**
  - `slot_odds`: with shares `q, h, e` as fractions: `x = e / (2q + e)` (0 when `q + e == 0`), `k = 2(1 + x)`, `a = h·k / (1 − h + h·k)` (0 when `h == 0`).
  - `Notes` keeps `pending: VecDeque<Dur>` and `(a, x)`; when `pending` is empty it draws a slot with `gen_range(0.0, 1.0)`: `< a` → `[Half]`, else two 1-beat events, each `< x` → `[Eighth{first:true}, Eighth{first:false}]` else `[Quarter]`. `next()` pops one duration with each new note.
  - `visible()`: `x += SPACING * dur.beats()`; `VisNote { dur, .. }`.
  - `tick()`: on a wrap pass `SPACING * self.notes.dur(0).map_or(1.0, Dur::beats)` (the width of the note about to be removed).

- [ ] **Step 4: Run** `cargo test` → PASS.

- [ ] **Step 5: Commit** `git commit -am "Draw half notes and eighth pairs; space the stream by duration"`

---

### Task 3: The page in 4/4 bars

**Files:**
- Modify: `src/page.rs` (geometry by beat, `PageGame::starts`, tests)
- Modify: `src/main.rs` (`page_layout`, `page_fit`, `page_scroll`, `page_window_size`, `start_game`, `page_screen`, their tests)

**Interfaces:**
- Consumes: `Dur`, `Notes::dur`, `Notes::set_dur`.
- Produces (page.rs):
  - `NOTE_DX = 26.0` (a beat), `NOTE_X0 = 6.0`, `MEASURE_W = 112.0` (constant now, not `4 * NOTE_DX`), `TICKS_PER_BAR: u32 = 8`; `NOTES_PER_MEASURE` is removed.
  - `lines(bars: usize, m: usize) -> usize`, `page_h(clef: usize, m: usize, bars: usize) -> f32`, `note_pos(clef: usize, m: usize, bars: usize, tick: u32) -> (f32, f32)` (x = `LINE_X0 + (bar % m)·MEASURE_W + NOTE_X0 + (tick % 8)·NOTE_DX / 2`).
  - `PageGame::start(&self, i: usize) -> u32` (tick of note i, from a `starts: Vec<u32>` built in `new`), `PageGame::bars(&self) -> usize` (`end_tick.div_ceil(8)`), `PageGame::line_of(&self, i: usize, m: usize) -> usize`.
- Produces (main.rs): `page_layout(w, h, clef, bars, buttons, touch)`, `page_fit(.., bars, ..)`, `page_window_size(clef, bars, w, h)`, `page_scroll(line: usize, line_px, view_h, max_scroll)`.

- [ ] **Step 1: Failing tests (page.rs)**
  - `geometry` rewritten on ticks: for each clef, `m` in 1..=5, `bars` in [30, 42, 60]: `note_pos(clef, m, bars, 0) == (LINE_X0 + 6.0, top)`; `note_pos(.., 8 * m) ` is one line lower; every tick < `bars * 8` gives `x > LINE_X0`, `x + 14.0 < page_w(m)` and, inside its bar, `x + 11.0 < bar's right barline`; `page_w(MEASURES) == 606.0`; `lines(30, 5) == 6`, `lines(20, 5) == 4`.
  - `a_page_never_ends_on_half_a_pair`: build `PageGame` with `eighth: 100`, and with `half: 0, eighth: 50` over 200 seeds (`macroquad::rand::srand(seed)`): the last note is never `Eighth { first: true }`; `total()` unchanged (120 / 80).
  - `bars_follow_the_durations`: quarter-only (`half: 0`) page in G → `bars() == 30`; `half: 100` → `bars() == 60`; `starts` strictly increase by the previous note's `ticks()`.
- main.rs tests: `page_layout_sane` passes `bars` from [`page::total(clef) / 4`, 60]; the desktop assertion becomes `l.page.h == page::page_h(clef, 5, bars) * l.ratio`; `page_scroll` tests take a line index (`page_scroll(cursor / 16, ..)` → same expected values); `page_window_size` tests pass `bars = page::total(clef) / 4`.

- [ ] **Step 2: Run** `cargo test page` → FAIL.

- [ ] **Step 3: Implement.** In `PageGame::new`, after drawing `total` notes, turn a last `Eighth { first: true }` into `Dur::Quarter`, then accumulate `starts`. Thread `bars` through `page_fit`/`page_layout`/`page_window_size` (replace `page::page_h(clef, ms)` by `page::page_h(clef, ms, bars)`). `start_game`: build the `PageGame` first, then `page_window_size(s.clef, g.bars(), ..)`. `page_screen`: `page_layout(.., g.bars(), ..)` and `page_scroll(g.line_of(g.cursor.min(g.total() - 1), l.measures), ..)`.

- [ ] **Step 4: Run** `cargo test` → PASS.

- [ ] **Step 5: Commit** `git commit -am "Page: place notes by beat in 4/4 bars"`

---

### Task 4: Drawing half notes, flags and beams

**Files:**
- Modify: `src/staff.rs` (`draw_note`, new `draw_notes`, `draw_zone`, `draw_page`)

**Interfaces:**
- Consumes: `VisNote.dur`, `PageGame::start`, `PageGame::bars`, `note_pos(clef, m, bars, tick)`.
- Produces: `fn draw_notes(s: &Staff, f: &Fonts, items: &[(VisNote, f32 /*k*/, f32 /*base*/, Color)])`, used by both `draw_zone` and `draw_page`.

- [ ] **Step 1: Implement `draw_notes`.** Item `i` and `i + 1` form a beamed pair when `i` is `Eighth { first: true }`, `i + 1` is `Eighth { first: false }` and both have the same `base` (same staff). A pair shares one stem direction: `stem_down((k1 + k2) / 2.0)`; each stem is 25 units; the beam is a 3.5-unit line from one stem tip to the other, in the first note's colour. A lone eighth (partner on the other staff in G+F, or missing) gets a flag: a 2-unit line from its stem tip, 7 units right and 10 units back toward the head. A half note: hollow head (`draw_ellipse_lines`, thickness 1.6 units) plus a stem. `draw_note` takes the stem direction and `dur` instead of computing them.
- [ ] **Step 2: `draw_page`:** positions from `note_pos(clef, m, g.bars(), g.start(i))`; barlines only up to `g.bars()` on the last line; the cursor highlight stays 17 units wide.
- [ ] **Step 3: Run** `cargo test && cargo clippy --all-targets` → PASS, no warning.
- [ ] **Step 4: Visual check** on Xvfb (see CLAUDE.md "Working rules", `XDG_DATA_HOME` in a scratch dir): screenshots of a stream game and a page game in G and in G+F with `half: 20, eighth: 30`. Expected: hollow half heads, beamed pairs with one stem direction, flags only for a pair split across the two staves, no head crossing a barline.
- [ ] **Step 5: Commit** `git commit -am "Draw half notes, beamed eighth pairs and flags"`

---

### Task 5: Database schema v4 and presets

**Files:**
- Modify: `src/db.rs` (`DEFAULT_PRESETS`, `MIGRATE_V4`, `init`, `settings_from`, `load_presets`, `insert_preset`, `load_settings`, `save_settings`, `save_game`, `best`, `history`, `overwrite_preset`, tests)

**Interfaces:**
- Consumes: `Settings.half`, `Settings.eighth`.
- Produces: `pub const DEFAULT_PRESETS: [(&str, usize, u8, u8, u8, u8); 12]` (name, clef, low, high, half, eighth); `settings_from(.. [Option<i64>; 9])` (… `max_speed`, `half`, `eighth`); settings keys `"half"`, `"eighth"`; schema `user_version = 4`.

Values:
```rust
pub const DEFAULT_PRESETS: [(&str, usize, u8, u8, u8, u8); 12] = [
    ("easy G", 0, 16, 22, 40, 0), ("medium G", 0, 16, 28, 20, 0), ("hard G", 0, 12, 32, 10, 10),
    ("easy F", 1, 10, 16, 40, 0), ("medium F", 1, 4, 16, 20, 0), ("hard F", 1, 0, 20, 10, 10),
    ("easy G+F", 2, 12, 19, 40, 0), ("medium G+F", 2, 4, 28, 20, 0), ("hard G+F", 2, 0, 32, 10, 10),
    ("expert G", 0, 12, 32, 10, 30), ("expert F", 1, 0, 20, 10, 30), ("expert G+F", 2, 0, 32, 10, 30),
];
```
`MIGRATE_V4`: `ALTER TABLE presets ADD COLUMN half INTEGER NOT NULL DEFAULT 0` (same for `eighth`, and both on `games`: old games were quarter-only, so 0 is their truth); recreate `games_by_settings` with `half, eighth` after `interval`; `PRAGMA user_version = 4`.
`init`: versions 0–2 run up to V4 then insert all 12 presets; version 3 runs V4, then for the first 9 entries `UPDATE presets SET half = ?, eighth = ? WHERE name = ?`, then inserts the 3 experts; version 4 commits; above 4 is "newer".

- [ ] **Step 1: Failing tests**
  - Existing preset tests expect 12 presets (fresh database and `Db::disabled()`), the 10th named "expert G" with `(half, eighth) == (10, 30)`.
  - `upgrade_from_v3_updates_the_built_in_presets`: build a v3 file (`SCHEMA_V1 + MIGRATE_V2 + MIGRATE_V3`, the 9 old presets inserted with the v3 column list, plus a custom preset "mine" and a preset renamed "my easy"), one finished game of "easy G"; open with `Db::open_at` → `user_version == 4`; "easy G" has `half == 40`; "mine" and "my easy" have `(0, 0)`; the three experts are last; the game is still in `history` with `(half, eighth) == (0, 0)`; `best(easy G settings, its id)` is `None` (shares differ).
  - `settings_round_trip` and `settings_default_when_missing_or_garbage` cover `half`/`eighth` (`set_setting("half", 250)` → 100; `("eighth", -5)` → 0).
  - `best_counts_finished_identical_settings_only`: a game with `eighth: 10` does not count for `eighth: 0`.
  - The "newer version" test opens `user_version = 5` (was 4).
- [ ] **Step 2: Run** `cargo test db::` → FAIL.
- [ ] **Step 3: Implement** the columns everywhere the seven settings are listed today (insert, select, update, `best`'s WHERE, `history`'s PARTITION BY and SELECT), and `default_presets()` from the 6-tuples.
- [ ] **Step 4: Run** `cargo test` → PASS.
- [ ] **Step 5: Commit** `git commit -am "Schema 4: note value shares; new preset shares and expert presets"`

---

### Task 6: The "Note values" cell on the start screen

**Files:**
- Modify: `src/ui.rs` (new `mini_slider`)
- Modify: `src/start.rs` (`flow` rows, the section's cells, tests)
- Modify: `src/i18n.rs` (`Tr.note_values: [&'static str; 3]`, EN `["Quarter notes", "Half notes", "Eighth notes"]`)

**Interfaces:**
- Consumes: `Settings::with_share`, `Settings::quarter`.
- Produces: `pub fn mini_slider(f: &Fonts, m: Mouse, r: Rect, label: &str, value: &str, steps: usize, index: &mut usize, u: f32)`: one line, label left (15·u), value right (bold, `ACCENT`), track between them, knob radius 7·u; it follows the mouse while the press started inside `r` (no enlarged grab area, so the three rows never overlap); reuses `slider_pick`.

- [ ] **Step 1: Tests in `start.rs`**: `flow` now counts 4 cells: `rows = 4_usize.div_ceil(cols)`. The existing mock-up and 16:9 tests must still pass unchanged (4 columns → one row). Add: `flow(1000.0, 0.0, BLOCK_H).cols == 3` gives two slider rows (`go_row(true).0 == slider_y + 180.0`).
- [ ] **Step 2: Run** `cargo test start::` → FAIL on the new assertion.
- [ ] **Step 3: Implement.** In the open section, the values cell is `cell(if page { 1 } else { 3 })`, split into three rows of `70/3` units; row `i` shows `tr.note_values[i]`, `format!("{}%", share)`, 11 steps; on change `st.settings = st.settings.with_share(i, idx as u8 * 10)`. Update `Flow`'s doc comments ("three sliders" → "the slider cells").
- [ ] **Step 4: Run** `cargo test && cargo clippy --all-targets` → PASS.
- [ ] **Step 5: Visual check** on Xvfb at 1280x720 and 800x600: the cell fits beside Speed at 1280x720, nothing overlaps, dragging Half to 60 % shows Quarter 40 %, a preset shows "modified" until the shares match it again.
- [ ] **Step 6: Commit** `git commit -am "Start screen: linked note value sliders"`

---

### Task 7: Docs and end-to-end check

**Files:**
- Create: `docs/superpowers/plans/2026-12-15-note-values.md` (this plan)
- Modify: `CLAUDE.md` (game.rs: `Dur`, slot draw; page.rs: bars by beat, `NOTE_DX` 26; db.rs: schema 4, 12 presets; start.rs: "Note values" cell; "Game rules": note values and page bars; "Things that span files": best scores include the shares)

- [ ] **Step 1:** Write the docs changes.
- [ ] **Step 2:** `cargo test && cargo clippy --all-targets && cargo build --release` → all green, no warning.
- [ ] **Step 3:** Run against a copy of the real database (`XDG_DATA_HOME` scratch dir with a copy of `~/.local/share/readyboy/readyboy.db`): it opens, presets show the new shares plus the three experts, history is intact.
- [ ] **Step 4:** `tools/phone.sh` if the user wants it on the phone (Android: check the compact cell is usable by touch).
- [ ] **Step 5: Commit** `git commit -am "Document note values"`

## Verification

- `cargo test` (all headless) and `cargo clippy --all-targets`.
- Xvfb screenshots (Tasks 4 and 6): stream and page in G and G+F with mixed values; start screen at 1280x720 and 800x600.
- Upgrade check on a copy of the real database (Task 7).
