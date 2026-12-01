# Code review: game logic and screens

Date: 2026-11-30. Reviewed commit: `16fcba8`. Related reports: [audit](2026-11-30-audit.md), [security review](2026-11-30-security-review.md).

## Context

Review of `src/game.rs` and `src/main.rs` (command `/code-review high`), limited to likely bugs, each with a concrete scenario. It respects the rules of CLAUDE.md: constants copied from the APK untouchable, a single click handled per frame, end box that ignores outside clicks.
Each point was then rechecked in the code and in the plan (`docs/superpowers/plans/2026-11-30-solfaread-linux.md`). The verdict of this second reading is at the top of each point.

## CLAUDE.md rules: respected

- **APK constants:** `BASES`, `RANGES`, durations, speed, `START_X`, atlas rectangles and colours match the plan word for word.
- **One click per frame:** `press` overwrites the previous click and `apply_key` consumes it with `take()`.
- **End box:** it is called with `outside_cancels = false`, and the test `end_dialog_ignores_clicks_outside` checks it.

The order of calls within a frame, the placement of notes, ledger lines, the layout and the saving of scores also follow the plan.

## Points raised

### 1. Narrow window: no note for 2 minutes (`src/game.rs:119`)

**Severity given by the review:** important. **Verdict:** confirmed.

- **Problem:** `Metronom::new` computes `len = end - start`, with `end = w / ratio`. When the visible width is at most `START_X` (85 units), `len` is zero or negative. The speed becomes negative (or infinite) and `offset` increases: the notes go off to the right and stay off screen.
- **Scenario:** a 220×720 window (narrow column of a tiling window manager). `layout` gives a `ratio` of about 2.77, so `view_w` ≈ 79 < 85 and `len` ≈ -6. `visible()` produces no note, `current` stays at -1, every click is ignored, and the game ends on "Your score: 0". Between 85 and about 130 units, the game stays playable, but with a single visible note.
- **Fix:** limit `ratio` to `w / (START_X + SPACING)` to keep `view_w ≥ 130` units; the staff is then drawn a bit smaller in very narrow windows.
- **Warning:** the fallback fix proposed by the review, "guard `len <= 0` in `Metronom`", is not enough. `update` brings `pos` back to `START_X` then forces `dt = 0`: the notes would stay frozen off screen.
- **Faithfulness:** the original Android app was probably locked to landscape; this case did not exist there.

### 2. The start menu disappears under the settings dialog (`src/main.rs:394`)

**Severity given by the review:** minor. **Verdict:** not a bug.

- **Finding of the review:** when the dialog is open, `start_screen` draws it then does `return None` before drawing the lists and buttons. Only the title stays visible under the dimmed background.
- **Why it is not a bug:** the plan requires it in black and white (task 5, step 3): "The start screen widgets are not drawn while it is open". Faithfulness to the original Android app, which left the activity visible under the dialog, can be discussed, but the plan has already decided.

### 3. Closing the window on the end box loses a new best score (`src/main.rs:531`)

**Severity given by the review:** minor. **Verdict:** confirmed. This point was missing from the audit.

- **Problem:** the score is only written to the preferences when the box returns a result (OK or Esc). Closing the window with the window manager leaves the loop without saving anything.
- **Scenario:** game over with 42 points, previous best 30. The "This is your best score" box is shown; the window is closed with the cross or Alt+F4. At the next launch, the table still shows 30.
- **Fix:** save the best score as soon as `tick()` returns true (end of game), and remove the saving from the box closing. OK and Esc both already save, so the result is the same in all cases, closing included. The box title does not change: it compares with `g.best`, read at the start of the game.

### 4. Gap of 2 dp between the cells of the score table (`src/main.rs:471`)

**Severity given by the review:** minor. **Verdict:** uncertain, purely visual.

- **Finding of the review:** each cell is shrunk by `margin = 1 dp` on each side, so two neighbouring cells are 2 dp apart, whereas the plan says "1 dp of space between cells". Difference: about 1.8 px at 1280×720.
- **Why it is uncertain:** if the original put `layout_margin="1dp"` on each cell, which is the usual practice on Android, the gap there was also 2 dp (neighbouring margins add up) and the code is faithful. The APK's XML layout would have to be read to decide.
- **Fix if the difference is confirmed:** `margin = 0.5 * dp`.

## Not checked

Neither the review nor the second reading ran the application or `cargo test`: everything comes from reading the code, the plan and the macroquad sources.
