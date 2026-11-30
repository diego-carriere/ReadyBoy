# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

Linux port (Rust + macroquad) of SolfaRead v1.2, an Android note-reading trainer: notes scroll along a staff and the player clicks their names as fast as possible for 2 minutes. The original's source was never published; its behaviour was recovered from the decompiled APK and written down in `docs/superpowers/plans/2026-11-30-solfaread-linux.md` (French). That plan is the only spec of the original: read it before changing game rules, layout or rendering. README and plan are in French; code and comments are in English.

## Commands

If `cargo` is not found (rustup was installed here with `--no-modify-path`), prefix commands with `export PATH="$HOME/.cargo/bin:$PATH" &&`.

```sh
cargo run --release                             # standalone binary: target/release/solfaread
cargo test                                      # all tests are headless
cargo test game::tests::wraps                   # a single test
cargo clippy --all-targets                      # warning-free today
tools/extract_assets.sh path/to/solfaread.apk   # regenerate assets/ (needs unzip, ffmpeg, system DejaVu fonts)
ALSA_CONFIG_PATH=/dev/null target/release/solfaread   # check the game still runs with no audio device
```

## Architecture

One binary, one dependency (macroquad 0.4.16 with `audio`). Every asset is embedded with `include_bytes!` in `main.rs`, so adding or renaming a file in `assets/` means editing `main.rs` (`SOUNDS`, `Assets`, `window_conf` icons).

- `src/game.rs`: pure game logic, no drawing. Port of the original's `Chopin` (note queue, here `Notes`), `Metronom` (scrolling) and `GLRenderer` rules (`Game`).
- `src/main.rs`: window, screens (`Screen::{Start, Scores, Game}`; each screen function returns `Option<Screen>` to switch), hand-written widgets, layout, staff drawing, sound.
- `src/prefs.rs`: `key=integer` file mirroring Android SharedPreferences, at `$XDG_CONFIG_HOME/solfaread/prefs` (else `~/.config/solfaread/prefs`). A missing or corrupt file, or a failed save, must never crash the app.
- `src/i18n.rs`: EN/FR text tables, picked from the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG`. Strings identical in both languages ("GO !", "OK", "Do Ré Mi") stay literals in `main.rs`.

Things that span files:

- **Note numbering:** a note `n` in 0..=32 is also its sample `assets/nNN.ogg` (0 = A1, 16 = middle C, 32 = E6). `note_name(n)` gives 0 = Do … 6 = Si, which is also the note button index. Clef indices: 0 G, 1 F, 2 G+F (grand staff: two staves, notes alternate between them), 3 C3, 4 C4. Best scores are stored under the pref key `clef * 10 + level` (`Game::mode()`).
- **Frame order** in `game_screen`: `apply_key()` (applies the click remembered from the last frame, so one answer per frame) → `visible()` → `tick()` → draw → note buttons call `press()`. `visible()` is not pure: like the original draw pass, it picks the current note and marks a note that passed the bar as missed. `Game.current` is an `i32` with -1 = none, as in the original.
- **Units:** game logic works in staff units, which are pixels of the `texture.png` atlas (a staff is 100 units high, y goes up from the bottom of the staff zone); `main.rs` scales them by `ratio` through the `Staff` helper. Interface sizes use a virtual DPI that treats the window height as 65 mm (`dpi`, `dp` = Android dp), and `layout()` is the original mm-based sizing algorithm.
- **Widgets** take a `Mouse` snapshot; `Mouse::NONE` makes them inert (under an open dropdown or a dialog). Clicks fire on release, as on Android. macroquad's built-in UI is deliberately not used: it always draws last, over the dialog dimming. Escape stands for Android's Back key everywhere.
- **Resize** restarts a running game (Android's `onSurfaceChanged`) but keeps a finished game's score dialog.
- **Sound:** one sound at a time (a new one cuts the previous), volume 0.5. A right answer plays the note, a wrong one plays `coin.wav` (the "duck").

## Fidelity to the original

- Constants are copied verbatim from the APK (`BASES`, `RANGES`, 120 000 ms game, 3 000 ms penalty, `SPACING` 45, max speed 240, `START_X` 85, atlas rectangles, colours): don't round or "clean up" them.
- The only deliberate behaviour change: when `notesMode` is unset, note names follow the locale (Do Ré Mi in French, C D E… otherwise).
- The plan is outdated in two places: the end-of-game dialog ignores clicks outside it (as the original did, via `FLAG_NOT_TOUCH_MODAL`; the plan says they cancel), and `Notes::to_first` is now `rewind`.
- Images and sounds come from the original APK (author Christophe Thommeret) and no licence was found: confirm with the author before redistributing them.

## Working rules

- No commits unless the user explicitly asks.
- To drive the UI automatically, use Xvfb with XTest (neither Xvfb nor xdotool is installed): rootful Xwayland silently drops XTest events, so clicks look ignored although the app is fine.
