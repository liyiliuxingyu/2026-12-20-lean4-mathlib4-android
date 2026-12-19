#!/usr/bin/env bash
# Cross-compile Lean 4.38.0-rc2 for aarch64 Android (bionic), stage1.
# Tested on Ubuntu 24.04 (proot on Android 15, aarch64) with clang-19 and an
# Android NDK sysroot. Adjust the paths below for your machine.
#
# Prerequisites (see docs/BUILD.md):
#   - Lean 4.38.0-rc2 host toolchain via elan (HOST_TC)
#   - lean4 source at tag v4.38.0-rc2 in $LEAN4_DIR
#   - libuv 1.53.0 and OpenSSL 3.5.0 source trees in $BUILD/libuv and $BUILD/openssl
#   - cadical 3.0.1 source tree in $BUILD/cadical
#   - leantar v0.1.22-pre3 aarch64-musl binary in $BUILD/leantar/
#   - Android sysroot in $ANDROID_SYSROOT with libandroid-spawn.a in
#     $ANDROID_SYSROOT/usr/lib/aarch64-linux-android/30
#   - Android toolchain file at $BUILD/toolchain/android.toolchain.cmake
#     (copy from build/toolchain/) and ndk-cc.sh at $BUILD/ndk-cc.sh
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
BUILD="${BUILD:-/root/lean-android-build}"
API="${API:-37}"
ANDROID_SYSROOT="${ANDROID_SYSROOT:-/root/android-sysroot}"
NDKBIN="${NDKBIN:-/root/ndk-fake/toolchains/llvm/prebuilt/linux-aarch64/bin}"
HOST_TC="${HOST_TC:-$HOME/.elan/toolchains/leanprover--lean4---v4.38.0-rc2}"
LEAN4_DIR="${LEAN4_DIR:-$BUILD/lean4}"
JOBS="${JOBS:-$(nproc)}"
TOOLCHAIN_FILE="${TOOLCHAIN_FILE:-$BUILD/toolchain/android.toolchain.cmake}"
NDK_CC="${NDK_CC:-$BUILD/ndk-cc.sh}"

say() { printf '\n==> %s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

[ -x "$NDKBIN/clang" ] || die "clang not found in $NDKBIN"
[ -x "$HOST_TC/bin/lean" ] || die "host Lean not found: $HOST_TC/bin/lean"
[ -d "$LEAN4_DIR/.git" ] || die "lean4 checkout not found: $LEAN4_DIR"
[ -f "$TOOLCHAIN_FILE" ] || die "toolchain file not found: $TOOLCHAIN_FILE"
[ -x "$NDK_CC" ] || die "ndk-cc.sh not found: $NDK_CC"

say "Applying Lean Patches"
for p in "$REPO"/build/patches/*.patch; do
  if git -C "$LEAN4_DIR" apply --reverse --check "$p" >/dev/null 2>&1; then
    echo "  already applied: $(basename "$p")"
  else
    git -C "$LEAN4_DIR" apply "$p"
    echo "  applied: $(basename "$p")"
  fi
done

say "Building libuv (static)"
if [ ! -f "$BUILD/libuv-build/libuv.a" ]; then
  cmake -S "$BUILD/libuv" -B "$BUILD/libuv-build" -G Ninja \
    -DCMAKE_TOOLCHAIN_FILE="$TOOLCHAIN_FILE" \
    -DCMAKE_MAKE_PROGRAM=/usr/bin/ninja \
    -DCMAKE_BUILD_TYPE=Release -DLIBUV_BUILD_TESTS=OFF -DBUILD_TESTING=OFF \
    > "$BUILD/libuv.log" 2>&1
  cmake --build "$BUILD/libuv-build" >> "$BUILD/libuv.log" 2>&1
fi

say "Building OpenSSL (static)"
if [ ! -f "$BUILD/openssl-install/lib/libcrypto.a" ]; then
  ( cd "$BUILD/openssl" && PATH="$NDKBIN:$PATH" ANDROID_NDK_ROOT="$BUILD/ndk-fake" \
    ./Configure android-arm64 -D__ANDROID_API__="$API" no-shared no-tests no-comp \
    --prefix="$BUILD/openssl-install" > "$BUILD/openssl.log" 2>&1 )
  ( cd "$BUILD/openssl" && PATH="$NDKBIN:$PATH" make -j"$JOBS" >> "$BUILD/openssl.log" 2>&1 )
  ( cd "$BUILD/openssl" && PATH="$NDKBIN:$PATH" make install_dev >> "$BUILD/openssl.log" 2>&1 )
fi

say "Writing libtool shim"
mkdir -p "$BUILD/shim"
cat > "$BUILD/shim/libtool" <<'EOF'
#!/usr/bin/env bash
AR=/usr/bin/llvm-ar
out=""; filelist=""
while [ $# -gt 0 ]; do
  case "$1" in
    -static) shift ;;
    -o) out="$2"; shift 2 ;;
    -filelist) filelist="$2"; shift 2 ;;
    *) shift ;;
  esac
done
rm -f "$out"
exec "$AR" rcs "$out" @"$filelist"
EOF
chmod +x "$BUILD/shim/libtool"

say "Seeding stage workspace"
rm -rf "$BUILD/stage"
mkdir -p "$BUILD/stage/leantar" "$BUILD/stage/cadical/src"
LEANTAR_BIN="$(ls "$BUILD"/leantar/leantar-v* 2>/dev/null | head -n1 || true)"
[ -n "$LEANTAR_BIN" ] || die "leantar binary not found in $BUILD/leantar"
cp -a "$LEANTAR_BIN" "$BUILD/stage/leantar/"
[ -d "$BUILD/cadical" ] || die "cadical source not found: $BUILD/cadical"
cp -a "$BUILD/cadical" "$BUILD/stage/cadical/src/cadical"

say "Configuring stage1 (cross)"
cmake -S "$LEAN4_DIR" -B "$BUILD/stage" \
  -DSTAGE1_PREV_STAGE="$HOST_TC" \
  -DCMAKE_TOOLCHAIN_FILE="$TOOLCHAIN_FILE" \
  -DCMAKE_MAKE_PROGRAM=/usr/bin/make \
  -DUSE_MIMALLOC=OFF \
  -DSTAGE1_CMAKE_BUILD_TYPE=Release \
  -DSTAGE1_LIBUV_LIB="$BUILD/libuv-build/libuv.a" \
  -DSTAGE1_LIBUV_INCLUDE_DIR="$BUILD/libuv/include" \
  -DSTAGE1_LEAN_CC_EXE="$NDK_CC" \
  -DSTAGE1_OPENSSL_ROOT_DIR="$BUILD/openssl-install" \
  -DSTAGE1_OPENSSL_USE_STATIC_LIBS=ON \
  -DSTAGE1_OPENSSL_CRYPTO_LIBRARY="$BUILD/openssl-install/lib/libcrypto.a" \
  -DSTAGE1_OPENSSL_SSL_LIBRARY="$BUILD/openssl-install/lib/libssl.a" \
  -DSTAGE1_OPENSSL_INCLUDE_DIR="$BUILD/openssl-install/include" \
  -DSTAGE1_LEANC_EXTRA_CC_FLAGS="--target=aarch64-linux-android$API --sysroot=$ANDROID_SYSROOT/usr -fPIC -ffunction-sections -fdata-sections -fvisibility=hidden -I$BUILD/libuv/include" \
  -DSTAGE1_LEAN_EXTRA_LINKER_FLAGS="-Wl,--gc-sections -Wl,--allow-shlib-undefined" \
  > "$BUILD/configure.log" 2>&1

say "Building stage1 (long)"
if ! ( cd "$BUILD/stage" && PATH="$BUILD/shim:$PATH" make stage1 -j"$JOBS" ) > "$BUILD/build.log" 2>&1; then
  tail -n 60 "$BUILD/build.log" >&2
  die "stage1 build failed; see $BUILD/build.log"
fi
ls -la "$BUILD/stage/stage1/bin/lean" "$BUILD/stage/stage1/lib/lean/libleanshared.so"
echo "done: $BUILD/stage/stage1"
