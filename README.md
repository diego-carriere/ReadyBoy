# ReadyBoy

Learn to read music by playing against the clock. Notes scroll along a staff: click their names as fast as you can. A Linux (and Android) note-reading trainer derived from SolfaRead.

## Features

- **Two game types**: *stream* (notes scroll for a set time) and *page* (a full page of notes answered in order, ranked by right answers, then time).
- **G clef, F clef or grand staff**, with any note range, quarter, half and eighth notes, or real melodies.
- **Presets** with their own records, plus stats charts of your progress.
- **Answer your way**: mouse, keys (**S D F G H J K**), a MIDI keyboard, or your voice (French note names).
- Metronome, volume controls, touch screen support.

## Build and run

Needs Rust, a C/C++ toolchain, `autoconf`, `automake`, `libtool` and the ALSA headers (`libasound2-dev`, `pkg-config`).

```sh
tools/build_libvosk.sh   # once: builds the speech library (~13 min)
cargo run --release
cargo test
```

Voice answers need the French Vosk model, installed next to the database (or set `$READYBOY_VOSK_MODEL`):

```sh
d=${XDG_DATA_HOME:-$HOME/.local/share}/readyboy && mkdir -p "$d" && cd "$d" && curl -LO https://alphacephei.com/vosk/models/vosk-model-small-fr-0.22.zip && unzip vosk-model-small-fr-0.22.zip
```

Without the model or a microphone, the game works as usual with mouse and keys. Settings and scores are saved in `~/.local/share/readyboy/readyboy.db`.

## Android

```sh
tools/build_android.sh   # needs the Android SDK/NDK, see the script
adb install -r --user 0 target/android/readyboy.apk
```

A debug-signed APK for sideloading. No voice answers there.

## Credits and licences

A port of **SolfaRead** v1.2 by **Christophe Thommeret**; the sounds in `assets/` come from its APK (no licence found: ask the author before redistributing). The icon is ReadyBoy's own. Fonts: Atkinson Hyperlegible and Noto Music (OFL 1.1). The binary embeds vosk-api, Kaldi and OpenFst (Apache-2.0), OpenBLAS and CLAPACK (BSD); the speech model (Apache-2.0) is not shipped.
