#!/usr/bin/env bash
# extract_assets.sh must refuse an APK holding a symbolic link, even when its path starts with "-".
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/repo/tools" "$t/apk/res/raw" "$t/apk/res/drawable-xxhdpi-v4" "$t/many/res/raw" "$t/many/res/drawable-xxhdpi-v4"
cp "$here/extract_assets.sh" "$t/repo/tools/"
ln -s /etc/hostname "$t/apk/res/raw/texture.png"
printf x > "$t/apk/res/drawable-xxhdpi-v4/ic_launcher.png"
(cd "$t/apk" && zip -q -y -r "$t/-evil.apk" res)
if (cd "$t" && repo/tools/extract_assets.sh -evil.apk) 2> "$t/err"; then echo "FAIL: accepted"; exit 1; fi
grep -q "lien symbolique" "$t/err" || { echo "FAIL: $(cat "$t/err")"; exit 1; }
# Many links: a pipe into grep -q would die of SIGPIPE under pipefail and hide them.
printf x > "$t/many/res/raw/texture.png"
printf x > "$t/many/res/drawable-xxhdpi-v4/ic_launcher.png"
perl -e 'symlink("/etc/hostname", "$ARGV[0]/l$_") for 1..20000' "$t/many/res/raw"
(cd "$t/many" && zip -q -y -r "$t/many.apk" res)
if (cd "$t" && repo/tools/extract_assets.sh many.apk) 2> "$t/err2"; then echo "FAIL: many links accepted"; exit 1; fi
grep -q "lien symbolique" "$t/err2" || { echo "FAIL: many links: $(cat "$t/err2")"; exit 1; }
echo PASS
