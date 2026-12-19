#!/data/data/com.termux/files/usr/bin/bash
exec > /sdcard/Download/DSH-Go/termux-lean4-demo.log 2>&1
set -x
date
termux-wake-lock 2>/dev/null || true
. "$HOME/lean4/env.sh"
cd "$HOME/lean4/test"
lean --version
echo '=== demo.lean (import Mathlib) ==='
time lean demo.lean
echo DEMO_EXIT=$?
termux-wake-unlock 2>/dev/null || true
echo DEMO_DONE
