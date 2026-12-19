exec > /sdcard/Download/DSH-Go/termux-mathlib-result.txt 2>&1
set -x
cd ~/lean-test
export LD_LIBRARY_PATH=$PWD/toolchain/lib/lean
./toolchain/bin/lean --version
tar -xf /sdcard/Download/DSH-Go/lean-android.tar -C . lean-android/mathlib4
ML=$PWD/lean-android/mathlib4
LP=$ML/olean
for d in $ML/deps/*; do LP=$LP:$d; done
cat > demo.lean <<'EOF'
import Mathlib
#check Real.sin_sq_add_cos_sq
example (x y : ℝ) : (x + y) ^ 2 = x ^ 2 + 2 * x * y + y ^ 2 := by ring
#eval (List.range 10).sum
EOF
./toolchain/bin/lean demo.lean
echo EXIT=$?
echo MATHLIB_TEST_DONE
