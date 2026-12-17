# ReadyBoy on Android (design)

Date: 2026-12-14. Status: to be validated. No commits.

## Intent

ReadyBoy is a free note-reading trainer that began life as an Android app (SolfaRead). This brings it back to Android as a touch-first app built from the same Rust code base, for the author first and anyone who wants to practise reading notes. The Linux desktop build must keep working exactly as it does today.

## Goals

- Both game types (stream and page), presets, stats, settings, sound, metronome and the saved scores, played with touch, in portrait and in landscape.
- MIDI keyboard answers (USB or Bluetooth, through Android's own MIDI API).
- One code base: Android-only and desktop-only code separated by `cfg(target_os = "android")` and target tables in `Cargo.toml`, behind one small seam.
- An APK built from a clean checkout by one documented, pinned, restartable script.

## Non-goals (this version)

- Voice answers (Vosk). The code stays, the engine reports `Unavailable` on Android. A later phase with its own gate (phase 6) may add it; its model delivery (bundled or downloaded) is decided then. `RECORD_AUDIO` would then be asked at run time through the Java hooks (`requestPermissions`), with no JNI crate; this is expected, not checked.
- Play Store distribution (AAB, upload key, application id registration, `targetSdk` 36, 16 KB page size). Notes are kept below so the move stays cheap.
- 32-bit ARM, tablets as a design target (they should work, they are not tuned), Wear, TV, Chromebook keyboards.
- Haptics: skipped. It would add the `VIBRATE` permission and a few lines to the Java hooks, so it waits for the author's word. A Kotlin or Gradle project, any new game rule.

## Anti-goals (a failure even if it works)

- Any change to Linux behaviour, tests, or the `ldd`/`cargo tree` invariants of `CLAUDE.md`.
- A dependency, a Java file or a tool added without the author's agreement.
- Desktop UI squeezed onto a phone: unreadable text, hit areas under 48 dp, or a single-pointer `Mouse` dropping an answer when two fingers alternate.
- A crash or a blocked frame from a missing audio device, MIDI port or database.
- A game rule changed to make the page fit (120 notes, 80 in G+F, order, scoring, record stay).

## Constraints

- `CLAUDE.md` rules bind: English only in the project, ask before any dependency or game rule, no commit unless asked, `cargo clippy --all-targets` warning-free, `ldd target/release/readyboy` shows no vosk, `cargo tree -i alsa-sys` shows one version.
- This machine has no Android SDK or NDK, no root, Java 25 (sdkman), Rust 1.100.1 with only the Linux target, Docker 29, `/dev/kvm` readable, 6 GB of RAM, 8 cores.
- Interface texts, comments, docs and file names stay in English.

## Decided with the user (2026-12-14)

| Question | Answer |
|---|---|
| Base | `main` (the author committed and pushed their work first: `14d69f6`, clean tree). Branch `android`, made in the main checkout. |
| Orientation | Portrait and landscape. Every screen needs both; the page is the hard one. |
| First release | Core plus MIDI. Voice is deferred (my reading of "Coeur + MIDI"; to be confirmed at the gate). |
| Test | An emulator on this machine; no phone. SDK, NDK and Rust targets may be installed under `~/Android` and `~/.rustup` without root, each with its size told first. |
| Distribution | Sideloaded APK, debug-signed. (Play Store was offered and not chosen.) |

## Calls I make (to be validated)

- No git worktree: the tree is clean and `main` is current, and a worktree would recompile everything and point `VOSK_LIB_DIR` elsewhere.
- `minSdk` 29 (midir's Android backend needs API 29+), `targetSdk` 35 (see "Back"), ABIs `arm64-v8a` and `x86_64` (the emulator image is x86_64).
- Application id: proposed in the plan (task 2), not chosen here. It cannot change once data is installed.
- The Android build never links libvosk.

## What was found

### Checked in the sources (`~/.cargo/registry/src/*/`)

| Fact | Source |
|---|---|
| Touches are turned into left-mouse events by default; every touch moves the one mouse. `touches()` exposes all of them keyed by id, but a touch that starts and ends in the same frame keeps only its last phase. | `macroquad-0.4.16/src/lib.rs` `touch_event`; `src/input.rs` `touches`, `simulate_mouse_with_touch` |
| Raw input events, in order, are available through `input::utils::register_input_subscriber` and `repeat_all_miniquad_input`. The exact use is not yet validated. | `macroquad-0.4.16/src/input.rs:231-244` |
| `high_dpi` changes nothing on Android: the display's `dpi_scale` stays 1.0, so `screen_width()` is in physical pixels. Density is not exposed. | `miniquad-0.4.11/src/native.rs:51`, `src/native/android.rs` (no assignment) |
| `order_quit()` is never read by the Android loop; only `SetFullscreen`, `ShowKeyboard` and `ScheduleUpdate` requests are handled. `request_new_screen_size` does nothing either. | `miniquad-0.4.11/src/native/android.rs` `process_request` |
| Back arrives as `KeyCode::Back` (keycode 4); hardware Escape as `KeyCode::Escape`. The view's key listener consumes every key. `MainActivity.onBackPressed` only logs and calls `super`. | `src/native/android/keycodes.rs:12,76`, `java/MainActivity.java:152-176,287-293` |
| Characters reach `get_char_pressed` through `onKey` (`getUnicodeChar`); the view makes no `InputConnection` of its own. `window::show_keyboard(bool)` calls `showSoftInput`. | `java/MainActivity.java:147-190,350-363`, `src/lib.rs:371` |
| System-bar and keyboard insets are applied as padding on the content, only from API 30. The app gets no numbers, and the display cutout is not part of `systemBars()`. `setFullScreen(true)` draws under the cutout (short edges) and hides the bars. | `java/MainActivity.java:197-250,320-348` |
| Pause calls `window_minimized_event` (macroquad pauses its audio and releases keys and touches); resume restores. Neither stops the game clock. Both are also pushed to input subscribers. | `macroquad-0.4.16/src/lib.rs:826-860`; `miniquad android.rs` messages `Pause`, `Resume` |
| Public JNI helpers: `native::android::{ACTIVITY, attach_jni_env, ndk_sys, ndk_utils}` with macros for int, bool, object, void calls and strings. `ACTIVITY` is the Activity as a global reference. No JNI crate is needed for plain method calls. | `miniquad-0.4.11/src/native/android.rs`, `android/ndk_utils.rs` |
| miniquad does not initialise `ndk-context`. cpal's AAudio backend panics ("android context was not initialized") without it. midir's Android backend (AMidi + JNI, API 29+, no permission for USB or BLE MIDI) uses an Android context too. | `ndk-context-0.1.1/src/lib.rs:72`; `cpal-0.18.2/src/host/aaudio/java_interface/utils.rs`; `midir-0.11.2/README.md`, `src/backend/android` |
| Android audio is OpenSL ES (`audir-sles`) with the same software mixer as Linux. | `quad-snd-0.2.8/Cargo.toml`, `src/opensles_snd.rs`, `src/mixer.rs` |
| `vosk` is a hard dependency and `build.rs` always links `libvosk.a`; `db::data_path` reads `XDG_DATA_HOME` and `HOME`; the only stderr write is `db::warn` (`src/db.rs:131`). | project sources |
| The page is 606 x 528 units (752 in G+F). At 1080 px wide (a portrait phone) the ratio is about 1.5 px per unit: about 10 px between staff lines, which is about 4 dp (0.6 mm), against 2.6 mm for the desktop's 10 px at 96 dpi. | `src/page.rs`, `src/main.rs` `page_layout` |
| The Linux graph still has one `alsa-sys` (0.4.0). | `cargo tree -i alsa-sys` |

### Checked on the web (2026-12-14, not on a device)

- Packaging tools: `cargo-quad-apk` upstream is crates.io 0.1.4 (2022); its `master` (2026-06) uses `cargo 0.87`, so edition 2024 should parse, and it falls back to `lib` for NDK r29. It calls `javac -source 1.8`, `d8 --min-api 26`, `aapt2`, `zipalign 4` (no 16 KB alignment) and links with `ld`. A community fork (`hoklims`, cargo `=0.95.0`, 0 stars) adds 16 KB alignment and CI. The published Docker image pins Rust 1.79. Neither tool has been run here.
- Android 16: apps targeting API 36 get predictive back by default, and the platform docs say `KEYCODE_BACK` and `onBackPressed` are then no longer called. A temporary manifest opt-out is documented; one third-party page claims it no longer works at 36, which contradicts the docs.
- Play (for the record): new apps and updates must target API 36 from 2026-08-31 (extension to 2026-11-01); updates must support 16 KB pages from 2027-02-01.

### Not checked (said plainly)

- Everything that runs, still open after phase 3: audio latency and gapless looping of the metronome click, soft-keyboard characters, the cutout, rotation, MIDI (not even started on Android: see the platform seam), pause and resume, a 16 KB-page device.
- The javac, symbol-export, SQLite and cpal compile questions, and Back, the data directory and quitting on the emulator, were answered in phases 2 and 3, below.
- The Android dependency graph: `cargo tree --target aarch64-linux-android` needs Android-only crates (`android-build`…) downloaded first.
- How `jni-min-helper` (midir) finds its context; its source is not downloaded.
- Voice on Android: cross-compiling Kaldi and OpenBLAS with the NDK, APK size with the model (66 MB here), `RECORD_AUDIO` flow. Not studied.
- Real device behaviour. No phone is available; an emulator cannot judge touch feel or audio latency.

### Checked in phase 2 (a one-screen macroquad crate, built by `tools/build_android.sh`, run on an API 36 emulator)

- Toolchain installed under `~/Android` (SDK platform 35, build-tools 35.0.0, NDK r29 `29.0.14206865`, emulator 37.3.10, system image `android-36;default;x86_64`) and the two Rust targets: about 5.8 GB and 300 MB.
- `javac --release 8 -Xlint:-options` compiles miniquad's two Java files with JDK 25. `d8`, `aapt2`, `zipalign -P 16`, `apksigner` work.
- A Rust 1.100 `cdylib` exports `quad_main`, `JNI_OnLoad` and the 11 `Java_quad_1native_QuadNative_*` functions (`llvm-nm -D`), for both ABIs. Cargo takes `--crate-type` only for libraries, so the script rewrites the app crate's `rustc` call with a `RUSTC_WORKSPACE_WRAPPER` (as cargo-apk does); `Cargo.toml` is not touched.
- The `.so` files have 16 KB `LOAD` alignment and are stored uncompressed and 16 KB aligned in the APK (`zipalign -c -P 16`). The emulator image uses 4 KB pages, so this is not run on a 16 KB device.
- APK of the hello crate: 1.7 MB (arm64-v8a 836 KB, x86_64 909 KB). Clean build 1 min 30 s; re-run with no change 18 s.
- The APK installs and runs on Android 16: macroquad draws, `touches()` receives a held finger at surface-relative coordinates, and the surface is 1080 x 2146 on a 1080 x 2400 screen, so miniquad's padding for the system bars is applied (the cutout inset is 128 px).
- One `SIGSEGV` in 40 launches (the first, right after the emulator booted), in quad-snd's audio thread (`mpmc` `recv` of `ControlMessage`, in `AudioContext::new`'s thread; symbolised against a sibling unstripped build). Not reproduced in 39 launches, stripped or not. It starts at every launch, with no sound played, so it is a risk for phase 5.

### Checked in phase 5 (lifecycle, screen, MIDI; physical Galaxy A54 SM-A546B, Android 16, 384 dp wide)

- Pause: Home during a page game, reopen: Start screen, the game is in Stats as abandoned with its answers. The pause is read from the input subscriber (`Pointers::minimized`), so it holds even if no frame ran in between.
- Game screen: the Java hook `readyboyGame` (spliced into miniquad's template by `tools/build_android.sh`) keeps the screen on and hides the system bars during a game. Confirmed on the A54: bars gone, a `SCREEN_BRIGHT_WAKE_LOCK` for readyboy.app during the game, released after Back.
- MIDI: `ndk-context` (Android-only dependency, approved) is initialised from `platform::init`. midir starts without a crash or a log line. The phone lists "Android USB Peripheral Port" as a MIDI input; counting it as a keyboard hid the note buttons, so `is_keyboard_port` ignores it. No real USB MIDI keyboard tried.
- Audio: the app opens an audio track; quality, latency and the metronome's loop gap are not judged or measured.
- Not checked: a screen-off pause, Back with a dialog or the soft keyboard open on the A54, a 16 KB-page device, `targetSdk` 36 Back, an `onDestroy` that kills the process (the activity can be destroyed while the process stays).

### Checked in phase 4 (touch and layout; API 36 emulator, 1080x2400 at 420 dpi = 411x914 dp, both orientations)

- Seen running: start screen portrait and landscape (drag scroll, collapsible settings), long press on a preset opens the name field, the soft keyboard shows with it, the field stays above it, typing and Enter work (AOSP keyboard), Settings dialog, end panel (and it survives rotation), Stats (two-line rows, drag scroll), stream game with touch in both orientations, rotation during a running game keeps score and clock.
- Cutout: from targetSdk 35 the window is forced to `layoutInDisplayCutoutMode=always`; a Java hook setting `NEVER` had no effect. The build script now pads miniquad's view by `systemBars | displayCutout`; seen with the emulator's double-cutout overlay (landscape).
- Not verified: two fingers at once (neither `sendevent` nor `adb emu event send` reached the app; miniquad's Java forwards secondary pointers by reading only), any real device, other keyboards, 360 dp width, 4:3 shapes.
- Linux: start screen pixel-identical to the pre-phase binary at 1280x720, 1366x768, 1920x1080, 800x600, 411x914, 914x411 (960x1080 is noisy even between two runs of the old binary). `cargo test`, clippy, `ldd` (no vosk), one alsa-sys: all clean.
- Page game: it measured about 4 dp between staff lines on a phone (0.6 mm). Approved and done: measures per line chosen from the width (2 upright, 4 sideways on the emulator, 2 on the 384 dp A54), staff lines at least 8 dp apart, vertical scroll following the cursor line. Seen on the emulator and on a physical Galaxy A54 (SM-A546B, Android 16, 1080x2340 at 450 dpi, upright). Sideways not looked at on the A54. Start screen sideways on the A54 (about 750 x 350 dp): the closed screen needed 540 units and scrolled; the compact arrangement (`start::flow(.., compact)`) brings it to 322, seen with everything in view and portrait unchanged.

### Checked in phase 3 (the real crate, built by `tools/build_android.sh`, run on the same API 36 emulator)

- The whole crate (bundled SQLite, cpal, midir, macroquad) compiles for `aarch64-linux-android` and `x86_64-linux-android` with no warning. Clean build 4 min 30 s on this machine. APK 7.3 MB (arm64-v8a and x86_64 `.so` of 3.7 and 3.9 MB). `quad_main`, `JNI_OnLoad` and the 11 `Java_quad_1native_*` functions are exported; the libraries it needs are libandroid, libaaudio, libOpenSLES, libdl, liblog, libm and libc; no libvosk. `libamidi` is not among them: how midir reaches AMidi is not checked.
- It installs and runs: the real start screen is drawn, `Enter` (a hardware key event sent by `adb`) starts a stream game, key answers score, and a game ran more than a minute without a crash.
- `getFilesDir()` through miniquad's `ACTIVITY` works: the database is created at `/data/data/readyboy.app/files/readyboy.db` (schema 3, nine presets).
- Back arrives in Rust as `KeyCode::Back`: in a game it abandons the game and the app stays in front, on the start screen it calls `quit()` (`wm_finish_activity ... app-request` in the event log). This is on API 36 with `targetSdk` 35 only; the Android 16 predictive-back question for `targetSdk` 36 is not tested.
- `platform::log` reaches logcat (tag `SAPP`). miniquad's log macros do not format a single argument, so the call passes the message as an argument.
- **`finish()` alone is not enough to quit.** miniquad stops its render thread when the activity is destroyed but leaves the process alive; the next launch then creates a second activity in it, quad-snd panics (`RecvError` in `opensles_snd.rs`) and the process aborts (Scudo). `quit()` therefore calls `finish()` and then `Process.killProcess(myPid())` through JNI, so the next launch is a cold start (tested: quit, then launch: `LaunchState: COLD`, no crash). The same hazard remains whenever the system destroys the activity but keeps the process (not reproduced; a Java `onDestroy` hook would cover it, see the risks).
- Linux: 135 tests pass, clippy has no warning, `ldd` shows no vosk, one `alsa-sys`; the start screen is pixel-identical before and after (1280 x 720, fresh database, also after a game and Escape), a game screen has the same layout, and Escape on the start screen still exits with code 0.

## Approaches considered

| Question | Options | Choice | Why |
|---|---|---|---|
| Build tool | (A) `cargo-quad-apk` upstream `master`, pinned to a commit. (B) the `hoklims` fork. (C) `tools/build_android.sh` calling `aapt2`, `javac`, `d8`, `zipalign`, `apksigner` directly | **C** | No third-party Rust tool in the chain that builds and signs the APK; everything is pinned in a script like `build_libvosk.sh`. Costs about 150 lines of bash that the project owns. (A) is the fallback if (C) stalls; it needs `-source 1.8` to work with JDK 25. |
| Java | (J0) none, raw JNI from Rust. (J1) about 40 lines injected through miniquad's own `//%` hooks. (J2) a `MainActivity` subclass | **J1** | Keeping the screen on and reading insets need the UI thread; raw JNI from the render thread is unsafe for views. J1 uses the insets object at the right moment. J2 avoids the hook preprocessor but reads insets by polling. The author must approve the Java. |
| Back key | (a) `targetSdk` 35 and map `KeyCode::Back` to Escape. (b) `targetSdk` 36 with an `OnBackInvokedCallback` in Java | **a** | No Java for Back, and sideloading has no 36 requirement. The cost is moving to (b) before any Play release. |
| Pause in a game | (a) abandon, with the existing "saved only with answers" rule. (b) freeze the clocks and resume | **a** | No rule changes, deterministic even if the app is killed. Freezing needs both game clocks stopped and a resume screen. |
| Pointer input | (a) keep the single `Mouse` everywhere. (b) raw touch events for the note buttons, `Mouse` for the rest | **b** | Two fingers alternating must both answer; with simulated mouse the second touch moves the one pointer. Raw events also keep a touch that lasts less than a frame. |
| Interface scale | (a) the desktop `unit = min(w/1280, h/720)`. (b) a dp-based unit; menu screens scroll, game screens fit. (c) separate hand-built phone layouts | **b** | A phone has 360 to 420 dp of height in landscape against the 720 units the start screen assumes; (a) would give 9 dp text. (b) keeps one code path with pure functions; (c) doubles the maintenance. |
| Page on a phone | (a) shrink the whole page. (b) fewer measures per line and vertical scroll that follows the cursor, with a minimum size in dp | **b** | (a) leaves 4 dp staff spacing. The rules do not change; the number of measures per line is a layout parameter. The author is asked before this touches `page.rs` geometry. |
| Renaming a preset | (a) double tap as on desktop. (b) long press (about 500 ms) on Android | **b** | A double tap is easy to hit by accident and has no feedback. The desktop double click stays. |
| Voice engine on Android | (a) `vosk` for every target. (b) `vosk` only for non-Android targets; `ENGINE` returns an error on Android | **b** | Reuses the `Unavailable` contract; no libvosk for the NDK in v1. `cpal` stays compiled (no `cfg` fork of `voice.rs`). |

## What is decided

### The platform seam

One module, `src/platform.rs`, with a desktop and an Android implementation behind `cfg(target_os = "android")`. It owns: the data directory, the density and safe-area insets, the soft keyboard, screen-on, quitting, the Back and pause events, logging, and whether input is touch. No other file names Android. Desktop functions keep today's behaviour (XDG path, `order_quit`, no insets, density 1).

- **Data:** `platform::db_path()`: `getFilesDir()` replaces `XDG_DATA_HOME`/`HOME` on Android (the file is `files/readyboy.db`); the schema and the "never crash, disable saving" contract are untouched.
- **Logging:** `db::warn` calls `platform::log`, which writes to logcat on Android.
- **Quit:** Escape (or Back) on the start screen calls `platform::quit()`: `order_quit` on desktop; on Android `finish()` then `Process.killProcess(myPid())` (see phase 3 above).
- **Back:** `platform::escape_pressed()` is Escape, or `Back` on Android; every screen asks it instead of reading `KeyCode::Escape`.
- **Context:** `ndk-context` is initialised once at start-up from miniquad's `ACTIVITY` and the `JavaVM`, so cpal and midir work. It needs a direct, Android-only dependency on `ndk-context` (0.1.1, already in the lock file through cpal and midir): **to be approved**. Until it is (phase 5), `Voice` and `Midi` report themselves unavailable on Android with one log line each (`voice::open_microphone` and `Midi::connect_all` return early), so cpal and midir never run there; the line is removed when `ndk-context` is in.
- **Built later:** `touch`, `density`, `insets`, `keep_screen_on`, `show_keyboard` and the event queue are added to `platform.rs` by the phase that first calls them.

### Build and packaging

- `tools/build_android.sh`, pinned and restartable: installs nothing silently, downloads the SDK command-line tools, `platforms;android-35`, `build-tools`, NDK (r28 or r29, to be pinned), builds `aarch64-linux-android` and `x86_64-linux-android` as a `cdylib`, copies miniquad's `QuadNative.java` and `MainActivity.java` with `TARGET_PACKAGE_NAME` and `LIBRARY_NAME` replaced, adds the hook code, compiles with `javac`, dexes with `d8`, links resources with `aapt2`, stores the libraries aligned to 16 KB, signs with `apksigner` and the debug key.
- The manifest is ours: one activity, `configChanges` covering orientation, screen size, density, UI mode and keyboard (without it a rotation restarts the activity and the game), no screen-orientation lock, `uses-feature android.software.midi` not required, no `INTERNET`, no `RECORD_AUDIO` in v1.
- `Cargo.toml`: `vosk` under `[target.'cfg(not(target_os = "android"))'.dependencies]`; `build.rs` skips libvosk when `CARGO_CFG_TARGET_OS` is `android`; the `quad-alsa-sys` patch is left alone (it only matters where quad-snd uses ALSA).

### Input

- **Pointers:** a pure `Pointers` state built from raw touch events (down, move, up, cancel, by id). Note buttons ask `pressed_in(downs, rect)` and answer on touch-down, one answer per frame as today. Desktop builds the same list from the mouse. Everything else keeps the `Mouse` snapshot.
- **No hover on touch:** on a touch device the mouse position is only meaningful while a finger is down and on the release frame, so the last-touched widget does not stay highlighted.
- **Hit areas:** at least 48 dp for buttons, checkboxes, preset blocks, the "set" and "×" strips, slider knobs; the range-handle grab radius grows to about 24 dp, and while dragging the handle stays offset above the finger so it is visible.
- **Long press:** a pure `LongPress` timer (about 500 ms, small movement allowed) renames a preset; Android only.
- **Hints:** `Esc`, `Enter` and the key letters on the note buttons are not drawn on a touch device.
- **Keyboard:** opening the name field calls `show_keyboard(true)`; closing it hides it. The field must stay visible: on API 30+ the surface shrinks under the keyboard, and the scrolled start screen brings the field into view.
- **Back:** `KeyCode::Back` is read wherever Escape is; on the start screen it leaves the app, in a game it abandons it.

### Scale and layout

- `ui::unit` gets the density from the seam: one unit is a fixed number of dp on Android (about 1) and the desktop formula elsewhere. `MIN_TEXT_PX` stays 12 on desktop and becomes a dp minimum on Android.
- **Game and page screens** keep fitting the window (`game_layout`, `page_layout` stay pure functions of width, height and now the safe-area insets and density). Portrait gets its own arrangement of the staff and the seven note buttons.
- **Start, Stats and dialogs** become a scrolled column: content height is computed in units, a drag scrolls, rows that spill are covered as the Stats tab already does. The preset row uses a per-line count that depends on width (8 on desktop, 4 in portrait). The Settings dialog (about 560 units tall) scrolls.
- **Page:** the portrait and landscape arrangements use a layout parameter for measures per line and follow the cursor with a vertical scroll, never below a minimum staff spacing in dp. `note_pos`, `page_h` and `PAGE_W` gain that parameter and keep today's value on desktop.
- **Safe areas:** four insets (left, top, right, bottom, cutout and bars) read from Java through the seam; the layouts subtract them. Pure maths, tested.
- **Immersive:** `set_fullscreen(true)` while a game runs, false elsewhere; screen kept on only during a game.

### Lifecycle

- **Pause, app switch, screen off during a game:** the game is abandoned (saved only if it has answers), the screen returns to Start. The abandon is decided from the ordered `WindowMinimized` events, so it holds even if no frame ran between pause and resume. The metronome and MIDI stop through the existing `listens()` rule; macroquad pauses its audio.
- **Rotation and resize:** a running game continues (`Game::resize`; the page layout is pure).
- **Missing audio device, MIDI port or permission:** never a crash or a blocked frame.

### MIDI

On by default as today. midir's Android backend is used as is; `Midi::keyboard()` hides the note buttons when a non-"Midi Through" port is connected, which on Android means a USB or Bluetooth keyboard. The `ignored` virtual-port test stays Linux-only. Real MIDI is only testable on the emulator through a virtual device, if at all.

## Left to the builder

- Exact dp numbers: the dp per unit, the dp minimum for text, the page's minimum staff spacing, the long-press delay, the handle offset. They are tuned on the emulator at several sizes.
- The NDK version (r28 or r29), the build-tools version, the emulator image.
- The names of the Java methods and of the manifest entries.
- How `quad_main` is exported from the real crate: in the hello crate it is a `#[cfg(target_os = "android")] #[unsafe(no_mangle)] pub extern "C" fn quad_main()` that calls `main()`; `platform.rs` or `main.rs` gets the same few lines.

## Expected tests

All headless on Linux unless noted.

- Pure logic with unit tests: `Pointers` from touch sequences (two fingers alternating, a sub-frame tap, cancel), `LongPress` timing and slop, safe-area maths, the dp unit, the scroll clamp, measures-per-line and page ratio, preset blocks per line.
- Layout sanity tests like `game_layout_sane`/`page_layout_sane`, extended to 20:9, 16:9 and 4:3 in portrait and landscape, with insets, and at 360 dp and 411 dp short sides.
- The existing tests, `cargo clippy --all-targets`, `ldd` and `cargo tree -i alsa-sys` after every phase.
- Visual proxy: run the desktop build under Xvfb at those window sizes and look at the screenshots (the recipe in `CLAUDE.md`).
- On the emulator, by hand and reported as such: install and launch, a stream game and a page game, presets, rename by long press, the soft keyboard in the name field, Back, rotation mid-game, app switch mid-game, sound, metronome, a saved score after a restart.

## Risks

1. **Layouts assume 720 units of height.** The start screen and dialogs are the largest rewrite; portrait roughly doubles it.
2. **Page legibility** is the biggest design risk and is not solved by scaling.
3. **Back at `targetSdk` 35** on a newer Android, and the Android 16 opt-out contradiction; unverified on the emulator.
4. **JNI symbols and `-source 1.8`** may not work with Rust 1.100 and JDK 25; the first "hello APK" spike answers both.
5. **Soft-keyboard characters:** with no `InputConnection`, some keyboards send no key events. Fallback: a tiny Java `InputConnection`, which is more Java to approve.
6. **Audio latency and metronome loop** are unmeasurable on an emulator. The v1 report will say "not measured".
7. **Touch input details:** the input-subscriber API is unproven; a missed frame must not lose a touch.
8. **Emulator on 6 GB of RAM** (3 GB in use now) is tight; a 2 GB guest and software GL may be slow.
9. **A dependency (`ndk-context`) and about 40 lines of Java** need the author's approval; without them the app cannot keep the screen on or give midir a context. A Java `onDestroy` that kills the process would also close the case where the system destroys the activity but keeps the process (a relaunch would then crash as above); `MainActivity` has no hook for `onDestroy`, so `tools/build_android.sh` would have to patch it.
10. **Merging with the author's work:** `build.rs` and `tools/build_libvosk.sh` change on both sides; keep Android edits small and apart.
11. **Play Store later** means `targetSdk` 36, an `OnBackInvokedCallback`, 16 KB alignment and an AAB: a second pass.
12. **Voice later** is the riskiest part (Kaldi and OpenBLAS for the NDK) and is not estimated here.

## Installs this needs (sizes are measured before each download)

Android command-line tools, `platform-tools`, one platform, one build-tools, one NDK, the emulator and one x86_64 system image, and the Rust targets `aarch64-linux-android` and `x86_64-linux-android`, all under `~/Android` and `~/.rustup`; no root, no system package. Nothing is installed before the plan is approved.
