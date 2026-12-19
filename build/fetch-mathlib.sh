#!/usr/bin/env bash
# Fetch the latest mathlib4 master and build/fill its .olean cache with the
# toolchain pinned in lean-toolchain (v4.38.0-rc2 at the time of this build).
set -euo pipefail

MATHLIB_DIR="${MATHLIB_DIR:-$HOME/mathlib4}"
export PATH="$HOME/.elan/bin:$PATH"

if [ ! -d "$MATHLIB_DIR/.git" ]; then
  git clone https://github.com/leanprover-community/mathlib4.git "$MATHLIB_DIR"
fi
cd "$MATHLIB_DIR"
git fetch origin master
git checkout -B master origin/master

TC="$(cat lean-toolchain)"
echo "mathlib4 lean-toolchain: $TC"
elan toolchain install "$TC"
lake exe cache get
lake build

echo "mathlib4 commit: $(git rev-parse HEAD)"
echo "mathlib4 .lake size: $(du -sh .lake | cut -f1)"
