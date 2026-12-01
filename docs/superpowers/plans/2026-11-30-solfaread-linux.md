> Describes the original SolfaRead v1.2; no longer the specification since `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md`

# SolfaRead for Linux (Rust + macroquad) — Implementation plan

> **For the executing agent:** required sub-skill: `superpowers:executing-plans` (native execution, see the end of the plan). Steps use `- [ ]` checkboxes.

**Goal:** recreate the Android app SolfaRead v1.2 (note-reading trainer) as a native Linux program, with exactly the same features.

**Architecture:** a single Rust binary. macroquad displays the sprites of the original atlas, plays the sounds and manages the window. The game logic (port of `Chopin`, `Metronom` and the `GLRenderer` rules) lives in `game.rs`, tested without a window; `main.rs` handles the screens, drawing and sounds. The original assets are extracted from the APK then embedded in the binary (`include_bytes!`).

**Tech Stack:** stable Rust (edition 2024), macroquad 0.4.16 with the `audio` feature, the only dependency. One-off tools: unzip and ffmpeg (already installed).

**Spec:** the "Specification" section below, taken from the disassembly of `solfaread.apk` (no source code repository found; author Christophe Thommeret).

## Context

The user is taking over SolfaRead, an Android note-reading app (Java + OpenGL ES 1.1, about twenty classes), to improve it later. First step: make it run on Linux with a performant stack, **without any additional feature**. They chose Rust + macroquad. As the source code is published nowhere, all the behaviour described below comes from the decompiled bytecode, the screen files (layouts) and `resources.arsc`.

## Specification

### Screens
1. **Start screen** — background image `background`; title "SolfaRead" in white, bold italic serif, centred at the top. In the central third of the width, vertically centred: drop-down list "key" (5 choices), list "level" (Level 1 to 5), buttons **Score**, **Settings**, **GO!**. The starting selections come from the preferences `current_mode` / `current_level` (0 by default). They are only saved on clicking GO!, which starts the game with `mode = key*10 + level`.
2. **Settings** — dialog box over the start screen, dimmed background `rgba(0,0,0,0.6)`. Title "Settings". 4 checkboxes:
   - "Do Re Mi" (`notesMode`: 0 = checked, 1 = unchecked);
   - "Big buttons" (`bigButtons`);
   - "Mute" (`muteSound`);
   - "Mute the duck" (`muteDuck`).

   "OK" button = saves. Esc or a click outside the box = cancels.
3. **Scores** — background image. Table centred on the middle half of the width:
   - header row "Levels | 1 | 2 | 3 | 4 | 5";
   - one row per key ("G key", "F key", "G and F keys", "C 3 key", "C 4 key") with the best score `prefs["{key*10+level}"]` (0 if it does not exist).

   Colours: headers and labels on a `#B0B0FF` background (alpha 0xDD), black text; scores on a `#0000FF` background (alpha 0x45), white text. 1 dp of space between cells.
4. **Game** — background image; staff area over the full width and a row of 7 note buttons at the bottom (see "Layout"). Duration: 2 min. At the end, dialog box:
   - title "This is your best score" if `score > best`, otherwise "Your score";
   - message: the score;
   - "OK" button.

   OK, Esc or a click outside the box: if `score > prefs[mode]`, the score is saved; then back to the start screen.

### Game rules (exact constants)
- Duration `DURATION_MS = 120_000`. Penalty for a wrong answer: `start_ms -= 3_000`, so the elapsed time jumps by 3 s.
- Right answer: `score += 1` and the note is played.
- Wrong answer: the note is marked "bad" (drawn in red with its name) and `coin.wav` is played (the "duck").
- In both cases, the current note moves on to the next one.
- A single answer per frame: the click is remembered (`last_key`, the last click overwrites the previous one) then applied at the start of the next frame. It is ignored if the game is over or if there is no current note.
- Sounds: volume 0.5; **one sound at a time** (the previous one is stopped before playing the next). `muteSound` mutes all sounds, `muteDuck` only mutes the duck.

### Notes, keys, levels
- A note `n` goes from 0 to 32 and matches the sample `nNN.ogg`: `n=0` = A1, `n=16` = C4 (middle C), `n=32` = E6.
- Note name (0 = Do … 6 = Si): `note_name(n) = (n % 7 + 5) % 7`. Button k (0 = Do … 6 = Si) is the right answer if `k == note_name(n)`.
- Key indices: 0 G, 1 F, 2 G+F, 3 C3, 4 C4.
- Tables indexed `[key][level]`:
  - `BASES = [[16,23,26,12,12],[10,3,14,0,0],[12,8,4,0,0],[10,17,20,6,6],[8,15,18,4,4]]`
  - `RANGES = [[7,7,7,7,21],[7,7,7,7,21],[8,16,24,33,33],[7,7,7,7,21],[7,7,7,7,21]]`
- Note draw (uniform, repeats allowed), with `b = BASES[key][level]`, `r = RANGES[key][level]` and `rand(m)` in [0, m):
  - key ≠ 2: `n = b + rand(r)`;
  - key 2 (G+F), according to the counter of notes already drawn `c` (0, 1, 2…): if `c` is even, `n = 16 + rand(b + r − 16)` (G staff); if it is odd, `n = b + rand(16 − b)` (F staff).
- Vertical position: `k = n − offset`, with offset 12 (G), 0 (F), 6 (C3), 4 (C4).
  - In G+F: if `n < 16`, bottom staff with `k = n`; otherwise top staff with `k = n − 12`.
  - All the coordinates of a note are relative to its staff; the top one is shifted by +100 units.
  - Check: `k = 6` matches the bottom line (E4 in G clef, G2 in F clef).

### Scrolling (port of `Metronom`, `SPACING = 45`, max speed 240)
- `new(end, start, spacing, now)`: `offset = end`, `len = end − start`, `time = now`. Created with `end = visible width in units` and `start = START_X = 40 + 45 = 85`.
- `update(pos, now) -> bool`:
```
pos = max(pos, start)
speed = 240 / len * ((pos - start) + spacing / 4)
dt = (now - time) * spacing / 1000 * speed / 60
if pos - dt < start { dt = pos - start }      // the current note stops just after the bar
offset -= dt
let wrapped = offset < 0; if wrapped { offset += spacing }   // only once, as in the original
time = now; wrapped
```
- **Display pass** (port of `GLRenderer.draw`), at every frame. `x` starts at `offset`, then while `x < visible width`:
  1. `idx` = read position in the queue, then `n = next()`.
  2. If `current == -1`, then `current = idx`.
  3. Read `bad(idx)`, **before** the next step.
  4. If `idx == current`:
     - if `x < START_X`: `set_bad(current)` and `current = -1`; the next note becomes current in the same pass;
     - otherwise: blue window behind the note, and `pos = x − 3`.
  5. `x += 45`.

  If no note is current, `pos` is the visible width.
- Then: `elapsed = metronom.time − start_ms`. If the game is running:
  - `elapsed ≥ 120 000` → end of game;
  - otherwise, if `update(pos, now)` returns true → remove the first note of the queue and do `current -= 1`.

  Keep `current: i32` with −1 for "none", as in the original.
- Resizing the window during a game restarts it (like `onSurfaceChanged` on Android).

### Rendering

`texture.png` atlas of 512×256. 1 unit = 1 atlas pixel; the y axis starts at the bottom of the staff area and goes up.

| Sprite | Rectangle in the atlas (x,y,w,h) | | Sprite | Rectangle in the atlas |
|---|---|---|---|---|
| staff | 0,0,330,100 | | ledger line | 127,201,17,3 |
| double staff | 0,0,330,200 | | time bar (green gradient) | 146,201,1,10 |
| G clef | 331,0,40,100 | | note, stem up | 0,213,11,29 |
| F clef | 331,100,40,100 | | same in red | 12,213,11,29 |
| clef background | 372,0,40,100 | | note, stem down | 24,213,11,29 |
| double clef background | 372,0,40,200 | | same in red | 36,213,11,29 |
| C3 clef | 454,0,40,100 | | Do…Si labels (fixed images) | x=18·i, y=201, 18×11 |
| C4 clef | 454,100,40,100 | | | |

- `ratio = (area_height − ct) / 100`, to be multiplied by 0.5 in G+F. Unit → screen conversion: `X = u·ratio`, `Y = area_bottom − (v + sprite_h)·ratio`. Visible width in units: `window_width / ratio`.
- Drawing order:
  1. black rectangle over the whole area;
  2. staff stretched to `width × 100·ratio` (double staff: `200·ratio`), stuck to the bottom of the area;
  3. for each visible note: ledger lines, note, label if "bad", window if it is the current note;
  4. clef background and clef at (0,0), limit bar at x = 85. In G+F: F clef at the bottom, G clef and second bar at the top (+100);
  5. time bar.
- Note: `up = 9.5 + 3.5·k`.
  - If `k > 17`: stem-down sprite placed at `(x, up − 19)`, label at `(x − 9, up − 14)`.
  - Otherwise: stem-up sprite placed at `(x, up)`, label at `(x, up + 15)`.
  - If the note is "bad": red version and label `note_name(n)`.
- Ledger lines (sprite placed at `(x − 3, p − 1)`):
  - if `up < 35`: `p = 28, 21, 14…` while `p > up + 1`;
  - if `up > 63`: `p = 70, 77, 84…` while `p < up + 6`.
- Window of the current note: rectangle of 17×100 units at `(x − 3, 0)` of its staff, colour `rgba(0, 0, 0.5, 0.2)`.
- Limit bar: 1×100 units at x = 85, colour `rgba(0, 0, 0, 0.2)`.
- Time bar: strip of `ct` px at the very top of the area. First a red rectangle `rgb(153,0,0)` over the full width, then the green sprite stretched to `width × ct` and shifted to the right by `elapsed/120000 · width`.
- No note leaves its staff (`k` stays between 0 and 20, so y between 9.5 and 89.5): no need to clip the drawing.

### Game screen layout (original algorithm, in mm)
The original computes in physical phone mm. We pretend the window height is 65 mm: `dpi = H / 65 · 25.4`, to be commented in the code with `// shortcut: window height = 65 mm (phone in landscape), switch to the real DPI if physical sizes are wanted`.

Computations in f32, like the original:
```
itm = 25.39 ; ct = (0.8·dpi/itm) as i32
bw = if big {15} else {8} (mm) ; gh = 200 (px) ; margin = 5 ; 7 buttons
if bw·7·dpi/itm + 40 > W { bw = ((W − 40)·itm/dpi/7) as i32 }
while (gh+2)·itm/dpi < 50 && (gh+2+margin+ct) + bw·dpi/itm < H { gh += 2 }
while (gh+margin+ct) + (bw+1)·dpi/itm < H && (bw+1)·dpi/itm·7 < W − 2·margin && bw < 15 { bw += 1 }
btn = (bw·dpi/itm) as i32                       // square buttons of btn×btn px
zone_h = if G+F { gh + ct } else { gh/2 + ct }   // integer division
rest = H − zone_h − btn ; zone_y = 0.4·rest     // Android's vertical margins 0.1 and 0.15
buttons stuck to the bottom and centred: x0 = (W − 7·btn)/2
```
- Safeguards: `btn ≥ 1`, `rest ≥ 0`, font size ≥ 1 (tiny window).
- Button labels: `notesMode == 0` → Do Re Mi Fa Sol La Si; `notesMode == 1` → C D E F G A B.
- All the other interface sizes are in Android dp, with 1 dp = `dpi/160` px (same virtual dpi): title 40 dp, margins 16 dp, widget text 18 dp, note button text ≈ 0.35·btn.

### Preferences (`$XDG_CONFIG_HOME/solfaread/prefs`, otherwise `~/.config/solfaread/prefs`)
- One `key=integer` line per setting: `current_mode`, `current_level`, `notesMode`, `bigButtons`, `muteSound`, `muteDuck` (0/1), and the best scores `"0"` to `"44"` (the key is the mode).
- Atomic write (temporary file then rename). Invalid lines are ignored. A write failure prints a message on stderr without crashing.
- If `notesMode` is missing: 0 when the language is French, 1 otherwise. This is the only deliberate difference from the original: it took a different default for the buttons and for the checkbox.

### Texts
Language: the first non-empty of LC_ALL, LC_MESSAGES, LANG. Starts with "fr" → French; otherwise English. (The French table has since been removed from the project: the interface is English only.)

| Element | EN |
|---|---|
| key list | G key / F key / G and F keys / C 3 key / C 4 key |
| level list | Level 1…5 |
| start screen buttons | Score / Settings / GO! |
| settings | Settings; Do Re Mi; Big buttons; Mute; Mute the duck; OK |
| score table | Levels; G key / F key / G and F keys / C 3 key / C 4 key |
| end of game | Your score / This is your best score; OK |

### Adaptations to the computer (necessary, not features)
- Touch becomes the mouse (click on release, like Android). Android's Back button becomes **Esc**:
  - in a game → back to the start screen without saving;
  - score screen → start screen;
  - dialog open → cancels;
  - drop-down list open → closes it;
  - start screen → quits the app.
- Resizable 1280×720 window, title "SolfaRead", app icon, vertical sync.
- No "Loading" screen (the sounds are embedded and load in under a second). No equivalent of `onPause`: losing focus does not stop the game.
- Sounds converted once and for all from 8/11 kHz to 44.1 kHz with ffmpeg: otherwise macroquad converts them by nearest neighbour, which gives a metallic sound. `background.jpg` is converted to PNG, because macroquad only reads PNG and TGA.

### Deliberately excluded (absent from the original)
Keyboard shortcuts for the notes, MIDI, statistics, full screen by a key, .deb/AppImage/Flatpak package, unused strings of the APK (Help, Save, Loading).

## Global Constraints
- Stable Rust, edition 2024. `macroquad = { version = "0.4.16", features = ["audio"] }` is the **only** dependency.
- All assets are embedded with `include_bytes!`: the binary is self-contained.
- The values of the spec are copied as they are (BASES, RANGES, 120 000, 3 000, 45, 240, 85, 65 mm, atlas rectangles, colours, volume 0.5).
- Release profile: `lto = true`, `codegen-units = 1`, `strip = true`. In debug: `[profile.dev.package."*"] opt-level = 3`.
- Window: miniquad's default X11 backend (via XWayland under Wayland) and `platform.swap_interval = Some(1)`.
- No commit without the user's explicit request (`cargo init` creates the git repository).

## Review Focus
1. Preferences file missing, corrupt, or folder impossible to write → the app starts with the default values and never crashes (test in task 4).
2. Tiny, very wide or very tall window → layout without a crash or a negative size (test in task 6).
3. Fast clicks (several in the same frame) → a single answer per frame, never counted twice (test in task 3).
4. Resizing in the middle of a game → game restarted cleanly, without a ghost note (manual check in task 6).
5. No audio device → the game stays playable without sound: quad-snd's audio thread stops by itself and the game goes on (manual check, see "Verification").

## File structure
- `Cargo.toml` — dependency and build profiles.
- `tools/extract_assets.sh` — regenerates `assets/` from the APK (keeps the trace of the provenance).
- `assets/` — texture.png, background.png, coin.wav, n00 to n32.ogg (44.1 kHz), icon16/32/64.rgba, DejaVuSans.ttf, DejaVuSerif-BoldItalic.ttf, DejaVu-LICENSE (42 files).
- `src/game.rs` — notes, scrolling, game rules (no dependency on the display, tested).
- `src/prefs.rs` — key=integer saving (tested).
- `src/i18n.rs` — English and French texts.
- `src/main.rs` — window, loading, widgets (button, checkbox, drop-down list), screens, layout, drawing, sounds.
- `README.md` — build, run, test; Esc = Back; provenance and licence of the assets.
- `docs/superpowers/plans/2026-11-30-solfaread-linux.md` — copy of this plan (the only written trace of the original behaviour).

---

### Task 1: Foundation — Rust, project, assets, window

**Files:** create `Cargo.toml`, `src/main.rs`, `tools/extract_assets.sh`, `assets/*`, `README.md`, `docs/superpowers/plans/2026-11-30-solfaread-linux.md`.
**Interfaces:** produces `assets/` (names above) and `fn window_conf() -> Conf`.

- [ ] **Step 1:** install Rust. This is up to the user (it changes `~/.cargo`, `~/.rustup` and the shell profile): `! curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`. Expected: `~/.cargo/bin/cargo --version` answers.
- [ ] **Step 2:** run `cargo init --name solfaread` in `solfaMore/`, complete `Cargo.toml` according to the Global Constraints, and copy this plan into `docs/superpowers/plans/`.
- [ ] **Step 3:** write `tools/extract_assets.sh`. A bash script with `set -euo pipefail`; it takes the APK path as an argument and unzips into a temporary folder. It must:
  - copy `res/raw/texture.png`;
  - convert `background.jpg` to `background.png`;
  - convert `n00` to `n32.ogg` with `ffmpeg -ar 44100 -c:a libvorbis -q:a 4`, and `coin.wav` with `-ar 44100 -c:a pcm_s16le`;
  - convert `res/drawable-xxhdpi-v4/ic_launcher.png` to `icon{16,32,64}.rgba` (`-vf scale=S:S -f rawvideo -pix_fmt rgba`);
  - copy `/usr/share/fonts/truetype/dejavu/{DejaVuSans.ttf,DejaVuSerif-BoldItalic.ttf}`, and `/usr/share/doc/fonts-dejavu-core/copyright` under the name `DejaVu-LICENSE`.
- [ ] **Step 4:** run `bash tools/extract_assets.sh solfaread.apk`. Check:
  - `ls assets | wc -l` → `42`;
  - `ffprobe -v error -show_entries stream=sample_rate -of csv=p=0 assets/n16.ogg` → `44100`;
  - `stat -c %s assets/icon64.rgba` → `16384`.
- [ ] **Step 5:** write a minimal `main.rs`:
  - `window_conf()`: title "SolfaRead", 1280×720, `window_resizable: true`, `high_dpi: true`, `icon: Some(Icon { small: *include_bytes!("../assets/icon16.rgba"), … })`, `platform.swap_interval = Some(1)`;
  - at startup, `rand::srand(miniquad::date::now() as u64)`;
  - a loop that draws `background.png` stretched over the whole window.
- [ ] **Step 6:** `cargo run` → a "SolfaRead" window shows the background and follows the resizing.
- [ ] **Step 7:** write `README.md` (about fifteen lines): `cargo run --release`, `cargo test`, Esc = Back, assets from Christophe Thommeret's APK (licence to be confirmed before any redistribution), DejaVu fonts (licence attached).

### Task 2: Note draw and check (`src/game.rs`)

**Files:** create `src/game.rs`; add `mod game;` in `main.rs`.
**Interfaces:** produces
- `pub fn note_name(n: u8) -> usize`
- `pub fn placement(clef: usize, n: u8) -> (f32, usize)` — returns `(k, staff)` with staff 0 = single or bottom, 1 = top
- `pub struct Notes`; `Notes::new(clef: usize, level: usize) -> Notes`; `next(&mut self) -> u8`; `to_first(&mut self)`; `remove_first(&mut self)`; `index(&self) -> usize`; `get(&self, idx: i32) -> Option<(u8, bool)>` (note and "bad" mark); `set_bad(&mut self, idx: i32)`; `answer(&mut self, key: usize, idx: i32) -> Option<bool>` (marks the note "bad" if the answer is wrong)

- [ ] **Step 1: tests** (in `game.rs`, `#[cfg(test)] mod tests { use super::*; … }`):
```rust
#[test] fn names() { assert_eq!(note_name(0), 5); assert_eq!(note_name(16), 0); assert_eq!(note_name(32), 2); }
#[test] fn bottom_line() {
    assert_eq!(placement(0, 18), (6.0, 0)); assert_eq!(placement(1, 6), (6.0, 0));
    assert_eq!(placement(3, 12), (6.0, 0)); assert_eq!(placement(4, 10), (6.0, 0));
    assert_eq!(placement(2, 15), (15.0, 0)); assert_eq!(placement(2, 16), (4.0, 1));
}
#[test] fn ranges() { for clef in [0, 1, 3, 4] { for level in 0..5 {
    let (b, r) = (BASES[clef][level], RANGES[clef][level]); let mut s = Notes::new(clef, level);
    let v: Vec<u8> = (0..2000).map(|_| s.next()).collect();
    assert!(v.iter().all(|&n| n >= b && n < b + r));
    assert_eq!(*v.iter().min().unwrap(), b); assert_eq!(*v.iter().max().unwrap(), b + r - 1);
} } }
#[test] fn grand_staff_alternates() { for level in 0..5 {
    let (b, r) = (BASES[2][level], RANGES[2][level]); let mut s = Notes::new(2, level);
    for i in 0..2000 { let n = s.next(); if i % 2 == 0 { assert!(n >= 16 && n < b + r) } else { assert!(n >= b && n < 16) } }
} }
#[test] fn answer_marks_bad() {
    let mut s = Notes::new(0, 0); let n = s.next();
    assert_eq!(s.answer(note_name(n), 0), Some(true)); assert_eq!(s.get(0), Some((n, false)));
    assert_eq!(s.answer((note_name(n) + 1) % 7, 0), Some(false)); assert_eq!(s.get(0), Some((n, true)));
    assert_eq!(s.answer(0, 5), None); assert_eq!(s.answer(0, -1), None);
}
```
- [ ] **Step 2:** `cargo test` → the tests fail (functions not defined).
- [ ] **Step 3:** implement according to the spec: queue `Vec<(u8, bool)>`, read index `seek`, draw counter `c`; `rand(m)` = `macroquad::rand::gen_range(0, m)` (the `ranges` test checks that the upper bound is indeed excluded).
- [ ] **Step 4:** `cargo test` → everything passes.

### Task 3: Scrolling and game rules (`src/game.rs`)

**Interfaces:** uses task 2. Produces:
- `pub const DURATION_MS: f64 = 120_000.0; pub const PENALTY_MS: f64 = 3_000.0; pub const SPACING: f32 = 45.0; pub const START_X: f32 = 85.0;`
- `pub struct Metronom` (private fields `start, len, spacing, offset: f32`, `time: f64`); `Metronom::new(end: f32, start: f32, spacing: f32, now_ms: f64) -> Metronom`; `update(&mut self, pos: f32, now_ms: f64) -> bool`
- `pub struct VisNote { pub x: f32, pub n: u8, pub bad: bool, pub current: bool }`
- `pub struct Game { pub notes: Notes, pub clef: usize, pub level: usize, pub score: i32, pub best: i32, pub stopped: bool, metronom: Metronom, start_ms: f64, current: i32, key: Option<usize> }`
- `Game::new(clef, level, best: i32, view_w: f32, now_ms: f64) -> Game` (`start_ms = now_ms`, metronome `new(view_w, START_X, SPACING, now_ms)`, `current = -1`); `press(&mut self, key: usize)`; `apply_key(&mut self) -> Option<(bool, u8)>` (returns: right answer?, note played); `visible(&mut self, view_w: f32) -> (Vec<VisNote>, f32)` (the display pass; the second element is `pos`); `tick(&mut self, pos: f32, now_ms: f64) -> bool` (true only on the frame where the game ends); `elapsed_ms(&self) -> f64`; `mode(&self) -> usize`

- [ ] **Step 1: tests:**
```rust
#[test] fn stops_at_bar() { let mut m = Metronom::new(1000.0, 85.0, 45.0, 0.0);
    assert!(!m.update(100.0, 60_000.0)); assert_eq!(m.offset, 985.0);
    assert!(!m.update(85.0, 120_000.0)); assert_eq!(m.offset, 985.0); }
#[test] fn wraps() { let mut m = Metronom::new(1000.0, 85.0, 45.0, 0.0); m.offset = 1.0;
    assert!(m.update(1000.0, 10.0)); assert!(m.offset > 44.0 && m.offset < 45.0); }
fn ready() -> (Game, u8) { let mut g = Game::new(0, 0, 0, 1000.0, 0.0);
    let (_, pos) = g.visible(1000.0); g.tick(pos, 16.0); let (v, _) = g.visible(1000.0);
    assert!(v[0].current); (g, v[0].n) }
#[test] fn correct_answer_scores() { let (mut g, n) = ready(); let e = g.elapsed_ms();
    g.press(note_name(n)); assert_eq!(g.apply_key(), Some((true, n)));
    assert_eq!(g.score, 1); assert_eq!(g.elapsed_ms(), e); }
#[test] fn wrong_answer_costs_3s() { let (mut g, n) = ready(); let e = g.elapsed_ms();
    g.press((note_name(n) + 1) % 7); assert_eq!(g.apply_key(), Some((false, n)));
    assert_eq!(g.score, 0); assert_eq!(g.elapsed_ms(), e + 3000.0); assert_eq!(g.notes.get(0), Some((n, true))); }
#[test] fn one_answer_per_frame() { let (mut g, n) = ready();
    g.press((note_name(n) + 1) % 7); g.press(note_name(n));
    assert_eq!(g.apply_key(), Some((true, n))); assert_eq!(g.apply_key(), None); assert_eq!(g.score, 1); }
#[test] fn missed_note_moves_on() { let (mut g, n) = ready(); g.metronom.offset = 80.0;
    let (v, _) = g.visible(1000.0); assert_eq!(g.notes.get(0), Some((n, true))); assert!(!v[0].current && v[1].current); }
#[test] fn ends_after_two_minutes() { let (mut g, _) = ready(); let (mut ended, mut t) = (0, 16.0);
    while t < 130_000.0 { t += 16.0; let (_, pos) = g.visible(1000.0); if g.tick(pos, t) { ended += 1 } }
    assert_eq!(ended, 1); assert!(g.stopped); g.press(0); assert_eq!(g.apply_key(), None); }
```
- [ ] **Step 2:** `cargo test` → the new tests fail.
- [ ] **Step 3:** implement `Metronom`, `visible` and `tick` according to the spec (section "Scrolling"). `apply_key`: always empties `key`; returns `None` if the game is over, if `current < 0` or if there is no note; otherwise `+1` to the score or `start_ms -= PENALTY_MS`, then `current += 1`.
- [ ] **Step 4:** `cargo test` → everything passes.

### Task 4: Preferences and texts

**Files:** create `src/prefs.rs` and `src/i18n.rs`.
**Interfaces:** produces
- `pub struct Prefs`; `Prefs::load() -> Prefs` (default path from the spec); `Prefs::load_from(path: PathBuf) -> Prefs`; `get(&self, key: &str) -> Option<i32>`; `set(&mut self, key: &str, value: i32)`; `save(&self) -> std::io::Result<()>`
- `pub struct Tr { pub fr: bool, pub clefs: [&'static str; 5], pub levels: [&'static str; 5], pub score: &'static str, pub settings: &'static str, pub big_buttons: &'static str, pub mute: &'static str, pub mute_duck: &'static str, pub levels_header: &'static str, pub table_rows: [&'static str; 5], pub your_score: &'static str, pub best_score: &'static str }`; `pub static EN: Tr`; `pub static FR: Tr`; `pub fn current() -> &'static Tr`. The texts identical in both languages ("SolfaRead", "GO!", "OK", "Do Re Mi", "1"…"5") stay constants of `main.rs`.

- [ ] **Step 1: tests** in `prefs.rs`:
```rust
fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("solfaread-test-{}-{name}", std::process::id())).join("prefs") }
#[test] fn roundtrip() { let p = tmp("rt"); let mut a = Prefs::load_from(p.clone());
    a.set("14", 37); a.set("muteDuck", 1); a.save().unwrap();
    let b = Prefs::load_from(p); assert_eq!(b.get("14"), Some(37)); assert_eq!(b.get("muteDuck"), Some(1)); assert_eq!(b.get("0"), None); }
#[test] fn missing_or_garbage() { let p = tmp("bad"); assert_eq!(Prefs::load_from(p.clone()).get("0"), None);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, "x\n=3\n12=abc\n20=5\n").unwrap();
    assert_eq!(Prefs::load_from(p).get("20"), Some(5)); }
```
- [ ] **Step 2:** `cargo test prefs` → the tests fail.
- [ ] **Step 3:** implement `Prefs` (a `BTreeMap<String, i32>`; `save` does `create_dir_all`, writes `prefs.tmp` then renames it). Write `i18n.rs` with the "Texts" table of the spec.
- [ ] **Step 4:** `cargo test` → everything passes.

### Task 5: Menus — start screen, settings, scores

**Files:** modify `src/main.rs`.
**Interfaces:** uses `Prefs` and `i18n::current()`. Produces:
- `enum Screen { Start, Scores, Game(game::Game) }`
- `struct Assets` (textures, fonts, sounds), loaded only once
- widgets `button(r: Rect, label: &str, fs: f32) -> bool`, `checkbox(r: Rect, label: &str, value: &mut bool, fs: f32)`, `dropdown(r: Rect, items: &[&str], selected: &mut usize, open: &mut bool, fs: f32)`

- [ ] **Step 1:** write the widgets by hand (light grey rectangle, centred DejaVu Sans text, hover, click on release). macroquad's UI module is not used: it is always drawn last, so over the dimming of the dialogs, and its styling takes as much code.
- [ ] **Step 2:** start screen (spec, screen 1). The open list is drawn last.
- [ ] **Step 3:** Settings dialog (spec, screen 2). The start screen widgets are not drawn while it is open.
- [ ] **Step 4:** Scores screen (spec, screen 3).
- [ ] **Step 5:** Esc handling according to "Adaptations to the computer". GO! saves the preferences and opens `Screen::Game` (for now just the background, Esc to go back).
- [ ] **Step 6:** manual check with `cargo run`:
  - choose a key and a level, click GO!, relaunch the app → the choices are kept;
  - tick the 4 settings, OK, relaunch → they are still ticked;
  - `cat ~/.config/solfaread/prefs` shows the keys;
  - `LANG=en_US.UTF-8 cargo run` then `LANG=fr_FR.UTF-8 cargo run` → texts in English then in French;
  - the score table only shows 0s.

### Task 6: Game — layout and staff drawing

**Files:** modify `src/main.rs`.
**Interfaces:** uses `Game::{new, visible, tick, elapsed_ms}`, `placement` and `note_name`. Produces `struct Layout { zone_y: f32, zone_h: f32, ct: f32, btn: f32, btn_x0: f32 }` and `fn layout(w: f32, h: f32, big: bool, both: bool) -> Layout`.

- [ ] **Step 1: test** in `main.rs`:
```rust
#[test] fn layout_sane() {
    for (w, h) in [(1.0, 1.0), (30.0, 300.0), (320.0, 200.0), (1280.0, 720.0), (3840.0, 400.0), (800.0, 2000.0)] {
        for big in [false, true] { for both in [false, true] { let l = layout(w, h, big, both);
            assert!(l.btn >= 1.0 && l.zone_y >= 0.0 && l.ct >= 0.0 && l.zone_h > l.ct); } } }
    let l = layout(1280.0, 720.0, false, false); assert_eq!((l.btn, l.zone_h, l.ct), (144.0, 285.0, 8.0));
}
```
- [ ] **Step 2:** `cargo test layout` → the test fails.
- [ ] **Step 3:** implement `layout` (spec, "Layout").
- [ ] **Step 4:** drawing of the staff area (spec, "Rendering"):
  - `Game::new(key, level, prefs[mode] or 0, width/ratio, get_time()*1000)` when the game starts, and at every change of window size;
  - at every frame: `visible()`, then drawing, then `tick(pos, get_time()*1000)`;
  - the 7 note buttons are drawn but stay inactive for now.
- [ ] **Step 5:** `cargo test` passes. Manual check for each of the 5 keys:
  - the staff and the clef are correct;
  - the notes come in from the right and stop just after the bar;
  - the blue window is on the current note;
  - ledger lines appear below and above the staff (level 5);
  - in G+F, double staff with top/bottom alternation;
  - the time bar turns red within 2 min;
  - resizing the window restarts the game.

### Task 7: Game — answers, sounds, end of game

**Files:** modify `src/main.rs`.
**Interfaces:** uses `Game::{press, apply_key, mode}`, the fields `score`, `best`, `stopped`, and `Prefs`.

- [ ] **Step 1:** load the 33 notes and `coin.wav` with `load_sound_from_bytes` (a `concat!` macro avoids writing 33 `include_bytes!` lines). Write `fn play(&mut self, i: usize)`: `stop_sound` on the last sound played, then `play_sound(…, PlaySoundParams { looped: false, volume: 0.5 })`.
- [ ] **Step 2:** a click on button k calls `game.press(k)`. At the start of each frame, `apply_key()`:
  - `Some((true, n))` → play note n, unless `muteSound`;
  - `Some((false, _))` → play the duck, unless `muteSound` or `muteDuck`.
- [ ] **Step 3:** when `tick` returns true, open the end dialog (spec, screen 4). On closing it: if `score > prefs[mode]`, do `prefs.set(mode, score)` then `save()`; back to the start screen.
- [ ] **Step 4:** manual check:
  - a right answer plays the right pitch (in G clef, C4 is on the first ledger line below the staff);
  - a wrong answer → red note with its name, duck cry, the time bar jumps by 3 s;
  - "Big buttons" does change the size of the buttons;
  - "Mute" and "Mute the duck" are respected;
  - after 2 min, "This is your best score" dialog, and the value appears in the table;
  - Esc in the middle of a game → back to the start screen without saving.

## End-to-end verification
1. `cargo test` passes, and `cargo clippy` reports nothing new.
2. `cargo build --release`, then `ls -lh target/release/solfaread` → a few MB, assets included.
3. Play a complete game with each key. If an Android phone or emulator is available, compare with the APK: scrolling speed, note position, colours.
4. Performance: during a game, `ps -o %cpu,rss -C solfaread` → a few % of one core and under 100 MB of memory; the window appears in under a second.
5. Without sound: `ALSA_CONFIG_PATH=/dev/null target/release/solfaread` → the app runs normally, without sound.

## Risks to know
- **Assets licence:** no repository or licence found; the images and sounds come from the APK. No problem for personal use; before publishing, confirm with the author.
- **Audio latency:** macroquad's audio engine (quad-snd) writes to ALSA in blocks of 4,096 samples, i.e. about 90 ms of possible delay. This is of the same order as SoundPool on Android; to be replaced later if it is a nuisance.
- **Quality of the original sounds:** the samples are 8 kHz ("telephone" sound) and are kept as they are.

## Execution
Natively in this session: the tasks follow one another on the same interfaces, about 800 lines of code in total. Then a complete re-read at the end.
