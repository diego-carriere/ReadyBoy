# Modernising ReadyBoy's interface and experience — Design

Date: 2026-11-30. Status: to be validated.
Mockups: [game screen](2026-11-30-modernisation-mockups/game.png), [start and end of game](2026-11-30-modernisation-mockups/start-and-end.png) (screenshots of the implemented game, which replaced the original hand-made mockups; this one predates the metronome and the Type row), [start screen](2026-11-30-modernisation-mockups/start.png), [page game](2026-11-30-modernisation-mockups/page.png) and [end of a page game](2026-11-30-modernisation-mockups/page-end.png) (2026-12-03, page mode: `2026-12-03-page-mode-design.md`).

## Intent

ReadyBoy is a free, published tool for practising note reading. It serves its author first, and anyone who wants to get better at reading notes. It is neither a teaching tool (no teacher or student view) nor a commercial product.

The current port faithfully reproduces SolfaRead v1.2 (Android). This overhaul turns it into **an improved version, with a single mode, as modern as possible**. There is no longer a "faithful" mode, nor any compatibility with the existing version: the APK constants, the original plan and the current preferences file no longer constrain anything.

## Goals

- A new look ("hybrid"): dark interface, staff drawn by code on a "paper" strip, readable typography, visual feedback on right answers.
- The keyboard in addition to the mouse.
- An adjustable game: clef, possible notes (range), average interval between two notes, duration, speed. Levels 1 to 5 become presets.
- The complete history of games in an SQLite database, to prepare the future statistics and the future game that insists on weak points.
- The fixes from the `docs/` reviews that are still relevant.

## Non-goals (for this time)

- Statistics screens, charts and the game that adapts to weak points. These are future features: only the storage is prepared.
- The metronome mode (an imposed tempo replacing the scrolling): a future feature, only the scrolling is isolated so that it can be replaced. A plain metronome click, which changes no rule, was added since: `2026-12-03-metronome-and-volumes-design.md`.
- Voice recognition (`tickets.md`), goals or challenges, full keyboard navigation in the menus (Tab, arrows), and distribution as a package.

## Anti-goals (what would make the overhaul fail even if it works)

- Showing C D E…: note names are **always** Do Re Mi Fa Sol La Si.
- A colour-blind mode: the current feedback on an error is fine.
- A tutorial or a start screen for beginners: **nothing**.
- A "classic" or "faithful" mode, or a migration of the old `prefs` file.
- The C3 and C4 clefs: they are removed.
- Decorative animations or transitions between screens.
- Adding a dependency without the author's agreement.

## Constraints

- Rust, edition 2024, macroquad 0.4.16 (with `audio`).
- **Dependencies:** the rule "macroquad only" is replaced by "every new dependency is presented to the author, with its cost, and the author decides". The only dependency accepted in addition: `rusqlite` with the `bundled` feature.
- All assets stay embedded in the binary with `include_bytes!`. The binary stays self-contained (SQLite is compiled in). Building the project now requires a C compiler.
- Never crash: a missing, corrupt or unwritable database leaves the game playable, without saving.
- Linux, X11 (XWayland under Wayland). English interface.
- No commit without the author's explicit request.

## Approaches considered

| Question | Options studied | Choice | Why |
|---|---|---|---|
| What does the "faithful mode" keep? | two separate modes; faithful = rules only; faithful = look only | **none**: a single modern mode, with no backward compatibility | author's decision |
| How to build | **in-place overhaul, in steps**; complete rewrite then switch; overhaul with egui | in-place overhaul | the game stays playable at every step, the already tested rules are kept (one answer per frame, scrolling, order of operations within a frame), no interface dependency. egui would have been one more dependency, hard to bend to the mockup, for five widgets. |
| Storage | append-only text file; **bundled SQLite**; system SQLite | bundled SQLite, settings included | the author finds the text file not durable enough. SQLite solves by itself the problems raised by the reviews (damaged byte, non-atomic write, `sync`, two instances open) and makes the future statistics simple to write. The bundled version keeps the binary self-contained. |
| Look | dark; paper; **hybrid** | hybrid | author's choice on mockups |
| Start screen | **settings up front**; presets up front (clef × level grid) | settings up front | the new settings are the heart of the overhaul, and Enter already replays the last game |

## What was decided

### Notation and texts

- Do Re Mi Fa Sol La Si everywhere. The `notesMode` setting, the `LETTERS` table and the "C D E in English" rule disappear.
- The name of a missed note is written as text, with the interface font, and no longer taken from an image.
- `i18n.rs` holds the English texts only. Clefs are written "G clef", "F clef", "G and F clefs" (not "key"). All the new texts, listed below, must be added.

### Look ("hybrid" mockup)

> Superseded on 2026-12-17 by `2026-12-17-rounded-ui-design.md`: the palette, the rounded shapes, the note colours and the header (now on the dark background, not on the paper) below are the old look. The fonts and the staff geometry still hold.

The values below come from the mockups. They are **starting values**: the builder may adjust them for contrast (aim for at least WCAG AA for text).

| Role | Value |
|---|---|
| interface background | `#15171c` |
| buttons / pressed buttons | `#262a33` / `#343946` |
| text / secondary text | `#eef0f4` / `#9aa1b0` |
| accent (selection, GO) | amber `#ffbe46` |
| "paper" strip / ink / staff lines | `#fbf8f1` / `#141414` / `#2a2a2a` |
| bar where the note waits | `#b9b2a3` |
| highlight of the current note | amber at 20% opacity |
| wrong note and its name | `#d33a3a` |
| halo of a right answer | green `rgba(46,157,91,0.35)` |

- **Fonts**, both under the OFL 1.1 licence, embedded, with their licence in `assets/`:
  - Atkinson Hyperlegible (regular and bold) for the interface. It is not installed here: download it from its official source (Braille Institute or Google Fonts);
  - Noto Music for the clefs (𝄞 U+1D11E, 𝄢 U+1D122). It is present here: `/usr/share/fonts/truetype/noto/NotoMusic-Regular.ttf`.
  - The DejaVu fonts and their licence disappear.
- **The staff is drawn by code:** lines, note heads (tilted ellipse, `draw_ellipse` accepts a rotation), stems, ledger lines, clefs as Noto Music glyphs. `texture.png` and `background.png` disappear from the binary and from `assets/`.
- **Vertical geometry:** the logic keeps working in staff units (a staff is 100 units high, `SPACING` 45, `START_X` 85). The current geometry is kept:
  - lines at 35, 42, 49, 56 and 63 units;
  - `up = 9.5 + 3.5·k`;
  - ledger lines every 7.

  Only the means of drawing changes.
- **Engraving:** a note's stem points down from the middle line (k ≥ 10), and no longer only above k = 17. The label of a wrong note follows this change (below the head when the stem goes up, above when it goes down).
- **Visual feedback:**
  - right answer: green halo around the answered note, which fades in about 250 ms;
  - wrong answer: red note with its name and the duck, as today;
  - a note button lights up while it is held down, with the mouse as well as the keyboard.
- **Score and time:** no time bar. One line on the paper, above the staff, in black: the score with the label "Score" on the left, the remaining time as `m:ss` (label "Time") on the right, which turns red in the last 10 seconds. The page game has the same line ("Notes" answered/total on the left, "Time" counting up on the right).
- **Sizes:** everything follows the window's height, and the layout changes with its width before anything shrinks (`2026-12-14-responsive-layout-design.md`, which supersedes the single scaled layout described here). The text size changes in steps (audit fix 3: round in steps of 8 px and pass the remainder as `font_scale`), with a readable minimum. The note buttons take the full width, so the "Big buttons" setting disappears. The virtual DPI of 65 mm and the millimetre layout algorithm (`layout()`) also disappear.
- **Narrow window:** it stays playable. The visible width never goes below `LOOKAHEAD` units (the start bar and three notes ahead; it was `START_X + 2·SPACING` before 2026-12-14); if needed, the staff shrinks (code review, point 1).
- No transition between screens.

### Screens

See `start.png`, `start-and-end.png`, `game.png`, `page.png` and `page-end.png`.

**Start screen** (replaces the current start screen and the "Score" screen):

- Header: "ReadyBoy" on the left, links "History" and "Sound" on the right.
- **Type:** two segmented buttons, "Stream" (default: the notes scroll for a set time) and "Page" (a fixed page of notes, see `2026-12-03-page-mode-design.md`).
- **Clef:** three segmented buttons, with glyph and name: G, F, G + F.
- **Presets:** five big buttons "Level 1" to "Level 5", each with its number of notes. Clicking one fills in the possible notes. The other settings do not change.
- **Notes:** a paper strip with the clef's staff. All the possible notes are drawn on it as a rising scale, on a light amber background. The lowest and the highest are in amber and are dragged with the mouse (one note at a time, natural notes only). You cannot go below 2 notes.
  - As soon as the notes no longer match a preset, no preset is selected. Conversely, notes that exactly match a preset select it.
  - In G + F, the strip shows both staves, with the same two handles.
- **Game settings:** a collapsible section under the presets, closed at each launch: type, clef, notes and the three sliders below. The presets, the metronome, the best score and GO stay outside it.
- **Sliders:**
  - "Interval between notes", from "stepwise" to "big leaps", with the interval shown (second … octave);
  - "Duration", shown as `m:ss` or in minutes;
  - "Speed", from "very slow" to "very fast";
- "Metronome", from "off" to "200 BPM" (off, then 40 to 200 BPM by 10), on the row of the best score and GO, outside the section: a click heard during the game, with no effect on the rules or the best scores.
- In page mode only "Interval between notes" is shown in the section: duration and speed have no role there (their values are kept for stream); the metronome stays.
- At the bottom: "Best for these settings N" (for a page: "N · m:ss.t", right answers and time), or a dash if there is none, and a big "GO!" button marked "Enter".
- The last settings are remembered: saved in the database on clicking GO, read back at startup. Esc quits the app.

**Game:** paper strip with the score and time line above the staff, row of 7 buttons. With a MIDI keyboard connected the row is not shown, and the staff takes its place. Each button carries its keyboard key in a corner. Esc abandons the game, which is saved as abandoned, and goes back to the start screen.

**Page game** (`page.png`): the page fills the middle of the screen: 6 lines of 5 measures of 4 notes (4 lines of two staves in G + F), a clef at the start of each line. Above the page, on the paper: "Notes" answered/total and "Time" counting up as `m:ss`. No Quit button (Esc abandons the game). Right: the seven note buttons stacked, Do at the top (not shown with a MIDI keyboard connected). The cursor note has the amber highlight; an answered note turns green (right) or red with its name (wrong), and the cursor moves on. No metronome click. Starting a page game asks for a window big enough for 10 px between staff lines (the window manager may give less; the page then only gets smaller); the window keeps that size afterwards.

**End of game:** a panel over the dimmed game screen.

- It shows "Game over", the score in large, then "New best! previous: N" or "Best: N", and finally "X right · Y wrong". After a page game (`page-end.png`): "right/total" in large, the record as "N · m:ss.t", then "m:ss.t · Y wrong".
- Two buttons: "Play again" (Enter), with the same settings, and "Home" (Esc).
- The game is saved **at the moment it ends**, before the panel appears: closing the window no longer loses anything (code review, point 3).
- A click outside the panel is ignored, so that a late click on a note does not close it.

**History:** the list of games, from the most recent to the oldest, scrolling with the wheel. Esc goes back to the start screen. Each row gives:

- the local date and time;
- the clef;
- the preset if the notes exactly match one of them, otherwise "custom";
- the duration;
- the score, or a dash;
- "★ best" or "abandoned". "★ best" marks the game that holds the **current** best score for its settings; in a tie, the oldest.
- Page games read "Page · <clef> · <level>", the time spent instead of the duration, and "right/total" as score; their record goes to the most right answers, then the shortest time.

```
Nov 30 21:42   G clef · Level 4          2 min   48   ★ best
Nov 30 21:30   F clef · Level 1          2 min   –    abandoned
Nov 29 18:05   G and F clefs · custom    1 min   17
Dec 03 16:30   Page · G clef · Level 1   0:34.7  19/120  ★ best
```

**Sound:** a small dialog window with three checkboxes, "Mute", "Mute the duck" and "Voice answers" (on by default; it reads "Voice answers (unavailable)" when the speech engine cannot start, for example with no model or no microphone), then two sliders, "Note volume" and "Metronome volume", from 0 % to 100 % by 10 % (50 % by default), greyed and locked while "Mute" is ticked. OK saves; Esc or a click outside the window cancels.

### Keyboard and mouse

- **Notes:** the keys S D F G H J K give Do Re Mi Fa Sol La Si. miniquad reads the character produced by the key (X11 keysym, without Shift). These seven letters are in the same place on AZERTY, QWERTY and QWERTZ, whereas the digits do not work on AZERTY. The letter is shown on each button.
- **Enter:** starts the game from the start screen, replays from the end of game.
- **Esc:** abandons a game, goes back to the start screen from the end of game or the history, cancels a dialog window, and quits from the start screen.
- The rule "a single answer per frame, the last one wins" applies to keys as well as clicks: both call `Game::press`.
- **Note buttons:** they react to the **press**, mouse down or key down, to reduce the delay. **Menus:** they react to the release, only if the press started on the same widget (audit, point 8).
- The sound does not change: one sound at a time, the note played on a right answer, the duck on a wrong one. Both play at the "Note volume" (50 % by default, the original 0.5; see `2026-12-03-metronome-and-volumes-design.md`).

### Game rules

- **Clefs:** 0 G, 1 F, 2 G + F. The note numbering does not change: 0 = A1 … 16 = middle C … 32 = E6, with the matching `nNN.ogg` sample. `placement()` loses its C-clef branches.
- **Notes available per clef** (bounds of the note choice): G 12 to 32, F 0 to 20, G + F 0 to 32. Only natural notes exist.
- **Presets** (lowest note – highest note, both included, taken from the original `BASES` and `RANGES` tables):

  | Clef | Lvl 1 | Lvl 2 | Lvl 3 | Lvl 4 | Lvl 5 |
  |---|---|---|---|---|---|
  | G | 16–22 | 23–29 | 26–32 | 12–18 | 12–32 |
  | F | 10–16 | 3–9 | 14–20 | 0–6 | 0–20 |
  | G + F | 12–19 | 8–23 | 4–27 | 0–32 | 0–32 |

  In G + F, levels 4 and 5 are identical in the original. They are kept as they are.
- **Draw:**
  - the first note is drawn uniformly among the possible notes;
  - each following note differs from it by `d ≥ 0` degrees, upwards or downwards, staying within the possible notes. `d` is random, with an average close to the chosen interval when the range allows it;
  - the chosen interval goes from 1 (second) to 7 (octave), and is 2 (third) by default, which is close to the original uniform draw;
  - `d` is drawn uniformly in `0..=2·interval` (average: the chosen interval): the same note can therefore come up twice in a row (decision of 2026-12-01, as in the original).
- **G + F:** the forced alternation between the two staves is removed. Each note goes on the staff that matches it: G from middle C (n ≥ 16), F below.
- **Duration:** from 30 s to 5 min, in steps of 30 s, 2 min by default. The penalty stays at 3 s per wrong answer, and the score counts the right answers.
- **Speed:** the current scrolling is kept (`Metronom`: the notes speed up, then the current note waits at the bar). The slider only sets the maximum speed: "normal" = 240, the original value. The other steps are up to the builder (for example ×0.6, ×0.8, ×1.25, ×1.5).
- **Isolate the scrolling** behind its own type, with the speed as a parameter, so that a future metronome mode can replace it.
- **Timer:** it moves to a monotonic clock (`std::time::Instant`, audit, point 2).
- **Resizing the window no longer restarts the game**: the visible width of the scrolling is updated (audit, point 5).
- **Missed note:** the branch is kept and `current` is bounded to -1 (audit, point 7).
- **Best scores:** the best score among the **finished** games of the same type whose clef, notes, interval, duration and speed are **identical** (for a page game, duration and speed are ignored, and a tie on score goes to the shorter time).
- **Page games:** rules in `2026-12-03-page-mode-design.md`.

### Storage (SQLite)

- **File:** `$XDG_DATA_HOME/readyboy/readyboy.db`, otherwise `$HOME/.local/share/readyboy/readyboy.db`. `XDG_DATA_HOME` is ignored if it is not absolute; if `HOME` is empty or missing, nothing is saved (security review, R3). The folder is created if needed.
- **Library:** `rusqlite`, `bundled` feature.
- **Schema v1.** The version is stored in `PRAGMA user_version`. Migrations are in the code and apply on opening.
  ```sql
  CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
  CREATE TABLE games (
    id INTEGER PRIMARY KEY,
    started_at INTEGER NOT NULL,     -- Unix seconds
    clef INTEGER NOT NULL,           -- 0 G, 1 F, 2 G+F
    low INTEGER NOT NULL, high INTEGER NOT NULL,   -- notes 0..32, included
    interval INTEGER NOT NULL,       -- chosen average interval, 1..7
    duration_ms INTEGER NOT NULL,
    max_speed INTEGER NOT NULL,      -- real value (240 = normal), not a step number
    score INTEGER NOT NULL,
    finished INTEGER NOT NULL        -- 1 finished, 0 abandoned
  );
  CREATE TABLE answers (
    game_id INTEGER NOT NULL REFERENCES games(id),
    seq INTEGER NOT NULL,            -- order within the game
    note INTEGER NOT NULL,
    key INTEGER,                     -- button 0..6, NULL = missed note
    correct INTEGER NOT NULL,
    response_ms INTEGER,             -- since the note became current
    PRIMARY KEY (game_id, seq)
  );
  ```
- **Schema v2** (page mode): `games` gains `kind INTEGER NOT NULL DEFAULT 0` (0 stream, 1 page; older games are stream games) and `elapsed_ms INTEGER` (time a page game took, NULL for stream), and `games_by_settings` is rebuilt with `kind`. The migration runs in the opening transaction; if it fails, the game runs without saving.
- **Settings in the database** (`settings`): the last type (`kind`), the last clef, the notes (lowest and highest), the interval, the duration, the speed, `metronome` (BPM, 0 = off), `mute`, `mute_duck`, `voice`, `note_volume` and `metronome_volume` (percent). A missing or unreadable value takes its default: stream, G, Level 1, third, 2 min, normal, metronome off, sound on, voice answers on, volumes 50 %.
- **Writing:** each game is written in one transaction when it ends or is abandoned. A crash during a game only loses that game. A game abandoned with no answer at all is not saved. The current note with no answer when the time runs out is not saved.
- **Abandoned games:** kept with `finished = 0`. They are excluded from the best scores, but their answers will serve the future statistics.
- **History dates:** compute them in local time with SQLite, for example `strftime('%m %d %H:%M', started_at, 'unixepoch', 'localtime')`, then show the month name from a table. This avoids a date-handling dependency.
- **Failures:**
  - database that cannot be opened or created, file that is not a database, or database of a newer version than the game: the game runs without saving. Best scores show a dash, and the history says it is unavailable. The user's file is never deleted;
  - write failure at the end of a game: message, and the game goes on;
  - messages go to stderr without panicking, even if stderr is closed (`let _ = writeln!(…)`, security review, R4).
- **Two instances open:** set a `busy_timeout` (of the order of one second).
- **The old file `~/.config/solfaread/prefs`** is ignored: neither read nor deleted. `prefs.rs` disappears.

### Assets

- **Kept:** `n00.ogg` to `n32.ogg`, `coin.wav` and `icon16/32/64.rgba`. They come from the APK: their licence is still not confirmed by the original author, and the warning in CLAUDE.md and the README still applies to them. (Update, 2026-12-15: the icons were later replaced by ReadyBoy's own, see `2026-12-15-app-icon-design.md`; only the sounds still come from the APK.)
- **Added:** Atkinson Hyperlegible (regular and bold), Noto Music, and their OFL licences.
- **Removed:** `texture.png`, `background.png`, the DejaVu fonts and `DejaVu-LICENSE`.
- **`tools/extract_assets.sh`:** it now only extracts the sounds and the icons (the sounds only, since 2026-12-15). The security review fix is applied to it (refuse any symbolic link in the APK) along with `realpath --`.

### Documentation to update

- **`CLAUDE.md`:**
  - remove the section "Fidelity to the original" and the rule "one dependency", and write the new dependency rule;
  - describe the new architecture (modules, SQLite database, 3 clefs, fonts);
  - update "Frame order", "Units" (no more atlas or virtual DPI) and "Commands" (C compiler required).
- **`README.md`:** features, keyboard keys, data location, build prerequisites.
- **Original plan** `docs/superpowers/plans/2026-11-30-solfaread-linux.md`: add at the top that it describes the original SolfaRead v1.2 and is no longer the specification.
- **`tickets.md`:** tick "Modernise the interface" once the overhaul is finished.

## New texts

History, Sound, Clef, Presets, Level N, N notes, Notes, Interval between notes, stepwise, big leaps, second … octave, Duration, Speed, very slow … very fast, Best for these settings, GO!, Enter, Esc, Score, Game over, New best!, previous: N, Best: N, X right · Y wrong, Play again, Home, custom, abandoned, History unavailable, Mute, Mute the duck, Voice answers, Voice answers (unavailable), OK, and the abbreviated month names.

## Left to the builder

- The exact split into modules. Proposal:
  - `game.rs`: rules, settings of a game, presets;
  - `db.rs`: database;
  - `ui.rs`: theme, fonts, text, widgets, mouse and keyboard;
  - `staff.rs`: drawing of the staff and of the note choice;
  - `main.rs`: window and screens.
- The order of the steps, provided the game stays playable after each one.
- The exact sizes, margins and proportions of each screen, in the spirit of the mockups, and the adjustment of colours for contrast.
- The law of the interval draw (constraints above), and the exact steps of the speed and interval sliders.
- The exact behaviour of the handles' dragging (snapping, priority when the two touch).
- The `rusqlite` version and the layout of the history.

## Expected tests

All tests stay headless.

- **Logic:**
  - the current `game.rs` tests are adapted to the 3 clefs;
  - the draw stays within the possible notes, immediate repeats possible, with an average interval close to the setting (statistical tolerance);
  - G + F without forced alternation;
  - the preset values;
  - the maximum speed passed to the scrolling;
  - resizing during a game keeps the score;
  - equality of settings for best scores.
- **Database, in memory** (`Connection::open_in_memory`):
  - migration from an empty database;
  - round trip of a game and its answers;
  - abandoned game excluded from best scores;
  - unreadable setting replaced by its default value;
  - a file that is not a database does not crash.
- **Interface:** text size steps, and minimum visible width held for extreme windows.
- **Final checks:** `cargo clippy --all-targets` without warnings, then a complete game by hand, and `ALSA_CONFIG_PATH=/dev/null target/release/solfaread`.

## Prepared for later

- **Chronological statistics and the game that insists on weak points:** the `answers` table (note, right or wrong, response time) joined to `games.started_at` is enough. Adding tables or columns will go through a migration (`user_version` 2).
- **Metronome:** the scrolling is isolated, and new settings will be added by migration. The `answers.key` column already accepts `NULL` for missed notes, which an imposed tempo will produce. The plain metronome click (setting `metronome`) is separate and stays when this mode comes.

## Risks to check early

- Rendering by macroquad (fontdue) of the glyphs outside the basic plane (U+1D11E, U+1D122) of Noto Music. To be tested from the first drawing step. If it fails, another way of drawing the clefs must be found.
- Compiling the bundled SQLite (build time, C compiler).
- The weight of the binary: it is 4.7 MB today, and about 1 MB more is expected with SQLite and the fonts.
