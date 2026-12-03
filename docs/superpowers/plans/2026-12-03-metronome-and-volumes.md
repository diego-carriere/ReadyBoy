# Metronome and Volume Sliders Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a metronome click set by a fourth start-screen slider, and note / metronome volume sliders in the Sound dialog that Mute greys out.

**Architecture:** The click is one generated WAV per tempo, exactly one beat long, played looped by macroquad's mixer while a game runs, so the tempo is sample-exact. Volumes and the tempo are three new keys in the existing `settings` table, outside `Settings` (no migration, best scores unaffected). Everything lives in the files that already own the start screen (`start.rs`), the sound (`main.rs`) and the WAV encoder (`voice.rs`).

**Tech Stack:** Rust, macroquad 0.4.16 `audio` (quad-snd 0.2.8 mixer), rusqlite (via `Db`).

**Spec:** `docs/superpowers/specs/2026-12-03-metronome-and-volumes-design.md`

## Global Constraints

- Everything written into the project is English (code, comments, texts, docs).
- No commits: the user commits only when they ask (CLAUDE.md). There are no commit steps.
- No new dependency.
- Commands: prefix with `export PATH="$HOME/.cargo/bin:$PATH" &&` if `cargo` is not found. `vendor/libvosk/libvosk.a` already exists.
- Tempo steps: off, then 40 to 200 BPM by 10. Default off.
- Volumes: 0 % to 100 % by 10 %, default 50 % (= today's fixed 0.5).
- Setting keys: `metronome` (BPM, 0 = off), `note_volume`, `metronome_volume` (percent).
- Mute silences notes, duck and metronome; while ticked in the dialog, both volume sliders are greyed and inert.
- The click is a separate sound: it never cuts and is never cut by an answer sound.
- `cargo clippy --all-targets` stays warning-free.

## Review Focus

1. **No audio device** (`ALSA_CONFIG_PATH=/dev/null`): loading 17 generated sounds and starting a looped one must not crash or block. Verified by the run in Task 2, Step 9.
2. **Garbage stored values** (`metronome` = -3, 125, 9999; volume = -5, 300): read as off / nearest step / clamped, never a panic or an out-of-range index. Tests in Task 1 (`volume_is_clamped`) and Task 2 (`tempo_index_snaps`).
3. **Replay from the end panel (Enter):** the click stops on the panel and restarts on beat one with the new game. `metronome_to_play` returns `None` for a stopped game (test in Task 2), so the main loop passes through "stopped"; checked by hand in Task 2, Step 9.
4. **A volume drag released outside the dialog** must not cancel it: `dialog_result` already ignores a press that started inside (`ui::tests::end_dialog_ignores_clicks_outside`); keep the sliders inside the dialog's frame so that test keeps covering them.
5. **Four slider columns:** label and value must not overlap. At 1280x720 a column is ~284 px; "Interval between notes" + "seventh" is ~245 px. The layout scales with `unit()`, so checking 1280x720 and a narrow window by hand (Task 2, Step 9) is enough.

---

### Task 1: Volume sliders in the Sound dialog

**Files:**
- Modify: `src/i18n.rs` (struct `Tr` and `EN`)
- Modify: `src/main.rs` (`Assets`, `Assets::play`, main loop, tests)
- Modify: `src/start.rs` (`Start.sound`, Sound dialog block at lines 183-199)
- Modify: `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md` (lines 143, 152, 209), `CLAUDE.md` (Sound bullet, `start.rs` line)

**Interfaces:**
- Produces: `pub fn volume(db: &Db, key: &str) -> f32` in `src/main.rs` (setting in percent, default 50, clamped 0..=100, divided by 100); `Assets.volume: f32`; `Tr.note_volume`, `Tr.metronome_volume`.

- [ ] **Step 1: Write the failing test** in `main.rs` `mod tests`:

```rust
#[test]
fn volume_is_clamped() {
    let db = Db::disabled();
    assert_eq!(volume(&db, "note_volume"), 0.5);
    db.set_setting("note_volume", 30);
    assert_eq!(volume(&db, "note_volume"), 0.3);
    db.set_setting("note_volume", 300);
    assert_eq!(volume(&db, "note_volume"), 1.0);
    db.set_setting("note_volume", -5);
    assert_eq!(volume(&db, "note_volume"), 0.0);
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test volume_is_clamped`
Expected: compile error, `volume` not found.

- [ ] **Step 3: Implement `volume`** in `main.rs`, next to `sound_to_play`.

- [ ] **Step 4: Run it to verify it passes**

Run: `cargo test volume_is_clamped`
Expected: PASS.

- [ ] **Step 5: Use the note volume for the answer sounds.** Add `volume: f32` to `Assets` (initialised to `0.5` in `main()`, so `record.rs` keeps its volume unchanged); `Assets::play` uses `self.volume` instead of `0.5`; in the main loop, next to the voice block, set `a.volume = volume(&db, "note_volume")` every frame. The duck uses the same volume.

- [ ] **Step 6: Add the texts** to `Tr` / `EN`: `note_volume: "Note volume"`, `metronome_volume: "Metronome volume"`.

- [ ] **Step 7: Draw the two sliders in the Sound dialog** (`start.rs`).
  - `Start.sound` becomes `Option<([bool; 3], [usize; 2])>` (flags, then volume indices 0..=10 for note, metronome); update its doc comment. Opening fills the indices with `(crate::volume(db, key) * 10.0).round() as usize`.
  - Dialog content height: `row * 3.0 + 140.0 * u`. Slider `i` at `Rect::new(area.x, area.y + row * 3.0 + i as f32 * 70.0 * u, area.w, 62.0 * u)`, with `ui::slider(f, m, r, label, &format!("{}%", v * 10), ("0%", "100%"), 11, &mut v, u)`.
  - When `flags[0]` (Mute, live) is set: pass `Mouse::NONE` to both sliders and, after drawing each, cover its rect with `draw_rectangle(.., Color { a: 0.6, ..SURFACE })`.
  - On OK, also `db.set_setting("note_volume", idx * 10)` and `db.set_setting("metronome_volume", idx * 10)`.

- [ ] **Step 8: Update the docs.** Modernisation spec: line 143 (Sound dialog: three checkboxes, then the two volume sliders, greyed under Mute), line 152 (answer sounds at the note volume, default 0.5), line 209 (add `note_volume`, `metronome_volume`, default 50 %). `CLAUDE.md`: the Sound bullet says "volume 0.5" → the `note_volume` setting (default 50 %), for notes and duck; the `start.rs` line mentions the dialog's volume sliders.

- [ ] **Step 9: Run all tests and clippy**

Run: `cargo test && cargo clippy --all-targets`
Expected: all tests pass, no warnings.

---

### Task 2: Metronome

**Files:**
- Modify: `src/voice.rs:289-307` (`write_wav`)
- Modify: `src/start.rs` (constants, `Start`, slider row at lines 157-166, GO branch, tests)
- Modify: `src/main.rs` (`click_wav`, `metronome_to_play`, `Assets`, `main()`, main loop, tests)
- Modify: `src/i18n.rs`
- Modify: `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md` (lines 23, 112-115, 209, 279), `CLAUDE.md` (`start.rs` line, Sound bullet, Architecture paragraph on assets)

**Interfaces:**
- Consumes: `volume(db, key) -> f32` (Task 1).
- Produces:
  - `pub(crate) fn wav_bytes(pcm: &[i16], rate: u32) -> Vec<u8>` in `voice.rs`; `write_wav(path, pcm)` becomes `std::fs::write(path, wav_bytes(pcm, RATE))`.
  - `pub const TEMPOS: [i64; 17]` (40, 50, …, 200), `pub fn tempo_index(bpm: i64) -> usize` (0 = off for `bpm <= 0`, else `1 +` the index of the nearest tempo), `pub fn tempo_label(tr: &Tr, index: usize) -> String` ("off" for 0, else "`TEMPOS[index - 1]` BPM") in `start.rs`.
  - `fn click_wav(bpm: i64) -> Vec<u8>` and `fn metronome_to_play(running: bool, mute: bool, bpm: Option<i64>) -> Option<usize>` (index into `TEMPOS`, `None` when not running, muted, missing or off) in `main.rs`.
  - `Tr.metronome_label: "Metronome"`, `Tr.off: "off"`.

- [ ] **Step 1: Write the failing tests.** In `start.rs` `mod tests`:

```rust
#[test]
fn tempo_index_snaps() {
    assert_eq!(tempo_index(0), 0);
    assert_eq!(tempo_index(-3), 0);
    assert_eq!(tempo_index(120), 9);
    assert_eq!(tempo_index(124), 9);
    assert_eq!(tempo_index(126), 10);
    assert_eq!(tempo_index(9999), 17);
    assert!((1..=17).all(|k| tempo_index(TEMPOS[k - 1]) == k));
    assert_eq!(tempo_label(&i18n::EN, 0), "off");
    assert_eq!(tempo_label(&i18n::EN, 9), "120 BPM");
}
```

In `main.rs` `mod tests`:

```rust
#[test]
fn click_is_one_beat_long() {
    let w = click_wav(120);
    assert_eq!((&w[0..4], &w[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 44_100);
    assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 2 * 22_050);
    assert_eq!(w.len(), 44 + 2 * 22_050);
    let sample = |i: usize| i16::from_le_bytes([w[44 + 2 * i], w[45 + 2 * i]]);
    assert!((0..441).any(|i| sample(i).unsigned_abs() > 10_000));
    assert!((22_050 - 4410..22_050).all(|i| sample(i) == 0));
    assert_eq!(click_wav(110).len(), 44 + 2 * 24_055); // 2_646_000 / 110 = 24054.55, rounded
}

#[test]
fn metronome_ticks_only_in_a_running_unmuted_game() {
    assert_eq!(metronome_to_play(true, false, Some(120)), Some(8));
    assert_eq!(metronome_to_play(true, false, Some(0)), None);
    assert_eq!(metronome_to_play(true, false, None), None);
    assert_eq!(metronome_to_play(true, true, Some(120)), None);
    assert_eq!(metronome_to_play(false, false, Some(120)), None);
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test tempo_index_snaps click_is_one_beat_long metronome_ticks`
Expected: compile errors, the functions are not defined.

- [ ] **Step 3: Split `write_wav`** into `wav_bytes(pcm, rate)` and the file write (byte-rate field = `rate * 2`). No behaviour change for `record.rs`.

- [ ] **Step 4: Implement `TEMPOS`, `tempo_index`, `tempo_label`** in `start.rs` next to `speed_index` (same nearest-step pattern), and the texts `metronome_label`, `off` in `i18n.rs`.

- [ ] **Step 5: Implement `click_wav` and `metronome_to_play`** in `main.rs`.
  - `click_wav`: `round(44_100 × 60 / bpm)` mono samples at 44.1 kHz (44.1 kHz so quad-snd's resampler leaves the length alone); sample `i` at `t = i / 44_100` s is `0.8 × i16::MAX × sin(2π × 2000 × t) × exp(-t / 0.008)` for `t < 0.04`, else 0; encoded with `voice::wav_bytes(&pcm, 44_100)`.
  - `metronome_to_play`: `running && !mute`, then `tempo_index(bpm.unwrap_or(0)).checked_sub(1)`.

- [ ] **Step 6: Run the tests to verify they pass**

Run: `cargo test tempo_index_snaps click_is_one_beat_long metronome_ticks`
Expected: PASS.

- [ ] **Step 7: Play the click.**
  - `Assets` gets `clicks: Vec<Sound>` (index = `TEMPOS` index) and `ticking: Option<usize>` (init `None`). `main()` loads one sound per tempo, `load_sound_from_bytes(&click_wav(bpm)).await.expect("generated click")`, right after `SOUNDS`.
  - Main loop, after the voice block: `let tick = metronome_to_play(listens(&screen), db.flag("mute"), db.setting("metronome"))`; when `tick != a.ticking`, `stop_sound(&a.clicks[old])` for the old one, `play_sound(&a.clicks[new], PlaySoundParams { looped: true, volume: volume(&db, "metronome_volume") })` for the new one, then store `tick`. `Assets::play` keeps stopping only `last`, never a click.

- [ ] **Step 8: The fourth slider** (`start.rs`).
  - `Start` gets `metronome: usize` (slider index, 0 = off); `Start::new(settings, metronome)`; `main()` passes `tempo_index(db.setting("metronome").unwrap_or(0))`.
  - Slider row: `colw = (cw - 3.0 * 32.0 * u) / 4.0`; at `col(3.0)`: `slider(f, m, col(3.0), tr.metronome_label, &tempo_label(tr, st.metronome), (tr.off, "200 BPM"), TEMPOS.len() + 1, &mut st.metronome, u)`.
  - GO branch: `db.set_setting("metronome", st.metronome.checked_sub(1).map_or(0, |k| TEMPOS[k]))` next to `save_settings`.
  - Module doc: "three sliders" → "four sliders".

- [ ] **Step 9: Check it by hand**

Run: `cargo test && cargo clippy --all-targets && cargo build --release`, then `target/release/readyboy`
Expected: all tests pass, no warnings; at 1280x720 and in a narrow window the four sliders do not overlap; at 60 BPM a game clicks steadily, answer sounds do not cut the click; the end panel and Escape stop it; Enter on the end panel restarts it on beat one; Mute in the Sound dialog greys and locks both volume sliders; the volumes are audible and survive a restart. Then `ALSA_CONFIG_PATH=/dev/null target/release/readyboy` starts and plays a game with the metronome on without crashing.

- [ ] **Step 10: Update the docs.** Modernisation spec: line 23 (the plain metronome click now exists, see the new spec; the "metronome mode" stays future), lines 112-115 (four sliders, add "Metronome": off, 40 to 200 BPM), line 209 (add `metronome`, default off), line 279 (unchanged meaning, mention the click is separate). `CLAUDE.md`: the `start.rs` line lists four sliders; the Sound bullet adds the looped one-beat click (`click_wav`, `metronome_to_play`) played only while a game runs, silenced by Mute, at `metronome_volume`; the assets sentence notes the click is generated, not embedded.
