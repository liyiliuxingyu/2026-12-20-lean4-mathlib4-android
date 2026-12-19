#!/usr/bin/env bash
exec /usr/bin/clang-19 --target=aarch64-linux-android37 --sysroot=/root/android-sysroot/usr -fPIC -rtlib=compiler-rt -ffunction-sections -fdata-sections -fvisibility=hidden -I /root/lean-android-build/libuv/include "$@"
