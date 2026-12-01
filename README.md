# SolfaRead (Linux)

Linux port of SolfaRead v1.2, an Android note-reading trainer:
notes scroll along the staff and you click their names as fast as possible for a set time (2 minutes by default).

## Features

- G clef, F clef, or both (grand staff); five preset levels per clef.
- Free choice of notes: drag the lowest and the highest note on the staff.
- Three sliders: interval between notes, duration (30 s to 5 min) and speed.
- A best score for each combination of settings, and a history of games.
- Sound: muted, or only the "duck" played on wrong answers.

## Build, run, test

```sh
cargo run --release   # needs Rust (https://rustup.rs) and a C compiler (cc)
cargo test
```

The binary `target/release/solfaread` is self-contained (assets are embedded).
Controls: mouse or keyboard. The seven notes are played with **S D F G H J K** (Do to Si, the letter is shown on each button); **Enter** starts the game from the start screen and replays from the end screen; **Esc** stands for Android's Back key (go back, cancel, quit).
Settings, games and best scores are saved in an SQLite database: `$XDG_DATA_HOME/solfaread/solfaread.db`, or `~/.local/share/solfaread/solfaread.db`.

## Assets

The sounds and the icon in `assets/` come from the original APK by Christophe Thommeret,
and can be regenerated with `tools/extract_assets.sh solfaread.apk`. No licence was found for
these assets: confirm with the author before any redistribution.
Fonts (SIL OFL 1.1 licence): Atkinson Hyperlegible, see `assets/OFL-AtkinsonHyperlegible.txt`; Noto Music, see `assets/OFL-NotoMusic.txt`.
