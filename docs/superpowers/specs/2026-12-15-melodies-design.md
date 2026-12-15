# Melodies: play real tunes instead of random notes — design

## Context

Today every game draws random notes (`Notes::generate`/`next_dur` in `src/game.rs`). The user wants a collection of
about 150 short, very simple, well-known melodies (nursery rhymes, carols, old classical themes, Bartók's
Mikrokosmos vol. 1), monophonic, that a preset can play instead of random notes. **Why (the user's answer):** the
pleasure of recognising the tune while playing: each right answer plays its note, so the player hears the melody
build up. Pitches are therefore what matters most; the written rhythm is for the eye (the sound follows the
player's pace, not the score).

