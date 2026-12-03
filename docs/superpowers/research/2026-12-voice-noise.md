# Voice answers in a class's babble (2026-12-03)

## Question

A session recorded in a class (background babble that changes over time) scored 0/140: the
engine never detected a speech onset, so it never decoded. Can the onset detection follow such a
background?

## Data

- `recordings/dev`, `recordings/test`: isolated words in quiet rooms (140 and 139 clips).
- The class session, split in two halves so that one can be tuned on and the other kept as a
  check: `recordings/dev-noisy` (clips 01–10 of each note, the first 15 s of the room noise) and
  `recordings/test-noisy` (clips 11–20, the last 15 s). Same session and day: the check is weaker
  than a new recording would be. The 30 s noise is kept as
  `recordings/test-noisy-noise-full-30s.wav`.

In the class, the speaker's words are only 4× louder than the background (median chunk RMS
ratio between a word's peak and the 20th percentile of the background), against 38× in the quiet
room, and a tenth of the words are under 2×. The room noise's first 7 s are 3–4× louder than the
rest.

## Why the old rule failed

The old rule set one threshold for the whole game: 3 × the 95th percentile of the first 500 ms of
chunk levels. With a changing background this is a bet: a loud half-second makes the game deaf
for the rest of the game (0/140 when the calibration fell in the loud 7 s; 28/140 with those 7 s
cut off), a quiet one makes it start on the babble.

## Changes

Rule (`vosk_engine::GrowingWindow`):

1. The threshold follows the background: 3 × the 10th percentile of the last 2 s of chunk levels
   (`voice::speech_threshold`, `HISTORY_CHUNKS`), recomputed every chunk.
2. A start whose last decode named nothing is dropped after 200 ms of quiet, and the rule listens
   again at once. Before, a start on babble listened for 1.5 s, then waited for 200 ms of quiet,
   and missed the word that came meanwhile. This change alone took dev-noisy from 42 to 51/70
   (factor 3, 10th percentile) and dev from 123 to 130/140.

Scorer (`voice::score`), so that it measures what a game would hear:

- After each clip, 1 s of the corpus's room noise (`voice::tail`) instead of digital silence. A
  threshold that follows the background falls to 50 on digital silence, which no game ever hears.
  With the old rule this alone takes dev from 130 to 127/140.
- The delay is measured from the start of the clip's loudest run (`voice::onset`: from the
  loudest chunk back to the start of its run above the midpoint, in dB, between the clip's
  10th percentile and that peak). The old reference, 3 × the 95th percentile of `noise.wav`,
  found no onset at all in the class recordings; a threshold crossing from the start of the clip
  caught babble before the word.
- The delay criterion goes from 200 to 250 ms (the user's decision).

## Tuning (dev and dev-noisy only)

| factor × percentile, history | dev | dev-noisy |
|---|---|---|
| 3 × p20, 2 s | 129/140 | 41/70 |
| 4 × p20, 2 s | 128/140 | 31/70 (1 false positive) |
| **3 × p10, 2 s** | **130/140** | **51/70** |
| 4 × p10, 2 s | 128/140 | 44/70 |
| 5 × p10, 2 s | 130/140 | 34/70 (1 false positive) |
| 3 × p5, 2 s | 130/140 | 40/70 |
| 4 × p5, 2 s | 129/140 | 50/70 |
| 3 × p10, 5 s | 129/140 | 46/70 |

3 × p10 and 4 × p5 differ by one clip: across dither seeds 1–4, they give 51 and 50/70 every
time. Decoding each whole clip at once gives 55/70 on dev-noisy: the model's ceiling in this
babble.

## Results

| corpus | old rule | new rule | delay | false positives on noise |
|---|---|---|---|---|
| dev | 130/140 (old scorer) | 130/140 | 200 ms | 0 |
| dev-noisy | 0 | 51/70 (72.9 %) | 200 ms | 0 |
| test (checked once) | 126/139 (old scorer) | 125/139 (89.9 %) | 180 ms | 0 |
| test-noisy (checked once) | 0 | 56/70 (80.0 %) | 240 ms | 0 |

Note: the 125/139 on test was seen once by mistake during tuning (the second corpus was not
pointed at dev-noisy); nothing was tuned on it.

`test` misses the 90 % criterion by a fraction of a clip (125.1 needed): its weak note is "mi"
(11/20, 6 never answered, 3 taken for "ré"), already 12/20 with the old rule. The class
recordings do not meet the criteria: in that babble, the remaining errors are mostly words never
answered (17 of 19 on dev-noisy), and the model's own ceiling is about 79 %.
