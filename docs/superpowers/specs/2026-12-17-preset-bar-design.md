# Preset bar: contextual actions, built-in restore, two start-screen fixes (design)

## Context
UX review asked by the user (Linux under Xvfb at 1280x720 with a scratch DB, Android on the A54). Linux and Android are
consistent (same layout and bar, double click ↔ long press, Enter hint on desktop only). The preset actions are the weak
point (`src/start.rs` 747-809, `preset_action` 539, confirm dialog 950):
- "×" deletes at once with no confirmation when the preset has no game: a built-in ("easy G") vanished in one click,
  and built-ins never come back.
- "set" and "+" do not say what they do; the name field has no placeholder, no OK/Cancel, no length hint, and on touch
  a tap outside confirms (an empty name cancels silently).
- On desktop the four buttons stretch over the whole width; "×" is as big as "+" and sits next to "set".
- A "modified" preset has no visible way back to its settings.
- "+" greys out at 16 presets without saying why.
- The floating ◀ ▶ arrows cover a preset's text (desktop and phone).
- Desktop: one click anywhere in the ambitus band moves the nearer end.

User decisions: **contextual bar** (chosen over "fix the 4-button bar" and "undo instead of confirm"); **built-ins stay
deletable, with a restore action** (chosen over protecting them or doing nothing). The empty bands of the closed screen
are left as they are.

## Design (approaches above; the rest are my calls, marked *call*)
Bar under the presets, by state:
```
no preset selected:        [ + New ]  [ … ]
selected, not modified:    [ + New ]  [ … ]
selected, modified:        [ + New ]  [ Save ]  [ Revert ]  [ … ]
```
- **+ New**: opens the name field to save the screen's settings as a new preset (as "+" today). At `MAX_PRESETS` it is
  disabled and its label reads "16 presets max" (*call*).
- **Save**: today's "set" (`preset_action(.., true)`, confirmation when the preset has games, unchanged).
  The name is cut with `fit` when long.
- **Revert**: `st.settings = p.settings` (what a click on the block already does).
- **⋯**: always shown, a `dropdown_button` + `dropdown_list` (`src/ui.rs`, as in Stats' `progress_list`, drawn last,
  over the settings section). Items: "Rename" and "Delete…" when a preset is selected; "Restore built-in presets" when
  at least one `DEFAULT_PRESETS` name is missing and there is room. Escape closes the menu first (`Open::Menu` in
  `key_action`, tested like the other cases).
- **Delete…** always asks (the `Confirm::Delete` dialog), also with 0 games: body "No game played with it." (new `Tr`
  string, *call*).
- **Restore built-in presets**: for each `DEFAULT_PRESETS` entry whose name no preset has, `add_preset(name,
  default_settings(p))` while under `MAX_PRESETS`; appended at the end; no confirmation (it only adds). A renamed
  built-in is therefore re-added under its original name (*call*: no "built-in" flag, no schema change). New
  `Db::restore_presets() -> usize`, `default_settings` stays private to db.rs.
- **Name field**: placeholder "Preset name" in `TEXT_DIM` when empty, counter "n/12" on the right, ✓ and ✕ buttons at
  its right end (✓ disabled when `check_name` fails). A click outside **cancels** on every platform (no silent
  confirm); Enter / Escape unchanged. Double click (desktop) and long press (touch) still open it for a rename.
- **Button sizes** (*call*): fixed width from the label (`text_width` + padding, at least `touch_min()`), not a quarter
  of the bar; "+ New" left, "⋯" right, Save and Revert after "+ New". Tints: New `TINT_ADD`, Save `TINT_SET`; red only
  on the "Delete…" item and the dialog's button.
- **Arrows**: at rest no block text under an arrow. Builder picks the way (e.g. the arrows sit in a gap padded at both
  ends of the list, `blocks` offset by the arrow width), keeping the `Carousel` tests green and adding one.
- **Ambitus (desktop)**: a press must be near a head, as on touch (`start.rs` 869-872), with a larger radius on desktop
  (about 20 units) so it stays easy to grab.

Non-goals: no change to game rules, DB schema, presets' order, the closed screen's empty bands, or the Stats screen.

## Files
- `src/start.rs`: bar (747-773), name field (594, 784-809), `preset_action`, `key_action` + `Open`, menu state on
  `Start`, ambitus grab, carousel arrows; tests for `key_action`, carousel.
- `src/db.rs`: `restore_presets` + a test (delete two built-ins, restore, both back, user presets untouched, cap held).
- `src/i18n.rs`: "+ New", "Save", "Revert", "Delete…", "Restore built-in presets", "Preset name",
  "presets max", "No game played with it."; drop `set` if unused.
- `CLAUDE.md`: the start-screen line describing "+", "Rename", "set", "×" (surgical `Edit`).
- `docs/superpowers/specs/2026-12-17-preset-bar-design.md`: this design, written first.

## Verification
- `cargo test`, `cargo clippy --all-targets` (warning-free).
- Linux under Xvfb (scratch `XDG_DATA_HOME`, driver in the scratchpad): screenshots at 1280x720 and 960x1080 of each
  bar state, the open menu, the name field (empty, typing, taken), the delete dialog with 0 games, restore after a
  delete; a click in the ambitus band away from the heads does nothing.
- Phone: `tools/phone.sh`, portrait and landscape (compact) screenshots of the bar and the menu; long press still
  renames; the soft keyboard still follows the field.

## Revisions (2026-12-17, after the first try on the phone)
- The ◀ ▶ gutters are withdrawn: the arrows float over the list again, as before.
- "Save" instead of `Save to "<name>"` (the name did not fit); the buttons are all left-aligned, "…" last.
- The settings section's `flow_for` takes the number of slider cells shown (`cell_count`): no hole under a page or melody game.
- The name field is as tall as the buttons (one line: "name taken" or the count at its right); on touch a tap on it
  shows the soft keyboard again after Back hid it.
