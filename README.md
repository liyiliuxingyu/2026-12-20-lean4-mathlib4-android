# 2026-12-20-lean4-mathlib4-android

> **2026-12-28 更新：Rust App 已在 PFZM10 真机验证通过（UI 黑屏根因已定位并修复）；最终包 3.0 GB，首次启动资源释放约 22 s + mathlib4 预热约 50 s。**
>
> **下载**：[GitHub Release v5.1-rust-4.39](https://github.com/liyiliuxingyu/2026-12-20-lean4-mathlib4-android/releases/tag/v5.1-rust-4.39)（最终 APK 45 个 64 MiB 分卷 + SHA256SUMS + dev-build17.apk；合并与安装见 `docs/release-4.39.md`）。
>
> **2026-12-27 更新：当前 App 已重写为纯 Rust（eframe/egui + NativeActivity，无 Java/Kotlin/Gradle），
> 使用 Lean 4.39.0-nightly-2026-12-17 + 本地 \`C:\\apps\\mathlib4\` 预编译 olean，
> 常驻 \`lean --server\` LSP，并新增悬停提示、补全、错误波浪线、1,865 条官方符号缩写与分类符号面板、
> Lean/Mathlib 函数浏览器与 Noto 中文字体。**
> 源码、构建与实测说明见 [rust-app/README.md](rust-app/README.md)；
> 旧的 Java 编辑器在 [android-app/](android-app/) 仅作历史保留。
>
> 4.39 工具链与 oleans 不提交 Git（数 GB）；完整 APK 约 3.2 GB，本地构建方式见 rust-app/README.md。

日期：2026-12-20

在 Android 手机（aarch64，Android 15）上**原生**运行 Lean 4 + mathlib4 的工程记录：
工具链直接编译为 Android bionic（不需要 proot / Ubuntu / elan），可以在 Termux 里编译 Lean 文件并 `import Mathlib`。
另外包含一个基于同一套 bionic 工具链的 Android 编辑器 App（Lean4 Android）的源码与构建说明。

## 版本与验证状态

| 组件 | 版本 / 提交 | 状态 |
| --- | --- | --- |
| Lean | **v4.38.0-rc2**，commit `f0762daa887268d43a6198ba4c4eed7f8e3ad59b` | Termux 原生 bionic 构建完成，编译验证通过 |
| mathlib4 | `master`，commit `094c6c4dd69cbfc98c60cc6559c824c4b975888f`（2026-12-19） | olean 缓存加载验证通过，完整 `import Mathlib` 编译通过 |
| Lean4 Android APK（旧 Java 版） | v3.2，Lean 4.38.0-rc1 + mathlib4 `38b052b` | 源码在 `android-app/`；历史版本，约 3.19 GB，未上传 |
| **Lean4 Android App（Rust，当前）** | v5.1，Lean **4.39.0-nightly-2026-12-17**（`9afc056e`）+ 本地 mathlib4 oleans（9,247 模块） | 常驻 LSP / 增量编译 / hover / 补全 / 函数浏览器 / 符号输入；**2026-12-28 真机验证通过**（黑屏根因已修复），详见 `rust-app/README.md` 与 `docs/rust-app-verification.md` |

说明：Termux 侧 mathlib4 master 的 `lean-toolchain` 指定 `leanprover/lean4:v4.38.0-rc2`，所以 Termux 采用这个配套版本。
当前 Rust App 使用本地 `C:\apps\lean`（4.39.0-nightly-2026-12-17）与 `C:\apps\mathlib4` 的匹配 oleans，见 [rust-app/README.md](rust-app/README.md)。

### 真机验证结果

环境：Android 15，Termux 0.118.0，aarch64，安装位置 `~/lean4`。

```text
$ lean --version
Lean (version 4.38.0, aarch64-unknown-linux-android30, commit f0762daa887268d43a6198ba4c4eed7f8e3ad59b, Release)
$ lake --version
Lake version 5.0.0-src+f0762da (Lean version 4.38.0)
```

- `termux/test/basic.lean`：exit 0，18.630 s，输出 `#eval (List.range 10).sum = 45`
- `termux/test/medium.lean`：exit 0，16.268 s，`#check Real.sin_sq_add_cos_sq` 与 `ring` 均通过
- `termux/test/demo.lean`：exit 0，1m32.401 s，完整 `import Mathlib` 通过，输出 `45`

注：`lean --version` 显示 `4.38.0` 是因为本构建使用上游 CMake 默认 version 字符串；commit `f0762daa` 即 tag `v4.38.0-rc2`。
标准库 olean 头内写入的版本串为 `4.38.0-rc2`、githash 为 `f0762daa...`。

完整验证日志在 [docs/verification](docs/verification/)。

## 仓库结构

```text
termux/         Termux 端文件：env.sh、lean/lake 包装脚本、安装与测试脚本、测试用的 Lean 文件
build/          Lean 交叉编译脚本、依赖 shim、Android toolchain 文件与补丁
  patches/      Lean 源码补丁（MTE/指针打包修复、LEAN_CC/lake 链接修复）
  libandroid-spawn/  bionic 下 posix_spawn 兼容层源码
android-app/    Lean4 Android APK 的 Java 源码、AndroidManifest 与小工具
docs/           构建/终端/APK/验证文档，以及 rc1 阶段的历史资料
```

## Termux 使用

安装完成后（本机已安装到 `~/lean4`）：

```sh
. ~/lean4/env.sh        # 新开 Termux 会自动加载（已写入 ~/.zshrc 和 ~/.bashrc）
lean --version
lean ~/lean4/test/basic.lean
lean ~/lean4/test/medium.lean
lean ~/lean4/test/demo.lean
```

`~/lean4/bin/lean` 会自动设置 `LD_LIBRARY_PATH`，并把 mathlib4 及其依赖的 olean 目录加入 `LEAN_PATH`，
因此任意 `.lean` 文件里可直接 `import Mathlib`。

prebuilt 安装包（约 3.6 GB）没有放进 Git 仓库，本机上位于：

- `/sdcard/Download/DSH-Go/lean4-termux.tar.gz`
- SHA-256：`2410b6dcb82de5f6c54a73f4640bafc7da133e9126a1e33eeab26e647ec7eb10`

从源码复现的过程见 [docs/TERMUX.md](docs/TERMUX.md) 与 [docs/BUILD.md](docs/BUILD.md)。

## 构建

交叉编译脚本在 `build/`，前置条件和步骤见 [docs/BUILD.md](docs/BUILD.md)。
核心脚本：

- `build/build-lean.sh`：编译 bionic aarch64 Lean 工具链（stage1）
- `build/fetch-mathlib.sh`：拉取 mathlib4 master 并获取/构建 olean 缓存
- `build/package-termux.sh`：打包 `lean4-termux.tar.gz`
- `build/assemble-android.sh`：整理给 Android shell / APK assets 使用的扁平目录

## Lean4 Android APK

- **当前版本**（`rust-app/`）：纯 Rust + NativeActivity，无 Java/Kotlin/Gradle/DEX；eframe/egui 界面，
  常驻 `lean --server`（LSP），内置 4.39 工具链与本地 mathlib4 oleans。首次启动预热 mathlib4 约 1 分钟，
  之后增量编译；保持前台/进程常驻可复用已预热的 LSP；ColorOS 回收后重开会重新预热。
  详见 [rust-app/README.md](rust-app/README.md)。
- **旧版**（`android-app/`，Java，无 Gradle）：WebView 风格的轻量原生编辑器，历史资料见 [docs/APK.md](docs/APK.md)。
- 完整 APK 约 3.2 GB（debug 签名），超过 GitHub 文件限制，未上传；本机构建产物在
  `lean4-mathlib4-android/rust-app/build/`。

## 已知限制（Rust App 见 rust-app/README.md 的“已知限制”一节）

- 完整 `import Mathlib` 内存占用很大：本机首次加载约 1 分 32 秒，期间系统可能回收后台应用；
  建议只按需 `import Mathlib.xxx`，或在显存/内存充足的设备上使用。
- `lake` 二进制已构建并验证 `lake --version`，但还没有完整测试用 Lake 工程依赖 mathlib4 的构建流程。
- APK 使用较早的 rc1 工具链与 mathlib4 `38b052b`；Termux 版本使用 rc2 + `094c6c4`。
- 未包含数 GB 的预编译产物和上游 Lean/mathlib4 源码树；版本与获取方式见文档。

## 第三方组件与许可

Lean 4 与 mathlib4 为 Apache-2.0；libuv 为 MIT；OpenSSL 为 Apache-2.0；cadical 为 MIT；
leantar 来自 leanprover 生态；libandroid-spawn 来自 Termux（BSD-2-Clause）。详见 [NOTICE.md](NOTICE.md)。
