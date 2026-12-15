# ReadyBoy

A Linux note-reading trainer, derived from SolfaRead :
notes scroll along the staff and you click their names as fast as possible for a set time. In page mode, you read a whole page of notes in order against the clock.

## Features

- Two game types: *stream* (notes scroll for a set time) and *page* (a fixed page of 120 notes, 80 on the grand staff, answered in order: each note turns green or red; you are ranked by right answers, then time). A page game asks for a bigger window so that the page stays readable.
- G clef, F clef, or both (grand staff); named presets you can create, rename, overwrite and delete (it starts with easy, medium and hard for each clef), each with its own records.
- Free choice of notes: drag the lowest and the highest note on the staff.
- Four sliders: mean interval between notes, duration of a game, speed, and a metronome click heard during the game. A page game only uses the interval and the metronome.
- A best score for each game type and combination of settings, and a history of games.
- Sound: muted, or only the "duck" played on wrong answers; note and metronome volumes.
- MIDI keyboard: answer with the matching key of a MIDI keyboard (white keys A1 to E6; "Exact octave" can be switched off to only match the note name).
- Voice answers: say the note name in French ("do", "ré", "mi", "fa", "sol", "la", "si") instead of clicking it.

## Build, run, test

Prerequisites: Rust (https://rustup.rs), a C/C++ toolchain (`cc`, `g++`, `make`), `git`, `autoconf`, `automake`, `libtool`, and the ALSA development headers that `cpal` needs (for example `libasound2-dev` and `pkg-config`).

The speech engine (Vosk) is linked statically from a `libvosk.a` built once from pinned sources (vosk-api v0.3.45, Kaldi, OpenFst, OpenBLAS, CLAPACK). Only the library members the game links are compiled: about 13 minutes on 8 threads, up to ~1.5 GB of RAM per job; set `JOBS` to override the job count, and `VOSK_LIB_DIR` to link a `libvosk.a` from another directory:

```sh
tools/build_libvosk.sh   # builds vendor/libvosk/libvosk.a, work tree in vendor/libvosk-build/
cargo run --release
cargo test               # needs libvosk.a too
```

The build script resumes where it stopped; it starts from scratch when one of its pinned revisions or the work tree's path changes (after moving the repository, for example). The repository path must not contain spaces.

The speech model is loaded at run time, not embedded (`$READYBOY_VOSK_MODEL` overrides its path). Install it next to the database, then restart the game (or untick and tick "Voice answers"):

```sh
d=${XDG_DATA_HOME:-$HOME/.local/share}/readyboy && mkdir -p "$d" && cd "$d" && curl -LO https://alphacephei.com/vosk/models/vosk-model-small-fr-0.22.zip && unzip vosk-model-small-fr-0.22.zip
```

The binary `target/release/readyboy` embeds its assets. It needs the speech model, and the system's C++ runtime (`libstdc++.so.6`, at least as recent as the build machine's).
Controls: mouse, keyboard or voice. The seven notes are played with **S D F G H J K** (Do to Si, the letter is shown on each button; with a MIDI keyboard connected the buttons are hidden to make room for the staff); **Enter** starts the game from the start screen and replays from the end screen; **Esc** stands for Android's Back key (go back, cancel, quit).

Voice answers are on by default (Settings dialog, "Voice answers"). The microphone is used only while a game is running: the game follows the level of the background noise (it needs half a second to start), then answers when it hears a note name, typically 200 ms of speech after you start saying it (plus the capture and decoding time). In a noisy room, such as a class, it misses more words. Without the model or a microphone the checkbox reads "Voice answers (unavailable)" and the mouse and keys work as usual. Keep the game's own sounds away from the microphone: use a headset, or PipeWire's echo-cancel module (`libpipewire-module-echo-cancel`).
Settings, games and best scores are saved in an SQLite database: `$XDG_DATA_HOME/readyboy/readyboy.db`, or `~/.local/share/readyboy/readyboy.db`. A database left by the former name (`solfaread/solfaread.db`) is moved there on first start.

## Android

The same code builds an Android app (touch screen, portrait and landscape; voice answers are not available there). Prerequisites: the Android SDK (platform 35, build-tools 35.0.0) and NDK 29.0.14206865 under `~/Android/sdk` (`ANDROID_HOME` overrides), a JDK, `zip`, and the Rust targets `aarch64-linux-android` and `x86_64-linux-android`. Then:

```sh
tools/build_android.sh                                # target/android/readyboy.apk, signed with ~/.android/debug.keystore
adb install -r --user 0 target/android/readyboy.apk
```

It is a debug-signed APK for sideloading, not a Play Store build. Back goes back, closes a dialog or leaves the app from the start screen; leaving the app (or turning the screen off) during a game abandons it, and it is saved only if you had answered. Settings and scores live in the app's private files. During a game the screen stays on and the system bars hide. A page game uses fewer measures per line on a narrow screen and scrolls to follow you. It has been run on an emulator and on one phone (a Galaxy A54, Android 16); audio latency and a real MIDI keyboard were not tested.

## Credits

ReadyBoy started as a Linux port of **SolfaRead** v1.2, an Android note-reading trainer by **Christophe Thommeret**.
Its behaviour was recovered from the decompiled APK, and its sounds are still the original's (the icon is ReadyBoy's own).

## Assets

The sounds in `assets/` come from the original APK by Christophe Thommeret,
and can be regenerated with `tools/extract_assets.sh solfaread.apk`. No licence was found for
these assets: confirm with the author before any redistribution.
The icon (`assets/icon*.rgba` and the Android launcher icon) is ReadyBoy's own, drawn in `tools/icon/icon.svg` and generated by `tools/make_icon.sh`.
Fonts (SIL OFL 1.1 licence): Atkinson Hyperlegible, see `assets/OFL-AtkinsonHyperlegible.txt`; Noto Music, see `assets/OFL-NotoMusic.txt`.

The binary contains vosk-api, Kaldi and OpenFst (Apache-2.0 licence) and OpenBLAS and CLAPACK (BSD licences), which require attribution when the binary is distributed. The speech model `vosk-model-small-fr-0.22` (Apache-2.0) is not shipped.
`patches/quad-alsa-sys` is a copy of quad-alsa-sys 0.3.2 (MIT licence, see its `LICENSE`) without its `links` line, so that it can sit next to cpal's alsa-sys.
