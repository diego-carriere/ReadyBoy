# Metronome and volume sliders — short design

## Context

A metronome while playing, set by a single slider placed right of "Speed" on the start screen, and two
volume sliders (notes, metronome) in the Sound dialog that are greyed and inert while "Mute" is ticked.

Decided with the user: the metronome is **a plain tempo click**. The scrolling stays as it is, no game rule
changes, no database migration, and best scores do not depend on the tempo. This is *not* the future
"metronome mode" of `2026-11-30-modernisation-ui-ux-design.md`, which would replace the scrolling.

## Approaches (picked: A)

- **A. One looped sound per tempo, exactly one beat long (picked).** At start-up, generate in code one WAV
  per tempo (a short click then silence, 60/BPM s in all) and load them all (~4 MB in memory). During a
  running game, the chosen one plays looped. quad-snd's mixer rewinds a looped sound inside the audio
  buffer (`quad-snd-0.2.8/src/mixer.rs:227`), so the tempo is sample-exact whatever the frame rate.
- B. One click played from the frame loop when the elapsed time crosses a beat: simpler, but each click may
  drift by up to a frame (~17 ms at 60 Hz, more on a slow frame), audible on a steady tempo.
- Dropped: a dedicated cpal output stream (exact, but a second audio stack for nothing).

## Behaviour

Items marked *(builder's call)* were not specified by the user.

- **Start screen:** the slider row becomes 4 columns: Interval, Duration, Speed, **Metronome**. Steps: off,
  then 40 to 200 BPM by 10 (18 steps). Value label "off" / "120 BPM", ends "off" / "200 BPM". Default off,
  so nothing changes for current players. *(builder's call: range, step, default)*
- **When it ticks:** only while a game runs (`listens(&screen)` in `main.rs`), first click at the start of
  the game. It stops at the end panel and on Escape, and keeps going on resize. No accented first beat.
  *(builder's call)*
- **Click sound:** generated in code (no asset, so no licence question): 16-bit mono 44.1 kHz, a ~40 ms
  decaying ~2 kHz sine, then silence up to the beat length. 44.1 kHz because quad-snd resamples anything
  else with a rounded length, which would shift the tempo. *(builder's call)*
- **Sound dialog:** under the three checkboxes, two sliders "Note volume" and "Metronome volume", 0 % to
  100 % by 10 %, default 50 % (today's fixed volume 0.5). OK saves; Esc or a click outside cancels, as today.
- **Note volume** sets the volume of the answer sounds: the note *and* the duck. *(builder's call)*
- **Mute** silences the notes, the duck **and the metronome**. While Mute is ticked in the dialog (live,
  before OK), both volume sliders are greyed (a translucent `SURFACE` overlay) and ignore the mouse.
  "Mute the duck" is unchanged and not greyed.
- One sound at a time still holds for the answer sounds. The click is a separate sound: it neither cuts nor
  gets cut by a note.

## Storage

Three new keys in the existing `settings` table, outside `Settings` (no migration, no `games` column):

- `metronome`: BPM, 0 = off; any other value reads as the nearest step. Saved on GO with the other
  start-screen settings.
- `note_volume`, `metronome_volume`: percent, default 50, clamped to 0..=100. Saved on OK.

## Changes

- `src/start.rs`: `TEMPOS` (40..=200 by 10) and `tempo_index(bpm)` (0 = off, `k` = `TEMPOS[k - 1]`) next to
  `speed_index`; `Start` keeps the metronome slider index and saves it on GO; four slider columns; the
  Sound dialog state carries the two volume indices and draws the two sliders, greyed and inert under Mute.
- `src/main.rs`: `click_wav(bpm)`; `Assets` gets the click sounds, the one ticking, and the answer volume
  (0.5 by default, so `record.rs` is unchanged); a pure `metronome_to_play(running, mute, bpm)`; the main
  loop starts and stops the looped click next to the voice block.
- `src/voice.rs`: `write_wav` split into `wav_bytes(pcm, rate)` and the file write, so the click reuses the
  encoder. No behaviour change.
- `src/i18n.rs`: "Metronome", "off", "Note volume", "Metronome volume".
- Docs: the modernisation spec (metronome non-goal, three sliders, volume 0.5, Sound dialog) and
  `CLAUDE.md` (Sound bullet, `start.rs` line, setting keys).

## Not doing (not asked)

A preview sound while dragging a volume slider, an accented downbeat, a visual beat indicator, greying
"Mute the duck" under Mute.

## Tests

- `click_wav`: RIFF/WAVE header at 44100 Hz, data size = 2 × round(44100 × 60 / bpm) bytes, click at the
  start, silence at the end.
- `tempo_index`: 0 → off, 120 → its step, 125 or garbage → nearest, round trip with `TEMPOS`.
- `metronome_to_play`: off, muted or not running → none; running at 120 → the step of 120.
- The existing WAV round-trip, `mute_settings_pick_the_sound` and `slider_indices` tests still pass.

## Verification

1. `cargo test` and `cargo clippy --all-targets` (warning-free).
2. `cargo run --release`: the four sliders fit at 1280x720 and in a narrow window; at 60 BPM the click is
   steady and notes do not cut it; the end panel and Escape stop it; Mute greys and locks both volume
   sliders; the volumes are audible and survive a restart.
3. `ALSA_CONFIG_PATH=/dev/null target/release/readyboy` still runs with no audio device.
