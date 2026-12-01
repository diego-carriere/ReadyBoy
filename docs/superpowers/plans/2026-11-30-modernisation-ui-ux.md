# SolfaRead fixes and modernisation — Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Note:** this plan was written when the interface still had a second language (French). The project has since become English only (see CLAUDE.md), so the passages about a second language, such as the `LC_ALL` / `LANG` choice, no longer apply.

**Goal:** fix the bugs found by the audit and the reviews, then turn the faithful port into a modern, adjustable version, with the game history in SQLite.

**Architecture:** an in-place overhaul, in steps, that leaves the game playable after each task. We keep the already tested logic of `game.rs` (one answer per frame, scrolling, order of operations within a frame) and extend it:

- `prefs.rs` is replaced by `db.rs` (SQLite);
- `main.rs` is split into `ui.rs` (theme, fonts, widgets, inputs), `staff.rs` (staff drawn by code) and `start.rs` (start screen).

**Tech Stack:** Rust edition 2024, macroquad 0.4.16 (`audio` feature), rusqlite (`bundled` feature).

**Spec:** `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md`, with its mockups. Sources of the fixes: `docs/2026-11-30-audit.md`, `docs/2026-11-30-code-review.md`, `docs/2026-11-30-security-review.md`.

## Global Constraints

- **No commit.** The author will commit themselves if they ask for it. Each task ends with a stopping point: show the diff, without committing.
- If `cargo` cannot be found, prefix the commands with `export PATH="$HOME/.cargo/bin:$PATH" &&`.
- **Dependencies:** macroquad 0.4.16 with `audio`, plus `rusqlite` with `features = ["bundled"]` (task 10). Any other dependency must be proposed to the author, who decides.
- All assets are embedded with `include_bytes!`, and the binary stays self-contained.
- Never crash: a missing, corrupt or unwritable file or database leaves the game playable. Messages go to stderr with `let _ = writeln!(std::io::stderr(), …)`, without panicking.
- Note names are always `Do Re Mi Fa Sol La Si`. The interface is in English.
- The logic counts in staff units: a staff is 100 units high, `SPACING = 45.0`, `START_X = 85.0`. The staff lines are at 35, 42, 49, 56 and 63 units.
- Note numbering: 0 = A1, 16 = middle C, 32 = E6, with the sample `assets/nNN.ogg`. `note_name(n)` gives 0 = Do … 6 = Si.
- `cargo test` (headless) and `cargo clippy --all-targets` must pass without warnings at the end of each task.
- Everything in the project is in English.

## Changes to the original rules that need your decision

The design has already decided most of the rule changes (table further down). Four choices remain that I made alone. **Each task concerned applies my default value until you decide.** Changing your mind costs one line and one test.

| # | Original rule | My proposal (default) | Task | Alternative |
|---|---|---|---|---|
| D1 | Note buttons react on release (Android) | They react on **press** (mouse down or key down), to reduce the delay | 12 | keep the release, with the press necessarily started on the button |
| D2 | The same note can come up twice in a row | **Never twice in a row**: the interval goes from 1 (second) to 7 (octave) degrees | 9 | allow interval 0. "Author's decision of 2026-12-01: D2 changed, the same note can come up twice in a row (interval drawn in 0..=2·interval)." |
| D3 | In G + F, levels 4 and 5 are identical (notes 0–32) | **Keep them identical** | 9 | give level 4 another range |
| D4 | A single speed, 240 | Maximum speed steps: `[144, 192, 240, 300, 360]` (×0.6 ×0.8 ×1 ×1.25 ×1.5), "normal" = 240 | 9 | other steps |

**Already decided in the design (for the record, nothing to decide):**

- Do Re Mi names only;
- C clefs removed;
- possible notes, interval, duration (30 s to 5 min) and speed adjustable, with the levels as presets;
- no more forced alternation in G + F;
- stems flipped from the middle line;
- resizing no longer restarts the game;
- a click must start on its widget;
- best scores per identical settings;
- abandoned game saved;
- 3 s penalty kept.

## Correspondence with the audit and the reviews

| Finding | Handled by |
|---|---|
| Audit 1 (non-UTF-8 byte in `prefs`), audit 9 (`sync_all`), security R1 (size), R2 (symbolic links), R3 (relative paths) | Task 10: `prefs.rs` is replaced by SQLite. Fixing `prefs.rs` beforehand would be code thrown away a few tasks later. R3 is taken up in `data_path`. |
| Audit 2 (timer on the system clock) | Task 1 |
| Audit 3 (font cache) | Task 8, then taken up in `ui.rs` in task 11 |
| Audit 4 (correction "Do" in C D E mode), audit 11 ("key" in English) | Task 7 |
| Audit 5 (resizing restarts the game) | Task 3 |
| Audit 6 (best-score key in 3 places) | Task 10 (`Db::best`, a single query) |
| Audit 7 ("missed note" branch and `current = -2`) | Task 4 |
| Audit 8 (click started elsewhere) | Task 5 |
| Audit 10 (`atlas()` duplicating `Rect::new`) | Task 13 (the atlas disappears) |
| Points left aside by the audit: overflowing table, empty `HOME`, `/tmp` dirtied by the tests, stems | table removed (task 14); task 10; in-memory or cleaned-up tests (task 10); task 13 |
| Code review 1 (narrow window) | Task 2, then taken up in `game_layout` in task 13 |
| Code review 2 (start screen hidden under the settings) | Task 15: the start screen stays drawn, inert, under the "Sound" window |
| Code review 3 (best score lost on closing) | Task 10: saving as soon as the game ends |
| Code review 4 (cell spacing) | Not applicable: the score table disappears (task 14) |
| Security 1 (symbolic link in the APK), `realpath --` | Task 6 |
| Security R4 (`eprintln!` that panics) | Task 10 (`warn`) |

## Review Focus

1. **Two instances open, one saving while the other writes.** Expected: no blocking beyond about 1 s, no panic; the game is not saved and a message is shown. Test `locked_db_gives_up_quickly` (task 10).
2. **Esc while dragging a handle, or with the "Sound" window open.** Expected: Esc first closes what is open, without quitting the app. Test `escape_closes_before_quitting` (task 15).
3. **A history of thousands of games.** Expected: loading limited to the 500 most recent, bounded scrolling. Tests `history_is_limited_newest_first` (task 10) and `scroll_is_clamped` (task 14).
4. **Changing clef with custom notes outside the new clef.** Expected: settings that are still valid, on the same level or on level 1. Test `clef_change_keeps_settings_valid` (task 9).
5. **Tiny, very narrow or 4K window, during a game.** Expected: no panic, at least two notes visible. Tests `resize_keeps_the_game` (task 3) and `game_layout_sane` (task 13).

Checked by reading the code, no test to add: a key held down only answers once. miniquad enables auto-repeat detection under X11 (`linux_x11.rs:64`), and macroquad only adds to `keys_pressed` the presses that are not repeats (`lib.rs:699`).

---

## Phase 1 — Bugs and robustness

Tasks 1 to 7 are independent of each other.

### Task 1: Monotonic timer (audit 2)

**Files:**
- Modify: `src/main.rs` (`new_game`, `game_screen`, tests)

**Interfaces:**
- Produces: `fn now_ms() -> f64`, the number of milliseconds elapsed since the first call, measured with `std::time::Instant` (`static START: LazyLock<Instant>`).

- [ ] **Step 1: write the failing test** (in `main.rs`, `mod tests`)

```rust
#[test]
fn now_ms_is_monotonic() {
    let a = now_ms();
    let b = now_ms();
    assert!(a >= 0.0 && b >= a);
}
```

- [ ] **Step 2:** `cargo test tests::now_ms_is_monotonic`. Expected: compile error, `now_ms` not found.
- [ ] **Step 3:** write `now_ms()`, then replace the two `get_time() * 1000.0` (`main.rs:308` and `main.rs:512`).
- [ ] **Step 4:** `cargo test` passes, and `grep -n get_time src/` returns nothing.
- [ ] **Step 5:** stopping point, no commit.

**Done when:** tests green, no more `get_time` in `src/`.

### Task 2: Playable narrow window (code review 1)

**Files:**
- Modify: `src/main.rs` (`staff_ratio`, its two callers, tests)

**Interfaces:**
- Produces: `fn staff_ratio(l: &Layout, both: bool, w: f32) -> f32`, which returns the current ratio bounded to `w / (START_X + 2.0 * SPACING)`. Import `SPACING` from `game`.

- [ ] **Step 1: write the failing test**

```rust
#[test]
fn narrow_window_shows_two_notes() {
    for (w, h) in [(220.0, 720.0), (100.0, 720.0), (1.0, 1.0), (1280.0, 720.0), (3840.0, 400.0)] {
        for both in [false, true] {
            let r = staff_ratio(&layout(w, h, false, both), both, w);
            assert!(w / r >= START_X + 2.0 * SPACING - 1e-3, "{w}x{h} both={both}");
        }
    }
    assert_eq!(staff_ratio(&layout(1280.0, 720.0, false, false), false, 1280.0), 2.77);
}
```

- [ ] **Step 2:** `cargo test tests::narrow_window_shows_two_notes`. Expected: compilation failure, because the `w` parameter is missing.
- [ ] **Step 3:** add the parameter and the bound, then update `new_game` and `game_screen`.
- [ ] **Step 4:** `cargo test` passes.
- [ ] **Step 5:** by hand, 220 px wide window: notes scroll and can be played.

**Done when:** test green; in a narrow window, the staff shrinks but the game stays playable.

### Task 3: Resizing no longer restarts the game (audit 5)

**Files:**
- Modify: `src/game.rs` (`Metronom`, `Game`, tests)
- Modify: `src/main.rs` (the `main` loop, `main.rs:574-581`)
- Modify: `CLAUDE.md` (the "Resize" bullet)

**Interfaces:**
- Produces: `Game::resize(&mut self, view_w: f32)`, which delegates to `Metronom::resize(&mut self, end: f32)`. The latter sets `len = end - start` and leaves `offset` and `time` untouched.

- [ ] **Step 1: write the failing test** (`game.rs`)

```rust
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
    g.resize(300.0); // narrower than the notes' position: nothing must panic
    let (_, pos) = g.visible(300.0);
    g.tick(pos, 32.0);
}
```

- [ ] **Step 2:** `cargo test game::tests::resize_keeps_the_game`. Expected: `resize` not found.
- [ ] **Step 3:** write the two methods. In `main`, on a size change, if a game is running, call `g.resize(w / ratio)` with the ratio of the new size, instead of `new_game`. Update the comment, and the "Resize" bullet of CLAUDE.md: the game goes on.
- [ ] **Step 4:** `cargo test` passes.

**Done when:** test green; by hand, resizing during a game keeps the score and the clock.

### Task 4: `current` never below -1 (audit 7)

**Files:**
- Modify: `src/game.rs` (`Game::tick`, tests)

- [ ] **Step 1: write the failing test**

```rust
#[test]
fn current_never_below_minus_one() {
    let (mut g, _) = ready();
    g.current = -1;
    g.metronom.offset = 0.5;
    assert!(!g.tick(1000.0, 32.0));
    assert_eq!(g.current, -1);
}
```

- [ ] **Step 2:** `cargo test game::tests::current_never_below_minus_one`. Expected: failure, `current` is -2.
- [ ] **Step 3:** in `tick`, write `self.current = (self.current - 1).max(-1);`.
- [ ] **Step 4:** `cargo test` passes.

**Done when:** test green, and the "missed note" branch is kept.

### Task 5: A click must start on its widget (audit 8)

**Files:**
- Modify: `src/main.rs` (`Mouse`, the `main` loop, tests)

**Interfaces:**
- Produces: `Mouse { pos: Vec2, down: bool, released: bool, press: Vec2 }`. `press` is where the left button was last pressed. The `main` loop updates it once per frame, at the start, in a `thread_local! { static PRESS: Cell<Vec2> }`, when `is_mouse_button_pressed(Left)` is true.
- `Mouse::clicked(r)` is `released && r.contains(pos) && r.contains(press)`.
- `Mouse::NONE` has `press` very far from the screen.

- [ ] **Step 1: write the failing test**

```rust
#[test]
fn click_needs_press_inside() {
    let r = Rect::new(0.0, 0.0, 10.0, 10.0);
    let m = Mouse { pos: vec2(5.0, 5.0), down: false, released: true, press: vec2(50.0, 50.0) };
    assert!(!m.clicked(r));
    assert!(Mouse { press: vec2(1.0, 1.0), ..m }.clicked(r));
}
```

- [ ] **Step 2:** `cargo test tests::click_needs_press_inside`. Expected: the `press` field does not exist.
- [ ] **Step 3:** add the field and the tracking. Update the `Mouse { … }` of the test `end_dialog_ignores_clicks_outside` (with `press` equal to `pos`).
- [ ] **Step 4:** `cargo test` passes.

**Done when:** tests green; by hand, pressing "Score" then releasing on "GO!" starts nothing.

### Task 6: Hardened extraction script (security review 1)

**Files:**
- Create: `tools/test_extract_assets.sh`
- Modify: `tools/extract_assets.sh`

- [ ] **Step 1: write the failing test** (`tools/test_extract_assets.sh`, executable)

```bash
#!/usr/bin/env bash
# extract_assets.sh must refuse an APK holding a symbolic link, even when its path starts with "-".
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/repo/tools" "$t/apk/res/raw" "$t/apk/res/drawable-xxhdpi-v4"
cp "$here/extract_assets.sh" "$t/repo/tools/"
ln -s /etc/hostname "$t/apk/res/raw/texture.png"
printf x > "$t/apk/res/drawable-xxhdpi-v4/ic_launcher.png"
(cd "$t/apk" && zip -q -y -r "$t/-evil.apk" res)
if (cd "$t" && repo/tools/extract_assets.sh -evil.apk) 2> "$t/err"; then echo "FAIL: accepted"; exit 1; fi
grep -q "symbolic link" "$t/err" || { echo "FAIL: $(cat "$t/err")"; exit 1; }
[ ! -e "$t/repo/assets/texture.png" ] || { echo "FAIL: copied"; exit 1; }
echo PASS
```

- [ ] **Step 2:** `tools/test_extract_assets.sh`. Expected: `FAIL` (the message of `realpath` or `ffmpeg` is shown instead of "symbolic link").
- [ ] **Step 3:** write `apk=$(realpath -- "$1")`, then, right after `unzip`, add `if find "$tmp" -type l | grep -q .; then echo "symbolic link in the APK, aborting" >&2; exit 1; fi`.
- [ ] **Step 4:** `tools/test_extract_assets.sh` prints `PASS`.

**Done when:** `PASS`, and the repository's `assets/` folder is untouched.

### Task 7: Do Re Mi only, "clef" in English (audit 4 and 11)

**Files:**
- Modify: `src/main.rs` (remove `LETTERS` and `doremi()`; the settings window only has 3 checkboxes: big buttons, mute, duck; `Menu.settings: Option<[bool; 3]>`)
- Modify: `src/i18n.rs` (remove the `fr` field, now useless; write "clef" in English; add `mod tests`)
- Modify: `CLAUDE.md` (remove "the only deliberate behaviour change" and the mention of "Do Re Mi" in `i18n.rs`)

- [ ] **Step 1: write the failing test** (`i18n.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn english_names_clefs_not_keys() {
        assert!(EN.clefs.iter().chain(EN.table_rows.iter()).all(|c| !c.contains("key")));
        assert_eq!(EN.clefs[0], "G clef");
    }
}
```

- [ ] **Step 2:** `cargo test i18n::tests`. Expected: failure, because the text is still "G key".
- [ ] **Step 3:** write the EN texts ("G clef", "F clef", "G and F clefs", "C 3 clef", "C 4 clef") and do the cleanup in `main.rs`. The `notesMode` key of the `prefs` file is now ignored.
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` pass, and `grep -n "LETTERS\|notesMode\|doremi" src/` returns nothing.

**Done when:** the buttons always show Do Re Mi, whatever the language; no more "Do Re Mi" checkbox in the settings.

## Phase 2 — Performance

### Task 8: Font sizes in steps (audit 3)

**Files:**
- Modify: `src/main.rs` (`text`, `text_width`, tests)

**Interfaces:**
- Produces: `fn font_px(fs: f32) -> (u16, f32)`. It returns an integer size that is a multiple of 8 and at least 8, as well as the `font_scale` such that `size × scale = max(fs, 1)`. The size is rounded up to the next step, so as to always shrink the image and never enlarge it.
- `text()` passes `font_size` and `font_scale` to `TextParams`.
- `text_width()` calls `measure_text(s, Some(font), size, scale)`.

- [ ] **Step 1: write the failing test**

```rust
#[test]
fn font_sizes_are_quantized() {
    let mut sizes = std::collections::BTreeSet::new();
    for i in 8..=1600 {
        let fs = i as f32 * 0.125;
        let (s, k) = font_px(fs);
        assert!(s % 8 == 0 && s >= 8);
        assert!((s as f32 * k - fs.max(1.0)).abs() < 1e-3 && k <= 1.0);
        if fs >= 10.0 { sizes.insert(s); }
    }
    assert!(sizes.len() <= 25);
}
```

- [ ] **Step 2:** `cargo test tests::font_sizes_are_quantized`. Expected: `font_px` not found.
- [ ] **Step 3:** write `font_px` and use it in the two functions.
- [ ] **Step 4:** `cargo test` passes.
- [ ] **Step 5, measurement by hand:** in release, note `ps -o rss= -C solfaread`, resize with the mouse for 20 s, then measure again. Expected: a rise of a few MB at most, against dozens before.

**Done when:** test green, and memory stays stable during a resize.

## Phase 3 — UI/UX (design of 2026-11-30)

Tasks 9 to 16 follow one another in order. Each leaves the game playable.

### Task 9: Adjustable rules, three clefs

**Files:**
- Modify: `src/game.rs` (settings, presets, draw, `Metronom`, `Game`, tests)
- Modify: `src/main.rs` (callers, transitional menus with 3 clefs, score table with 3 rows, `CLEFS` reduced to 3 sprites)
- Modify: `src/i18n.rs` (`clefs` and `table_rows` become `[&str; 3]`)
- Modify: `CLAUDE.md` ("Note numbering": clefs 0 G, 1 F, 2 G + F; remove the section "Fidelity to the original", replaced by a line saying the rules are now those of the spec of 2026-11-30)

**Interfaces:**
- Produces, in `game.rs`:

```rust
pub const CLEF_SPAN: [(u8, u8); 3] = [(12, 32), (0, 20), (0, 32)];
pub const PRESETS: [[(u8, u8); 5]; 3] = [
    [(16, 22), (23, 29), (26, 32), (12, 18), (12, 32)],
    [(10, 16), (3, 9), (14, 20), (0, 6), (0, 20)],
    [(12, 19), (8, 23), (4, 27), (0, 32), (0, 32)],
];
pub const SPEEDS: [i32; 5] = [144, 192, 240, 300, 360]; // D4 ; 240 = normal
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings { pub clef: usize, pub low: u8, pub high: u8, pub interval: u8, pub duration_ms: i32, pub max_speed: i32 }
impl Default for Settings // G, (16, 22), interval 2, 120_000, 240
impl Settings {
    pub fn with_preset(self, level: usize) -> Settings; // level bounded to 0..=4
    pub fn with_clef(self, clef: usize) -> Settings;    // keeps the preset index, or 0 if custom
    pub fn preset(&self) -> Option<usize>;              // first level that matches exactly
    pub fn clamped(self) -> Settings;
}
pub fn placement(clef: usize, n: u8) -> (f32, usize); // C branches removed
impl Notes { pub fn new(s: &Settings) -> Notes }
impl Metronom { pub fn new(end: f32, start: f32, spacing: f32, max_speed: f32, now_ms: f64) -> Metronom }
impl Game { pub fn new(settings: Settings, best: Option<i32>, view_w: f32, now_ms: f64) -> Game }
// Game: `pub settings: Settings` and `pub best: Option<i32>` replace `clef`, `level` and `best: i32`;
// the duration comes from `settings.duration_ms`; `DURATION_MS`, `MAX_SPEED`, `BASES`, `RANGES` and `mode()` disappear.
```

- **Rules of `clamped()`:**
  - a clef greater than 2 becomes 0;
  - with `(a, b) = CLEF_SPAN[clef]`, `low` is bounded between `a` and `b - 1`, then `high` between `low + 1` and `b`;
  - `interval` is bounded between 1 and 7;
  - `duration_ms` is bounded between 30,000 and 300,000, then rounded to the nearest multiple of 30,000;
  - `max_speed` takes the nearest value of `SPEEDS`.
- **Draw** (only the tests constrain it; here is the recommended method):
  - the first note is uniform in `[low, high]`;
  - then, `d` is drawn uniformly in `1..=2·interval−1`, with a random direction;
  - if the note leaves the range, the other direction is taken. If it still leaves, the greatest possible distance is taken in the direction that leaves the most room.
- **Transitional in `main.rs`, removed in task 10:**
  - `new_game(prefs, s: Settings)`;
  - the best score is stored under the key `s.preset().map(|p| (s.clef * 10 + p).to_string())`, and nothing is saved for a custom game;
  - the menus build `Settings::default().with_clef(clef).with_preset(level)`.

- [ ] **Step 1: write the failing tests** (`game.rs`). Replace `ranges` and `grand_staff_alternates`, remove the C cases from `bottom_line`, and switch `ready()` to `Game::new(Settings::default(), None, 1000.0, 0.0)`.

```rust
#[test]
fn presets_and_spans() {
    assert_eq!(Settings::default().preset(), Some(0));
    assert_eq!(Settings::default().with_clef(2).with_preset(4).preset(), Some(3)); // D3: lvl 4 = lvl 5
    let custom = Settings { low: 13, high: 30, ..Settings::default() };
    assert_eq!(custom.preset(), None);
    assert_eq!(custom.with_clef(1), Settings { clef: 1, low: 10, high: 16, ..custom });
}

#[test]
fn settings_are_clamped() {
    let s = Settings { clef: 9, low: 40, high: 2, interval: 0, duration_ms: 1, max_speed: -5 };
    assert_eq!(s.clamped(), Settings { clef: 0, low: 31, high: 32, interval: 1, duration_ms: 30_000, max_speed: 144 });
    assert_eq!(Settings { duration_ms: 104_000, max_speed: 250, ..Settings::default() }.clamped().duration_ms, 90_000);
}

#[test]
fn clef_change_keeps_settings_valid() {
    for clef in 0..3 {
        for (low, high) in [(0, 1), (12, 32), (25, 26), (0, 32)] {
            let s = Settings { clef, low, high, ..Settings::default() }.clamped();
            for to in 0..3 { let t = s.with_clef(to); assert_eq!(t, t.clamped(), "{clef} {low}-{high} -> {to}"); }
        }
    }
}

#[test]
fn draws_follow_settings() {
    for clef in 0..3 { for level in 0..5 { for interval in 1..=7 {
        let s = Settings { interval, ..Settings::default().with_clef(clef).with_preset(level) };
        let mut q = Notes::new(&s);
        let v: Vec<u8> = (0..500).map(|_| q.next()).collect();
        assert!(v.iter().all(|&n| n >= s.low && n <= s.high));
        assert!(v.windows(2).all(|w| w[0] != w[1])); // D2
    }}}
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
    a.update(1000.0, 10.0);
    b.update(1000.0, 10.0);
    assert!(((1000.0 - b.offset) - 2.0 * (1000.0 - a.offset)).abs() < 1e-3);
}

#[test]
fn game_ends_after_its_duration() {
    let mut g = Game::new(Settings { duration_ms: 30_000, ..Settings::default() }, None, 1000.0, 0.0);
    let (mut t, mut end) = (0.0, None);
    while t < 40_000.0 { t += 16.0; let (_, pos) = g.visible(1000.0); if g.tick(pos, t) { assert!(end.is_none()); end = Some(t); } }
    assert!(end.is_some_and(|e| (30_000.0..=30_016.0).contains(&e)));
}
```

- [ ] **Step 2:** `cargo test game::tests`. Expected: compile errors (`Settings`, `PRESETS` not found).
- [ ] **Step 3:** write the interfaces above. Adapt the existing tests (`stops_at_bar` and `wraps` with `240.0`, `ends_after_two_minutes` with the default settings). Adapt `main.rs`, `i18n.rs` and `CLAUDE.md`.
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` pass.
- [ ] **Step 5, by hand:** play a game in G, in F and in G + F, and the menus only offer 3 clefs.

**Done when:** tests green, no more trace of the C clefs or of `BASES` / `RANGES` in `src/`.

### Task 10: SQLite database in place of `prefs.rs`

**Files:**
- Create: `src/db.rs`
- Delete: `src/prefs.rs`
- Modify: `Cargo.toml` (`cargo add rusqlite --features bundled`)
- Modify: `src/game.rs` (answer log, `Game::new` receives `started_at`)
- Modify: `src/main.rs` (`Prefs` replaced by `Db` everywhere, saving at the end of a game and on abandoning)
- Modify: `CLAUDE.md` (line `prefs.rs` → `db.rs`; build command: C compiler required; dependency rule: the author decides)
- Modify: `README.md` (data location, C compiler)

**Interfaces:**
- Produces, in `game.rs`:

```rust
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Answer { pub note: u8, pub key: Option<usize>, pub correct: bool, pub response_ms: Option<i64> }
// Game: `pub answers: Vec<Answer>` and `pub started_at: i64` (Unix seconds).
// `response_ms` = metronom.time at the moment of the answer − metronom.time when the note became current.
// A note marked missed in `visible()` adds Answer { key: None, correct: false, response_ms: None }.
impl Game { pub fn new(settings: Settings, best: Option<i32>, view_w: f32, now_ms: f64, started_at: i64) -> Game }
```

- Produces, in `db.rs`:

```rust
pub struct Db { conn: Option<rusqlite::Connection> }   // None = nothing is saved
pub struct GameRecord<'a> { pub started_at: i64, pub settings: Settings, pub score: i32, pub finished: bool, pub answers: &'a [Answer] }
pub struct HistoryRow { pub month: u8, pub day: u8, pub time: String, pub settings: Settings, pub score: i32, pub finished: bool, pub record: bool }
pub const HISTORY_LIMIT: usize = 500;
pub fn data_path(xdg_data_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf>;
impl Db {
    pub fn open() -> Db;                    // data_path(env XDG_DATA_HOME, env HOME), then open_at; None → disabled()
    pub fn open_at(path: &Path) -> Db;      // creates the folder, busy_timeout 1000 ms, migration; any error → warn + disabled
    pub fn disabled() -> Db;
    pub fn available(&self) -> bool;
    pub fn setting(&self, key: &str) -> Option<i64>;   // TEXT value read as an integer, None if missing or unreadable
    pub fn set_setting(&self, key: &str, value: i64);
    pub fn flag(&self, key: &str) -> bool;             // setting != 0
    pub fn load_settings(&self) -> Settings;           // keys clef, low, high, interval, duration_ms, max_speed; missing → default; then clamped()
    pub fn save_settings(&self, s: &Settings);
    pub fn save_game(&self, g: &GameRecord) -> Option<i64>;   // one transaction, returns the id
    pub fn best(&self, s: &Settings) -> Option<i32>;          // finished games with identical settings
    pub fn history(&self, limit: usize) -> Option<Vec<HistoryRow>>; // None = unavailable; most recent first
}
fn warn(msg: impl std::fmt::Display); // let _ = writeln!(std::io::stderr(), "solfaread: {msg}")
```

- Schema v1 is the one in the spec (`settings`, `games`, `answers`, with `PRAGMA user_version = 1`). A database whose `user_version` is greater than 1 disables saving.
- **`data_path`:**
  - `$XDG_DATA_HOME/solfaread/solfaread.db` if the variable is absolute;
  - otherwise `$HOME/.local/share/solfaread/solfaread.db`;
  - `None` if `HOME` is empty or missing.
- **In `history`, the dates come from SQLite:** `CAST(strftime('%m', started_at, 'unixepoch', 'localtime') AS INTEGER)`, likewise for `%d`, and `strftime('%H:%M', …)`.
- **`record`:** the game is finished and its id is the first of the subquery "finished games with identical settings, sorted by `score DESC, started_at ASC, id ASC`".
- **Setting keys, in addition to the game settings:** `mute`, `mute_duck`, and `big_buttons` (transitional until task 13).
- **In `main.rs`:**
  - save the game as soon as `g.tick()` returns `true`, with `finished: true`, before the end window. The window no longer saves anything;
  - Esc in a game: save with `finished: false` if `answers` is not empty;
  - the end title is "best score" if `score > best.unwrap_or(0)`;
  - the transitional menu starts from `db.load_settings()`, and GO calls `save_settings`.

- [ ] **Step 1: write the failing tests.**
  - In `game.rs`: adapt `ready()` to `started_at = 0`, then

```rust
#[test]
fn answers_are_logged() {
    let (mut g, n) = ready();
    g.press((note_name(n) + 1) % 7); g.apply_key();
    assert_eq!(g.answers.len(), 1);
    let a = g.answers[0];
    assert_eq!((a.note, a.key, a.correct), (n, Some((note_name(n) + 1) % 7), false));
    assert!(a.response_ms.is_some_and(|ms| ms >= 0));
}
```

    and add to `missed_note_moves_on`: `assert_eq!(g.answers.last().map(|a| a.key), Some(None));`.

  - In `db.rs`: an in-memory database with `Connection::open_in_memory()` (helper `#[cfg(test)] fn memory() -> Db`), and temporary files in `std::env::temp_dir()`, named with the pid and deleted at the end, along with their `-journal` and `-wal`.

```rust
fn rec(t: i64, s: Settings, score: i32, finished: bool) -> GameRecord<'static> {
    GameRecord { started_at: t, settings: s, score, finished, answers: &[] }
}

fn temp(name: &str) -> PathBuf { std::env::temp_dir().join(format!("solfaread-{}-{name}.db", std::process::id())) }
fn cleanup(p: &Path) { for ext in ["", "-journal", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{ext}", p.display())); } }

#[test]
fn fresh_db_is_version_1() {
    let db = memory();
    let c = db.conn.as_ref().unwrap();
    assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    let n: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('settings', 'games', 'answers')", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3);
}

#[test]
fn settings_default_when_missing_or_garbage() {
    let db = memory();
    assert_eq!(db.load_settings(), Settings::default());
    db.set_setting("interval", 99);
    assert_eq!(db.load_settings().interval, 7);
    db.conn.as_ref().unwrap().execute("INSERT OR REPLACE INTO settings VALUES ('low', 'abc')", []).unwrap();
    assert_eq!(db.load_settings().low, Settings::default().low);
}

#[test]
fn game_roundtrip() {
    let db = memory();
    let answers = [Answer { note: 16, key: Some(0), correct: true, response_ms: Some(812) },
                   Answer { note: 18, key: None, correct: false, response_ms: None }];
    let id = db.save_game(&GameRecord { started_at: 1_764_511_331, settings: Settings::default(), score: 1, finished: true, answers: &answers }).unwrap();
    let rows = db.history(10).unwrap();
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!((r.settings, r.score, r.finished, r.record), (Settings::default(), 1, true, true));
    assert!((1..=12).contains(&r.month) && (1..=31).contains(&r.day) && r.time.len() == 5);
    let n: i64 = db.conn.as_ref().unwrap().query_row("SELECT COUNT(*) FROM answers WHERE game_id = ?1", [id], |x| x.get(0)).unwrap();
    assert_eq!(n, 2);
}

#[test]
fn best_counts_finished_identical_settings_only() {
    let db = memory();
    let s = Settings::default();
    let other = Settings { interval: 3, ..s };
    db.save_game(&rec(1, s, 30, true)); db.save_game(&rec(2, s, 50, false)); db.save_game(&rec(3, other, 40, true));
    assert_eq!(db.best(&s), Some(30));
    assert_eq!(db.best(&other), Some(40));
    assert_eq!(db.best(&Settings { duration_ms: 60_000, ..s }), None);
}

#[test]
fn record_flag_marks_oldest_best() {
    let db = memory();
    let s = Settings::default();
    db.save_game(&rec(1, s, 42, true)); db.save_game(&rec(2, s, 42, true)); db.save_game(&rec(3, s, 30, true)); db.save_game(&rec(4, s, 99, false));
    let flags: Vec<(i32, bool)> = db.history(10).unwrap().iter().map(|r| (r.score, r.record)).collect();
    assert_eq!(flags, [(99, false), (30, false), (42, false), (42, true)]);
}

#[test]
fn history_is_limited_newest_first() {
    let db = memory();
    for t in 0..30 { db.save_game(&rec(t, Settings::default(), t as i32, true)); }
    let scores: Vec<i32> = db.history(10).unwrap().iter().map(|r| r.score).collect();
    assert_eq!(scores, (20..30).rev().collect::<Vec<_>>());
}

#[test]
fn garbage_file_disables_saving() {
    let p = temp("garbage");
    std::fs::write(&p, b"not a database at all, really").unwrap();
    let db = Db::open_at(&p);
    assert!(!db.available());
    assert_eq!(db.save_game(&rec(1, Settings::default(), 1, true)), None);
    assert!(db.history(10).is_none());
    assert_eq!(std::fs::read(&p).unwrap(), b"not a database at all, really");
    cleanup(&p);
}

#[test]
fn newer_schema_disables_saving() {
    let p = temp("newer");
    rusqlite::Connection::open(&p).unwrap().execute_batch("PRAGMA user_version = 99").unwrap();
    assert!(!Db::open_at(&p).available());
    cleanup(&p);
}

#[test]
fn locked_db_gives_up_quickly() {
    let p = temp("locked");
    let a = Db::open_at(&p);
    a.conn.as_ref().unwrap().execute_batch("BEGIN EXCLUSIVE").unwrap();
    let t = std::time::Instant::now();
    let b = Db::open_at(&p); // may already give up here: disabled is also a success
    assert_eq!(b.save_game(&rec(1, Settings::default(), 1, true)), None);
    assert!(t.elapsed().as_secs() < 3);
    cleanup(&p);
}

#[test]
fn data_path_rules() {
    let p = |x: Option<&str>, h: Option<&str>| data_path(x.map(Into::into), h.map(Into::into));
    assert_eq!(p(Some("/x"), Some("/h")), Some("/x/solfaread/solfaread.db".into()));
    assert_eq!(p(Some("rel"), Some("/h")), Some("/h/.local/share/solfaread/solfaread.db".into()));
    assert_eq!(p(Some(""), Some("/h")), Some("/h/.local/share/solfaread/solfaread.db".into()));
    assert_eq!(p(None, Some("")), None);
    assert_eq!(p(None, None), None);
}
```

- [ ] **Step 2:** `cargo test`. Expected: compile errors (`db`, `Answer` not found).
- [ ] **Step 3:** add `rusqlite` (`bundled` feature), write `db.rs`, the answer log and the wiring in `main.rs`, then delete `prefs.rs` and `fn save`. Add `0` as `started_at` to the `Game::new` calls in the tests (`ready()`, `game_ends_after_its_duration`).
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` pass, and `grep -rn "Prefs\|prefs::" src/` returns nothing.
- [ ] **Step 5, by hand:**
  - play a game, then close the window on the end box; relaunch: the best score is there;
  - run `XDG_DATA_HOME=/proc target/release/solfaread`: the game works, a message is shown on stderr, and nothing crashes.

**Done when:** tests green, self-contained binary (`ldd` does not show `libsqlite3`), and the old `prefs` file is neither read nor touched.

### Task 11: Theme, fonts and widgets (`ui.rs`)

**Files:**
- Create: `src/ui.rs`. Move into it from `main.rs`: `Mouse`, `text`, `text_width`, `centered`, `font_px`, `button`, `checkbox`, `dropdown` (until task 15), `dialog` and `dialog_result`, with their tests.
- Add: `assets/AtkinsonHyperlegible-Regular.ttf`, `assets/AtkinsonHyperlegible-Bold.ttf` (official source: repository `googlefonts/atkinson-hyperlegible`), `assets/NotoMusic-Regular.ttf` (copied from `/usr/share/fonts/truetype/noto/NotoMusic-Regular.ttf`), `assets/OFL-AtkinsonHyperlegible.txt`, `assets/OFL-NotoMusic.txt`.
- Delete: `assets/DejaVuSans.ttf`, `assets/DejaVuSerif-BoldItalic.ttf`, `assets/DejaVu-LICENSE`, `assets/background.png`.
- Modify: `src/main.rs` (`Assets` receives `Fonts`; plain `BG` background; all screens take the theme colours; sizes in `unit()` instead of `dp()`, except the game screen's `layout()`, replaced in task 13)
- Modify: `CLAUDE.md` and `README.md` (fonts and licences)

**Interfaces:**
- Produces, in `ui.rs`:

```rust
pub const BG: Color;          // #15171c
pub const SURFACE: Color;     // #1c1f26
pub const BUTTON: Color;      // #262a33
pub const BUTTON_DOWN: Color; // #343946
pub const TEXT: Color;        // #eef0f4
pub const TEXT_DIM: Color;    // #9aa1b0
pub const ACCENT: Color;      // #ffbe46
pub const PAPER: Color;       // #fbf8f1
pub const INK: Color;         // #141414
pub const STAFF_LINE: Color;  // #2a2a2a
pub const BAR: Color;         // #b9b2a3
pub const WRONG: Color;       // #d33a3a (to be darkened if the contrast test requires it)
pub const RIGHT_HALO: Color;  // rgba(46,157,91,0.35)
pub const CURRENT: Color;     // ACCENT at 20% opacity
pub const MIN_TEXT_PX: f32 = 12.0;
pub struct Fonts { pub regular: Font, pub bold: Font, pub music: Font }
pub fn unit(w: f32, h: f32) -> f32;                        // min(w / 1280, h / 720): 1.0 = size of the mockups
pub fn contrast(a: Color, b: Color) -> f32;                // WCAG 2 contrast ratio
pub fn font_px(fs: f32) -> (u16, f32);                     // the one from task 8, with fs brought up to at least MIN_TEXT_PX
pub fn slider_pick(track: Rect, steps: usize, x: f32) -> usize;  // 0 on the left, steps-1 on the right, bounded
pub fn segment_at(r: Rect, n: usize, p: Vec2) -> Option<usize>;  // n equal parts, None outside r
pub fn slider(f: &Fonts, m: Mouse, r: Rect, label: &str, value: &str, ends: (&str, &str), steps: usize, index: &mut usize, u: f32);
pub fn segmented(f: &Fonts, m: Mouse, r: Rect, items: &[(&str, &str)], selected: &mut usize, u: f32); // (Noto Music glyph, label)
```

  `slider` follows the mouse as long as the button is held down and the press started on its track (`m.press`).

- [ ] **Step 1, risk, by hand (do it first):** load `NotoMusic-Regular.ttf`, then provisionally draw "𝄞 𝄢" (U+1D11E, U+1D122) at 120 px on the start screen, run the game, look, and remove this drawing.
  - Expected: two readable clefs.
  - **If an empty square or nothing is shown: stop and warn the author.** Another way of drawing the clefs will have to be decided.
- [ ] **Step 2: write the failing tests** (`ui.rs`). Move `font_sizes_are_quantized` and `click_needs_press_inside` from `main.rs`. In the first, replace `fs.max(1.0)` with `fs.max(MIN_TEXT_PX)`. Then

```rust
#[test]
fn contrast_meets_aa() {
    for (fg, bg, min) in [(TEXT, BG, 4.5), (TEXT_DIM, BG, 4.5), (TEXT, BUTTON, 4.5), (INK, PAPER, 4.5),
                          (WRONG, PAPER, 4.5), (BG, ACCENT, 4.5), (STAFF_LINE, PAPER, 3.0), (ACCENT, BG, 3.0)] {
        assert!(contrast(fg, bg) >= min, "{fg:?} on {bg:?}: {}", contrast(fg, bg));
    }
    assert!((contrast(WHITE, BLACK) - 21.0).abs() < 0.01);
}

#[test]
fn tiny_text_stays_readable() {
    let (s, k) = font_px(3.0);
    assert!(s as f32 * k >= MIN_TEXT_PX - 1e-3);
}

#[test]
fn slider_pick_clamps() {
    let t = Rect::new(100.0, 0.0, 200.0, 10.0);
    assert_eq!(slider_pick(t, 7, 0.0), 0);
    assert_eq!(slider_pick(t, 7, 1000.0), 6);
    assert_eq!(slider_pick(t, 7, 200.0), 3);
}

#[test]
fn segment_at_splits_evenly() {
    let r = Rect::new(0.0, 0.0, 300.0, 50.0);
    assert_eq!(segment_at(r, 3, vec2(10.0, 10.0)), Some(0));
    assert_eq!(segment_at(r, 3, vec2(299.0, 10.0)), Some(2));
    assert_eq!(segment_at(r, 3, vec2(10.0, 60.0)), None);
}
```

- [ ] **Step 3:** `cargo test ui::tests`. Expected: compile errors (`ui` module missing).
- [ ] **Step 4:** create `ui.rs`, move the code, add the fonts and change the style of the screens. If `contrast_meets_aa` fails on a colour, adjust that colour; the spec allows it.
- [ ] **Step 5:** `cargo test` and `cargo clippy --all-targets` pass, and `grep -rn "DejaVu\|background" src/` returns nothing.

**Done when:** tests green, all screens in the dark theme with Atkinson Hyperlegible, and the Noto Music clefs confirmed at step 1.

### Task 12: Keyboard and note buttons on press

**Files:**
- Modify: `src/ui.rs` (keys, `Mouse.pressed`, note button)
- Modify: `src/main.rs` (`game_screen` reads the keys; Enter on the start screen does GO)
- Modify: `README.md` and `CLAUDE.md` (keys)

**Interfaces:**
- Produces, in `ui.rs`:

```rust
pub const NOTE_KEYS: [KeyCode; 7] = [KeyCode::S, KeyCode::D, KeyCode::F, KeyCode::G, KeyCode::H, KeyCode::J, KeyCode::K];
pub const KEY_LABELS: [&str; 7] = ["S", "D", "F", "G", "H", "J", "K"];
pub fn note_for_key(k: KeyCode) -> Option<usize>;
// Mouse: new field `pressed: bool` (is_mouse_button_pressed(Left) during this frame)
pub fn pressed(m: Mouse, r: Rect) -> bool;   // m.pressed && r.contains(m.pos)    (D1)
pub fn note_button(f: &Fonts, m: Mouse, r: Rect, name: &str, key: &str, lit: bool, fs: f32) -> bool;
// drawn in BUTTON_DOWN if `lit` or if the mouse is held down on it; key letter in the top-left
// corner, in TEXT_DIM; returns pressed(m, r)
```

- In `game_screen`, for each `i` such that `is_key_pressed(NOTE_KEYS[i])`, call `g.press(i)` (the last one wins, as for clicks). `lit = is_key_down(NOTE_KEYS[i])`.
- On the start screen, `Enter` or `KpEnter`, with no open list or dialog window, has the same effect as GO.

- [ ] **Step 1: write the failing tests**

```rust
#[test]
fn keys_map_to_notes() {
    for (i, k) in NOTE_KEYS.iter().enumerate() { assert_eq!(note_for_key(*k), Some(i)); }
    assert_eq!(note_for_key(KeyCode::A), None);
    assert_eq!(note_for_key(KeyCode::Key1), None);
}

#[test]
fn note_buttons_fire_on_press() {
    let r = Rect::new(0.0, 0.0, 10.0, 10.0);
    let m = Mouse { pos: vec2(5.0, 5.0), down: true, released: false, press: vec2(5.0, 5.0), pressed: true };
    assert!(pressed(m, r));
    assert!(!pressed(Mouse { pressed: false, released: true, ..m }, r));
    assert!(!pressed(Mouse { pos: vec2(50.0, 5.0), ..m }, r));
}
```

- [ ] **Step 2:** `cargo test ui::tests`. Expected: compile errors.
- [ ] **Step 3:** write the interfaces and the wiring. Add `pressed: false` to the `Mouse` literals of the existing tests (`click_needs_press_inside`, `end_dialog_ignores_clicks_outside`).
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` pass.
- [ ] **Step 5, by hand:** a whole game on the keyboard (AZERTY), and Enter starts the game from the start screen.

**Done when:** tests green, playable on the keyboard as with the mouse, with the letter shown on each button.

### Task 13: Staff drawn by code and new game screen

**Files:**
- Create: `src/staff.rs`. Move `Staff` and `draw_zone` into it from `main.rs`, rewritten without the atlas.
- Modify: `src/game.rs` (right-answer halo)
- Modify: `src/main.rs` (`game_layout` replaces `layout`, `dpi`, `dp` and `staff_ratio`; new game screen; removal of the "Big buttons" setting, the settings window only has 2 checkboxes; removal of the atlas constants)
- Delete: `assets/texture.png`
- Modify: `tools/extract_assets.sh` (it only keeps the sounds and the icons: no more `texture.png`, `background`, or DejaVu fonts)
- Modify: `CLAUDE.md` (sections "Units" and "Frame order": no more atlas or virtual DPI)

**Interfaces:**
- Produces, in `staff.rs` (staff units, y upwards from the bottom of the staff):

```rust
pub const LINES: [f32; 5] = [35.0, 42.0, 49.0, 56.0, 63.0];
pub fn head_y(k: f32) -> f32;          // 14.0 + 3.5 * k (k = 6 → 35, bottom line)
pub fn stem_down(k: f32) -> bool;      // k >= 10.0 (middle line and above)
pub fn ledgers(k: f32) -> Vec<f32>;    // below: 28, 21, 14… while p > head_y(k) − 3.5; above: 70, 77, 84… while p < head_y(k) + 1.5
pub fn draw_zone(f: &Fonts, g: &Game, notes: &[VisNote], band: Rect, ratio: f32);
```

  Geometry of a note at abscissa `x`:
  - head: ellipse centred at `(x + 5.5, head_y(k))`, radii 5.5 and 4, tilted by −20°;
  - stem: 25 units, upwards from the right edge (`x + 11`), or downwards from the left edge (`x`);
  - ledger lines: from `x − 3` to `x + 14`;
  - window of the current note: `(x − 3, 0, 17, 100)`, in `CURRENT`;
  - name of a wrong note: in `WRONG`, bold font, below the head if the stem goes up, above if it goes down;
  - clefs: Noto Music glyphs, the G clef wrapped around the 2nd line (49 − 7 = 42) and the F clef framing the 4th line (56). Size and position are to be tuned by eye.
- Produces, in `game.rs`:

```rust
pub const FLASH_MS: f64 = 250.0;
// VisNote receives `pub flash: f32`: 1.0 just after a right answer on this note, then 0.0 after FLASH_MS
// (computed with metronom.time). Game keeps `flash: Option<(i32, f64)>` (index in the queue, time),
// shifted by −1 when tick() removes the first note.
```

- Produces, in `main.rs`:

```rust
struct GameLayout { top: Rect, band: Rect, keys: Rect, ratio: f32 }
fn game_layout(w: f32, h: f32, both: bool) -> GameLayout;
// margins 18·u, top bar 32·u, row of 7 buttons over the full width (minus the margins),
// button height min(0.16·h, 0.75·width of a button), band = the rest, at least 1 px;
// ratio = band.h / (if both { 200 } else { 100 }), bounded to w / (START_X + 2·SPACING)
fn remaining_label(ms: f64) -> String;   // "m:ss", rounded up to the next second
fn time_bar_alarm(remaining_ms: f64) -> bool;   // < 10_000
```

  The top bar shows, from left to right:
  - "Score" in `TEXT_DIM`, then the score;
  - a thin bar in `ACCENT`, or in `WRONG` if `time_bar_alarm`, filled according to the remaining time;
  - `remaining_label`.

  The buttons are those of task 12. The `RIGHT_HALO` halo has its opacity multiplied by `flash`.

- [ ] **Step 1: write the failing tests**

```rust
// staff.rs
#[test]
fn ledgers_follow_original_rule() {
    assert_eq!(ledgers(4.0), vec![28.0]);
    assert_eq!(ledgers(2.0), vec![28.0, 21.0]);
    assert!(ledgers(5.0).is_empty() && ledgers(6.0).is_empty() && ledgers(15.0).is_empty());
    assert_eq!(ledgers(16.0), vec![70.0]);
    assert_eq!(ledgers(20.0), vec![70.0, 77.0, 84.0]);
}

#[test]
fn stems_flip_at_middle_line() {
    assert_eq!(head_y(10.0), 49.0);
    assert!(!stem_down(9.0) && stem_down(10.0));
}

// game.rs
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

// main.rs
#[test]
fn game_layout_sane() {
    for (w, h) in [(1.0, 1.0), (220.0, 720.0), (320.0, 200.0), (1280.0, 720.0), (3840.0, 2160.0), (3840.0, 400.0), (800.0, 2000.0)] {
        for both in [false, true] {
            let l = game_layout(w, h, both);
            for r in [l.top, l.band, l.keys] { assert!(r.w >= 0.0 && r.h >= 0.0 && r.x >= 0.0 && r.y >= 0.0 && r.right() <= w + 0.5 && r.bottom() <= h + 0.5); }
            assert!(l.ratio > 0.0 && w / l.ratio >= START_X + 2.0 * SPACING - 1e-3);
        }
    }
}

#[test]
fn time_labels() {
    assert_eq!(remaining_label(120_000.0), "2:00");
    assert_eq!(remaining_label(59_001.0), "1:00");
    assert_eq!(remaining_label(9_500.0), "0:10");
    assert_eq!(remaining_label(0.0), "0:00");
    assert!(time_bar_alarm(9_999.0) && !time_bar_alarm(10_000.0));
}
```

  Delete `layout_sane` and `narrow_window_shows_two_notes` (task 2): `game_layout_sane` replaces them.

- [ ] **Step 2:** `cargo test`. Expected: compile errors.
- [ ] **Step 3:** write `staff.rs`, the halo, `game_layout` and the new screen. Remove the atlas, `texture.png`, `dpi`, `dp`, `layout` and the `big_buttons` setting. Update the script and CLAUDE.md.
- [ ] **Step 4:** `cargo test`, `cargo clippy --all-targets` and `tools/test_extract_assets.sh` pass. `grep -rn "texture\|atlas\|fn dp\|fn dpi\|big_buttons" src/` returns nothing.
- [ ] **Step 5, by hand** (compare with `docs/superpowers/specs/2026-11-30-modernisation-mockups/game.png`):
  - the three clefs are well placed;
  - the ledger lines are correct in the low and high registers;
  - the stems change direction at the middle line;
  - the green halo appears on a right answer, the note turns red with its name on a wrong one;
  - the time bar turns red at 10 s;
  - the narrow window stays playable.

**Done when:** tests green, game screen matching the mockup, no more graphic asset from the APK in the binary.

### Task 14: End of game and history

**Files:**
- Modify: `src/main.rs` (end panel in place of the end window; `Screen::History` in place of `Screen::Scores`; the "Score" button of the transitional start screen opens the history)
- Modify: `src/i18n.rs` (new texts, short `clefs`, `months`, `day_first`, removal of `table_rows` and `levels_header`)

**Interfaces:**
- Produces, in `main.rs`:

```rust
enum Screen { Start, History { rows: Option<Vec<HistoryRow>>, scroll: f32 }, Game(Game) }
#[derive(Debug, PartialEq)] enum EndTitle { NewBest(Option<i32>), Best(Option<i32>) }  // previous best / current best
fn end_title(score: i32, best: Option<i32>) -> EndTitle;   // NewBest if score > best.unwrap_or(0)
fn tally(answers: &[Answer]) -> (usize, usize);            // (right, wrong with a button); missed ones do not count
fn duration_label(tr: &Tr, ms: i32) -> String;             // "2 min", "1 min 30", "30 s"
fn history_columns(tr: &Tr, r: &HistoryRow) -> [String; 5]; // date, clef · level or custom, duration, score or "–", mark
fn clamp_scroll(scroll: f32, content_h: f32, view_h: f32) -> f32;   // within [0, max(0, content_h − view_h)]
```

- Produces, in `i18n.rs`:
  - `clefs: [&str; 3]`: `["G clef", "F clef", "G and F clefs"]`;
  - `months: [&str; 12]`: `["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]`;
  - `day_first: bool`: false, "Nov 30 21:42" (removed later with the French table).
- Texts:

  | Field | Text |
  |---|---|
  | `game_over` | Game over |
  | `new_best` | New best! |
  | `previous` | previous: |
  | `best` | Best: |
  | `right` | right |
  | `wrong` | wrong |
  | `play_again` | Play again |
  | `home` | Home |
  | `enter` | Enter |
  | `esc` | Esc |
  | `level` | Level |
  | `custom` | custom |
  | `abandoned` | abandoned |
  | `record_mark` | ★ best |
  | `history` | History |
  | `history_unavailable` | History unavailable |

- **End panel:**
  - Enter or "Play again" restarts `new_game(db, g.settings)`;
  - Esc or "Home" goes back to the start screen;
  - a click outside the panel is ignored (we keep `end_dialog_ignores_clicks_outside`).
- **History:**
  - the rows are loaded only once, with `db.history(HISTORY_LIMIT)`, on entering the screen;
  - the wheel (`mouse_wheel().1`) scrolls, bounded by `clamp_scroll`;
  - Esc goes back to the start screen;
  - if `rows` is `None`, the screen shows `history_unavailable`.

- [ ] **Step 1: write the failing tests**

```rust
#[test]
fn end_title_cases() {
    assert_eq!(end_title(48, Some(42)), EndTitle::NewBest(Some(42)));
    assert_eq!(end_title(10, None), EndTitle::NewBest(None));
    assert_eq!(end_title(0, None), EndTitle::Best(None));
    assert_eq!(end_title(42, Some(42)), EndTitle::Best(Some(42)));
}

#[test]
fn tally_ignores_missed_notes() {
    let a = |key, correct| Answer { note: 16, key, correct, response_ms: None };
    assert_eq!(tally(&[a(Some(0), true), a(Some(1), false), a(None, false), a(Some(0), true)]), (2, 1));
}

#[test]
fn history_labels() {
    let row = HistoryRow { month: 11, day: 30, time: "21:42".into(), settings: Settings::default().with_preset(3),
                           score: 48, finished: true, record: true };
    assert_eq!(history_columns(&i18n::EN, &row), ["Nov 30 21:42", "G clef · Level 4", "2 min", "48", "★ best"].map(String::from));
    let custom = HistoryRow { settings: Settings { clef: 2, low: 1, high: 30, duration_ms: 90_000, ..Settings::default() },
                              finished: false, record: false, ..row };
    assert_eq!(history_columns(&i18n::EN, &custom)[1..], ["G and F clefs · custom", "1 min 30", "–", "abandoned"].map(String::from));
}

#[test]
fn scroll_is_clamped() {
    assert_eq!(clamp_scroll(-50.0, 1000.0, 400.0), 0.0);
    assert_eq!(clamp_scroll(900.0, 1000.0, 400.0), 600.0);
    assert_eq!(clamp_scroll(100.0, 300.0, 400.0), 0.0);
}
```

- [ ] **Step 2:** `cargo test`. Expected: compile errors.
- [ ] **Step 3:** write the interfaces, the panel (mockup `start-and-end.png`, lower part) and the history screen. Delete `scores_screen` and `Screen::Scores`. In `i18n::tests::english_names_clefs_not_keys`, remove `table_rows`, which no longer exists.
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` pass.
- [ ] **Step 5, by hand:**
  - finish a game: the panel is correct, Enter replays;
  - abandon a game with Esc: it shows up as "abandoned" in the history;
  - the wheel scrolls the history.

**Done when:** tests green, panel and history matching the spec.

### Task 15: "Settings up front" start screen

**Files:**
- Create: `src/start.rs` (state and drawing of the start screen, pure computation helpers)
- Modify: `src/staff.rs` (`note_at`, `draw_ambitus`)
- Modify: `src/main.rs` (`Screen::Start` delegates to `start.rs`; removal of `Menu`, of the old `start_screen` and of the settings window, replaced by the "Sound" window)
- Modify: `src/ui.rs` (removal of `dropdown`)
- Modify: `src/i18n.rs` (start screen texts; removal of `levels`, `score`, `settings` and `big_buttons`)

**Interfaces:**
- Produces, in `staff.rs`:

```rust
pub fn note_at(clef: usize, y: f32) -> u8;
// natural note closest to a height y (staff units, from the bottom of the band):
// G k = round((y − 14) / 3.5), n = k + 12; F n = k; G + F: if y >= 100, n = round((y − 114) / 3.5) + 12
// bounded to at least 16, otherwise n = round((y − 14) / 3.5) bounded to at most 15; then bounded to CLEF_SPAN[clef]
pub fn draw_ambitus(f: &Fonts, band: Rect, s: &Settings, ratio: f32); // scale from low to high, ends in ACCENT, pale ACCENT background
```

- Produces, in `start.rs`:

```rust
#[derive(Clone, Copy, PartialEq, Debug)] pub enum End { Low, High }
#[derive(Debug, PartialEq)] pub enum EscapeAction { CloseDialog, CancelDrag, Quit }
pub struct Start { pub settings: Settings, drag: Option<(End, Settings)>, sound: Option<[bool; 2]>, best: Option<(Settings, Option<i32>)> }
pub fn drag_to(s: Settings, end: End, n: u8) -> Settings;       // low < high always, within CLEF_SPAN
pub fn escape_action(sound_open: bool, dragging: bool) -> EscapeAction;
pub fn interval_name(tr: &Tr, interval: u8) -> &'static str;    // 1 second … 7 octave
pub fn speed_index(max_speed: i32) -> usize;                    // index in SPEEDS
pub fn duration_index(ms: i32) -> usize;                        // (ms / 30_000) − 1
pub fn start_screen(a: &mut Assets, tr: &Tr, db: &Db, st: &mut Start) -> Option<Screen>;
```

  Layout, following the mockup `start-and-end.png`, upper part:
  - header: "SolfaRead", and on the right the links "History" and "Sound";
  - "Clef": `segmented` with 3 items, glyphs 𝄞, 𝄢 and 𝄞𝄢;
  - "Presets": 5 big buttons "Level N" with "N notes", in `ACCENT` if `settings.preset() == Some(i)`;
  - "Notes": `draw_ambitus` on a paper band;
  - three `slider`s: interval (7 steps), duration (10 steps), speed (5 steps);
  - "Best for these settings N", or "–", taken from `db.best`. The result is cached in `best` and only recomputed when `settings` changes;
  - "GO!" button in `ACCENT`, marked "Enter".

  An end is dragged by pressing within 12·u of its head: `drag = Some((end, settings before the drag))`. During the drag, `settings = drag_to(…, note_at(clef, mouse_y in units))`.

  GO or Enter: `db.save_settings`, then the game. The "Sound" window contains "Mute" and "Mute the duck"; it is drawn over the start screen, which stays visible but inert (`Mouse::NONE`). OK saves; Esc or a click outside cancels.

  Esc: `escape_action`. For `CancelDrag`, the settings from before the drag are restored.
- Texts:

  | Field | Text |
  |---|---|
  | `clef_label` | Clef |
  | `presets` | Presets |
  | `notes_label` | Notes |
  | `notes_count` | notes |
  | `interval_label` | Interval between notes |
  | `stepwise` | stepwise |
  | `leaps` | big leaps |
  | `intervals[7]` | second, third, fourth, fifth, sixth, seventh, octave |
  | `duration_label` | Duration |
  | `speed_label` | Speed |
  | `speeds[5]` | very slow, slow, normal, fast, very fast |
  | `best_for_settings` | Best for these settings |
  | `sound` | Sound |
  | `mute` | Mute |
  | `mute_duck` | Mute the duck |

- [ ] **Step 1: write the failing tests**

```rust
// staff.rs
#[test]
fn note_at_snaps_and_clamps() {
    assert_eq!(note_at(0, 35.0), 18);      // bottom line in G = E
    assert_eq!(note_at(0, 37.0), 19);
    assert_eq!(note_at(1, 35.0), 6);       // bottom line in F = G
    assert_eq!(note_at(2, 135.0), 18);     // top staff
    assert_eq!(note_at(2, 49.0), 10);      // middle line of the bottom staff
    assert_eq!(note_at(0, 0.0), 12);
    assert_eq!(note_at(0, 500.0), 32);
}

// start.rs
#[test]
fn drag_keeps_a_valid_range() {
    let s = Settings::default();                               // G 16–22
    assert_eq!(drag_to(s, End::Low, 30), Settings { low: 21, ..s });
    assert_eq!(drag_to(s, End::High, 10), Settings { high: 17, ..s });
    assert_eq!(drag_to(s, End::High, 40), Settings { high: 32, ..s });
    assert_eq!(drag_to(s, End::Low, 13).preset(), None);
    assert_eq!(drag_to(Settings { low: 13, ..s }, End::Low, 16).preset(), Some(0));
}

#[test]
fn escape_closes_before_quitting() {
    assert_eq!(escape_action(true, false), EscapeAction::CloseDialog);
    assert_eq!(escape_action(false, true), EscapeAction::CancelDrag);
    assert_eq!(escape_action(false, false), EscapeAction::Quit);
}

#[test]
fn slider_indices() {
    assert_eq!(interval_name(&i18n::EN, 2), "third");
    assert_eq!(interval_name(&i18n::EN, 7), "octave");
    assert_eq!(speed_index(240), 2);
    assert_eq!(duration_index(120_000), 3);
    assert_eq!(duration_index(300_000), 9);
}
```

- [ ] **Step 2:** `cargo test`. Expected: compile errors.
- [ ] **Step 3:** write `start.rs`, `note_at` and `draw_ambitus`, wire the screen, then delete `Menu`, `dropdown` and the old texts.
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` pass. `grep -rn "dropdown\|Menu\b\|levels_header\|big_buttons" src/` returns nothing.
- [ ] **Step 5, by hand** (compare with the mockup):
  - change clef;
  - choose a preset;
  - drag each end, which deselects the preset;
  - adjust the three sliders;
  - the best score follows the settings;
  - Enter starts the game;
  - on relaunch, the settings are remembered;
  - the "Sound" window opens over the start screen;
  - Esc first closes the window or cancels the drag, then quits.

**Done when:** tests green, start screen matching mockup v2, no more trace of the Android interface.

### Task 16: Final verification and remaining documentation

**Files:**
- Modify: `README.md` (features, keys S D F G H J K / Enter / Esc, data in `~/.local/share/solfaread/solfaread.db`, C compiler required, licences: OFL fonts; sounds and icon from the APK, licence to be confirmed with the original author)
- Modify: `CLAUDE.md` (complete re-read: 6-module architecture, one more dependency, dependency rule, no more "fidelity" section)
- Modify: `docs/superpowers/plans/2026-11-30-solfaread-linux.md` (add at the top: "Describes the original SolfaRead v1.2; no longer the specification since `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md`")
- Modify: `tickets.md` (tick "Modernise the interface"; local file, ignored by git)

- [ ] **Step 1: automatic checks**
  - `cargo test`;
  - `cargo clippy --all-targets` (no warning);
  - `tools/test_extract_assets.sh` (`PASS`);
  - `cargo build --release`;
  - `ldd target/release/solfaread | grep -c sqlite` gives `0`;
  - `ls -l target/release/solfaread` gives about 6 MB or less.
- [ ] **Step 2: search for leftovers.** The command `grep -rn "texture\|DejaVu\|Prefs\|LETTERS\|dp(\|BASES\|Ut 3" src/ CLAUDE.md README.md` must return nothing, apart from justified historical text.
- [ ] **Step 3: without a sound card.** `ALSA_CONFIG_PATH=/dev/null target/release/solfaread`: the game starts and can be played, without sound.
- [ ] **Step 4: end-to-end game, by hand.**
  - start a 30 s game in G + F, on the keyboard;
  - resize the window during the game;
  - finish, then replay;
  - look at the history;
  - relaunch the app: the settings and best scores are remembered.
- [ ] **Step 5: update the documentation listed above**, then make a stopping point without a commit.

**Done when:** all the checks pass, and the documentation describes the game as it is.
