# Rounded UI, "Marquetry" look — Design

Date: 2026-12-17. Status: implemented. Reference mockup: `2026-12-17-ui-refresh-mockups/d3-marquetry.html` (the other mockups there are the directions that were not chosen).

## Intent

Rounder, more modern corners and a less generic look than the dark-grey-and-amber theme, without the clichés the author named: a Spotify-like music app, dark with neon or violet, glassmorphism and gradients, loud gamification. The instrument is the image: ivory keys on deep green felt, brass for the accent.

## What changed

- **Palette** (`ui.rs`): `BG #0d2a21`, `SURFACE #153a2e`, `BUTTON #1f4d3d`, `TEXT #f6efd9`, `TEXT_DIM #b7c9bb`, `ACCENT #e3b85a` (brass), `PAPER #f4eedd`, `INK #16140f`, hairline `EDGE #3f7561`. `WRONG` is `#c42d2d` (4.5:1 on the paper); `WRONG_ON_DARK #ff7a6b` for the time running out on the dark background. `contrast_meets_aa` checks the pairs.
- **Shapes**: no square corners. Every rounded shape is one mesh (`rounded_rect*`), so a see-through colour is never blended twice. A button's radius is a third of its height (`radius_of`); cards and the paper are rounder; sliders and the scroll bar are pills.
- **Note colours**: `NOTE_COLORS[note_name]`, seven muted colours, dark text on all of them (checked, at least 4.5:1). A note button is an ivory piano key with a rail in its colour, filled with the colour while held; a preset block has a rail in the colour of its place in the list (the active one: light brass); the ambitus shows every note in its colour; the column behind the current note takes it (stream and page). The note names are always written: colour never carries information alone.
- **Ambitus**: the notes between the ends are fully opaque, outlined in ink, and no longer pale grey; the ends are bigger, thicker outlined and framed by two brass handles. The drag logic is unchanged.
- **Header of a game**: score and time sit on the dark background above the paper (no paper strip any more).
- **Not done**: a "most missed notes" line of the mockup (no such data), the app icon (still amber), every game rule.

## Verified

`cargo test`, `cargo clippy --all-targets`, and screenshots at 1280x720 of the start screen (closed and open), a stream game and its end panel, a page game, Settings and Stats, driven through Xvfb.
