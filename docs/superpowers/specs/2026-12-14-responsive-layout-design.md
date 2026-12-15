# A responsive layout for ReadyBoy — Design

Date: 2026-12-14. Status: implemented.
Screenshots: [`2026-12-14-responsive-screens/`](2026-12-14-responsive-screens/), named `<screen>-<width>x<height>.png`.

## Intent

Until now every screen was drawn once, for 1280x720, and scaled by one factor, `min(w / 1280, h / 720)`. A window of another shape (the half of a 1080p monitor, 960x1080) kept the 1280x720 arrangement at 75 %: small text, small buttons, and a lot of unused height. The user wants **the arrangement to change before the objects shrink**.

## Goals

- The scale follows the window's **height**. Objects are only made smaller when the width is so short that no rearrangement fits (the *width cap*).
- Each screen rearranges with the width it has: fewer presets and sliders per row, the type above the clef, the note buttons in a row under the page instead of a column beside it.
- Target windows: half screen (960x1080), laptop (1280x720, 1366x768), large screen (1920x1080 and above).
- At 16:9 nothing changes: the start screen is byte-identical to the previous version at 1280x720, 1366x768 and 1920x1080 (compared on screenshots, six start-screen states each).

## Non-goals and anti-goals

- No second, hand-made "tall" layout: the arrangement is a pure function of the width in units, so every in-between shape works.
- No cap on the size on large screens: everything keeps growing with the height (the user's choice).
- No new dependency, no new setting, no change to the game rules.
- No scrolling: a window is never too small for the start screen, the scale goes down until it fits.

## The rule

`ui::unit(w, h, min_w) = min(h / 720, w / min_w)`. `min_w` is the narrowest content, in units, that screen can arrange:

| Screen | `min_w` | Why |
|---|---|---|
| Game, page, recorder | `PLAY_MIN_W` = 528 | the end-of-game panel is 480 wide, plus margins |
| Stats | `STATS_MIN_W` = 980 | the longest history row |
| Start | `start_unit` | see below |

## Start screen

`start::flow(cw, presets, free_h)` is a pure function of the content width `cw` in units (the window's, less 2 × 24, up to 1232). It decides, in this order of preference:

| What | Rule |
|---|---|
| Presets per line | `⌊(cw + 10) / 155⌋`, 1 to 8 (a block is at least 145 wide). Any number of lines. |
| Type and clef | side by side from 652, otherwise one above the other |
| Slider columns of the section | `⌊(cw + 32) / 316⌋`, 1 to 4 (a column is at least 284 wide); the sliders fill them left to right, then down |
| Metronome, best score, GO | one row from 960; otherwise the metronome, then the best score and GO on the row under it |
| Notes band | what the height leaves, between 158 and 260 units |

`start_unit(w, h, presets)` starts at `min(h / 720, w / 680)` and lowers the scale by 2 % until the height `flow` needs (section open, three sliders: the largest) fits. A smaller scale leaves more units of width, which gives at least as many columns and a screen that is no taller, so the loop always ends. The height is always computed for the open section so that opening it, or switching to a page game, does not change the scale.

At 960x1080 with the nine default presets the scale is about 1.18 (it was 0.75), with 5 presets per line, two slider columns and GO on its own row.

## Game (stream)

`game_layout` groups the header, the staff and the note buttons, and centres the group in height. The staff is as tall as the height allows, but the stream always shows `LOOKAHEAD` = `START_X + 3.3 · SPACING` ≈ 233 units: the start bar and about three notes ahead, which is what a 16:9 window shows. In a window narrower than that the staff is smaller (never the view shorter); the rest is dark space above and below the group. The user chose this over a staff as big as the width allows with only two notes ahead, so that the difficulty does not depend on the window's shape.

## Page

`page_layout` tries two arrangements and keeps the one with the bigger page: the note buttons in a column on the right (as before; it wins at 16:9) or in a row under the sheet (it wins when the window is narrow and tall; the row has the stream game's height and the group is centred in height). `page_window_size` still asks for a window where the page reaches 10 px between staff lines, and uses whichever arrangement needs less. A half screen needs no larger window for a G page; a G+F page still does, and the window manager's clamp makes the page smaller.

## Approaches considered

| Question | Options | Choice | Why |
|---|---|---|---|
| How to change the arrangement | two layouts, wide and tall, chosen by the aspect ratio; **a fluid arrangement that counts columns from the width in units** | fluid | the user's choice; covers every shape, not only the two that were thought of |
| What follows the width | the scale (before); **only a cap** | cap | "change the arrangement before the size of the objects" |
| Large screens | cap the size in pixels; **everything grows** | grows | the user's choice |
| Look-ahead of the stream in a narrow window | the biggest staff (two notes ahead); **the 16:9 view (three notes ahead)** | 16:9 view | the user's choice |

## Screens

Every screen was captured from the running game, under Xvfb, at the four target sizes. The set kept here is 960x1080 (the shape that changes) and 1280x720 (the reference); 1366x768 and 1920x1080 were checked too and are not kept (their arrangement is the 1280x720 one at their scale).

| Screen | Names (`<name>-960x1080.png`, `<name>-1280x720.png`) |
|---|---|
| Start, section closed | `start-closed` |
| Start, section open: stream G / page / G+F | `start-open`, `start-open-page`, `start-open-gf` |
| Start, 16 presets (the tallest) | `start-16-presets` |
| Settings dialog, Stats | `settings`, `stats` |
| Stream game G / G+F, end of a game | `game-g`, `game-gf`, `game-end` |
| Page game G / G+F, end of a page game | `page-g`, `page-gf`, `page-end` |

Also: `start-open-600x1000.png` (type above the clef, two slider columns) and `start-open-800x600.png` (GO back on the metronome's row after the scale went down), and the previous version at 960x1080 for comparison, `before-start-open`, `before-game-g` and `before-page-g`.

At 1280x720, 1366x768 and 1920x1080 the six start-screen states (`start-closed`, `start-open`, `start-open-page`, `start-open-gf`, `start-16-presets`, `settings`) are byte-identical to the previous version's screenshots.

Two effects of following the height, not wanted for themselves: a page game asks for a slightly bigger window than before (1280x859 instead of 1280x846 for a G page from 1280x720, 1280x1212 instead of 1166 in G+F), because the margins and the header now grow with the window's height as well; and a G+F page on a 1080p monitor is still clamped by the window manager.

## Tests

All headless. `ui`: the scale follows the height and the cap. `start`: `flow` gives the mock-up layout at 1232 units (hence the 16:9 identity), rearranges when narrower, never needs more height for more width; `start_unit` is the height's scale at 16:9, rearranges before shrinking at 960x1080, and always fits the window, for windows from 1x1 to 3840x2160 and 0 to 16 presets. `main`: the game layout keeps the 16:9 geometry and centres a tall window; the page puts its buttons in a column at 16:9 and in a row at 960x1080; the layouts stay inside the window for extreme sizes.

## Left out

- The metronome could fill the empty cell of the slider grid when the section is open; it stays on the GO row so that it is visible with the section closed.
- The Stats history keeps its column fractions; below 980 units it shrinks.
