#!/usr/bin/env bash
# Regenerates the app icon from tools/icon/icon.svg (docs/superpowers/specs/2026-12-15-app-icon-design.md):
#   assets/icon{16,32,64}.rgba                                   the Linux window icon (embedded by main.rs)
#   tools/android/res/drawable-xxxhdpi/ic_launcher_foreground.png   the Android adaptive foreground, art in the central 264 px
# Dev-time only (needs google-chrome and ffmpeg, python3 with PIL for the checks): run it when the design changes and
# commit the outputs. Nothing is replaced unless every check passes. Run from anywhere; CHROME overrides the browser.
# The glyph is hinted by the host's fontconfig: the same machine reproduces the files byte for byte, another one may
# change some pixels of the clef, so regenerate on one machine and commit what it makes.
set -euo pipefail
cd "$(dirname "$0")/.."

CHROME=${CHROME:-google-chrome}
for tool in "$CHROME" ffmpeg python3; do
    command -v "$tool" >/dev/null || { echo "make_icon.sh: $tool not found" >&2; exit 1; }
done
[ -f assets/NotoMusic-Regular.ttf ] || { echo "make_icon.sh: assets/NotoMusic-Regular.ttf missing" >&2; exit 1; }

OUT=$(mktemp -d)
PAGE=$(mktemp --suffix=.html tools/icon/.renderXXXXXX)
trap 'rm -rf "$OUT" "$PAGE"' EXIT

# Each size is rendered directly at that size, never downscaled: ffmpeg's lanczos on non-premultiplied RGBA leaves dark
# fringes on transparent edges. The SVG is inlined in a page (an SVG loaded as <img> cannot load its font). Headless Chrome
# has a minimum window size, so every shot is 512x512 and the icon is cropped from its top-left corner (no resampling).
render() {
    local n=$1
    local cls=""; [ "$n" -le 16 ] && cls='class="small" '   # simplified at 16 px, see icon.svg
    { echo '<!DOCTYPE html><body style="margin:0">'
      sed "s/<svg /<svg ${cls}style=\"width:${n}px;height:${n}px;display:block\" /" tools/icon/icon.svg; } > "$PAGE"
    "$CHROME" --headless=new --disable-gpu --no-sandbox --force-device-scale-factor=1 \
        --default-background-color=00000000 --screenshot="$OUT/shot$n.png" --window-size=512,512 \
        "$(python3 -I -c 'import pathlib, sys; print(pathlib.Path(sys.argv[1]).resolve().as_uri())' "$PAGE")" >/dev/null 2>&1 \
        || { echo "make_icon.sh: $CHROME failed" >&2; exit 1; }
    # Chrome exits 0 without a file when the URL or the page is wrong.
    [ -s "$OUT/shot$n.png" ] || { echo "make_icon.sh: $CHROME wrote no screenshot for the ${n} px render" >&2; exit 1; }
    ffmpeg -loglevel error -y -i "$OUT/shot$n.png" -vf "crop=$n:$n:0:0" -frames:v 1 "$OUT/$n.png"
}
for n in 16 32 64 264; do render "$n"; done
for n in 16 32 64; do ffmpeg -loglevel error -y -i "$OUT/$n.png" -f rawvideo -pix_fmt rgba "$OUT/icon$n.rgba"; done
# Android: the 264 px art centred in the 432 px layer (inside the 66 dp safe zone); padding does not resample.
ffmpeg -loglevel error -y -i "$OUT/264.png" -vf "format=rgba,pad=432:432:84:84:color=0x00000000" "$OUT/ic_launcher_foreground.png"

# Checks, on the files in $OUT, before anything is moved into place.
python3 -I - "$OUT" <<'EOF'
import os, sys
from PIL import Image

out = sys.argv[1]
def fail(msg):
    sys.exit(f"make_icon.sh: check failed: {msg}")

AMBER = (0xFF, 0xBE, 0x46)
def near(c, ref, tol): return all(abs(a - b) <= tol for a, b in zip(c, ref))

for n in (16, 32, 64):
    path = f"{out}/icon{n}.rgba"
    if not os.path.exists(path): fail(f"{path} was not produced")
    data = open(path, "rb").read()
    if len(data) != n * n * 4: fail(f"icon{n}.rgba is {len(data)} bytes, expected {n * n * 4}")
    if data[3] != 0: fail(f"icon{n}.rgba corner pixel is not transparent")
    # A mostly transparent pixel is on the outer edge of the amber ring or arms: it must be amber, not a dark fringe.
    for i in range(0, len(data) if n > 16 else 0, 4):  # not at 16: the ring is about 1 px there, every edge pixel mixes in the disc
        r, g, b, a = data[i:i + 4]
        if 64 <= a < 200 and not near((r, g, b), AMBER, 24):
            fail(f"icon{n}.rgba has a non-amber edge pixel {(r, g, b, a)} at index {i // 4}")

# Font check, on every render (each is its own Chrome run): the clef is the only light pixel (amber and the dark disc are
# not), so a missing font leaves none and a fallback glyph leaves well under the least expected. Real counts: 8, 29, 141, 2573.
for n, least in ((16, 5), (32, 20), (64, 100), (264, 1800)):
    im = Image.open(f"{out}/{n}.png").convert("RGBA")
    light = sum(1 for y in range(n) for x in range(n) if im.getpixel((x, y))[3] == 255 and min(im.getpixel((x, y))[:3]) >= 150)
    if light < least: fail(f"only {light} light pixels in the {n} px render (at least {least} expected): the clef is missing")

fg = Image.open(f"{out}/ic_launcher_foreground.png").convert("RGBA")
if fg.size != (432, 432): fail(f"foreground is {fg.size}, expected 432x432")
if fg.getpixel((0, 0))[3] != 0: fail("foreground corner is not transparent")
if fg.getchannel("A").getbbox() != (84, 84, 348, 348): fail(f"foreground art box is {fg.getchannel('A').getbbox()}, expected (84, 84, 348, 348)")
print("make_icon.sh: checks passed")
EOF

cp "$OUT"/icon16.rgba "$OUT"/icon32.rgba "$OUT"/icon64.rgba assets/
cp "$OUT"/ic_launcher_foreground.png tools/android/res/drawable-xxxhdpi/ic_launcher_foreground.png
echo "make_icon.sh: wrote assets/icon{16,32,64}.rgba and the Android foreground"
