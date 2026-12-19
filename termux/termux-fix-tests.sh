#!/data/data/com.termux/files/usr/bin/bash
exec > /sdcard/Download/DSH-Go/termux-lean4-tests.log 2>&1
set -x
date
cp /sdcard/Download/DSH-Go/fixed/basic.lean /sdcard/Download/DSH-Go/fixed/medium.lean /sdcard/Download/DSH-Go/fixed/demo.lean "$HOME/lean4/test/"
. "$HOME/lean4/env.sh"
cd "$HOME/lean4/test"
termux-wake-lock 2>/dev/null || true
lean --version
echo '=== basic.lean ==='
time lean basic.lean
echo BASIC_EXIT=$?
echo '=== medium.lean ==='
time lean medium.lean
echo MEDIUM_EXIT=$?
termux-wake-unlock 2>/dev/null || true
echo TESTS_DONE
