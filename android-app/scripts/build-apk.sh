#!/usr/bin/env bash
# Build the Lean4 Android APK from source + prebuilt bionic toolchain/mathlib assets.
#
# Requirements: JDK 17 (javac/java/keytool), Android SDK build-tools (aapt2, lib/d8.jar,
#   lib/apksigner.jar) and android.jar (API 35), plus zip and tar.
# For host without Android SDK: pass AAPT2 with a qemu prefix, e.g.
#   AAPT2='qemu-x86_64-static -L /opt/x86root /path/build-tools/aapt2'
#
# Required environment:
#   ANDROID_JAR    path to android.jar (platform API 35)
#   BUILD_TOOLS    path to unzipped Android build-tools directory
#   TOOLCHAIN_DIR  bionic Lean toolchain dir containing bin/ and lib/lean
#                  (from build/build-lean.sh + build/assemble-android.sh)
#   MATHLIB_DIR    mathlib4 build dir containing olean/ and deps/
#                  (from build/fetch-mathlib.sh)
# Optional:
#   FONT           path to JuliaMono-Regular.ttf (else falls back to system monospace)
#   ASSETS_DIR     pre-staged assets dir containing toolchain/, mathlib/, fonts/
#   WORK_DIR       build output directory (default: <repo>/apk-build-out)
#   AAPT2 / D8_JAR / APKSIGNER_JAR  override tool paths
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
APP="$(cd "$HERE/.." && pwd)"
ROOT="$(cd "$APP/../.." && pwd)"
WORK="${WORK_DIR:-$ROOT/apk-build-out}"

ANDROID_JAR="${ANDROID_JAR:?set ANDROID_JAR to android.jar}"
BUILD_TOOLS="${BUILD_TOOLS:?set BUILD_TOOLS to unzipped Android build-tools dir}"
TOOLCHAIN_DIR="${TOOLCHAIN_DIR:-}"
MATHLIB_DIR="${MATHLIB_DIR:-}"
FONT="${FONT:-}"
ASSETS_DIR="${ASSETS_DIR:-}"
AAPT2="${AAPT2:-$BUILD_TOOLS/aapt2}"
D8_JAR="${D8_JAR:-$BUILD_TOOLS/lib/d8.jar}"
APKSIGNER_JAR="${APKSIGNER_JAR:-$BUILD_TOOLS/lib/apksigner.jar}"
read -r -a AAPT2_CMD <<< "$AAPT2"

rm -rf "$WORK"
mkdir -p "$WORK/classes" "$WORK/assets"

# ---- 1. stage assets (skipped if ASSETS_DIR already contains them) ----
if [ -n "$ASSETS_DIR" ] && [ -d "$ASSETS_DIR/toolchain" ] && [ -d "$ASSETS_DIR/mathlib" ]; then
  cp -a "$ASSETS_DIR/." "$WORK/assets/"
else
  [ -n "$TOOLCHAIN_DIR" ] || { echo "set TOOLCHAIN_DIR or ASSETS_DIR" >&2; exit 2; }
  [ -n "$MATHLIB_DIR" ] || { echo "set MATHLIB_DIR or ASSETS_DIR" >&2; exit 2; }
  mkdir -p "$WORK/assets/toolchain/bin" "$WORK/assets/toolchain/lib/lean" \
           "$WORK/assets/mathlib/olean" "$WORK/assets/mathlib/deps"
  cp -a "$TOOLCHAIN_DIR/bin/." "$WORK/assets/toolchain/bin/"
  chmod +x "$WORK"/assets/toolchain/bin/*
  # full Init/Std/Lake stdlib: .olean/.private/.server/.ir/.sig plus shared libs
  ( cd "$TOOLCHAIN_DIR/lib/lean" && find . -type f \( -name '*.so' -o -name '*.olean' \
      -o -name '*.olean.private' -o -name '*.olean.server' -o -name '*.ir' -o -name '*.sig' \) \
      -print0 | while IFS= read -r -d '' f; do
      mkdir -p "$WORK/assets/toolchain/lib/lean/$(dirname "$f")"
      cp -a "$f" "$WORK/assets/toolchain/lib/lean/$f"
    done )
  if [ -n "$FONT" ] && [ -f "$FONT" ]; then
    mkdir -p "$WORK/assets/fonts" && cp -a "$FONT" "$WORK/assets/fonts/JuliaMono-Regular.ttf"
  fi
  ( cd "$MATHLIB_DIR" && find olean deps -type f \( -name '*.olean' \
      -o -name '*.olean.private' -o -name '*.olean.server' -o -name '*.ir' -o -name '*.sig' \) \
      -print0 | while IFS= read -r -d '' f; do
      mkdir -p "$WORK/assets/mathlib/$(dirname "$f")"
      cp -a "$f" "$WORK/assets/mathlib/$f"
    done )
fi

# ---- 2. compile Java and dex ----
javac -encoding UTF-8 -source 8 -target 8 -Xlint:-options \
  -bootclasspath "$ANDROID_JAR" -d "$WORK/classes" \
  "$APP"/src/com/leanandroid/runner/*.java
jar cf "$WORK/classes.jar" -C "$WORK/classes" .
java -cp "$D8_JAR" com.android.tools.r8.D8 --lib "$ANDROID_JAR" \
  --min-api 30 --output "$WORK" "$WORK/classes.jar"

# ---- 3. link resources/manifest, package dex + assets ----
( cd "$WORK" && "${AAPT2_CMD[@]}" link -o app.unsigned.apk -I "$ANDROID_JAR" \
    --manifest "$APP/AndroidManifest.xml" --min-sdk-version 30 --target-sdk-version 28 )
( cd "$WORK" && zip -q -j app.unsigned.apk classes.dex )
( cd "$WORK" && zip -q -r -1 app.unsigned.apk assets )

# ---- 4. debug keystore + sign + verify ----
KS="$WORK/debug.keystore"
[ -f "$KS" ] || keytool -genkeypair -keystore "$KS" -alias androiddebugkey \
  -keyalg RSA -keysize 2048 -validity 10000 -storepass android -keypass android \
  -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
java -jar "$APKSIGNER_JAR" sign --ks "$KS" --ks-pass pass:android --key-pass pass:android \
  --out "$WORK/lean4-android.apk" "$WORK/app.unsigned.apk"
java -jar "$APKSIGNER_JAR" verify "$WORK/lean4-android.apk"
echo "Built: $WORK/lean4-android.apk ($(du -h "$WORK/lean4-android.apk" | cut -f1))"
