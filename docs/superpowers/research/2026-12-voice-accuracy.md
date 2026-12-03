# Voice accuracy: model or decision rule? (2026-12-03)

## Question

On `recordings/corpus` (since moved to `recordings/dev`), voice answers score 130/140 (92.9 %), and 7 of the 10 errors are "sol"
decided as "si". Do these errors come from the Vosk model (`vosk-model-small-fr-0.22`, closed
grammar) or from the `GrowingWindow` decision rule (decode a growing window from 300 ms before
the onset every 40 ms, answer when two decodes in a row agree)?

## Method

The ignored test `vosk_engine::tests::trace_corpus_decodes` replays the corpus exactly as
`voice::score` does (same 500 ms calibration on `noise.wav`, same clip order, same 1 s silent tail
after each clip, no reset between clips). Game code is unchanged. For each clip it prints:

- every decode `GrowingWindow` makes: window length (300 ms pre-roll + speech since the onset),
  the note, and every word with its confidence (`Recognizer::set_words`);
- the rule's decision;
- the note from decoding the whole clip at once, on a second recognizer.

At the end it runs `voice::score` and asserts both confusion matrices are equal, so the trace
shows the decodes behind the measured score.

```sh
cargo test --release vosk_engine::tests::trace_corpus_decodes -- --ignored --nocapture
READYBOY_DITHER_SEED=9 cargo test --release vosk_engine::tests::trace_corpus_decodes -- --ignored --nocapture
```

### A side finding: decoding is not deterministic within a process

My first version of the trace did not match `voice::score`: it got 8 sol→si instead of 7, and
`voice::score` run afterwards in the same process changed too. The cause is Kaldi's dither.
`FrameExtractionOptions::dither` defaults to 1.0; neither the model's `conf/mfcc.conf` nor Vosk
changes it. `Dither()` (`kaldi/src/feat/feature-window.cc`) adds Gaussian noise of ±1 LSB to every
frame, and each frame seeds that noise from libc's global `rand()`. So every decode depends on all
the `rand()` draws made before it in the process: other recognizers, model loading, earlier
decodes. A fresh process starts at seed 1, which is why `corpus_meets_the_criteria` always gives
130/140. Both corpus tests now call `srand(1)` after loading the model, so they give the same score
alone or in one process (with `--test-threads=1`: parallel tests share `rand()`).

The trace therefore calls `srand(seed)` before the rule's replay and before `voice::score`, loads
both models before that, and decodes the whole clips in a second pass so that they do not move
the `rand()` stream the rule sees.

## Results

Seed 1 (what `corpus_meets_the_criteria` measures):

| | correct |
|---|---|
| `GrowingWindow` | 130/140 |
| whole clip | 137/140 |

The 10 rule errors:

| clip | rule | whole clip | decodes that named a note (window ms: note) | cause |
|---|---|---|---|---|
| sol_10 | si | sol 1.00 | 380: si 0.50, 460: si 0.67, 500: si 0.73 | rule |
| sol_11 | si | sol 1.00 | 420: si 0.65, 460: si 0.81 | rule |
| sol_12 | si | sol 1.00 | 460: si 0.62, 500: si 0.77 | rule |
| sol_13 | si | sol 1.00 | 420: si 0.62, 460: si 0.71 | rule |
| sol_14 | si | sol 1.00 | 460: si 0.71, 500: si 0.80 | rule |
| sol_15 | si | sol 1.00 | 460: si 0.53, 500: si 0.66 | rule |
| sol_18 | si | sol 1.00 | 460: si 0.66, 500: si 0.68 | rule |
| fa_16 | si | fa 0.83 | 460: si 0.61, 500: si 0.70 | rule |
| fa_20 | do | do 1.00, fa 1.00 | 500: si 0.40, 620: do 0.86, 660: do 1.00 | model |
| re_20 | none | [unk] 0.84 | none | model |

The whole-clip decode misses fa_20, re_20 and re_03 (`[unk]` 0.40; the rule gets re_03 right).

Across 10 seeds (1 to 10) the rule gives 130/140 five times and 129/140 five times. The only clip
that changes is sol_09: at window 500 ms it decodes "si" (0.75), and the next decode either says
"sol" (seed 1) or "si" again (seeds 2, 3, 5, 9, 10). The other 10 errors are the same for every
seed. The whole-clip score stays at 137/140.

What the trace shows about sol and si:

- All 7 sol→si errors are decided on windows of 460–500 ms, that is after only 160–200 ms of
  speech. On those 7 clips, the whole-clip decode says "sol" with confidence 1.00.
- 10 of the 20 sol clips go through a "si" decode. The 3 that end up right (sol_08, sol_09,
  sol_20 at seed 1) are saved because the next decode came out "sol" and broke the run.
- No si clip ever goes through a "sol" decode. The confusion only goes one way: given the start of
  "sol" (/s/ and the start of the vowel), the closed grammar picks the short word "si". fa_13,
  fa_16 and fa_20 also go through "si" on short windows.
- Confidence does not separate right and wrong decisions: the wrong decisions have confidences of
  0.53–0.86 (the lower of the two agreeing decodes), and 78 of the 130 right decisions are at or
  below 0.86. The lowest right decision is at 0.27.

## Conclusion

The sol→si errors come from the decision rule, not from the model. Given the whole word, the
model names all 7 clips "sol" with confidence 1.00. The rule answers too early: two decodes 40 ms
apart, on windows holding 160–200 ms of speech, both see only the start of "sol" and both say
"si", so they agree. fa_16 fails the same way. Only 2 of the 10 errors (fa_20, re_20) are model
errors: on those clips the whole-clip decode is wrong too.

The model is not blameless: it answers "si" for a truncated "sol" with confidence 0.53–0.81
instead of `[unk]`. But that is the input the rule chose to give it. A rule with no time limit
would reach the model's ceiling, 137/140 (97.9 %) on this corpus. The cost is latency: the
criterion is a median of at most 200 ms from onset to decision, and the current median is exactly
200 ms.

Untested levers, for a later change (each changes game behaviour, so it needs the user's go-ahead):
do not let "si" win before a minimum of speech, require more than two agreeing decodes for "si",
or wait for the decoded word to end (word end time from `set_words` before the window end).
Separately, setting `--dither=0` would make the score reproducible between runs, at the cost of a
model configuration change that has to be checked against the corpus.
