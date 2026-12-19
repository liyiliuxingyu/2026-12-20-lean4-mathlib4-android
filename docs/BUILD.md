# 交叉编译与打包

下面记录在本机（Android 15 上的 Ubuntu 24.04 proot，aarch64）成功构建
Lean 4.38.0-rc2（aarch64-linux-android，bionic）+ mathlib4 的过程。
工具链不运行在 proot 里；**编译主机**是 proot Ubuntu，**目标**是 Android bionic。

## 环境与版本

- 主机工具链：`elan` 安装的 `leanprover/lean4:v4.38.0-rc2`（aarch64-unknown-linux-gnu）
- 目标：`aarch64-linux-android`（bionic），编译目标 API 37，sysroot 使用 API 30 的库目录
- 编译器：Ubuntu clang-19 / lld（`/usr/bin/clang-19` 等）
- 依赖源码：libuv 1.53.0、OpenSSL 3.5.0、CaDiCaL 3.0.1
- `leantar-v0.1.22-pre3-aarch64-unknown-linux-musl`
- 目录假设（脚本默认值，可在环境变量中改）：
  - `BUILD=/root/lean-android-build`
  - Lean 源码：`$BUILD/lean4`（tag `v4.38.0-rc2`）
  - Android sysroot：`/root/android-sysroot`，NDK 工具目录：`/root/ndk-fake`
  - mathlib4：`/root/workspace/lean-mathlib/mathlib4`

## 1. 准备主机工具链

```sh
~/.elan/bin/elan toolchain install leanprover/lean4:v4.38.0-rc2
git clone https://github.com/leanprover/lean4.git /root/lean-android-build/lean4
cd /root/lean-android-build/lean4 && git checkout v4.38.0-rc2
```

## 2. 应用 Lean 补丁

`build/patches/` 中有两个补丁（`build/build-lean.sh` 会自动应用）：

- `0001-runtime-object-mte.patch`：修复 `src/runtime/object.cpp` 中对象头指针打包在
  ARM MTE/HWASAN 下的崩溃（对应 lean4#13113）。bionic/ColorOS 真机必需，否则 `lean` 会异常退出。
- `0002-stdlib-make-cc-and-links.patch`：
  - 支持 `LEAN_CC_EXE`，让交叉编译时 stdlib 的 C 代码用 Android clang 编译；
  - 修正 `lake` / `leanchecker` 的链接（bionic 下需整库链接 `libLake.a`、`libLeanExport.a`），
    并生成去掉 `LeanExport.c.o.export` 的 `libLeanExport-nomain.a`，避免 `main`/`run_main` 重复定义；
  - 生成归档时使用 `/usr/bin/llvm-ar`（生成的 `stdlib.make` 中 `CMAKE_AR` 未定义）。

```sh
cd /root/lean-android-build/lean4
git apply /path/to/repo/build/patches/0001-runtime-object-mte.patch
git apply /path/to/repo/build/patches/0002-stdlib-make-cc-and-links.patch
```

## 3. 准备 Android 依赖

1. 准备 Android NDK 风格的工具链和 sysroot（本机为 clang-19 + `/root/android-sysroot`，
   包含 `usr/lib/aarch64-linux-android/30` 下的 bionic 库）。
2. 交叉编译 bionic 版 `libuv` 与 `OpenSSL`（静态库），分别放在
   `$BUILD/libuv-build/libuv.a`、`$BUILD/openssl-install/`。
3. 编译 `libandroid-spawn`，放到 sysroot 的 `usr/lib/aarch64-linux-android/30/libandroid-spawn.a`：
   ```sh
   clang++-19 --target=aarch64-linux-android37 --sysroot=/root/android-sysroot \
     -fPIC -I.build/libandroid-spawn -c build/libandroid-spawn/posix_spawn.cpp -o posix_spawn.o
   llvm-ar rcs /root/android-sysroot/usr/lib/aarch64-linux-android/30/libandroid-spawn.a posix_spawn.o
   ```
4. 准备 `$BUILD/cadical`（3.0.1）、`$BUILD/leantar/leantar-v0.1.22-pre3-aarch64-unknown-linux-musl`。
5. 复制/修改工具链文件：
   ```sh
   mkdir -p $BUILD/toolchain
   cp build/toolchain/android.toolchain.cmake $BUILD/toolchain/
   cp build/ndk-cc.sh $BUILD/
   # 按实际路径修改这两个文件里的 /root/android-sysroot、/root/ndk-fake 等路径
   ```

## 4. 构建 stage1 工具链

```sh
JOBS=$(nproc) build/build-lean.sh
```

脚本会：构建 libuv/OpenSSL、生成 libtool shim、配置 CMake（`STAGE1_PREV_STAGE` 指向
官方 rc2 主机工具链，`-DUSE_MIMALLOC=OFF`，指定 Android sysroot/C 编译器/链接选项），
然后 `make stage1`。第一次构建耗时较长（本机在 8 核上约一小时量级）。

关键点：`STAGE1_PREV_STAGE` 必须使用同版本官方 rc2 工具链；官方 rc2 的 `.olean` 读取会检查
githash，而 `src/Lean/Elab` 在本版本有变更，旧版本 olean 无法混用。升级 Lean 时先清理旧 stdlib：

```sh
make -C $BUILD/stage/stage1 clean-stdlib
```

检查构建结果：

- `$BUILD/stage/stage1/bin/lean`、`bin/lake`、`bin/leanchecker` 等存在
- `$BUILD/stage/stage1/lib/lean` 下应有 2890 个 `.olean`（含 `.olean.server/.private/.ir/.sig`）
- `Init.olean` 头：version `5`，版本串 `4.38.0-rc2`，githash `f0762daa...`

`lake`/`leanchecker` 链接如果出现 `duplicate symbol: main`，检查 `stdlib.make` 中
`libLeanExport-nomain.a` 规则是否真的删除了 `LeanExport.c.o.export`；必须先删除旧的该归档再重链：

```sh
cd $BUILD/stage/stage1
rm -f lib/lean/libLeanExport-nomain.a
make -f stdlib.make -j8 lake leanchecker
```

## 5. 准备 mathlib4 缓存

```sh
MATHLIB_DIR=/root/workspace/lean-mathlib/mathlib4 build/fetch-mathlib.sh
```

此时 mathlib4 master 的 `lean-toolchain` 为 `v4.38.0-rc2`。`lake exe cache get` 获取 Mathlib
源码对应的 olean（本机下载了 9229 个文件，约 6.5 GB 解压后；`.lake` 总计约 8.1 GB）；
`lake build` 会补齐 batteries/aesop 等依赖与本地缓存中缺的文件。

## 6. 打包给 Termux

仓库中的 `build/package-termux.sh` 使用 GNU tar 的绝对路径变换，把以下内容放入归档的 `lean4/`：

- `termux/` → `lean4/`（`bin/lean`、`bin/lake`、`env.sh`、`test/`、`README.md`、`VERSION.txt`）
- `$STAGE1`（`bin`、`lib/lean`、`include`、`share`）→ `lean4/toolchain/`
- mathlib4 仓库（排除 `.git` 和 `.lake/build/bin` 中的宿主 `cache` 可执行文件）→ `lean4/mathlib4/`

```sh
BUILD=/root/lean-android-build \
STAGE1=/root/lean-android-build/stage/stage1 \
MATHLIB_DIR=/root/workspace/lean-mathlib/mathlib4 \
OUT=/sdcard/Download/DSH-Go/lean4-termux.tar.gz \
build/package-termux.sh
```

本机产物：`/sdcard/Download/DSH-Go/lean4-termux.tar.gz`，大小 3,830,644,643 字节，
SHA-256 `2410b6dcb82de5f6c54a73f4640bafc7da133e9126a1e33eeab26e647ec7eb10`。

## 7. 在 Termux 中安装

把 tar 放到 `/sdcard/Download/DSH-Go/`，在 Termux 执行 `termux/termux-install-lean4.sh`。
更详细的目录、脚本和结果见 [TERMUX.md](TERMUX.md)。

## 已知问题

- 在 Android 上 `lean` 不能直接运行 glibc 的官方 Linux 包（bionic 与 glibc ABI 不同），必须交叉编译；
  `elan`/预编译包原生不支持 `aarch64-unknown-linux-android`。
- 生成的 `stdlib.make` 中 `CMAKE_AR` 变量为空，补丁改为显式 `/usr/bin/llvm-ar`。
- `lake` 的完整工程依赖工作流未在真机完整测试；本仓库验证的是 `lean` 直接编译（`LEAN_PATH` 指向 olean）。
