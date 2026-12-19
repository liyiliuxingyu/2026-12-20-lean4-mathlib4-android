exec > /sdcard/Download/DSH-Go/termux-lean-result.txt 2>&1
set -x
uname -a
id
echo TERMUX_PREFIX=$PREFIX
echo HOME=$HOME
mkdir -p ~/lean-test && cd ~/lean-test
rm -rf toolchain
tar xzf /sdcard/Download/DSH-Go/patched-lean-toolchain.tar.gz
export LD_LIBRARY_PATH=$PWD/toolchain/lib/lean
./toolchain/bin/lean --version
printf '#eval (List.range 10).sum\n#check Nat.add_comm\n' > t.lean
./toolchain/bin/lean t.lean
echo EXIT_CODE=$?
echo TOOLCHAIN_TEST_DONE
