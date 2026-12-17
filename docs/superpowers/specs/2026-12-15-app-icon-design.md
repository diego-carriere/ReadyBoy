# App icon: a treble clef in a sniper scope

> Restyled on 2026-12-17 for the rounded look (`2026-12-17-rounded-ui-design.md`): same scope and clef, now felt `#0D2A21`/`#153A2E`, brass `#E3B85A` and ivory `#F4EEDD` with round caps; the hairline, the ticks and the 16 px simplification are gone, and the Android background is `#0D2A21`. Chosen among `2026-12-17-icon-options/` (variant 1a). The palette and measures below are the original ones.

Date: 2026-12-15. Status: approved by the user and implemented (concept "W1"); the 16 px render drops the hairline and ticks only, the user's call after the independent review.

## Intent

ReadyBoy still ships the icon of the original SolfaRead (a glossy blue disc with a staff and a clef). The user wants an icon of their own for the Linux window and the Android launcher: a stylised treble clef seen through the reticle of a sniper scope. The pun is the name: note reading as a shooting game ("ready", "boy", click the note as fast as possible).

## Goals

- One icon design, used on Linux (16, 32 and 64 px) and on Android (adaptive icon foreground, 432 px layer).
- The clef stays readable through the reticle at 64 px and above; the ring and the four mouth posts stay recognisable at 16 and 32 px.
- The icon uses the app's own palette (`src/ui.rs`): BG `#15171C`, ACCENT `#FFBE46`, PAPER `#FBF8F1`. No red.
- The clef is the same glyph the game draws (Noto Music U+1D11E, `assets/NotoMusic-Regular.ttf`, OFL).
- The icon is reproducible from one source file in the repo, so a later tweak is one edit and one command.

## Non-goals

- No change to any game code, rule, screen or dependency. `main.rs` keeps `include_bytes!` on `assets/icon{16,32,64}.rgba`, same names and sizes.
- No splash screen, no in-game logo, no monochrome or themed Android icon layer, no store listing graphics.
- No `.desktop` file or installed icon theme: the repo has none today.

## Anti-goals

- An icon that looks like a weapon first and a music app second. The clef is the subject; the scope frames it.
- A reticle that hides the clef: the crosshair must be see-through.

## The chosen design (W1)

Drawn on a 100 × 100 canvas, centre (50, 50), transparent outside the shapes:

1. **Outer arms:** four amber (`#FFBE46`) butt-capped lines, stroke 5.5, from the canvas edge to 11 units in (e.g. x = 50, y 0 to 11), on the four axes.
2. **Scope ring:** circle r = 40, fill `#15171C`, amber stroke 7.
3. **Clef:** Noto Music U+1D11E, `font-size` 60, `text-anchor` middle, fill `#FBF8F1`, `transform="translate(50 50) scale(.64) translate(-50 -42.5)"`. The 42.5 is the measured vertical centre of the glyph's box in font coordinates (the box spans about -10 to 93.8 with the baseline at y = 70), so the clef is centred in the scope. An earlier mock-up put it about 3 units too high; do not reuse that offset.
4. **Posts (mouth of the scope inwards), drawn over the clef:** four lines on the axes from r = 36 to r = 22 from the centre, amber stroke 3.4, drawn over a `#15171C` stroke 5.2 of the same line (a thin dark halo so the amber reads on the white clef). Fully opaque.
5. **Hairline cross, over the clef:** four amber lines from r = 22 to the centre, stroke 1.2, group opacity 0.5 (opacity on the group, not on each line, so the crossing at the centre does not double up).
6. **Ticks, over the clef:** on each of the four arms, a perpendicular amber tick at distance 7 (half-length 2.2), 13 (half-length 3.6) and 19 (half-length 2.2) from the centre, stroke 1.1, group opacity 0.5.

Android: the same art is the adaptive foreground, scaled so the 100-unit canvas fills the central 264 px of the 432 px layer (inside the 66 dp safe zone), on the existing background colour `#15171C` (`tools/android/res/values/colors.xml`, unchanged). The arm tips touch the edge of that square, which stays inside the safe circle.

## Approaches considered

How to produce the pixels (the look is settled):

- **A. Source SVG, rasterised with headless Chrome (recommended, my call).** Chrome is installed, loads the Noto Music font through `@font-face` from `assets/`, draws a transparent background, and antialiases well. Each size (16, 32, 64 and 264 px) is rendered directly at that size, never downscaled, because ffmpeg's lanczos on non-premultiplied RGBA leaves dark fringes on transparent edges; ffmpeg only crops, pads and writes raw RGBA. A dev-time tool only: the generated files are committed, the normal build needs neither Chrome nor ffmpeg.
- B. SVG rasterised by ffmpeg's librsvg. Fewer tools, but librsvg needs fontconfig to find Noto Music (a `FONTCONFIG_FILE` pointing at `assets/`), which is fragile. It would also work if the glyph is converted to a path first, but nothing here extracts outlines (no fontTools).
- C. Draw the icon with macroquad code at start-up, as the staff is drawn. No files to regenerate, but the Android icon needs a PNG anyway, and window icons are needed before the first frame.

## Files and commands (the builder's to settle, expected shape)

- `tools/icon/icon.svg`: the source, as described above.
- `tools/make_icon.sh`: renders the SVG, writes `assets/icon16.rgba`, `assets/icon32.rgba`, `assets/icon64.rgba` and `tools/android/res/drawable-xxxhdpi/ic_launcher_foreground.png` (432 × 432, art in the central 264 px).
- `tools/build_android.sh`: its comment above the `aapt2` call (how the foreground PNG was made from `icon64.rgba`) is replaced by a pointer to `tools/make_icon.sh`.
- CLAUDE.md: the `tools/` command list gets one line for `tools/make_icon.sh`.

## Left to the builder

- Whether 16 px needs its own simplified render. Decided: yes. The 16 px render hides the hairline and ticks (class `fine` in the SVG), which turn the clef to mud at that size. The ring, the four outer arms and the four posts stay, as the Goals say.

## Verification

- The three `.rgba` files are exactly 16 × 16 × 4, 32 × 32 × 4 and 64 × 64 × 4 bytes (a wrong size fails `include_bytes!` in `window_conf`).
- `cargo build --release`, run the binary, look at the window icon.
- Look at the three sizes and the 432 px foreground as images.
- `tools/build_android.sh`, install on the emulator or device, check the launcher icon under the circle and the rounded-square masks: centred, not cropped.
- `cargo test` still passes.
