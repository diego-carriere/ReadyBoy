#!/usr/bin/env bash
# Builds an installable, debug-signed ReadyBoy APK for arm64-v8a and x86_64.
# Usage: tools/build_android.sh   (APP_DIR=<crate> to build another crate, e.g. a scratch one; default: this repo)
# Needs: the Android SDK at $ANDROID_HOME (default ~/Android/sdk) with platform-tools, platforms/android-$PLATFORM,
# build-tools/$BUILD_TOOLS and ndk/$NDK; the Rust targets aarch64-linux-android and x86_64-linux-android;
# a JDK (javac, keytool); zip, python3. Nothing is downloaded except the crates cargo needs.
# No cargo-apk, no Gradle: the crate is built as a cdylib, miniquad's two Java files are compiled, and aapt2, d8,
# zipalign and apksigner finish the job. The APK is `$APP_DIR/target/android/<crate>.apk`.
# Libraries are stored uncompressed and 16 KB aligned. The signing key is ~/.android/debug.keystore (made with
# keytool if missing, never in the repository).
# Re-running rebuilds the Java, the manifest and the APK from scratch (seconds); cargo keeps its own cache.
set -euo pipefail
cd "$(dirname "$0")/.."
APP_DIR=$(realpath "${APP_DIR:-$PWD}")

SDK=${ANDROID_HOME:-$HOME/Android/sdk}
PLATFORM=35                  # compileSdk
BUILD_TOOLS=35.0.0
NDK=29.0.14206865
MIN_SDK=29                   # midir's Android backend needs API 29
TARGET_SDK=35                # 36 would stop sending KEYCODE_BACK (docs/superpowers/specs/2026-12-14-android-design.md)
APP_ID=${APP_ID:-readyboy.app}
# ABI : Rust target
ABIS=(arm64-v8a:aarch64-linux-android x86_64:x86_64-linux-android)

BT=$SDK/build-tools/$BUILD_TOOLS
LLVM=$SDK/ndk/$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin
JAR=$SDK/platforms/android-$PLATFORM/android.jar
missing=()
for t in cargo javac keytool zip python3; do command -v "$t" >/dev/null || missing+=("$t"); done
for f in "$BT/aapt2" "$BT/d8" "$BT/zipalign" "$BT/apksigner" "$LLVM/aarch64-linux-android$MIN_SDK-clang" "$JAR"; do
    [ -e "$f" ] || missing+=("$f")
done
if [ ${#missing[@]} -gt 0 ]; then
    echo "build_android.sh: missing: ${missing[*]}" >&2
    exit 1
fi

NAME=$(cargo metadata --no-deps --format-version 1 --manifest-path "$APP_DIR/Cargo.toml" | python3 -I -c '
import json, sys
m = json.load(sys.stdin)
bins = [(p["name"], p["version"]) for p in m["packages"] for t in p["targets"] if "bin" in t["kind"]]
print(*bins[0])')
VERSION=${NAME#* }
NAME=${NAME% *}
LIB=${NAME//-/_}
OUT=$APP_DIR/target/android
WORK=$OUT/work
rm -rf "$WORK"
mkdir -p "$WORK/classes" "$WORK/lib"
SO=$OUT/so   # kept between runs: cargo skips rustc, so the wrapper too, when the crate is unchanged

# One cdylib per ABI. Cargo only takes `--crate-type` for libraries, so (as cargo-apk does) a rustc wrapper, run
# for the workspace's own crate only, turns the bin into the cdylib MainActivity loads and drops a copy where
# $SO_OUT says (under $SO, which a re-run keeps); a stand-in `<crate>-<hash>` file keeps cargo's bin bookkeeping happy. `quad_main`, which
# miniquad's Java glue calls, is exported by the crate itself. The NDK clang is the linker.
cat > "$WORK/rustc-cdylib" <<'WRAP'
#!/usr/bin/env bash
# Build scripts inherit this wrapper through the environment: only the app crate's own compile is rewritten.
rustc=$1; shift
prev=; name=; extra=; dir=
for a in "$@"; do
    case "$prev" in
        --crate-name) name=$a ;;
        --out-dir) dir=$a ;;
        -C) case "$a" in extra-filename=*) extra=${a#extra-filename=} ;; esac ;;
    esac
    prev=$a
done
if [ "$name" != "$APP_CRATE" ] || [ -z "$dir" ]; then exec "$rustc" "$@"; fi
args=(); prev=
for a in "$@"; do
    [ "$prev" = --crate-type ] && [ "$a" = bin ] && a=cdylib
    args+=("$a"); prev=$a
done
"$rustc" "${args[@]}" || exit $?
cp "$dir/lib$name$extra.so" "$SO_OUT" && cp "$dir/lib$name$extra.so" "$dir/$name$extra"
WRAP
chmod +x "$WORK/rustc-cdylib"
for pair in "${ABIS[@]}"; do
    abi=${pair%%:*}; triple=${pair##*:}
    up=$(echo "$triple" | tr 'a-z-' 'A-Z_')
    mkdir -p "$WORK/lib/$abi" "$SO/$abi"
    export "CARGO_TARGET_${up}_LINKER=$LLVM/$triple$MIN_SDK-clang"
    export "CC_${triple//-/_}=$LLVM/$triple$MIN_SDK-clang" "AR_${triple//-/_}=$LLVM/llvm-ar"
    export "CARGO_TARGET_${up}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
    APP_CRATE=$LIB SO_OUT=$SO/$abi/lib$LIB.so RUSTC_WORKSPACE_WRAPPER=$WORK/rustc-cdylib \
        cargo build --release --manifest-path "$APP_DIR/Cargo.toml" --bin "$NAME" --target "$triple"
    [ -f "$SO/$abi/lib$LIB.so" ] || { echo "build_android.sh: no library for $triple (cargo clean, then re-run)" >&2; exit 1; }
    cp "$SO/$abi/lib$LIB.so" "$WORK/lib/$abi/"
done

# miniquad's Java glue, from the exact version Cargo.lock pins.
MQ=$(cargo metadata --format-version 1 --manifest-path "$APP_DIR/Cargo.toml" --filter-platform aarch64-linux-android \
    | python3 -I -c '
import json, os, sys
m = json.load(sys.stdin)
print(next(os.path.dirname(p["manifest_path"]) for p in m["packages"] if p["name"] == "miniquad"))')
mkdir -p "$WORK/java"
cp "$MQ/java/QuadNative.java" "$WORK/java/"
# miniquad pads its view by the system bars; the display cutout (a notch) must count too, since from targetSdk 35 the
# window may no longer opt out of it (layoutInDisplayCutoutMode is forced to "always"). The layouts then need no inset.
# During a game the cutout is not padded: the game fills the whole screen, the notch hides a few pixels at an edge.
# miniquad's onKey answers true for every key, which swallows the volume buttons: they are left to the system.
sed -e "s/TARGET_PACKAGE_NAME/$APP_ID/" -e "s/LIBRARY_NAME/$LIB/" \
    -e 's/insets.getInsets(WindowInsets.Type.systemBars());/insets.getInsets(WindowInsets.Type.systemBars() | (MainActivity.readyboyGameOn ? 0 : WindowInsets.Type.displayCutout()));/' \
    -e 's/public boolean onKey(View v, int keyCode, KeyEvent event) {/&\n        if (keyCode == KeyEvent.KEYCODE_VOLUME_UP || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN) return false;/' \
    -e "/\/\/% MAIN_ACTIVITY_BODY/r tools/android/game_screen.java" \
    "$MQ/java/MainActivity.java" > "$WORK/java/MainActivity.java"
grep -q 'readyboyGame' "$WORK/java/MainActivity.java" || { echo "build_android.sh: miniquad's MainActivity.java lost its MAIN_ACTIVITY_BODY hook" >&2; exit 1; }
grep -q 'KEYCODE_VOLUME_UP' "$WORK/java/MainActivity.java" || { echo "build_android.sh: miniquad's MainActivity.java changed, the volume-key patch did not apply" >&2; exit 1; }
grep -q 'readyboyGameOn ? 0' "$WORK/java/MainActivity.java" || { echo "build_android.sh: miniquad's MainActivity.java changed, the cutout patch did not apply" >&2; exit 1; }
javac --release 8 -Xlint:-options -classpath "$JAR" -d "$WORK/classes" "$WORK/java/QuadNative.java" "$WORK/java/MainActivity.java"
(cd "$WORK/classes" && find . -name '*.class' -print0 | xargs -0 "$BT/d8" --lib "$JAR" --min-api "$MIN_SDK" --output "$WORK")

cat > "$WORK/AndroidManifest.xml" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="$APP_ID" android:versionCode="1" android:versionName="$VERSION">
    <uses-sdk android:minSdkVersion="$MIN_SDK" android:targetSdkVersion="$TARGET_SDK" />
    <uses-feature android:glEsVersion="0x00020000" android:required="true" />
    <uses-feature android:name="android.software.midi" android:required="false" />
    <application android:label="ReadyBoy" android:icon="@mipmap/ic_launcher" android:hasCode="true" android:extractNativeLibs="false" android:theme="@android:style/Theme.DeviceDefault.NoActionBar">
        <activity android:name=".MainActivity" android:exported="true" android:launchMode="singleTask"
                  android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|uiMode|keyboard|keyboardHidden|navigation">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
EOF
# The icon: an adaptive icon on the app's background colour (ic_launcher_background in tools/android/res/values/colors.xml).
# Its foreground, tools/android/res/drawable-xxxhdpi/ic_launcher_foreground.png, is generated by tools/make_icon.sh from
# tools/icon/icon.svg: the art fills the central 264 px of the 432 px layer (inside the 66 dp safe zone).
"$BT/aapt2" compile --dir tools/android/res -o "$WORK/res.zip"
"$BT/aapt2" link -o "$WORK/base.apk" "$WORK/res.zip" -I "$JAR" --manifest "$WORK/AndroidManifest.xml" \
    --min-sdk-version "$MIN_SDK" --target-sdk-version "$TARGET_SDK" --version-code 1 --version-name "$VERSION"
# Libraries stored (-0), classes.dex compressed.
(cd "$WORK" && zip -q -X base.apk classes.dex && zip -q -X -0 -r base.apk lib)
"$BT/zipalign" -f -P 16 4 "$WORK/base.apk" "$WORK/aligned.apk"

KEYSTORE=$HOME/.android/debug.keystore
if [ ! -f "$KEYSTORE" ]; then
    mkdir -p "$HOME/.android"
    keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
APK=$OUT/$NAME.apk
"$BT/apksigner" sign --ks "$KEYSTORE" --ks-pass pass:android --key-pass pass:android --ks-key-alias androiddebugkey \
    --out "$APK" "$WORK/aligned.apk"
"$BT/apksigner" verify "$APK"
"$BT/zipalign" -c -P 16 4 "$APK"
echo "built $APK ($(du -h "$APK" | cut -f1))"
