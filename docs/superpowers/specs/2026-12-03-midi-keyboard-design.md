# MIDI keyboard input (design)

Date: 2026-12-03. Status: approved by the user. No commits.

## Intent

The player plugs a MIDI keyboard into the computer and answers notes by pressing the matching key, in stream and
page games. It mirrors `Voice` (`src/voice.rs`): an answer source enabled by a setting, listening only while a
game runs, handing the main loop at most one answer per frame. No game rule changes, and `press`/`apply_key` are
untouched.

## Non-goals

Port selection UI; hot-plug during a game (a keyboard plugged in mid-game is picked up at the next game start);
MIDI output or sound from the keyboard; velocity or channel handling; black keys; a "MIDI unavailable" label (a
failure is one stderr line); a display of the connected devices.

## Decided with the user

- Dependency `midir` (approved). It must share one `alsa-sys` with cpal, or the `links = "alsa"` conflict returns.
- Listen to **all** input ports, re-scanned each time a game starts. No keyboard, or a port lost mid-game, never
  crashes or blocks a frame: silent degradation, one stderr line at most.
- Two settings, both on by default, in the Settings dialog: "MIDI keyboard" (`midi`) and "Exact octave"
  (`midi_octave`).
- Listening only while a game runs, the `listens()` rule of `Voice` (running `Screen::Game`, unfinished
  `Screen::Page`).
- The MIDI answer is not ignored during the first 400 ms of a game (like keys and voice).

## Mapping

Pure, in `src/midi.rs`.

- Only note-on counts: status `0x90..=0x9F` (every channel) with velocity above 0. Note-off (`0x8n`), note-on with
  velocity 0, every other message and any message shorter than 3 bytes are ignored.
- White keys MIDI 33..=88 map to note `n` 0..=32 (`n = 7 * (key / 12) + step - 19`, `step` = 0..=6 for C D E F G
  A B). 33 (A1) → 0, 60 (C4) → 16, 88 (E6) → 32. Black keys and keys outside 33..=88 give no answer, no penalty.
- The answer button is `note_name(n)`.

## Exact octave and one answer per frame

`press(key)` takes a button index only, and stays so. The octave check happens **before** `press`, on the main
thread, against the note `apply_key` will judge:

- `Game::current_note()` and `PageGame::current_note()` (one-line accessors) give the note waiting for an answer.
- `midi::answer(n, current, exact)` returns the button for `note_name(n)`. With `exact` on and a current note `c`
  that is not `n` but has the same name (right name, wrong octave), it returns the next button `(name + 1) % 7`,
  a guaranteed wrong answer. A different name is already wrong and keeps its own button. Exact off, or no current
  note: just the name, like the on-screen buttons.
- The current note cannot change between the frame that resolves the press and the `apply_key` of the next one:
  the stream's `current` changes only in `apply_key` and in `visible()` (which runs after `apply_key`), and a
  page's cursor only in `apply_key`. A wrong answer then follows the existing rules (coin sound, stream penalty,
  red note in a page game).
- Known limit: the answer log records the neighbouring button as `key` for a right name in the wrong octave. Only
  `note` and `correct` matter to scores and stats.

## Precedence

Mouse, keys, voice and MIDI share the loop over the 7 buttons in each screen: a button fires `press(k)` when it is
clicked or `key`, `voiced` or `played` names it, and the last press of the frame wins, so **the highest button
index wins** among the four sources (as it did among three). Inside MIDI the **last note-on of the frame** wins,
like `Voice::update`.

## Listening and rescan

- `Midi::new()` opens nothing. `set_listening(true)` (rising edge) drains stale events, re-scans every input port
  and connects each one (midir needs one `MidiInput` per connection); `set_listening(false)` drops all the
  connections, so nothing arrives outside a game. `update()` drains the channel each frame and returns the last
  note only while listening.
- Each callback runs the pure parser and sends the note over an `mpsc` channel.
- No ALSA sequencer client: one `warn` line, final for the session. A port that fails to connect: one `warn` line,
  the others still work. No port: silent. A port lost mid-game just stops sending.
- Connecting runs on the main thread at the first frame of a game (a few ms per port). Midi Through is an input
  port too and is connected; nothing sends on it.

## Settings

Two flags in the existing `settings` table, read with `db.flag_or(key, true)` like `voice`: no migration. The
Settings dialog gets the two checkboxes after "Voice answers"; it grows by two rows and the volume sliders move
down. "Exact octave" is not greyed when MIDI is off.

## Changes

- `Cargo.toml`: `midir = "0.11"`.
- `src/midi.rs` (new): `key_to_note`, `answer`, `Midi`, tests.
- `src/game.rs`, `src/page.rs`: `current_note()`.
- `src/main.rs`: `Midi` next to `Voice` in the main loop; `game_screen`/`page_screen` take the note played and add
  it to the button condition.
- `src/start.rs`: five dialog checkboxes instead of three. `src/i18n.rs`: two texts. `src/db.rs`: tests only.
- `CLAUDE.md`.

## Tests

- Headless: `key_to_note` (A1, C4, E6 edges, one below and above, black keys, velocity 0, note-off, other
  messages, other channel, all white keys in order) and `answer` (both octave modes, no current note).
- Ignored, real path: a midir virtual output port sends note-on to `Midi` (needs `/dev/snd/seq`).
