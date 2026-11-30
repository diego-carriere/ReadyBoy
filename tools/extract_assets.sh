#!/usr/bin/env bash
# Regenerates assets/ from the original Android APK (SolfaRead v1.2 by Christophe Thommeret).
# Sounds are resampled to 44.1 kHz here because macroquad's own resampler is nearest-neighbour
# (metallic sound); background.jpg becomes PNG because macroquad only decodes PNG/TGA.
# Usage: tools/extract_assets.sh path/to/solfaread.apk
set -euo pipefail

apk=$(realpath "$1")
out="$(cd "$(dirname "$0")/.." && pwd)/assets"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"

unzip -q -j "$apk" 'res/raw/*' res/drawable-xxhdpi-v4/ic_launcher.png -d "$tmp"
ff() { ffmpeg -nostdin -v error -y "$@"; }

cp "$tmp/texture.png" "$out/"
ff -i "$tmp/background.jpg" "$out/background.png"
for f in "$tmp"/n[0-9][0-9].ogg; do
  ff -i "$f" -ar 44100 -c:a libvorbis -q:a 4 "$out/$(basename "$f")"
done
ff -i "$tmp/coin.wav" -ar 44100 -c:a pcm_s16le "$out/coin.wav"
for s in 16 32 64; do
  ff -i "$tmp/ic_launcher.png" -vf "scale=$s:$s" -f rawvideo -pix_fmt rgba "$out/icon$s.rgba"
done

fonts=/usr/share/fonts/truetype/dejavu
cp "$fonts/DejaVuSans.ttf" "$fonts/DejaVuSerif-BoldItalic.ttf" "$out/"
cp /usr/share/doc/fonts-dejavu-core/copyright "$out/DejaVu-LICENSE"
