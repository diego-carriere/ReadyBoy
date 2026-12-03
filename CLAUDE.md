# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

ReadyBoy is a Linux port (Rust + macroquad) of SolfaRead v1.2 (by Christophe Thommeret), an Android note-reading trainer: notes scroll along a staff and the player clicks their names as fast as possible for a set time (2 minutes by default). The original's source was never published; its behaviour was recovered from the decompiled APK and written down in `docs/superpowers/plans/2026-11-30-solfaread-linux.md`. That plan is the only spec of the original (its rules have since been changed, see "Game rules and origin"): read the modernisation spec `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md` before changing layout or rendering. Everything in the project (code, comments, interface texts, docs, file names) is in English.

## Commands

If `cargo` is not found (rustup was installed here with `--no-modify-path`), prefix commands with `export PATH="$HOME/.cargo/bin:$PATH" &&`.

```sh
tools/build_libvosk.sh                          # once, before any cargo build or test: static vendor/libvosk/libvosk.a (long; JOBS=n to override; restarts from scratch when a pin or the repo path changes)
cargo run --release                             # standalone binary: target/release/readyboy
cargo test                                      # all tests are headless
cargo test game::tests::wraps                   # a single test
cargo clippy --all-targets                      # warning-free today
tools/extract_assets.sh path/to/solfaread.apk   # regenerate assets/ (needs unzip, ffmpeg; keeps only the sounds and the icons)
ALSA_CONFIG_PATH=/dev/null target/release/readyboy   # check the game still runs with no audio device
target/release/readyboy record [--rhythm] recordings/dev   # record voice clips (see src/record.rs)
```

## Architecture

One binary, four dependencies: macroquad 0.4.16 with `audio`, `rusqlite` with `bundled` (SQLite is compiled in, so the build needs a C compiler, e.g. `cc`; the binary links no `libsqlite3`), `vosk` 0.3.1 (speech) and `cpal` 0.18 (microphone capture). Any other dependency: propose it to the user, who decides. `vosk` links a static `libvosk.a`: `build.rs` looks for it in `$VOSK_LIB_DIR` (default `vendor/libvosk/`, git-ignored, built by `tools/build_libvosk.sh`), refuses a `libvosk.so` there, and adds `stdc++`; `ldd target/release/readyboy` must show no vosk. `cpal`'s alsa-sys and macroquad's quad-alsa-sys both declare `links = "alsa"`, so `patches/quad-alsa-sys` (a copy of 0.3.2 without that line) replaces the latter through `[patch.crates-io]`. Every asset is embedded with `include_bytes!` in `main.rs`, so adding or renaming a file in `assets/` means editing `main.rs` (`SOUNDS`, `Assets`, `window_conf` icons).

- `src/game.rs`: pure game logic, no drawing. Port of the original's `Chopin` (note queue, here `Notes`), `Metronom` (scrolling) and `GLRenderer` rules (`Game`).
- `src/main.rs`: window, screens (and `readyboy record …`, which runs `record::run` instead) (`Screen::{Start, History, Game}`; each screen function returns `Option<Screen>` to switch), `game_layout()`, the game screen (top bar, end-of-game panel), the history screen, sound.
- `src/start.rs`: the start screen (`start_screen`, `Start`): clef, level presets, draggable note range, three sliders (interval, duration, speed), best score, GO, and the Sound dialog.
- `src/record.rs`: the corpus recorder, through `Voice` with a `Tap` engine that keeps every chunk. Writes `noise.wav` (30 s, if missing) and 20 clips per note named `<note>_<NN>.wav` (first free `NN`, never overwrites). Isolated words: 2 s from each note's display. `--rhythm`: the game's `ENGINE` answers as in a game, plays the game's sound (note or duck), shows the next note at once (3 s without an answer moves on), and the stream is cut at the quietest 300 ms between answers (`clip_starts`).
- `src/staff.rs`: the staff, notes and clefs drawn by code (`draw_zone`), in staff units.
- `src/ui.rs`: dark theme colours, `Fonts` (Atkinson Hyperlegible regular and bold for the interface, Noto Music for the clef glyphs U+1D11E and U+1D122), `unit()`, text helpers (`font_px`, minimum `MIN_TEXT_PX`) and the hand-written widgets (`Mouse`, `button_hint`, `note_button`, `checkbox`, `slider`, `segmented`, `dialog`). The fonts are OFL 1.1, their licences are `assets/OFL-*.txt`.
- `src/db.rs`: SQLite database (`settings`, `games`, `answers`; schema in `PRAGMA user_version`) at `$XDG_DATA_HOME/readyboy/readyboy.db` (else `~/.local/share/readyboy/readyboy.db`). A missing, corrupt, locked or newer-version database, or a failed write, disables saving and must never crash the app. The old `prefs` file is ignored; a database at the former `solfaread/solfaread.db` is moved to the new path on first start.
- `src/i18n.rs`: the English interface texts (`Tr`, `EN`). There is no other language.
- `src/voice.rs`: voice answers, engine-neutral. `Voice` captures the default microphone with cpal (mono, box-decimated to 16 kHz, 20 ms `CHUNK`s) and feeds a `SpeechEngine` on a worker thread, which sends note button indices back; `update()` drains them each frame. A missing microphone, model or engine, an engine that panics, or a microphone lost mid-session (cpal's fatal stream errors) gives `VoiceState::Unavailable` (final, logged once on stderr) and never crashes or blocks a frame. A device that cannot pause is closed when listening stops and reopened when it starts. Test-only: the corpus scorer (`score`, `Score`, `read_wav`): it feeds 1 s of the corpus's room noise after each clip (`tail`), and measures the delay from the start of the clip's loudest run (`onset`).
- `src/vosk_engine.rs`: the only engine, Vosk `vosk-model-small-fr-0.22` with a closed grammar (`GRAMMAR`, index = note button) and the `GrowingWindow` decision rule: a chunk is loud above `speech_threshold` of the last 2 s of chunk levels (3 × their 10th percentile, so it follows a changing background such as a class's babble); listen after 500 ms; on two loud chunks, re-decode from 300 ms before the onset every `REDECODE_EVERY` chunks; answer when two decodes agree, then wait for 200 ms of quiet; drop a start whose last decode named nothing after 200 ms of quiet (`docs/superpowers/research/2026-12-voice-noise.md`). The model is loaded at run time from `$READYBOY_VOSK_MODEL`, else next to the database. The ignored test `corpus_meets_the_criteria` scores it on the dev corpus and the test corpus separately, `$READYBOY_VOICE_DEV` and `$READYBOY_VOICE_TEST` (default `recordings/dev` and `recordings/test`: tune on dev, check on test), and asserts the criteria on both (`READYBOY_VOICE_DEV=recordings/dev-noisy READYBOY_VOICE_TEST=recordings/test-noisy` for the class recordings, which do not meet them; `cargo test --release vosk_engine::tests::corpus_meets_the_criteria -- --ignored --nocapture`). The ignored test `trace_corpus_decodes` prints every decode per dev clip (see `docs/superpowers/research/2026-12-voice-accuracy.md`). Kaldi dithers every frame from libc's global `rand()`, so a score depends on every decode made earlier in the same process: both corpus tests call `srand` (seed 1) after loading the model, and must run one at a time (`--test-threads=1`), since parallel tests share `rand()`. A one-clip difference between two rules can be dither: check several seeds (`READYBOY_DITHER_SEED`).

Things that span files:

- **Note numbering:** a note `n` in 0..=32 is also its sample `assets/nNN.ogg` (0 = A1, 16 = middle C, 32 = E6). `note_name(n)` gives 0 = Do … 6 = Si, which is also the note button index. Clef indices: 0 G, 1 F, 2 G+F (grand staff: two staves, a note goes on the staff it belongs to, G from middle C up). The notes a game draws come from `Settings` (`low`..=`high` within `CLEF_SPAN`; the five levels are `PRESETS`). Best scores come from `Db::best`: finished games at exactly the same settings.
- **Frame order** in `game_screen`: `apply_key()` (applies the click remembered from the last frame, so one answer per frame) → `visible()` → `tick()` → draw (top bar, `draw_zone`) → note buttons call `press()` for the mouse, the keys and the voice answer of this frame (the mouse is ignored for the first 400 ms of a game, so the double-click on GO cannot answer; keys and voice are not). Before any screen is drawn, `main()` makes the `Voice` follow the `voice` setting, sets it listening only during a running game (`listens()`) and takes its note with `update()`. `visible()` is not pure: like the original draw pass, it picks the current note and marks a note that passed the bar as missed. `Game.current` is an `i32` with -1 = none, as in the original.
- **Units:** game logic works in staff units (a staff is 100 units high, 200 for the grand staff; y goes up from the bottom of the staff); `staff.rs` scales them by `ratio` (from `game_layout()`, capped so that a narrow window still shows the start bar and two notes). There is no atlas: heads, stems and ledger lines are drawn by code, clefs are Noto Music glyphs. Interface sizes use `ui::unit(w, h)` (1.0 = the 1280x720 mock-ups).
- **Widgets** take a `Mouse` snapshot; `Mouse::NONE` makes them inert (under a dialog or a finished game). Clicks fire on release, as on Android, except the note buttons, which answer on press. macroquad's built-in UI is deliberately not used: it always draws last, over the dialog dimming. Escape stands for Android's Back key everywhere. Keys: `S D F G H J K` play the seven notes (`NOTE_KEYS`), Enter starts the game from the start screen (no drag or dialog) and replays from the end panel.
- **Resize** keeps a running game going (`Game::resize` only updates the scroll length, so score, notes and clock stay) and keeps a finished game's score dialog. The original restarted the game (`onSurfaceChanged`).
- **Sound:** one sound at a time (a new one cuts the previous), volume 0.5. A right answer plays the note, a wrong one plays `coin.wav` (the "duck").
- **Voice:** on by default (setting `voice`, the third checkbox of the Sound dialog). The microphone is captured only while a game is running (`Screen::Game` not stopped); the stream is paused everywhere else, and unticking the setting drops it. To swap the speech engine, write a new file implementing `voice::SpeechEngine` and change `ENGINE` in `main.rs`: nothing else names Vosk.

## Game rules and origin

- The rules are now those of the spec `docs/superpowers/specs/2026-11-30-modernisation-ui-ux-design.md`, no longer the original's; ask the user before changing game rules (the user's standing instruction).
- Images and sounds come from the original APK (author Christophe Thommeret) and no licence was found: confirm with the author before redistributing them.

## Working rules

- The project is English only: no French anywhere in it (code, comments, interface, docs, file names, commit messages). The only exception is this rule: the user talks to the AI in French, so reply to the user in French, but write everything that goes into the project in English.
- No commits unless the user explicitly asks.
- To drive the UI automatically, use Xvfb with XTest (neither Xvfb nor xdotool is installed): rootful Xwayland silently drops XTest events, so clicks look ignored although the app is fine.
