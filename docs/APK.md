# Lean4 Android APK（源码与构建说明）

> **注意（2026-12-27）**：当前 App 是 `rust-app/` 下的纯 Rust NativeActivity 版本（Lean 4.39 nightly +
> 本地 mathlib4 oleans，常驻 LSP、hover/补全/函数浏览器/符号输入/画中画保活），见 [rust-app/README.md](../rust-app/README.md)。
> 本文档描述的是 `android-app/` 中保留的旧版 Java 编辑器（Lean 4.38.0-rc1），仅作历史资料。

`android-app/` 是 Android 上直接运行 Lean 的轻量原生编辑器（应用名 **Lean4 Android**，包名
`com.leanandroid.runner`，`versionName 3.2`）。它不依赖 WebView 或网络，内置 bionic 版 Lean 工具链与
mathlib4 的 olean 资源。

## 源码

- `src/com/leanandroid/runner/MainActivity.java`：全部界面与逻辑。纯 Java + Android 原生 View，
  包括 Lean 输入框、特殊符号栏、消息/输出区、约 1.2 秒防抖的自动编译（`lean-worker` 线程），
  以及首次启动时从 APK `assets/` 复制预置数据到应用私有目录的逻辑。
- `src/com/leanandroid/runner/PrepService.java`：低优先级前台服务，启动时显示『正在准备 mathlib4 数据…』通知。
- `src/com/leanandroid/runner/RunReceiver.java`：接收 `com.leanandroid.runner.RUN` 广播并打开编辑器（autorun）。
- `AndroidManifest.xml`：`minSdkVersion 30`、`targetSdkVersion 28`（与 Termux 一致，允许从应用数据目录执行可执行文件），
  声明 `allowNativeHeapPointerTagging="false"`。
- `tools/no_mte.c`：小工具，通过 `prctl(PR_SET_TAGGED_ADDR_CTRL, 0)` 关闭当前进程的 MTE 标签后 exec 目标程序；
  仅作为调试/兼容辅助，正式运行时使用打过 MTE 补丁的 `lean`。

## 内置资源（不在仓库中）

APK 的 `assets/` 非常大，未放入 Git 仓库：

```text
assets/
├── fonts/JuliaMono-Regular.ttf
├── toolchain/                 bionic 版 Lean 工具链（Lean 4.38.0-rc1, commit 4b0b4e96）
│                             完整 Init/Std/Lake 标准库（.olean/.olean.server/.private/.ir/.sig 等）
└── mathlib/                   mathlib4 master（commit 38b052b）的 olean 缓存与依赖（约 46k 个文件）
```

首次启动时复制到应用私有目录（支持续传，完成后写 `mathlib/.complete`）。

## 功能要点

- 实时编译：编辑后约 1.2 秒防抖运行 Lean，顶栏显示 通过/错误数/耗时。
- Lean 特殊符号栏（∀∃→↔λℕℝ⊆⟨⟩⊢ 等 80+ 个符号），点击插入光标处。
- 使用 JuliaMono 字体；界面仿 live.lean-lang.org（λ Lean Live 风格）。
- 示例代码、清空/恢复示例按钮、可选择的输出区。

## 关键修复（与 Lean 工具链有关）

1. **MTE 兼容**：`src/runtime/object.cpp` 中删除对象头指针打包的工作队列，改用 `std::vector`
   （上限指针截断问题，对应 lean4#13113）；否则在启用 MTE 的 ColorOS/Android 上会崩溃。
2. **标准库资产完整**：`Init/Std/Lake` 的全部子模块（含 `.olean.server`、`.olean.private`、`.ir`、`.sig`）
   都要进入 assets；只拷贝顶层 `Init.olean` 会导致 `failed to open file '.../Init.olean.server'`。
3. **targetSdk 28**：使应用可以从自己的数据目录执行 `lean`。

## 构建与产物

原构建在 Ubuntu 主机上用 `android.jar`、`javac`、D8 和 `apksigner` 完成（debug 签名），
把 `assets/` 与编译后的 `classes.dex` 一起打包，源码目录没有 Gradle 脚本。
预编译 APK 约 3.19 GB，本机路径 `/sdcard/Download/DSH-Go/lean4-android.apk`，**未上传 GitHub**（超过单文件限制）。

### 构建脚本

[`android-app/scripts/build-apk.sh`](../android-app/scripts/build-apk.sh) 把上述步骤脚本化：

```bash
chmod +x android-app/scripts/build-apk.sh
ANDROID_JAR=/path/android.jar \
BUILD_TOOLS=/path/android-14 \          # 解压后的 build-tools（含 aapt2、lib/d8.jar、lib/apksigner.jar）
TOOLCHAIN_DIR=/path/toolchain \         # build/assemble-android.sh 产出的 bionic 工具链
MATHLIB_DIR=/path/mathlib4/.lake/build/lib/lean \
FONT=/path/JuliaMono-Regular.ttf \
WORK_DIR=/tmp/apk-out \
  android-app/scripts/build-apk.sh
```

- 脚本会校验 `Init/Std/Lake` 完整标准库和 mathlib 的 `.olean/.private/.server/.ir/.sig` 文件并按目录结构放入 `assets/`，再编译 dex、打包、debug 签名并校验；
- 也可以先准备好 `ASSETS_DIR`（包含 `toolchain/`、`mathlib/`、`fonts/`）直接传给脚本跳过暂存；
- 没有 Android SDK 的主机可用 `AAPT2='qemu-x86_64-static -L /x86root /path/aapt2'` 之类的包装命令；
- 缺少 `FONT` 时回退系统 monospace（仍能构建）。

## 当前状态与限制

- APK 使用 Lean **4.38.0-rc1** 与 mathlib4 `38b052b`；仓库中 Termux 版本使用更新后的
  Lean 4.38.0-rc2 与 mathlib4 `094c6c4`。
- 依据当时的开发记录，APK 已在真机安装，但应用内的完整编译验证没有完成并记录（Shizuku 当时已停止）；
  工具链本身的 `lean --version` 与 Termux 编译验证见 [VERIFICATION.md](VERIFICATION.md)。
- 应用内资源复制发生在主线程之外，但在低内存设备上首次启动复制大量文件仍可能较慢。