# Voice Answers (Vosk small-fr behind a swappable engine adapter) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the player say the note name ("do", "ré", "mi", "fa", "sol", "la", "si") instead of clicking it. The speech engine sits behind a one-trait adapter, so another engine can replace Vosk by adding one file and changing one line.

**Architecture:**
- **Capture** (`src/voice.rs`): cpal captures the default microphone. Each 20 ms block is mixed to mono and decimated to 16 kHz, the same path that recorded the evaluation corpus. The blocks go to a worker thread.
- **Worker:** feeds a `Box<dyn SpeechEngine>` and sends the notes it decides back to the main thread over a channel.
- **Engine** (`src/vosk_engine.rs`): the only engine today. It is Vosk `vosk-model-small-fr-0.22` with a closed grammar and a "growing window, same note twice" decision rule.
- **Game side:** a voice answer is applied exactly like a note-button press (`Game::press`).

**Tech Stack:**
- Rust 2024, macroquad 0.4.16, rusqlite (bundled);
- new: `vosk` 0.3.1 over a self-built static `libvosk.a` (vosk-api v0.3.45), and `cpal` 0.18 for capture.

**Spec:** there is no separate design doc. The decisions below were taken by the user on 2026-12-01, and the numbers come from the user's voice harness (one speaker, 140 clips, 60 s of room noise). UI changes follow `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md` (Sound dialog). Read `CLAUDE.md` first.

## Global Constraints

### Project rules
- **Language:** everything written into the project is English. The only exception is the speech grammar: the seven words `"do", "ré", "mi", "fa", "sol", "la", "si"` plus `"[unk]"` are the French model's vocabulary, not prose.
- **Commits:** none unless the user explicitly asks (CLAUDE.md). Each task ends with a report, not a commit.
- **Dependencies:** the user approved exactly two new ones, always enabled (no Cargo feature): `vosk = "0.3.1"` and `cpal = "0.18"`. Add nothing else: no `hound`, `rand`, `libloading` or resampler crate. Test helpers write their own WAV code.

### Linking and the model
- **libvosk:** linked statically from a self-built `libvosk.a` (vosk-api tag `v0.3.45`, the version the crate's ABI and the measurements use). The release binary must not depend on `libvosk.so`: `ldd target/release/readyboy | grep -c vosk` prints `0`. If the static build cannot be made to work, stop and report to the user. Never fall back to the prebuilt `.so`.
- **Model location:** `vosk-model-small-fr-0.22` is a directory loaded at run time, not embedded, because Vosk loads models from a path. The path is `$READYBOY_VOSK_MODEL` if set. Otherwise it is `<data dir>/readyboy/vosk-model-small-fr-0.22`, where `<data dir>` is the database's directory from `db::data_path`.
- **Failure handling:** a missing model, missing microphone, unsupported capture format or engine failure must never crash the game, and must never block a frame (the model loads in about 0.7 s, on the worker thread). Voice then reads as unavailable and keys and mouse work as before.

### Game behaviour
- **Default:** voice answers are on by default. A third checkbox, "Voice answers", sits in the Sound dialog and is stored as setting `voice` (missing = on). When the engine is unavailable, the checkbox label reads "Voice answers (unavailable)".
- **Answers:** a voice answer is `g.press(k)` with `k` = note button index (0 = Do … 6 = Si, the order of `SOLFEGE` and of the grammar). There is no rule change, and still one answer per frame: if keys, mouse and voice all answer in one frame, the highest note wins, as today.
- **Microphone:** it is captured only while a game is running (`Screen::Game(g)` with `!g.stopped`). The stream is paused everywhere else.

### Decision rule and adapter
- **Decision rule** (measured on the user's corpus: 92.1 % right, median delay 180 ms after speech onset on the audio clock; one re-decode costs 20.6 ms median, 38 ms p95 on the i7-1065G7):
  - after `reset()`, calibrate for 25 chunks (500 ms): threshold = max(50, 3 × the p95 chunk RMS of those chunks);
  - speech onset = the first of two consecutive chunks louder than the threshold;
  - keep the last 15 chunks (300 ms) in a ring from the first chunk after `reset()`, calibration included;
  - on the chunk that confirms the onset, then every `REDECODE_EVERY` chunks, run Vosk on [onset − 300 ms, now] and force a final result;
  - emit the note when two consecutive re-decodes give the same note;
  - then stay silent until 10 consecutive quiet chunks (200 ms);
  - give up 75 chunks (1.5 s) after the onset.
- **Engine swap:** write a new file that implements `SpeechEngine`, then change the `ENGINE` constant in `src/main.rs`. Nothing else in the game names Vosk.

## Review Focus

1. **No model, no microphone, no audio device** (`ALSA_CONFIG_PATH=/dev/null target/release/readyboy`): the game starts and plays with keys, the Sound dialog shows "Voice answers (unavailable)", and nothing panics. Tests: `engine_error_makes_voice_unavailable` (Task 2), `load_fails_cleanly_without_a_model` (Task 3).
2. **Stale answers:** a word said on the start screen or over the end panel must not answer the next game's first note. Test: `notes_are_dropped_when_not_listening` (Task 2).
3. **Engine thread dies mid-game** (panic in the rule or in the C library wrapper): the game goes on and voice becomes unavailable. Test: `panicking_engine_makes_voice_unavailable` (Task 2).
4. **Unusual capture formats** (44.1 kHz, 48 kHz stereo, i16/i32/f32, 8 kHz): converted correctly, or voice unavailable. Tests: `block_len_per_rate`, `mono_mix_and_box_decimation` (Task 2).
5. **The game's own sounds** (note sample after a right answer, duck after a wrong one) heard by the microphone must not answer by themselves. No unit test can cover this, so a manual acceptance step owns it (Task 4, Step 7).

---

### Task 1: Static libvosk build and link

**Files:**
- Create: `tools/build_libvosk.sh`, `build.rs`
- Modify: `Cargo.toml` (dependencies), `.gitignore` (add `/vendor/`), `src/main.rs` (test module only), `README.md` (build section), `CLAUDE.md` (Commands, Architecture: "four dependencies", build.rs, `vendor/libvosk`)

**Interfaces:**
- Produces: a `cargo build` that links `libvosk.a` from `$VOSK_LIB_DIR` (default `<repo>/vendor/libvosk`), plus the crates `vosk` and `cpal` available to later tasks.

- [x] **Step 0: Record the current size**

Run: `cargo build --release && ls -l target/release/readyboy`
Expected: a size in bytes. Note it for Step 6.

- [x] **Step 1: Write the failing test** in `src/main.rs`'s test module.

```rust
#[test]
fn libvosk_is_linked() {
    vosk::set_log_level(vosk::LogLevel::Error);
}
```

- [x] **Step 2: Run it to make sure it fails**

Run: `cargo test libvosk_is_linked`
Expected: FAIL to compile (crate `vosk` not found).

- [x] **Step 3: Write `tools/build_libvosk.sh [out_dir]`** (default `vendor/libvosk`; work tree `vendor/libvosk-build/`, never `/tmp`, which is a small tmpfs here).
  - **Prerequisites:** check them first (git, g++, make, cmake, autoconf, automake, libtool). If any is missing, print the list and exit 1.
  - **Pinned sources:** reproduce natively the steps of vosk-api tag `v0.3.45`'s `travis/Dockerfile.manylinux`, at the exact revisions it uses:
    - alphacep/kaldi branch `vosk`;
    - OpenBLAS v0.3.20 with `ONLY_CBLAS=1 DYNAMIC_ARCH=1 TARGET=NEHALEM USE_LOCKING=1 USE_THREAD=0`;
    - alphacep/clapack v3.2.1;
    - alphacep/openfst with `--enable-static --enable-ngram-fsts --enable-lookahead-fsts --with-pic`;
    - Kaldi `make online2 rnnlm`.

    Write every revision into the script as a commit hash; no floating branch.
  - **Archive:** build the vosk objects with vosk-api's `src/Makefile` flags (`-fPIC -DFST_NO_DYNAMIC_LINKING`). Instead of its final `--shared` link, merge the vosk `.o` files and every archive on that Makefile's link line (the `kaldi-*.a` files, `libfst.a`, `libfstngram.a`, `libopenblas.a`, `liblapack.a`, `libblas.a`, `libf2c.a`) into `<out_dir>/libvosk.a` with an `ar -M` MRI script, then `strip -g` it.
  - **End check:** finish with `nm -g <out_dir>/libvosk.a | grep -q ' T vosk_recognizer_new'`.

- [x] **Step 4: Write `build.rs`**
  - It emits `cargo:rerun-if-env-changed=VOSK_LIB_DIR` and `cargo:rerun-if-changed=<dir>/libvosk.a`, `cargo:rustc-link-search=native=<dir>` and `cargo:rustc-link-lib=dylib=stdc++`.
  - It panics with a message naming `tools/build_libvosk.sh` when `<dir>/libvosk.a` is missing, and when `<dir>/libvosk.so` exists (the linker would silently prefer it).
  - If the link needs another system library (for example `gfortran`), add it with a one-line comment saying why. Any library outside the base system means: stop and report.
  - Add `vosk = "0.3.1"` and `cpal = "0.18"` to `Cargo.toml`.

- [x] **Step 5: Build libvosk and run the test**

Run: `tools/build_libvosk.sh && cargo test libvosk_is_linked`
Expected: PASS. Note the wall-clock build time for the report.

- [x] **Step 6: Check static linking and size**

Run: `cargo build --release && ldd target/release/readyboy | grep -c vosk; ls -l target/release/readyboy`
Expected: `0`. Report the size from Step 0 and the new size.

- [x] **Step 7: Docs.**
  - **README:** prerequisites (the tools above, plus the ALSA development headers that `cpal` needs, for example `libasound2-dev` and `pkg-config`), `tools/build_libvosk.sh`, and the model install:

    ```sh
    mkdir -p ~/.local/share/readyboy && cd ~/.local/share/readyboy && curl -LO https://alphacephei.com/vosk/models/vosk-model-small-fr-0.22.zip && unzip vosk-model-small-fr-0.22.zip
    ```

    It also needs a licence note: the binary now contains vosk-api, Kaldi and OpenFst (Apache-2.0) and OpenBLAS and CLAPACK (BSD), which require attribution. The model is Apache-2.0 and is not shipped.
  - **CLAUDE.md:** dependency count, `build.rs`, `vendor/libvosk`, and the fact that `cargo test` needs `libvosk.a` built once.

- [x] **Step 8: Report.** Show `git diff --stat`, the build time and the sizes. Do not commit.

---

### Task 2: The engine-neutral voice layer (`src/voice.rs`)

**Files:**
- Create: `src/voice.rs` (add `mod voice;` in `src/main.rs`)
- Test: in-module `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `pub trait SpeechEngine { fn feed(&mut self, pcm: &[i16]) -> Option<usize>; fn reset(&mut self); }`
    - `pcm` is always exactly `CHUNK` samples: 20 ms, 16 kHz, mono.
    - `feed` returns a note button index 0..=6, at most once per spoken word.
    - `reset` forgets all audio and decision state; it is called each time listening starts.
  - `pub const RATE: u32 = 16_000; pub const CHUNK: usize = 320;`
  - `pub type MakeEngine = fn() -> Result<Box<dyn SpeechEngine>, String>;` (runs on the worker thread)
  - `pub enum VoiceState { Loading, Ready, Unavailable(String) }`
  - `pub struct Voice` with:
    - `pub fn start(make: MakeEngine) -> Voice`
    - `pub fn set_listening(&mut self, on: bool)`
    - `pub fn update(&mut self) -> Option<usize>`
    - `pub fn state(&self) -> &VoiceState`
  - Test-only, for Task 3: `pub(crate) fn read_wav(path: &Path) -> Vec<i16>`, `pub(crate) struct Score` and `pub(crate) fn score(engine: &mut dyn SpeechEngine, corpus: &Path) -> Score`.

- [x] **Step 1: Write the failing tests** for the pure helpers, the worker plumbing and the scorer. Fake engines are plain `fn`s that return a small struct implementing `SpeechEngine`. `wait_for(v, pred)` calls `v.update()` every 5 ms until `pred(note, v.state())` holds and returns that note. It panics after 2 s.

```rust
#[test]
fn block_len_per_rate() {
    assert_eq!(block_len(48_000), Some(960));
    assert_eq!(block_len(44_100), Some(882));
    assert_eq!(block_len(16_000), Some(320));
    assert_eq!(block_len(8_000), None);   // below 16 kHz
    assert_eq!(block_len(11_025), None);
}

#[test]
fn mono_mix_and_box_decimation() {
    assert_eq!(to_mono(&[1.0, -1.0, 0.5, 0.5], 2), vec![0.0, 0.5]);
    let out = to_pcm16k(&[0.5; 960], 48_000);
    assert_eq!(out.len(), CHUNK);
    assert!(out.iter().all(|&s| s == (0.5 * i16::MAX as f32) as i16));
    assert_eq!(to_pcm16k(&[0.25; 320], 16_000).len(), CHUNK); // identity rate
}

#[test]
fn voice_reports_ready_and_forwards_notes() {
    let mut v = Voice::spawn(says_three_on_second_chunk, None);
    v.set_listening(true);
    v.to_worker.send(ToWorker::Audio(vec![0; 2 * CHUNK])).unwrap();
    assert_eq!(wait_for(&mut v, |n, _| n.is_some()), Some(3));
    assert!(matches!(v.state(), VoiceState::Ready));
}

#[test]
fn engine_error_makes_voice_unavailable() {
    let mut v = Voice::spawn(|| Err("no model".into()), None);
    wait_for(&mut v, |_, s| matches!(s, VoiceState::Unavailable(_)));
    assert!(matches!(v.state(), VoiceState::Unavailable(r) if r == "no model"));
}

#[test]
fn notes_are_dropped_when_not_listening() {
    let mut v = Voice::spawn(says_three_on_second_chunk, None);
    v.to_worker.send(ToWorker::Audio(vec![0; 2 * CHUNK])).unwrap(); // not listening
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(v.update(), None);
    v.set_listening(true);
    assert_eq!(v.update(), None); // nothing left over from before
}

#[test]
fn panicking_engine_makes_voice_unavailable() {
    let mut v = Voice::spawn(panics_on_feed, None);
    v.set_listening(true);
    v.to_worker.send(ToWorker::Audio(vec![0; CHUNK])).unwrap();
    wait_for(&mut v, |_, s| matches!(s, VoiceState::Unavailable(_)));
}

#[test]
fn scores_a_fake_engine() {
    // write_wav (test helper) writes a temp corpus: do_01.wav and re_01.wav (300 ms of
    // amplitude 20, then 400 ms of amplitude 8000), noise.wav (2 s of amplitude 20).
    // The fake engine answers Do on the 3rd loud chunk of each clip.
    let s = score(&mut answers_do_on_third_loud_chunk(), &dir);
    assert_eq!((s.total, s.correct, s.noise_fp), (2, 1, 0));
    assert_eq!(s.median_delay_ms, Some(60));
}
```

- [x] **Step 2: Run them to make sure they fail**

Run: `cargo test voice::`
Expected: FAIL to compile (items not defined).

- [x] **Step 3: Implement the pure helpers** in `src/voice.rs`.
  - `fn block_len(rate: u32) -> Option<usize>`: `rate / 50` when `rate >= 16_000 && rate % 50 == 0`.
  - `fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32>`: average of each frame.
  - `fn to_pcm16k(block: &[f32], rate: u32) -> Vec<i16>`: box-filter decimation. Each output sample is the mean of the input samples in its 1/16000 s slot, clamped to [-1, 1] and scaled by `i16::MAX`. Port it from the harness's `record.rs`, the path that recorded the corpus, with its `shortcut:` comment.

- [x] **Step 4: Implement `Voice`.**
  - **Worker messages:** `enum ToWorker { Audio(Vec<i16>), Reset }` and `enum FromWorker { State(VoiceState), Note(usize) }`.
  - **Struct:** `Voice { stream: Option<cpal::Stream>, to_worker: Sender<ToWorker>, from_worker: Receiver<FromWorker>, state: VoiceState, listening: bool }`.
  - **`Voice::spawn(make, stream)`** starts the worker thread:
    - call `make()` and send `State(Ready)`, or `State(Unavailable(e))` and return;
    - then for each message: `Reset` calls `engine.reset()` and clears the pending samples; `Audio` appends and calls `engine.feed` on each full `CHUNK`, forwarding `Some(n)` as `Note(n)`.
  - **`Voice::start(make)`:**
    - opens `cpal::default_host().default_input_device()` with `default_input_config()`;
    - accepts sample formats I16, I32 and F32, as in `record.rs`;
    - builds the stream paused: its callback mixes to mono, accumulates `block_len(rate)` samples and sends `ToWorker::Audio(to_pcm16k(block))`;
    - any failure (no device, unsupported rate or format) gives a `Voice` with no worker, no stream and `Unavailable(reason)`.
  - **`set_listening(on)`:** acts only on a change. On: send `Reset` and `stream.play()`. Off: `stream.pause()`.
  - **`update()`:**
    - drains `from_worker`: states replace `self.state`; notes are kept only if `listening` (the last one wins);
    - a disconnected channel while not `Unavailable` becomes `Unavailable("the voice engine stopped")`;
    - entering `Unavailable` drops the stream (frees the microphone);
    - log each new `Unavailable` reason once on stderr, in the format of `db.rs`'s `warn`.

- [x] **Step 5: Implement the test-only scorer** (port of the harness's `lib.rs`; it moves into the repo here because the harness lives in a temporary folder).
  - **`read_wav`:** parses RIFF chunks and asserts mono, 16 kHz, 16-bit.
  - **Threshold and onset:** the threshold is max(50, 3 × p95 chunk RMS of `noise.wav`); a clip's onset is the first of two consecutive chunks above it.
  - **Feeding:** `score` calls `engine.reset()`, then feeds the first 25 chunks of `noise.wav` for calibration, then each `<note>_<NN>.wav` followed by 50 silent chunks, then the whole `noise.wav`, counting any decision there as a false positive.
  - **Delay:** `(decision_chunk + 1 − onset_chunk) × 20` ms.
  - **`Score`:** `{ total, correct, confusion: [[usize; 8]; 7], noise_fp, median_delay_ms: Option<i64>, feed_ms_p99: f64 }`, with `Display` printing accuracy, the confusion matrix, false positives, the median delay and p99.

- [x] **Step 6: Run the tests**

Run: `cargo test voice:: && cargo clippy --all-targets`
Expected: all PASS, no warnings.

- [x] **Step 7: Report.** Show `git diff --stat`. Do not commit.

---

### Task 3: The Vosk adapter (`src/vosk_engine.rs`)

**Files:**
- Create: `src/vosk_engine.rs` (add `mod vosk_engine;` in `src/main.rs`)
- Test: in-module `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: `voice::{SpeechEngine, CHUNK, RATE}` and, in tests, `voice::{score, Score}`; `db::data_path`.
- Produces:
  - `pub fn load() -> Result<Box<dyn SpeechEngine>, String>`: matches `voice::MakeEngine`, so Task 4 uses `vosk_engine::load` as `ENGINE`;
  - `pub const GRAMMAR: [&str; 8] = ["do", "ré", "mi", "fa", "sol", "la", "si", "[unk]"];` (index = note button).

- [x] **Step 1: Write the failing tests.**
  - The rule is engine-independent: `struct GrowingWindow<D: FnMut(&[i16]) -> Option<usize>>` owns the state machine, and `D` decodes a window.
  - Tests drive it with a scripted decoder that pops answers from a `Vec` and records each window length.
  - Helpers: `quiet()` = `[10; CHUNK]`, `loud()` = `[5000; CHUNK]`. `calibrate(w)` feeds 25 `quiet()` chunks.
  - Use `REDECODE_EVERY` symbolically so the tests survive Step 6.

```rust
#[test]
fn decodes_from_300_ms_before_onset_once_two_chunks_are_loud() {
    let mut w = scripted(vec![None; 10]);
    calibrate(&mut w);
    assert_eq!(w.feed(&loud()), None);
    assert_eq!(w.calls(), 0);              // one loud chunk is not an onset
    w.feed(&loud());                       // confirms the onset: first decode
    assert_eq!(w.window_lens(), vec![(15 + 2) * CHUNK]); // pre-roll filled during calibration
}

#[test]
fn same_note_twice_emits_once_then_waits_for_quiet() {
    let mut w = scripted(vec![None, Some(2), Some(2), Some(2), Some(5), Some(5)]);
    calibrate(&mut w);
    let out: Vec<_> = (0..12 * REDECODE_EVERY).filter_map(|_| w.feed(&loud())).collect();
    assert_eq!(out, vec![2]);              // locked out after the answer
    for _ in 0..10 { w.feed(&quiet()); }   // 200 ms of quiet re-arms
    let again: Vec<_> = (0..8 * REDECODE_EVERY).filter_map(|_| w.feed(&loud())).collect();
    assert_eq!(again, vec![5]);
}

#[test]
fn flip_flop_never_emits() {
    let mut w = scripted([Some(4), Some(6)].repeat(10));
    calibrate(&mut w);
    assert!((0..20 * REDECODE_EVERY).all(|_| w.feed(&loud()).is_none()));
}

#[test]
fn gives_up_1_5_s_after_onset() {
    let mut w = scripted(vec![None; 200]);
    calibrate(&mut w);
    for _ in 0..100 { w.feed(&loud()); }
    assert_eq!(w.calls(), (75 - 2) / REDECODE_EVERY + 1); // decodes at chunks 2, 2+R, … ≤ 75
}

#[test]
fn reset_recalibrates() {
    let mut w = scripted(vec![None; 10]);
    calibrate(&mut w);
    w.reset();
    w.feed(&loud()); w.feed(&loud());
    assert_eq!(w.calls(), 0);              // still calibrating
}

#[test]
fn model_path_prefers_the_environment() {
    assert_eq!(model_path_from(Some("/m".into()), None, Some("/h".into())), Some(PathBuf::from("/m")));
    assert_eq!(model_path_from(None, None, Some("/h".into())),
        Some(PathBuf::from("/h/.local/share/readyboy/vosk-model-small-fr-0.22")));
}

#[test]
fn load_fails_cleanly_without_a_model() {
    let e = VoskEngine::load_from(Path::new("/nonexistent/model")).err().unwrap();
    assert!(e.contains("/nonexistent/model"));
}

/// Needs the model and the corpus: READYBOY_VOSK_MODEL (or the default path) and
/// READYBOY_VOICE_CORPUS (default recordings/corpus).
#[test]
#[ignore]
fn corpus_meets_the_criteria() {
    let s = voice::score(&mut *load().unwrap(), &corpus_dir());
    println!("{s}");
    assert!(s.correct * 100 >= s.total * 90, "accuracy below 90 %");
    assert_eq!(s.noise_fp, 0);
    assert!(s.median_delay_ms.unwrap() <= 200);
    assert!(s.feed_ms_p99 <= 20.0 * REDECODE_EVERY as f64, "decoding cannot keep up");
}
```

- [x] **Step 2: Run them to make sure they fail**

Run: `cargo test vosk_engine::`
Expected: FAIL to compile.

- [x] **Step 3: Implement `GrowingWindow`** exactly as the decision rule in Global Constraints. Its constants (`CALIBRATION_CHUNKS = 25`, `PRE_ROLL_CHUNKS = 15`, `REDECODE_EVERY = 2`, `QUIET_TO_REARM = 10`, `GIVE_UP_CHUNKS = 75`) each carry a one-line comment. On `REDECODE_EVERY`: the measured rule used 1 (20 ms), but at 20.6 ms per re-decode one core falls behind, so it starts at 2 (40 ms).
  - **States:** `Calibrating(Vec<f64>)` → `Idle { ring }` → `Listening { window, since_onset, prev }` → `Lockout { quiet }` → `Idle`.
  - **Timing:** the window counts the onset chunk as `since_onset = 1`. A decode runs when `since_onset >= 2 && (since_onset - 2) % REDECODE_EVERY == 0 && since_onset <= GIVE_UP_CHUNKS`.
  - **Ring:** it keeps the last `PRE_ROLL_CHUNKS` chunks from the first chunk after `reset()`, calibration included.
  - **Test helpers:** `corpus_dir()` reads `READYBOY_VOICE_CORPUS`, defaulting to `recordings/corpus` under `CARGO_MANIFEST_DIR`.

- [x] **Step 4: Implement `VoskEngine`**
  - Fields: a `vosk::Model`, a `vosk::Recognizer` and a `GrowingWindow` whose decoder is a closure or method over the recognizer.
  - **`load_from(dir)`:**
    - calls `vosk::set_log_level(LogLevel::Error)`;
    - `Model::new` returning `None` gives an error naming the path;
    - every `GRAMMAR` word except `[unk]` must pass `model.find_word`, otherwise it is an error naming the word, because Vosk would silently drop it;
    - then `Recognizer::new_with_grammar(&model, RATE as f32, &GRAMMAR)`.
  - **Decode:**
    - feed the window in `CHUNK` slices with `accept_waveform`;
    - if a slice returns `DecodingState::Finalized`, keep the note from `result()`;
    - otherwise take the note from `final_result()`, which also resets the recognizer;
    - a note is the first word whose index in `GRAMMAR[..7]` exists.
  - **`load()`:** `model_path_from(env::var_os("READYBOY_VOSK_MODEL"), env::var_os("XDG_DATA_HOME"), env::var_os("HOME"))`, then `load_from`, boxed.

- [x] **Step 5: Run the unit tests**

Run: `cargo test vosk_engine:: && cargo clippy --all-targets`
Expected: all PASS (the ignored test is skipped), no warnings.

- [x] **Step 6: Calibrate on the corpus** (only if `recordings/corpus` and the model exist; otherwise say so in the report).

Run: `cargo test --release vosk_engine::tests::corpus_meets_the_criteria -- --ignored --nocapture`, once with `REDECODE_EVERY = 2` and once with `1`.
Expected: keep the value that passes all four assertions with the lower median delay. Report both score tables verbatim. If neither passes, stop and report: do not loosen the assertions.

- [x] **Step 7: Report.** Show `git diff --stat` and the score tables. Do not commit.

---

### Task 4: Game integration (input, Sound dialog, docs)

**Files:**
- Modify:
  - `src/main.rs` (engine slot, listening, frame order);
  - `src/start.rs` (Sound dialog: third checkbox);
  - `src/i18n.rs` (two strings);
  - `src/db.rs` (`flag_or`);
  - `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md` (Sound dialog line 143, settings list line 209, text list line 239);
  - `CLAUDE.md` (Architecture: `voice.rs`, `vosk_engine.rs`; Frame order: voice answers join keys; Sound);
  - `README.md` (voice answers, echo advice).

**Interfaces:**
- Consumes: `voice::{Voice, VoiceState, MakeEngine}`, `vosk_engine::load`.
- Produces: `Db::flag_or(&self, key: &str, default: bool) -> bool`; `Tr { voice, voice_unavailable }`; `const ENGINE: voice::MakeEngine = vosk_engine::load;` in `src/main.rs`, the single swap point.

- [x] **Step 1: Write the failing tests**

```rust
// src/db.rs
#[test]
fn flag_or_uses_the_default_only_when_missing() {
    let db = Db::disabled();
    assert!(db.flag_or("voice", true));
    db.set_setting("voice", 0);
    assert!(!db.flag_or("voice", true));
}

// src/main.rs
#[test]
fn mic_listens_only_during_a_running_game() {
    assert!(!listens(&Screen::Start));
    let mut g = new_game_for_test(); // Game::new with Settings::default(), view_w 1000.0, now 0.0
    assert!(listens(&Screen::Game(Box::new(g.clone()))));
    g.stopped = true;
    assert!(!listens(&Screen::Game(Box::new(g))));
}
```

If `Game` is not `Clone` and its fields are private, build the two games separately instead.

- [x] **Step 2: Run them to make sure they fail**

Run: `cargo test flag_or_uses mic_listens`
Expected: FAIL to compile.

- [x] **Step 3: Implement.**
  - **`Db::flag_or`:** `self.setting(key).map_or(default, |v| v != 0)`.
  - **`fn listens(screen: &Screen) -> bool`** in `src/main.rs`.
  - **i18n:** `voice: "Voice answers"`, `voice_unavailable: "Voice answers (unavailable)"`.
  - **`main()`:**
    - **Slot:** `let mut voice: Option<Voice> = None;`. Each frame, before drawing:
      - if `db.flag_or("voice", true) != voice.is_some()`, set `voice = want.then(|| Voice::start(ENGINE))`;
      - then `voice.set_listening(listens(&screen))` and `let voiced = voice.update()` (both `None`-safe).
    - **Screens:** pass `voiced` to `game_screen`, and `voice.as_ref().map(Voice::state)` to `start_screen`.
  - **`game_screen(…, voiced: Option<usize>)`:** in the note-button loop, `… || key == Some(k) || voiced == Some(k)` calls `g.press(k)`, guarded like `key` by `!g.stopped`.
  - **`start_screen(…, voice: Option<&VoiceState>)`, Sound dialog:**
    - `st.sound` becomes `Option<[bool; 3]>`, initialised with `db.flag_or("voice", true)` third;
    - content height `row * 3.0`;
    - the third label is `tr.voice_unavailable` when `voice` is `Some(VoiceState::Unavailable(_))`, else `tr.voice`;
    - OK also saves `voice`.

- [x] **Step 4: Run all tests**

Run: `cargo test && cargo clippy --all-targets`
Expected: all PASS, no warnings.

- [x] **Step 5: Docs.**
  - **Modernisation spec:** the Sound dialog now has three checkboxes ("Voice answers" on by default, "(unavailable)" when the engine cannot start); the setting `voice` joins the settings list; both texts join the text list.
  - **CLAUDE.md:** the two new modules, the swap point (`ENGINE`), the microphone captured only during a running game, and voice answers in the frame order (applied with keys via `press`).
  - **README:** how voice answers work and how to install the model. To keep the game's own sounds from reaching the microphone, use a headset, or PipeWire's echo-cancel module (`libpipewire-module-echo-cancel`).

- [x] **Step 6: Run the no-audio check**

Run: `cargo build --release && ALSA_CONFIG_PATH=/dev/null timeout 5 target/release/readyboy; echo $?`
Expected: `124` (still running when killed, no panic). The stderr warning names the voice failure.

- [ ] **Step 7: Manual acceptance** (with the user, on real hardware). Report each item as observed, never as assumed.
  1. Say each note name once during a game: each answer lands on the right button.
  2. Answer 60 s by keys only, speakers at normal volume, saying nothing: 0 voice answers (the game's notes and duck must not answer).
  3. Untick "Voice answers": the desktop's microphone indicator turns off.
  4. Rename the model folder: the dialog shows "Voice answers (unavailable)" and keys still work.

- [ ] **Step 8: Report.** Show `git diff --stat` and the acceptance results. Do not commit.
