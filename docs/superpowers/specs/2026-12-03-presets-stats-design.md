# Named presets, Stats screen, Settings menu (design)

Date: 2026-12-03. Status: approved by the user.
Implementation plan: `docs/superpowers/plans/2026-12-03-presets-stats.md`. No code, no commits.

## Intent

The start screen offers five fixed levels per clef (`game::PRESETS`), and a level only sets the note range. The
user wants **their own exercises**: named presets that store a whole game set-up (type, clef, range, interval,
duration, speed), that they can create, rename, overwrite and delete, each with its own records. Two smaller
changes come with it: the "Sound" menu becomes "Settings", and "History" becomes a "Stats" screen with tabs, so
that charts can be added later as new tabs.

## Goals

- Named presets replace the five levels: click to load, "+" to create, double-click to rename, "set" to
  overwrite, "×" to delete. Each preset has its own records.
- Migration creates nine presets, easy / medium / hard for each clef, and starts the records afresh.
- Start screen: "Sound" → "Settings" (entry and dialog title), "History" → "Stats". The Type control moves below
  the presets row.
- Stats screen with an extensible tab mechanism; its only tab, "History", is today's list.

## Non-goals and anti-goals

- No charts and no chart data now (a later data-viz feature).
- No change to the game rules, `Game`, `Metronom`, `PageGame` or the page game's layout.
- No reordering of presets, no import/export, no clipboard paste, no cursor movement inside a name.
- No new dependency, no macroquad built-in UI, no other language.
- Anti-goal: losing games silently. After the one-off migration (decided by the user), only "set" deletes games,
  always after a dialog that says how many.
- Anti-goal: a shortcut firing while a name is being typed (Enter starting a game, Escape quitting).

## Decided with the user

- Presets are the user's own exercises (one player).
- Games are linked to presets by a **`games.preset_id` column** (NULL = custom), not by matching settings.
- "set" on a preset with games: confirmation dialog, then its games and their answers are **deleted**.
- "×" on a preset with games: confirmation dialog, then the preset is deleted and its games are **kept as
  custom** (`preset_id` set to NULL).
- Metronome BPM stays global, outside presets (as today, outside `Settings`).
- **The migration deletes every existing game and answer** and creates **nine presets**: easy, medium and hard
  for each of G, F and G+F. Preset blocks are drawn **smaller** than today's level buttons so they fit.

## Behaviour (items marked *call* are my proposals, open to correction)

### Selection and "modified"

- `Start.selected: Option<i64>` is the selected preset's id. Clicking a preset block loads its seven settings
  into the screen (type included) and selects it.
- The **active** preset is the selected one when the screen's settings are the same game as its settings
  (`Settings::same_game`: all seven fields equal, except that duration and speed are ignored when both are page
  games, the rule `Db::best` already uses). *call*
- Drawing: active preset = amber fill (today's selected level). Selected but not the same game = **modified**:
  normal button colour, 2u amber outline, hint line reads "modified". Other presets: normal button. *call*
- **Type** behaves like every other control: changing it after selecting a preset makes the preset "modified".
  *call*: read-only Type would force creating a preset just to try a page game; deselecting would hide which
  preset the user started from.
- A game is saved with `preset_id` = the active preset, else NULL (custom). So all games of a preset are played
  at its exact settings, and its records stay comparable.
- "Best for these settings": active preset → best among its games; otherwise best among custom games at the same
  settings (today's matching rule plus `preset_id IS NULL`).
- Changing clef can no longer "keep the level": the range resets to that clef's default range
  `DEFAULT_RANGE = [(16, 22), (10, 16), (12, 19)]` (the former level 1 of each clef). `PRESETS`, `preset()`
  and `with_preset()` are removed. *call*
- Remembered between launches: setting key `preset` (the id, 0 = none), saved on GO together with the settings,
  as today's settings are. At start-up, a stored id that no longer exists, or no stored id (first start after
  the migration), selects the first preset that is the same game as the loaded settings, else none. *call*

### Presets row

- Smaller blocks than today's 54u level buttons: `bw = (cw − 7 × 10u) / 8` (145u at 1280×720) by 46u, 8 per
  line, 10u gaps; the row ends with a "+" block (empty button with a "+" centred). *call*
- **At most 16 presets**: two lines of 8. The "+" block is hidden once 16 exist. The nine default presets plus
  "+" take two lines. *call*
- Block content: name (bold 16u) on the upper half, hint (12u, dim) below: "7 notes · Stream" / "7 notes · Page",
  or "modified". On the right, a 32u strip: "×" at the top, "set" at the bottom (dim text, bright on hover).
  The rest of the block is the click area (load, double-click rename). A name wider than its room is cut with
  "…" (only happens at small window sizes, where text hits `MIN_TEXT_PX`). *call*
- **Name**: at most **12 characters** (Unicode scalar values, not bytes), trimmed of surrounding spaces;
  duplicates compared case-insensitively (`to_lowercase`). *call*
- With no preset at all, the row holds only "+".

### Creating and renaming (inline text field)

- "+" click: the "+" block becomes a text field (BUTTON colour, 2u amber outline). Double-click on a block's
  click area (two releases on the same block within 400 ms; the first click has already loaded it): the
  block's name becomes the field, prefilled with the current name.
- Typing: characters from `get_char_pressed()`; control characters are dropped; characters past 12 are ignored.
  Backspace (`is_key_pressed`, so without auto-repeat) removes the last character. The cursor is always at the
  end: a 2u bar blinking 0.5 s on, 0.5 s off. *shortcut: no auto-repeat on Backspace, upgrade if long names are
  ever allowed.*
- macroquad never empties its character queue on its own: it holds every letter typed since start-up (the
  note keys of every game). The queue is **drained when the field opens**, so old letters never appear.
- **Enter**: empty name → cancel; duplicate → the field stays open, outline and hint in `WRONG`, hint "name
  taken"; else confirm. Create: inserts the preset with the screen's current settings at the end of the row and
  selects it. Rename: changes only the name.
- **Escape**: cancels (nothing created, old name kept). It does not quit the game.
- **Click outside the field**: confirms when the name is valid, else cancels. *call*
- While the field is open, every other widget gets `Mouse::NONE`, and Enter/Escape belong to the field. The "is
  a field or a dialog open" test is taken **at the start of the frame**, so the Enter that confirms a name never
  also starts a game in the same frame, and the Escape that cancels never quits. The note keys `S D F G H J K`
  are only read on game screens, and only for the current frame, so letters typed in a name never answer a note.
- Non-ASCII: any character miniquad's X11 backend delivers (e.g. "é" from an AZERTY key) is accepted; dead keys
  and input methods are not supported by miniquad. Glyphs missing from Atkinson Hyperlegible draw as nothing.
- Clipboard: not supported (12-character names). *call*

### Set and delete

- **set**: when the screen's settings are the same game as the preset, nothing happens. Otherwise, with no games
  linked, the preset is overwritten at once; with games, a dialog: title "Overwrite «name»?", text "N games and
  their answers will be deleted.", buttons "Cancel" and "Overwrite". Confirm: one transaction deletes the
  preset's answers and games and updates the preset. The preset becomes selected (and active).
- **×**: with no games linked, the preset is deleted at once. With games, a dialog: title "Delete «name»?",
  text "Its N games stay in Stats as custom.", buttons "Cancel" and "Delete". Confirm: one transaction sets their
  `preset_id` to NULL and deletes the preset. Deleting the selected preset clears the selection; the screen's
  settings stay (now custom). easy, medium and hard can be deleted like any other.
- Counts include abandoned games (they are games that will be lost or kept).
- The dialogs use `ui::dialog`, which gains an OK label and an optional Cancel button (`ok: &str,
  cancel: Option<&str>`); the Settings dialog passes `("OK", None)` and looks as today. Escape and a click
  outside cancel, as today.

### Start screen rows (1280×720 units; `e` = 54 when the presets need a second line, else 0)

| Row | y (top..bottom) |
|---|---|
| Header: "ReadyBoy", links "Stats", "Settings" | 24..72 |
| "PRESETS" label | 80 |
| Presets line 1 / line 2 | 100..146 / 154..200 |
| "TYPE" label (left third) and "CLEF" label (right two thirds) | 154+e |
| Type control (width (cw − 32u) / 3) and Clef control (the rest), side by side | 174+e .. 234+e |
| "NOTES — n notes" label | 242+e |
| Range band | 264+e .. 502 (238u or 184u, today 160u) |
| Sliders (unchanged) | 514..584 |
| Best and GO (unchanged) | 604..666 |

Type and Clef share one row, which pays for the second presets line: the band never gets smaller than today's.
Every y and size is in `unit()` units and `cw` is always 1232u (since `w ≥ 1280u`), so the layout scales
uniformly to any window; only text hits the 12 px floor below `u ≈ 0.6` (names then end with "…").

### Settings and Stats

- The header links read "Settings" and "Stats". The Settings dialog is the Sound dialog with the title
  "Settings"; its content is unchanged.
- `Screen::History { rows, scroll }` becomes `Screen::Stats(Stats)`, `Stats { tab: usize, history: History }`,
  `History { rows, scroll }`. `STATS_TABS: [StatsTab; 1] = [StatsTab::History]`, each tab with a name in `Tr` and
  one draw function (`history_tab`, today's list body). `stats_screen` draws the header (title "Stats", Home
  button, Escape), then the tab bar, then `match STATS_TABS[tab]`. Adding a tab later = a variant, a name, a
  state field in `Stats`, a draw function.
- **Tab bar: hidden while there is only one tab** (recommended). A bar with one tab is a control that does
  nothing; the bar (the existing `segmented` widget, under the header) shows on its own once a second tab is
  added. The tab opens on the first tab each time. *call*
- History rows: "Level N" becomes the preset's name, or "custom": "G clef · easy", "Page · G clef · my page".

## Data (schema version 3)

```sql
CREATE TABLE presets (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, kind INTEGER NOT NULL, clef INTEGER NOT NULL,
    low INTEGER NOT NULL, high INTEGER NOT NULL, interval INTEGER NOT NULL, duration_ms INTEGER NOT NULL,
    max_speed INTEGER NOT NULL);
INSERT INTO presets (name, kind, clef, low, high, interval, duration_ms, max_speed) VALUES
    ('easy G', 0, 0, 16, 22, 2, 120000, 240), ('medium G', 0, 0, 16, 28, 2, 120000, 240),
    ('hard G', 0, 0, 12, 32, 2, 120000, 240), ('easy F', 0, 1, 10, 16, 2, 120000, 240),
    ('medium F', 0, 1, 4, 16, 2, 120000, 240), ('hard F', 0, 1, 0, 20, 2, 120000, 240),
    ('easy G+F', 0, 2, 12, 19, 2, 120000, 240), ('medium G+F', 0, 2, 4, 28, 2, 120000, 240),
    ('hard G+F', 0, 2, 0, 32, 2, 120000, 240);
DELETE FROM answers;
DELETE FROM games;
ALTER TABLE games ADD COLUMN preset_id INTEGER REFERENCES presets(id);
DROP INDEX games_by_settings;
CREATE INDEX games_by_settings ON games (finished, preset_id, kind, clef, low, high, interval, duration_ms, max_speed, score);
PRAGMA user_version = 3;
```

- **The nine presets** (contents are my *call*; names and the 3 × 3 grid are the user's): all stream, interval 2
  (third), 2 min, normal speed (240); only the range grows. Note 16 = middle C; G staff lines 18..26, F staff
  lines 6..14.

  | | G | F | G+F |
  |---|---|---|---|
  | easy (former level 1) | 16–22 (C4–B4) | 10–16 (D3–C4) | 12–19 (F3–F4) |
  | medium (the staff, one ledger line each side) | 16–28 (C4–A5) | 4–16 (E2–C4) | 4–28 (E2–A5) |
  | hard (the whole clef) | 12–32 (F3–E6) | 0–20 (A1–G4) | 0–32 (A1–E6) |

  Names fit the 12-character limit ("medium G+F" is 10). "easy G" equals `Settings::default()`.
- **Old games are deleted** (the user's decision: records start afresh with the presets). On the user's real
  database this removes 18 games, once, on the first start of the new version. `preset_id` is then always
  either a preset or NULL for games played as custom from then on.
- `init`: 0 → V1, V2, V3; 1 → V2, V3; 2 → V3; 3 → nothing; newer → error. All in the existing opening
  transaction: a failed migration rolls back, disables saving and never crashes (existing rule).
- Presets order: by `id` (creation order). Names are validated in Rust (no SQL constraint).
- **Best**: today's query plus `AND preset_id IS ?` (SQLite's `IS` matches NULL to NULL). For a preset the
  settings match is redundant but correct, since its games all share its settings.
- **Record flag** (history): `preset_id` added first to the window's `PARTITION BY`: one ranking per preset, and
  custom games ranked per settings as today.
- `Db` keeps presets in a cache like the settings (`RefCell<Vec<Preset>>`, loaded once, written through), so the
  frame loop never queries the database and presets work with saving disabled: a disabled database starts with
  the nine default presets in memory. Game counts are queried only when "set" or "×"
  is clicked (0 when disabled).
- `GameRecord.preset_id: Option<i64>`; `HistoryRow.preset: Option<String>` (LEFT JOIN on `presets`). The preset
  travels in the screen, not in the game logic: `Screen::Game(Box<Game>, Option<i64>)` and
  `Screen::Page(Box<PageGame>, Option<i64>)`; `start_game(db, settings, preset)` builds them and passes
  `db.best(&settings, preset)` to the game, so the end panel's "new best" also compares within the preset; a
  replay from the end panel keeps the same preset. `Game` and `PageGame` do not change.
- Ids are never reused (*call*): `id INTEGER PRIMARY KEY AUTOINCREMENT`, and a disabled database counts from the
  highest id it ever gave. Deleting the selected preset also resets the stored `preset` setting to 0.

## Approaches considered

1. **Chosen: `games.preset_id`.** Ownership is exact: "set" deletes exactly the preset's games, "×" turns them
   custom, two presets with the same settings keep separate records, renaming changes nothing. Cost: one
   column, one migration, `preset_id IS ?` in two queries.
2. Matching on equal settings (as `Db::best` today): no column, but "+" right after loading a preset would
   create a twin sharing its records, "set" would also delete custom games at the same settings, and "×" could
   not turn games into custom ones.
3. Dropped: storing presets in the `settings` key/value table (no ids, no join for history names).

## Texts (English, `i18n.rs`)

`settings: "Settings"` (replaces `sound`), `stats: "Stats"`, `stats_tabs: ["History"]`, `set: "set"`,
`modified: "modified"`, `name_taken: "name taken"`, `cancel: "Cancel"`, `overwrite: "Overwrite"`,
`delete: "Delete"`, plus the dialog sentences (wording left to the builder). `level` is removed; `custom`,
`presets`, `history_unavailable` stay.

## Tests (headless, `cargo test`)

- `Settings::same_game` (page ignores duration/speed, stream does not, kinds differ); `with_clef` resets to
  `DEFAULT_RANGE`.
- Text editing as pure functions: append, 12-character limit counted in chars ("é" counts one), control
  characters dropped, Backspace on multi-byte characters; name check (trim, empty, case-insensitive duplicate,
  renaming to its own name in another case is allowed); rows needed for n presets (1 line up to 7, 2 lines from
  8, "+" hidden at 16); start-up selection (valid stored id, missing id, no match); double-click timing.
- Database: fresh database is version 3 with the nine presets in order; migration from v2 and from v1 (files
  with games and answers) leaves the nine presets and no game or answer; failed migration and newer version
  disable saving and leave the file untouched; preset and custom records stay apart at identical settings; two
  presets with identical settings keep separate records; overwrite deletes only that preset's games and
  answers; delete turns its games custom (they then count for the custom best); add/rename/count; refusal of a
  17th preset; ids not reused after a delete; everything works with saving disabled; history rows carry the
  preset name and per-preset record flags.
- `history_columns` with preset names and "custom".
- UI under Xvfb + XTest (CLAUDE.md): one and two preset lines at 1280×720, 640×360 and 1920×1080; create by
  typing, Backspace, Enter does not start a game, Escape cancels without quitting, double-click rename, set and
  × with and without games (dialogs), Type change shows "modified", Stats and Settings titles.

## Left to the builder

Exact block internals and colours within the design above, dialog wording, how the text field is drawn, the
`Preset` and editing struct names, and where the small pure helpers live (`start.rs`, `db.rs`, `game.rs`).

## Risks

- Data deletion ("set") is the only destructive path: one transaction, covered by tests, behind a dialog.
- The migration **deletes every game** (decided by the user): the user's 18 games go on the first start of the
  new version. Check it on a copy of the real database in a scratch `XDG_DATA_HOME`, never on the real file; the
  user can copy `~/.local/share/readyboy/readyboy.db` beforehand if they want to keep the old games.
- Text input relies on miniquad's X11 character events: check Backspace and a non-ASCII character under Xvfb.
- Frame-order bugs (Enter/Escape applied twice in one frame): covered by the start-of-frame test above and the
  Xvfb run.
