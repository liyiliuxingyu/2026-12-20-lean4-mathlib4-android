#!/data/data/com.termux/files/usr/bin/bash
exec > /sdcard/Download/DSH-Go/termux-diag.log 2>&1
set -x
date
uname -a
echo HOME=$HOME
echo SHELL=$SHELL
echo PREFIX=$PREFIX
echo TERMUX_VERSION=$TERMUX_VERSION
id
df -h "$HOME" 2>/dev/null || true
command -v tar gzip zstd lean lake || true
ls -la "$HOME" 2>/dev/null | head -30
ls -la "$HOME/lean4" 2>/dev/null || echo NO_LEAN4_DIR
for f in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.profile"; do echo "== $f"; tail -8 "$f" 2>/dev/null; done
echo DIAG_DONE
