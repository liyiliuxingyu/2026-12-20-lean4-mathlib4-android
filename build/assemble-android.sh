#!/usr/bin/env bash
set -euo pipefail
BUILD=/root/lean-android-build
S=$BUILD/stage/stage1
OUT=$BUILD/dist/lean-android
M=/root/workspace/lean-mathlib/mathlib4

rm -rf $OUT; mkdir -p $OUT/bin $OUT/lib/lean
cp -a $S/bin/lean $S/bin/lake $S/bin/leanc $S/bin/leanir $S/bin/leanexport $S/bin/leanchecker $S/bin/leanmake $S/bin/cadical $S/bin/leantar $OUT/bin/
/usr/bin/llvm-strip $OUT/bin/* 2>/dev/null || true
chmod +x $OUT/bin/*
cp -a $S/lib/lean/*.so $S/lib/lean/*.olean $OUT/lib/lean/
[ -d $S/include ] && cp -a $S/include $OUT/ || true
[ -d $S/share ] && cp -a $S/share $OUT/ || true

# mathlib4 oleans (platform independent) and sources
mkdir -p $OUT/mathlib4
cp -a $M/.lake/build/lib/lean $OUT/mathlib4/olean
cp -a $M/Mathlib $OUT/mathlib4/ 2>/dev/null || true
git -C $M rev-parse HEAD > $OUT/mathlib4/COMMIT.txt
git -C $M log -1 --format='%ci %s' >> $OUT/mathlib4/COMMIT.txt

# dependency oleans
DEPS=$OUT/mathlib4/deps
mkdir -p $DEPS
for p in $M/.lake/packages/*/; do
  name=$(basename $p)
  if [ -d "$p/.lake/build/lib/lean" ]; then cp -a $p/.lake/build/lib/lean $DEPS/$name; fi
done

cp /root/workspace/lean-mathlib/demo.lean $OUT/ 2>/dev/null || true

# launcher for Android shell
cat > $OUT/lean.sh <<'EOF'
#!/system/bin/sh
HERE=$(cd "$(dirname "$0")" && pwd)
DEPS=""
for d in $HERE/mathlib4/deps/*; do DEPS="$DEPS:$d"; done
export LEAN_PATH=$HERE/mathlib4/olean$DEPS
export LD_LIBRARY_PATH=$HERE/lib/lean
exec $HERE/bin/lean "$@"
EOF
chmod +x $OUT/lean.sh
cp /root/lean-android-build/dist/README.md $OUT/ 2>/dev/null || true
echo 'assembled:'; du -sh $OUT; du -sh $OUT/bin $OUT/lib $OUT/mathlib4/olean