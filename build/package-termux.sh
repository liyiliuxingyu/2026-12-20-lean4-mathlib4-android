#!/usr/bin/env bash
# Package the compiled bionic Lean toolchain + mathlib4 for Termux.
# Mirrors the command used for the published build; adjust paths if needed.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
BUILD="${BUILD:-/root/lean-android-build}"
STAGE1="${STAGE1:-$BUILD/stage/stage1}"
MATHLIB_DIR="${MATHLIB_DIR:-/root/workspace/lean-mathlib/mathlib4}"
OUT="${OUT:-/sdcard/Download/DSH-Go/lean4-termux.tar.gz}"
mkdir -p "$(dirname "$OUT")"

tar -P -I 'gzip -1' -cf "$OUT" \
  --exclude="$MATHLIB_DIR/.git" \
  --exclude="$MATHLIB_DIR/.lake/build/bin" \
  --transform="s,^$REPO/termux,lean4," \
  --transform="s,^$STAGE1,lean4/toolchain," \
  --transform="s,^$MATHLIB_DIR,lean4/mathlib4," \
  "$REPO/termux/bin" "$REPO/termux/env.sh" "$REPO/termux/README.md" "$REPO/termux/VERSION.txt" "$REPO/termux/test" \
  "$STAGE1/bin" "$STAGE1/lib/lean" "$STAGE1/include" "$STAGE1/share" \
  "$MATHLIB_DIR"

sha256sum "$OUT" > "$OUT.sha256"
ls -lh "$OUT" "$OUT.sha256"
