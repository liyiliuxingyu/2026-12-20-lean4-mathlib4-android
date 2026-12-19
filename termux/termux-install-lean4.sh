#!/data/data/com.termux/files/usr/bin/bash
# 在 Termux 里安装 Lean 4 + mathlib4 到 ~/lean4
exec > /sdcard/Download/DSH-Go/termux-lean4-install.log 2>&1
set -x
date
echo HOME=$HOME PREFIX=$PREFIX SHELL=$SHELL
command -v tar gzip
df -h "$HOME" 2>/dev/null || true

TAR=/sdcard/Download/DSH-Go/lean4-termux.tar.gz
if [ ! -f "$TAR" ]; then echo "missing $TAR"; exit 2; fi
ls -la "$TAR"
if command -v sha256sum >/dev/null 2>&1 && [ -f "$TAR.sha256" ]; then
  ( cd /sdcard/Download/DSH-Go && sha256sum -c lean4-termux.tar.gz.sha256 ) || { echo SHA_FAILED; exit 2; }
fi
termux-wake-lock 2>/dev/null || true

if [ -e "$HOME/lean4" ]; then
  echo "ERROR: $HOME/lean4 already exists; refusing to overwrite"
  exit 3
fi

mkdir -p "$HOME"
cd "$HOME" || exit 4
tar -xzf "$TAR" -C "$HOME" || { echo TAR_FAILED; exit 5; }
chmod -R u+rwX "$HOME/lean4" 2>/dev/null || true
chmod +x "$HOME/lean4/toolchain/bin/"* "$HOME/lean4/bin/"* 2>/dev/null || true
if [ -d /sdcard/Download/DSH-Go/fixed ]; then
  cp /sdcard/Download/DSH-Go/fixed/*.lean "$HOME/lean4/test/" 2>/dev/null || true
fi

HOOK='[ -f "$HOME/lean4/env.sh" ] && . "$HOME/lean4/env.sh"'
for f in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.profile"; do
  if [ -f "$f" ]; then
    grep -qF 'lean4/env.sh' "$f" || printf '\n# Lean 4 + mathlib4 (Termux)\n%s\n' "$HOOK" >> "$f"
  fi
done
[ -f "$HOME/.bashrc" ] || printf '# Lean 4 + mathlib4 (Termux)\n%s\n' "$HOOK" > "$HOME/.bashrc"

. "$HOME/lean4/env.sh"
command -v lean lake
lean --version
lake --version

cd "$HOME/lean4/test" || exit 6
echo '=== basic.lean ==='
time lean basic.lean
echo BASIC_EXIT=$?
echo '=== demo.lean ==='
time lean demo.lean
echo DEMO_EXIT=$?
termux-wake-unlock 2>/dev/null || true
echo INSTALL_DONE
