# Named Presets, Stats Screen and Settings Menu Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the five fixed levels with named, editable presets that each keep their own records; rename "Sound" to "Settings" and turn "History" into a "Stats" screen with tabs.

**Architecture:** Presets live in a new `presets` table (schema 3) and in a write-through cache inside `Db`, like the settings. Games point to their preset through `games.preset_id` (NULL = custom); `best` and the history record flag add `preset_id` to today's matching. The start screen holds the selection and the inline text field; the pure parts (text editing, name check, selection, key precedence) are small functions in `start.rs` with headless tests. The preset travels with the game in the `Screen` variants, so `Game` and `PageGame` do not change.

**Tech Stack:** Rust, macroquad 0.4.16, rusqlite (bundled). No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-03-presets-stats-design.md` (approved; its rules and calls are settled, this plan only fixes names, signatures and order).

## Global Constraints

- Everything in the project is in English; the user is answered in French.
- No new dependency; no macroquad built-in UI.
- No game rule changes; `Game`, `Metronom`, `PageGame` and the page screen stay as they are.
- No commits unless the user asks (no commit steps below).
- Commands: prefix with `export PATH="$HOME/.cargo/bin:$PATH" &&` if `cargo` is not found; `vendor/libvosk/libvosk.a` must exist (`tools/build_libvosk.sh`).
- A failed migration or database error disables saving and never crashes; the session keeps working from the cache.
- Schema 3 migration deletes every game and answer, then creates the nine presets (user's decision).
- Nine presets, in this order, all `kind 0, interval 2, duration_ms 120000, max_speed 240`: `easy G` (clef 0, 16–22), `medium G` (0, 16–28), `hard G` (0, 12–32), `easy F` (1, 10–16), `medium F` (1, 4–16), `hard F` (1, 0–20), `easy G+F` (2, 12–19), `medium G+F` (2, 4–28), `hard G+F` (2, 0–32).
- At most 16 presets (`MAX_PRESETS`); names at most 12 chars (`NAME_MAX`, counted with `chars()`), trimmed, unique case-insensitively.
- "set" deletes the preset's games and answers (dialog when it has games); "×" keeps them as custom (dialog when it has games).
- A game is linked to the active preset only: selected **and** `same_game` as the screen's settings.
- Metronome BPM stays a global setting, outside presets.
- `cargo clippy --all-targets` stays warning-free.

## Decisions left to the builder

- **Default presets in Rust:** `db::DEFAULT_PRESETS: [(&str, usize, u8, u8); 9]` (name, clef, low, high); `init` inserts them from Rust inside the migration transaction (one source of truth, also used for a disabled database).
- **Cache is the session's truth:** preset mutations update `Db.presets` first, then write through (logged on failure), as `set_setting` does. A disabled database numbers new presets from `next_id`, which starts above the highest id and never goes down; with a connection, ids come from `AUTOINCREMENT`.
- **Dialog text:** title `Overwrite "<name>"?` / `Delete "<name>"?`; body `<n> game(s) and their answers will be deleted.` / `<n> game(s) stay in Stats as custom.`; OK labels `Overwrite` / `Delete`; Cancel button `Cancel`.
- **Block hit areas:** the 32u right strip of a block is split: top 46 % "×", bottom 54 % "set"; the rest loads (and double-click renames).
- **Stats tab:** opens on tab 0 each time; the tab bar is a `segmented` row 40u high under the header, drawn only when `STATS_TABS.len() > 1`.

## Review Focus

1. **Enter or Escape on the frame a name is confirmed or cancelled:** the game must not start and the window must not close. Pinned by `key_action_precedence` (Task 3) and the Xvfb run (Task 6).
2. **Letters typed during games** (note keys stay in macroquad's character queue forever): a new field must open empty. Drained on open (Task 4); checked under Xvfb after a game played with keys (Task 6).
3. **Hand-edited or garbage `presets` rows** (out-of-range values, NULL name, duplicate names): load clamped, never panic. Pinned by `garbage_presets_load_clamped` (Task 2).
4. **Deleting the selected preset, then relaunching:** no preset selected, and a later new preset never takes its id. Pinned by `preset_ids_are_not_reused` (Task 2) and `initial_selection_rules` (Task 3).
5. **Database locked or unwritable mid-session:** presets can still be added, renamed, set and deleted for the session. Pinned by `presets_work_without_a_database` (Task 2).

---

### Task 1: `same_game` and default ranges (`src/game.rs`)

**Files:** Modify `src/game.rs` (tests inside).

**Interfaces:**
- Produces: `game::DEFAULT_RANGE: [(u8, u8); 3] = [(16, 22), (10, 16), (12, 19)]`; `Settings::same_game(&self, other: &Settings) -> bool` (all fields equal, except `duration_ms` and `max_speed` when both are `PAGE`); `Settings::with_clef(self, clef: usize) -> Settings` now sets `DEFAULT_RANGE[clef.min(2)]`.
- `PRESETS`, `preset()`, `with_preset()` stay until Task 4 removes them.

- [ ] **Step 1: Write the failing tests:** `same_game_rules`: `s.same_game(&s)`; stream with another `duration_ms` → false; two page settings differing only in `duration_ms`/`max_speed` → true; same fields but `kind` 0 vs `PAGE` → false; another `interval` → false. `with_clef_resets_the_range`: `Settings::default().with_clef(1)` has `(low, high) == (10, 16)`, `with_clef(2)` → `(12, 19)`, a custom `(13, 30)` in G → `with_clef(0)` gives `(16, 22)`. Update `presets_and_spans` so it no longer expects `with_clef` to keep a level.
- [ ] **Step 2: Run `cargo test game::`**: the new tests fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `cargo test`**: all pass.

### Task 2: Schema 3, presets cache and preset-aware records (`src/db.rs`, `src/main.rs`)

**Files:** Modify `src/db.rs` (tests inside), `src/main.rs` (callers, `Screen` variants), `src/start.rs` (two call sites).

**Interfaces:**
- Consumes: `Settings::same_game` (Task 1).
- Produces in `db.rs`:
  - `MIGRATE_V3`: `CREATE TABLE presets (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, kind INTEGER NOT NULL, clef INTEGER NOT NULL, low INTEGER NOT NULL, high INTEGER NOT NULL, interval INTEGER NOT NULL, duration_ms INTEGER NOT NULL, max_speed INTEGER NOT NULL); DELETE FROM answers; DELETE FROM games; ALTER TABLE games ADD COLUMN preset_id INTEGER REFERENCES presets(id); DROP INDEX games_by_settings; CREATE INDEX games_by_settings ON games (finished, preset_id, kind, clef, low, high, interval, duration_ms, max_speed, score); PRAGMA user_version = 3;` then the `DEFAULT_PRESETS` inserts. `init`: 0 → V1, V2, V3; 1 → V2, V3; 2 → V3; 3 → nothing; newer → error; one transaction.
  - `pub const MAX_PRESETS: usize = 16;`, `pub const DEFAULT_PRESETS: [(&str, usize, u8, u8); 9]`.
  - `#[derive(Clone, Debug, PartialEq)] pub struct Preset { pub id: i64, pub name: String, pub settings: Settings }`.
  - `Db` gains `presets: RefCell<Vec<Preset>>` (ordered by id, loaded in `Db::new`, settings through `settings_from`, a NULL name read as `""`; disabled → `DEFAULT_PRESETS` with ids 1..=9) and `next_id: Cell<i64>`.
  - `Db::presets(&self) -> Vec<Preset>`; `add_preset(&self, name: &str, s: &Settings) -> Option<i64>` (`None` at `MAX_PRESETS`); `rename_preset(&self, id: i64, name: &str)`; `preset_games(&self, id: i64) -> i64` (finished and abandoned; 0 when disabled); `overwrite_preset(&self, id: i64, s: &Settings)` (one transaction: its answers, its games, then the update); `delete_preset(&self, id: i64)` (one transaction: `UPDATE games SET preset_id = NULL`, delete the row).
  - `best(&self, s: &Settings, preset: Option<i64>) -> Option<Best>`: today's query plus `AND preset_id IS ?8`.
  - `GameRecord.preset_id: Option<i64>`, written by `save_game`.
  - `HistoryRow.preset: Option<String>`: `LEFT JOIN presets p ON p.id = g.preset_id`; the record window's `PARTITION BY` starts with `preset_id`.
- Produces in `main.rs`: `Screen::Game(Box<Game>, Option<i64>)`, `Screen::Page(Box<PageGame>, Option<i64>)`; `start_game(db: &Db, s: Settings, preset: Option<i64>) -> Screen` (passes `db.best(&s, preset)` to the game); `record(db, g, preset, finished)`, `record_page(db, g, preset, finished, now_ms)`; `game_screen`/`page_screen` take the preset and replay with it. `start.rs` calls `start_game(db, st.settings, None)` and `db.best(&self.settings, None)` until Task 4.

- [ ] **Step 1: Write the failing tests** (`db.rs`):
  - `fresh_db_is_version_3` (`user_version` 3; `presets()` names in the order of `DEFAULT_PRESETS`, `presets()[0].settings == Settings::default()`, `presets()[7].settings` is clef 2, 4..=28).
  - `migration_from_v2_drops_games` (a file built with `SCHEMA_V1` + `MIGRATE_V2`, one game and one answer → `Db::open_at` → version 3, 9 presets, `history(10)` empty, `SELECT COUNT(*) FROM answers` 0); `migration_from_v1_drops_games` (same from `SCHEMA_V1` only); replace `fresh_db_is_version_2` and `migration_from_v1_keeps_stream_games`.
  - `failed_migration_disables_saving` gains a `user_version = 2` file without tables → `conn` None and the file's bytes unchanged; `newer_schema_disables_saving` uses 4.
  - `preset_and_custom_records_stay_apart`: same settings, a game with `preset_id: Some(1)` scoring 30 and a custom one scoring 50 → `best(&s, Some(1)) == Some((30, None))`, `best(&s, None) == Some((50, None))`; a second preset added with the same settings has `best == None`.
  - `overwrite_deletes_only_its_games`: games and answers for presets 1 and 2 → `overwrite_preset(1, &other)` → `preset_games(1) == 0`, no answer left for those game ids, preset 2's games intact, `presets()[0].settings == other`.
  - `delete_keeps_games_as_custom`: a preset-1 game scoring 40 → `delete_preset(1)` → 8 presets, `best(&s, None) == Some((40, None))`, its history row has `preset == None`.
  - `add_rename_count`: `add_preset("mine", &s)` returns an id shown last in `presets()`; `rename_preset` changes the name in the cache and after reopening the file; `preset_games` counts an abandoned game; with 16 presets `add_preset` returns `None`.
  - `preset_ids_are_not_reused`: add, delete it, add again → the second id is greater (on a file and on `Db::disabled()`).
  - `presets_work_without_a_database`: `Db::disabled()` has the nine defaults; add/rename/overwrite/delete change `presets()`; `preset_games` is 0.
  - `garbage_presets_load_clamped`: insert `(name NULL, clef 9, low 200, high -4, interval 0, …)` by hand → reopen → that preset's settings equal their `clamped()` form, name `""`, no panic.
  - `history_rows_carry_preset_names`: a preset-1 game and a custom game at the same settings → rows have `preset` `Some("easy G")` and `None`, and **both** carry `record == true` (separate rankings).
  - Existing tests: `rec()` gains `preset_id: None`; `best(&s)` calls become `best(&s, None)`.
- [ ] **Step 2: Run `cargo test db::`**: the new tests fail.
- [ ] **Step 3: Implement** `db.rs`, then the `main.rs` callers (`Screen` variants, `listens`, the resize branch and the metronome check match the new variants; `mic_listens_only_during_a_running_game` gains `None`).
- [ ] **Step 4: Run `cargo test`** and `cargo clippy --all-targets`: all pass, no warning.

### Task 3: Dialog buttons and the start screen's pure helpers (`src/ui.rs`, `src/start.rs`)

**Files:** Modify `src/ui.rs`, `src/start.rs` (tests inside both).

**Interfaces:**
- Consumes: `db::{Preset, MAX_PRESETS}`, `Settings::same_game`.
- Produces in `ui.rs`: `dialog(f, m, title, content_h, fs, u, outside_cancels, ok: &str, cancel: Option<&str>) -> (Rect, Option<bool>)` (`#[allow(clippy::too_many_arguments)]`; the Cancel button sits left of OK, same size, a plain non-accent button like the private `draw_button(.., false)`, and returns `Some(false)` when clicked). The Settings dialog passes `("OK", None)`.
- Produces in `start.rs`:
  - `pub const NAME_MAX: usize = 12;`, `pub const PER_LINE: usize = 8;`, `pub const DOUBLE_CLICK_MS: f64 = 400.0;`
  - `pub fn edit_text(text: &mut String, typed: impl IntoIterator<Item = char>, backspace: bool)`: Backspace first (pops one `char`), then appends non-control chars while `text.chars().count() < NAME_MAX`.
  - `#[derive(Debug, PartialEq)] pub enum NameError { Empty, Taken }`; `pub fn check_name(text: &str, presets: &[Preset], target: Option<i64>) -> Result<String, NameError>` (trimmed; `Taken` when another preset's name matches with `to_lowercase`, the preset `target` itself excluded).
  - `pub fn preset_lines(presets: usize) -> usize`: slots = presets + 1 while below `MAX_PRESETS`, else presets; `slots.div_ceil(PER_LINE).clamp(1, 2)`.
  - `pub fn active(selected: Option<i64>, presets: &[Preset], s: &Settings) -> Option<i64>`.
  - `pub fn initial_selection(stored: Option<i64>, presets: &[Preset], s: &Settings) -> Option<i64>`: a stored id that exists, else the first preset `same_game` as `s`, else `None` (stored 0 counts as missing).
  - `pub fn is_double_click(last: Option<(i64, f64)>, id: i64, now_ms: f64) -> bool`: same id and `now_ms - t <= DOUBLE_CLICK_MS`.
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum Open { Dialog, Field, Drag, Nothing }`, `#[derive(Debug, PartialEq)] pub enum KeyAction { ConfirmName, CancelName, CancelDrag, Quit, Go }`; `pub fn key_action(open: Open, enter: bool, escape: bool) -> Option<KeyAction>`: Dialog → `None` (the dialog reads Escape itself); Field → Enter `ConfirmName`, Escape `CancelName`; Drag → Escape `CancelDrag`, Enter nothing; Nothing → Escape `Quit`, Enter `Go`. Escape wins over Enter in the same frame.

- [ ] **Step 1: Write the failing tests** (`start.rs`):
  - `edit_text_rules`: `"ab"` + `['c', '\u{8}', '\n']` → `"abc"`; `"abcdefghijkl"` + `['m']` → unchanged; `"é"` counts one (12 × `é` accepted, 13th refused); `"abé"` with backspace → `"ab"`.
  - `check_name_rules`: `"  "` → `Err(Empty)`; `" Mine "` → `Ok("Mine")`; `"EASY g"` with the defaults → `Err(Taken)`; renaming preset 1 to `"Easy G"` with `target: Some(1)` → `Ok`.
  - `preset_line_count`: `preset_lines(0) == 1`, `(7) == 1`, `(8) == 2`, `(9) == 2`, `(15) == 2`, `(16) == 2`.
  - `initial_selection_rules`: stored `Some(3)` existing → `Some(3)`; stored `Some(99)` → the first `same_game` preset (`Settings::default()` → `Some(1)`); stored `Some(0)` same; custom settings and no stored id → `None`.
  - `active_needs_the_same_game`: selected 1 with its settings → `Some(1)`; with another interval → `None`; `None` selected → `None`.
  - `double_click_window`: `(Some((2, 1000.0)), 2, 1400.0)` true; `1401.0` false; another id false; `None` false.
  - `key_action_precedence`: every row of the rule above, including `(Field, true, true) == Some(CancelName)` and `(Dialog, true, true) == None`.
  - In `drag_keeps_a_valid_range`, drop the two `preset()` assertions.
- [ ] **Step 2: Run `cargo test start::`**: the new tests fail.
- [ ] **Step 3: Implement** the helpers and the `dialog` change (update the Settings dialog call).
- [ ] **Step 4: Run `cargo test`**: all pass.

### Task 4: The start screen with presets (`src/start.rs`, `src/main.rs`, `src/game.rs`, `src/page.rs`, `src/i18n.rs`)

**Files:** Modify `src/start.rs`, `src/main.rs` (`history_columns`, start-up), `src/game.rs` (remove `PRESETS`, `preset()`, `with_preset()`), `src/page.rs` (tests), `src/i18n.rs`.

**Interfaces:**
- Consumes: Tasks 1–3.
- `Start` gains `selected: Option<i64>`, `editing: Option<Editing>`, `confirm: Option<Confirm>`, `last_click: Option<(i64, f64)>`; `best` caches `(Settings, Option<i64>, Option<Best>)`. `Start::new(settings: Settings, metronome: usize, selected: Option<i64>)`; `main` passes `initial_selection(db.setting("preset"), &db.presets(), &settings)`.
- `pub struct Editing { pub target: Option<i64>, pub text: String }` (`None` = new preset); `pub enum Confirm { Overwrite { id: i64, games: i64 }, Delete { id: i64, games: i64 } }`.
- `fn preset_block(f: &Fonts, m: Mouse, r: Rect, p: &Preset, look: Look, tr: &Tr, u: f32) -> Option<BlockClick>` with `enum Look { Active, Modified, Plain }`, `enum BlockClick { Load, Set, Delete }`.
- `history_columns` uses `r.preset` (or `tr.custom`) where it used `Level N`.
- `i18n::Tr`: `sound` → `settings: "Settings"`; add `stats: "Stats"`, `set: "set"`, `modified: "modified"`, `name_taken: "name taken"`, `cancel: "Cancel"`, `overwrite: "Overwrite"`, `delete: "Delete"`, `games_word: ["game", "games"]`, `games_deleted: "and their answers will be deleted."`, `games_kept: "stay in Stats as custom."`; remove `level`.

- [ ] **Step 1: Update the tests that name levels:** `history_labels` (`main.rs`) builds rows with `preset: Some("easy G".into())` → column 1 `"G clef · easy G"`, page row `"Page · G and F clefs · easy G+F"`, a `preset: None` row → `"… · custom"`; `page.rs` tests loop over `DEFAULT_RANGE` and the clef's full `CLEF_SPAN` instead of `with_preset`; `game.rs` drops `preset()` assertions. Run `cargo test`: they fail to compile until Step 2.
- [ ] **Step 2: Implement the frame:**
  - Read `open` (`Dialog` if Settings or a confirm dialog is open, else `Field`, `Drag`, `Nothing`) and `key_action(open, enter_pressed(), is_key_pressed(KeyCode::Escape))` **before drawing anything**, and act on it once. Every widget gets `Mouse::NONE` unless `open == Nothing` (a drag keeps today's handling).
  - Rows exactly as the spec's table (`e = 54` when `preset_lines(n) == 2`); Type and Clef side by side; header links "Stats" and "Settings".
  - Blocks `bw = (cw − 7 × 10u) / 8` by 46u, `+` block while `n < MAX_PRESETS`; a name wider than its room is cut and ends with "…". Load: settings and selection; on `is_double_click` open the field on that block. `+`: open a new field. Opening a field drains `get_char_pressed()` first.
  - Field: each frame `edit_text(text, std::iter::from_fn(get_char_pressed), is_key_pressed(KeyCode::Backspace))`; cursor bar visible while `get_time().fract() < 0.5`; `ConfirmName` and a live-mouse release outside the field (pressed outside too) run `check_name`: `Ok` → `add_preset` (then select it) or `rename_preset`; `Empty` → close; `Taken` → stay open with `WRONG` outline and hint `name_taken` (a click outside then closes it).
  - Set: same game → nothing; `preset_games == 0` → `overwrite_preset` now; else `Confirm::Overwrite`. ×: `preset_games == 0` → `delete_preset` now; else `Confirm::Delete`. On delete of the selected preset: `selected = None`, `db.set_setting("preset", 0)`. After overwrite: select it. Invalidate `st.best` after any change.
  - GO: `save_settings`, `set_setting("metronome", …)`, `set_setting("preset", selected.unwrap_or(0))`, `start_game(db, st.settings, active(...))`.
  - Best: `db.best(&settings, active(...))`.
- [ ] **Step 3: Run `cargo test`** and `cargo clippy --all-targets`: all pass, no warning.

### Task 5: Stats screen with tabs (`src/main.rs`, `src/start.rs`, `src/i18n.rs`)

**Files:** Modify `src/main.rs`, `src/start.rs` (the "Stats" link), `src/i18n.rs` (`stats_tabs: ["History"]`, remove `history`).

**Interfaces:**
- `#[derive(Clone, Copy)] enum StatsTab { History }`, `const STATS_TABS: [StatsTab; 1] = [StatsTab::History];`
- `struct History { rows: Option<Vec<([String; 5], HistoryRow)>>, scroll: f32 }`, `struct Stats { tab: usize, history: History }`; `Screen::History { .. }` becomes `Screen::Stats(Stats)`.
- `fn stats_screen(a: &Assets, tr: &Tr, st: &mut Stats) -> Option<Screen>`: header (title `tr.stats`, Home button, Escape), tab bar only when `STATS_TABS.len() > 1`, then `match STATS_TABS[st.tab.min(STATS_TABS.len() - 1)]`.
- `fn history_tab(a: &Assets, tr: &Tr, h: &mut History, area: Rect)`: today's list body (rows, spill covers, scroll bar, "History unavailable") inside `area`.

- [ ] **Step 1: Move the code** (no behaviour change for the list); the start screen opens `Screen::Stats(Stats { tab: 0, history: History { rows, scroll: 0.0 } })`.
- [ ] **Step 2: Run `cargo test`** and `cargo clippy --all-targets`: all pass, no warning.

### Task 6: Checks and docs

- [ ] `cargo test` and `cargo clippy --all-targets`: all pass, no warning.
- [ ] Migration on a **copy** of `~/.local/share/readyboy/readyboy.db` in a scratch `XDG_DATA_HOME` (never the real file): the game starts, nine presets, empty Stats.
- [ ] Xvfb + XTest as CLAUDE.md describes, scratch `XDG_DATA_HOME`, screenshots with `ffmpeg -f x11grab`:
  - start screen at 1280x720, 640x360, 1920x1080 with the nine presets (two lines) and after deleting down to 7 (one line);
  - play a stream game answering with `S D F`, back home, click `+`: the field is empty; type `abc`, Backspace, Enter: preset `ab` added and selected, **no game starts**;
  - double-click `ab`, Escape: name kept, **the window stays open**;
  - move a slider: `ab` shows "modified"; switch Type to Page: still "modified"; "set" on `ab` (no games: no dialog); play a game, then "set" again after a change: the dialog shows "1 game …", Cancel keeps it, Overwrite removes it from Stats;
  - × on a preset with a game: dialog, Delete: the game stays in Stats as "custom";
  - the header reads "Stats" / "Settings"; the Settings dialog title is "Settings", its content unchanged; the Stats screen shows the history with no tab bar.
- [ ] Update `CLAUDE.md`: `start.rs` line (named presets row, Type and Clef row, the Settings dialog, the text field and its key rules), `db.rs` line (schema 3, `presets` table, `games.preset_id`, the cache), "Note numbering" (`DEFAULT_RANGE` and the presets table instead of `PRESETS`; `Db::best` per preset or custom), the Voice line ("the third checkbox of the Settings dialog"), `Screen::Stats` in the `main.rs` line, and the Widgets paragraph (Enter/Escape belong to an open name field). Update `README.md` ("Settings dialog").
