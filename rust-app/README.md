# Lean Live — 纯 Rust NativeActivity App（Lean 4.39 nightly + 本地 mathlib4）

`rust-app/` 是一个**没有 Java/Kotlin/Gradle/DEX** 的 Android 应用（`android:hasCode="false"`，入口为 `android.app.NativeActivity`）：
界面用 eframe/egui（glow OpenGL），引擎是一个常驻的 `lean --server`（LSP）进程。
它使用本机 `C:\apps\lean` 的 **Lean 4.39.0-nightly-2026-12-17**（commit `9afc056e...`）工具链与
`C:\apps\mathlib4` 的预编译 olean（9,247 个模块 / 46,235 个产物，约 6.25 GB），整套资源打进一个约 3.2 GB 的安装包里离线运行。

> 旧版 Java 编辑器在 `android-app/`，仅作历史保留；当前版本完全在 `rust-app/`。

## 功能

- **常驻 Lean LSP**：`lean --server` 只启动一次，mathlib4 预热一次；之后每次编辑用 `textDocument/didChange` 做增量编译（不再 didClose/didOpen 重载 Mathlib）。
- **VS Code 式提示**：
  - 悬停/点按函数名 → `textDocument/hover` 显示签名与文档（自动查询 + “提示”按钮/错误跳转）；
  - 输入时自动弹出补全（`textDocument/completion`），支持 `Real.sin`、`Nat.add_comm` 等命名空间补全；
  - 错误/警告在编辑器内红色/黄色下划线，并在“消息”卡片顶部给出可点按跳转的问题条；
  - 轻量 Lean 语法高亮（关键字/注释/字符串/数字/`#` 命令）。
- **完整符号输入**：
  - 官方 VS Code Lean 4 unicode-input 表 **1,865 条** `\` 缩写（`\to`、`\forall`、`\R`、`\<=`、`\=>`…），空格/回车确认；也支持前缀自动替换（`\alp7` → `α7`）；
  - 15 个中文分类、479 个符号的点按面板（常用/逻辑/箭头/关系/集合/数论/代数/分析/拓扑/范畴论/希腊字母/上下标/黑板体/括号/其他）；
  - 输入 `\` 时弹出缩写候选项（egui CompletionPopup，可点选）。
- **Lean / Mathlib 函数浏览器**：离线索引约 34 万条声明（名称、种类、模块、行号、签名、文档），可按名称/命名空间子串搜索，查看签名和文档，一键插入名称或 `#check`。
- **字体**：JuliaMono（代码/数学）+ Noto Sans Math + Noto Sans SC（完整中文，OFL）；GB2312 6763 字与全部 UI/符号覆盖率 100%，不再出现乱码方框。`NotoSansSC-Regular.ttf` 由 Noto Sans SC 可变字体在 wght=400 实例化的 TrueType 版（10.6 MB）；同目录也保留字体组交付的 CFF OTF（8.3 MB）与 1.85 MB 的 OFL 子集 `ui-cjk.ttf` 作为嵌入回退。注意：epaint 0.38 的文本栈实际是 harfrust + skrifa + vello（并非 ab_glyph；ab_glyph 只经 sctk-adwaita 用于 Wayland），TTF/CFF 均受支持；TTF 切换不是黑屏的已证实修复（见 `docs/rust-app-ui-audit.md`）。
- **画中画后台保活（实验代码，当前版本未启用）**：`src/pip.rs` 实现了纯 Rust JNI 自动进入画中画（需 Android 12+）；但本机 ColorOS 已有视频画中画时会冲突，且 JNI 调用在真机上导致过窗口异常，因此当前版本已关闭该功能并从清单移除 `supportsPictureInPicture`，App 以“保持前台 + 进程常驻”方式复用已预热的 LSP。
- **其它**：编辑内容自动保存到 `files/last.lean`（若上次代码含 `import Mathlib`，重启后恢复）；约 1.1 秒防抖自动编译 + “运行”立即编译；示例/清空。

## 启动预热与“每次都重新加载”问题

打开 App 时默认代码是 `import Mathlib ...`，App 启动后立即在后台启动 `lean --server` 并预热；在真机上
**完整 `import Mathlib` 冷启动约 50–60 秒**（rc1 4.38 实测 59.41 s；4.39 最终包实测：资源释放 21.9 s + 预热 49.73 s，进程启动到就绪 71.7 s；数据已释放时重开预热 52.13 s），之后增量编译仅 0.3–0.4 s。
**只要 App 进程不被系统回收，Lean 服务与已加载的 mathlib4 一直常驻**，重新回到 App 不需要重新预热。

为什么不能“秒开”？我们实测并阅读了 Lean 4.39 的增量快照（`--incr-header-save` / `--incr-load`）：

1. **上游 bug**：[leanprover/lean4#17500](https://github.com/leanprover/lean4/issues/17500)（2026-12-25 报告，仍 open）。Lean 用模块名的哈希生成虚拟基址；`import Mathlib` 的 9,247 个模块 / 46,235 个产物里必然出现地址区间重叠。本地 mathlib4 静态扫描出 **1 对重叠**，正是 issue 里的同一对：
   `Mathlib.Dynamics.Ergodic.MeasurePreserving`（`.olean.private`）与 `Mathlib.Tactic.Inclusion.Extension.IntervalDyadicReal.Series`（`.olean`）。快照加载时 `region_reader` 会因重叠直接报错（我们在 4.38 设备上复现过，并在 4.39 host 二进制上用最小例子复现；不重叠的对照例子可正常加载）。
2. 即使上游修复该 bug，**4.39 的 `lean --server` 目前根本不转发 `--incr-load`**（`Shell.lean` 只把 incr 参数传给 frontend 模式；见 `artifacts/snapshot-research/REPORT.md`），所以快照无法加速常驻 LSP。
3. 因此在当前版本，唯一可靠做法是**保持进程存活**：首次打开 App 等约 1 分钟（期间请保持前台）；之后不要划掉 App / 重启，回到 App 直接是“已就绪”；ColorOS 的 `o-kill(4008) kill-res` 会在切到其他应用后回收后台进程，一旦被回收，下次打开会重新预热一次。
4. 画中画保活（`src/pip.rs`）是纯 Rust 能做到的尝试，但本机测试中与已有视频画中画冲突、JNI 曾触发窗口黑屏，因此**默认关闭**；若需要真正的后台常驻，标准方案是 Java/Kotlin 前台服务（与“纯 Rust、无 Java”约束冲突，未采用）。

## 构建

### 前置

- Rust 1.100（`C:\apps\rust`）、`cargo-ndk` 4.x、Android NDK r30、build-tools 37.0、platform 37.2、JDK 21；
- 本机工具链位于 `..\toolchain\android`；
- 4.39 Android 工具链由 `.github/workflows/build-android-nightly-toolchain.yml` 在 GitHub Actions 交叉编译（NDK r30 + host Lean 4.39 nightly；含 libuv/OpenSSL/CaDiCaL、`free_sized` 补丁、`libc++_shared.so`）；
- mathlib4 oleans 来自 `C:\apps\mathlib4\.lake\build\lib\lean`（5 种扩展：`.olean/.olean.private/.olean.server/.ir/.sig`）+ 7 个依赖包；
- 字体 `NotoSansSC-Regular.otf`、`NotoSansMath-Regular.ttf`（OFL，许可证在 `assets/fonts/`）；
- `decls.tsv`（341,190 条，73.8 MiB）由 `scripts/build_decl_index.py` 从本地 `C:\apps\mathlib4` 与 `C:\apps\lean\src\lean` 源码生成（不 import Mathlib，4 GB 内存主机约 5 分钟可跑）；该文件已被 `.gitignore` 排除，构建完整 APK 前需先生成或放到 `rust-app/assets/`。

### 命令

```powershell
# 1) （可选）重新生成函数索引（约 5 分钟）
python scripts\build_decl_index.py --out assets\decls.tsv

# 2) 编译 .so（release，thin LTO；2 核机器约 6–8 分钟）
powershell -ExecutionPolicy Bypass -File scripts\build_local.ps1 -Task build

# 3) 开发 shell 包（只含字体/TSV 小资源，复用手机上已释放的 toolchain/mathlib）
powershell -ExecutionPolicy Bypass -File scripts\build_local.ps1 -Task dev-apk

# 4) 完整 4.39 APK（需要先准备 assets-nightly: toolchain/ + mathlib/，或放到任意目录并用 -AssetsDir 指定）
powershell -ExecutionPolicy Bypass -File scripts\build_local.ps1 -Task full-apk
```

手动等价命令：

```powershell
$env:RUSTUP_HOME='C:\apps\rust\rustup'; $env:CARGO_HOME='C:\apps\rust\cargo'; $env:PATH='C:\apps\rust\cargo\bin;'+$env:PATH
$env:TMP='...\adb\artifacts\tmp'; $env:TEMP=$env:TMP; $env:TMPDIR=$env:TMP
$env:ANDROID_NDK_HOME='...\adb\toolchain\android\ndk\android-ndk-r30'
cargo ndk -t arm64-v8a -P 30 build --release
python scripts\pack_apk.py --so target\aarch64-linux-android\release\liblean4_android.so `
  --assets-dir ..\..\assets-nightly --overlay-dir assets --skip-verify `
  --out build\lean4-android-4.39-rust.apk
```

`pack_apk.py` 只使用 aapt2 / zip / zipalign / apksigner（无 Gradle、无 javac、无 D8），把 Rust `.so` 与 assets 打入 APK，并生成 `assets/rust_assets.tsv` 供 NDK AAssetManager 释放资源。

调试签名 keystore 不提交：

```powershell
keytool -genkeypair -keystore keystore\debug.keystore -alias androiddebugkey -keyalg RSA -keysize 2048 `
  -validity 10000 -storepass android -keypass android -dname 'CN=Android Debug,O=Android,C=US'
```

### 准备 assets-nightly（不提交 Git）

```text
assets-nightly/
├── toolchain/     # 4.39 Android 工具链（bin/lean, lib/lean/*.so, lib/lean/*.olean, ...）
└── mathlib/
    ├── olean/     # C:\apps\mathlib4\.lake\build\lib\lean 下 5 种扩展
    └── deps/<pkg>/  # LeanSearchClient, Qq, aesop, batteries, importGraph, plausible, proofwidgets
```

## 从零复现（4.39 nightly + 本地 mathlib4）

1. **工具链**：GitHub Actions run `52095248925` 的 artifact `lean4-rc2-android-toolchain`（artifact id `17971895246`，命名沿用 rc2，实际内容为 4.39）
   - zip 719,886,494 B，sha256 `57e4bd2b4431e5220ce1d7b52a0f31a1c67be2481b888722fbb1e3e1812fb3a7`；zip 内是 `lean4-rc2-android-toolchain.tar.zst`，解压出 `bin/` + `lib/`（14,446 文件，2.84 GB）到 `artifacts/nightly-toolchain`。
   - 工作流：`.github/workflows/build-android-nightly-toolchain.yml`（NDK r30 + host Lean 4.39 nightly；补丁 `0001`/`0002` + `free_sized` 兼容；交叉编译 libuv/OpenSSL/CaDiCaL）。
2. **mathlib4 oleans**：`C:\apps\mathlib4`（`lean-toolchain` = `leanprover/lean4:nightly-2026-12-17`）。取 `.lake\build\lib\lean` 下 5 种后缀：`.olean`、`.olean.private`、`.olean.server`、`.ir`、`.sig`，以及 7 个依赖包（aesop、batteries、importGraph、LeanSearchClient、plausible、proofwidgets、Qq；`Cli` 无 olean，跳过）。共 44,100 + 2,135 个文件（6.25 + 0.29 GB）。
3. **函数索引**：在 `rust-app` 目录运行 `python scripts\build_decl_index.py --out assets\decls.tsv`（约 5 分钟；产物 341,190 行 / 77,365,459 B，sha256 `e735f9a3db0a0424dc3963cff0b2447abbd7253d357c9ea7f8e7bcc7ff292e05`；未入 Git）。
4. **暂存 assets-nightly**：`python scripts\stage_assets.py`（默认读取 `artifacts\nightly-toolchain`、`C:\apps\mathlib4`，硬链接到 `assets-nightly`；`--verify-only` 只校验，`--clean --copy` 全量复制重建）。脚本会校验 `Init.olean` 与 `Mathlib.olean` 头为 `4.39.0-nightly-2026-12-17` / `9afc056e21744a3cefba1dc459201b4f3e881c72` 以及 14,446 / 44,100 / 2,135 的文件数。
5. **编译 + 打包**：见上面“命令”。最终 APK 的 sha256 与验证状态见“当前构建状态”与 `docs/rust-app-verification.md`。

6. **兜底基础包（旧 UI，可选）**：旧 build7 的 `LEAN_PATH` 只含 `toolchain/lib/lean` 与 `mathlib/olean`（不扫描 `mathlib/deps`），所以兜底包要把依赖 olean 合并进 `mathlib/olean`：
   - `python scripts\stage_assets.py --merge-deps --out ..\..\assets-basic-merged`（硬链接生成 toolchain 14,446 + `mathlib/olean` 46,235 + `COMMIT.txt`；不生成 `mathlib/deps`）；
   - `python scripts\pack_apk.py --so <build7 so> --assets-dir ..\..\assets-basic-merged --sevenzip --skip-verify --work build\apk-pack-basic2 --out build\lean4-android-4.39-basic.apk`；
   - build7 `.so` 8,016,752 B，sha256 `ec3b04bb9d68b288e238cefc2fe76faa67e44135c5b426922a11b908edc67689`，从 `build/dev-lsp.apk`（sha256 `6a74bdc56ae6ee134fdc37c1ecc76bb2533b99678e620cd99a9e06826477c78d`）提取；其源码早于当前仓库，未入库。标准 `assets-nightly` 布局仅供新 UI 引擎使用；详见 `docs/rust-app-basic-fallback.md`。

运行时小资源 sha256（均在 `rust-app/assets/`，打进 APK 的 `assets/` 根）：

| 文件 | 字节 | sha256 |
| --- | --- | --- |
| NotoSansSC-Regular.ttf | 10,596,368 | e4720d51150739db13e8b4dc3d19eda6b7b2888d792d2450dc4ea1a99f03ac2e |
| NotoSansMath-Regular.ttf | 1,015,396 | 3f495fe933c06786e4d5f6d86b8ee70b6753a68ee3b9d87528726de0f6e2c47d |
| ui-cjk.ttf（OFL 子集，嵌入 .so 回退） | 1,855,756 | 9689157c97111b675464821cb78fb446e6ec85ed1b93d7f16100a3b144e57121 |
| JuliaMono-Regular.ttf | 3,262,140 | e93e9eb1084100092412594339f026857b2b8874586718e5d5934319d9db4cd9 |
| abbreviations.tsv | 67,857 | 1728c7c0e3f6ec2b8e71cfd94918d6169e3d621af404ab8c65e484b348309a9a |
| symbols.tsv | 17,703 | a4bea59864f57d245da964453a75811725f5bcb044542feb877abe361e40eceb |
| decls.tsv（生成，不入 Git） | 77,365,459 | e735f9a3db0a0424dc3963cff0b2447abbd7253d357c9ea7f8e7bcc7ff292e05 |
| UTC（TZif，111 B） | 111 | fddce1e648a1732ac29afd9a16151b2973cdf082e7ec0c690f7e42be6b598b93 |

## 目录

- `src/main`/`lib.rs`：egui 界面（编辑器、符号面板、悬停/补全、问题条、函数浏览器、字体安装、PiP 开关）；
- `src/engine.rs`：常驻 `lean --server` LSP 客户端（initialize/initialized/didOpen/didChange、diagnostics、`$/lean/fileProgress`、hover、completion、自动重启）；
- `src/extract.rs`：NDK AAssetManager 释放 toolchain/mathlib（4 线程、按文件大小续传）；
- `src/library.rs`：离线声明索引加载/搜索；
- `src/pip.rs`：raw JNI 画中画自动进入（实验代码，当前版本未启用）；
- `assets/`：JuliaMono、Noto Sans SC/Math（OFL）、`ui-cjk.ttf`（OFL 子集回退）、`abbreviations.tsv`、`symbols.tsv`、`decls.tsv`、`UTC`；
- `scripts/pack_apk.py`、`scripts/build_decl_index.py`、`scripts/stage_assets.py`、`scripts/build_local.ps1`、`scripts/device_test.py`（真机一键冒烟/黑屏二分：`python scripts/device_test.py --apk build/dev-build16-full.apk --flags no_popup`，结果存 `artifacts/device-test/<label>/`）；
- `AndroidManifest.xml`、`res/values/styles.xml`、`Cargo.toml`。

## 已知限制

- 首次启动（或进程被回收后）必须重新预热 mathlib4（约 1 分钟）；快照方案受上游 #17500 与 #17500 之外的限制，见上。
- 进程内常驻；若 ColorOS 杀掉进程，下次启动会重新预热（实测按 Home 后约 2.5 s 进程即被回收）。画中画保活当前版本未启用（见上）。
- 补全项的 `detail` 文档在 Lean 中通过 `completionItem/resolve` 懒加载；本实现未调用 resolve，因此补全列表主要显示名称（签名/文档用悬停或函数浏览器查看）。
- 函数索引由源码静态解析生成，签名/文档为尽力提取（可能有少量解析遗漏）；不是 Lean 环境 dump。
- 未实现：go-to-definition、goal 面板（`$/lean/plainGoal`）、重命名、语义高亮等更深的 IDE 功能。
- 首次安装需解压约 9.2 GB 数据到应用私有目录（真机实测 21.9 s，取决于存储）；APK 约 3.0 GB，流式安装约 332 s。
- 兜底基础包使用旧 build7 UI：无 hover/补全/函数库/新字体，少量中文为豆腐块；仅用于在新 UI 修复前验证 4.39 加载/编译。
- targetSdk 28 / minSdk 30；允许从应用数据目录执行 `lean`（Android 10+ 的 W^X 兼容）。

## 证据与报告

- `artifacts/snapshot-research/REPORT.md`：4.39 快照不可用与本地地址冲突证据；
- `artifacts/lsp-probe/REPORT.md`：hover/completion/workspace-symbol 的原始 JSON 与行为；
- `artifacts/decl-index/REPORT.md`：声明索引生成、覆盖率与限制；
- `artifacts/symbols/REPORT.md`：官方缩写表、分类与触发语义；
- `artifacts/fonts/REPORT.md`：字体来源、覆盖审计、许可证。

## 当前构建状态（2026-12-27）

- **GitHub Release**：[v5.1-rust-4.39](https://github.com/liyiliuxingyu/2026-12-20-lean4-mathlib4-android/releases/tag/v5.1-rust-4.39) — 最终 APK 按 64 MiB 拆成 45 卷（`lean4-android-4.39-rust.apk.part01…part45`）+ `.sha256` + `SHA256SUMS.txt` + `README-4.39.md` + `dev-build17.apk`；合并后校验 2,998,744,073 B / sha256 `c94ff725…`（已用同一 45 卷重算验证）。见 `docs/release-4.39.md`。
- 最终完整 APK（**已真机验证**）：`rust-app/build/lean4-android-4.39-rust.apk`，**2.999 GB**（2,998,744,073 B），sha256 `c94ff72503c4822624608676c1dbc9517decbec1330c6b1803af42f2cf850f78`（versionName 5.1-rust-4.39 / versionCode 7；无 PiP 清单属性；TTF 中文字体；decls v4；2026-12-28 重打）。
- 构建耗时：7-Zip + zipalign + apksigner 共 772.1 s（约 12.9 min，本机 2 核）；`apksigner verify` → Verifies（v3；cert SHA-256 `869095c1…`）。
- 代码：最终 APK 使用 **build17** 的 `liblean4_android.so` 9,921,520 B——修复了自定义 layouter `#` 分支死循环（黑屏根因），保留阶段日志与安全开关。
- 诊断/修复包：[dev-build17.apk](build/dev-build17.apk)（42 MB，sha256 `488b9e5d51ec0ff9b8f3f11ecf2a780897e25aacc6f02e5b7103b908282ddad6`，build17 修复 `.so` + 小资源；用于在 rc1 数据上验证 UI 正常）。
- build16 诊断包（历史，用于二分黑屏；均带 no-PiP 清单 + 阶段/字体/frame done 日志 + 安全开关）：
  - [dev-build16-full.apk](build/dev-build16-full.apk)：42.2 MB，sha256 `5014ea33c99bf08451002dc9d776487997dc1431813be530627494b607638200`（TTF 全量 10.6 MB）
  - [dev-build16-otf.apk](build/dev-build16-otf.apk)：35.8 MB，sha256 `8fbdf129d376c127e9eebe8ddd9a534530964e94d984a583c58eeefb464da384`（CFF OTF 全量 8.3 MB，用于字体 A/B）
  - [dev-build16-ttfsub.apk](build/dev-build16-ttfsub.apk)：37.3 MB，sha256 `8a7583e6eb600ebe83774a33bce9574e346c5fddf7d73dc4d2b13f53ba636ab4`（TrueType 子集 2.37 MB，与 ui-cjk 相同 7,954 个码点）
  - 运行时开关：在应用私有目录 `files/` 放置 `safe_ui`（同时关闭自定义 layouter 与补全弹窗）、`no_popup`、`no_layouter` 或 `small_fonts`（跳过运行时 Noto 大字体、只用嵌入子集），再启动即可二分定位黑屏；日志写入 `files/ui.log`（含选中字体资产、逐阶段、`ui: frame N done`）。`adb shell run-as com.leanandroid.runner sh -c 'touch files/safe_ui'`。
- 兜底基础包（旧 UI，**根因修复后不再必需，仅作应急兜底；尚未真机验证**）：`rust-app/build/lean4-android-4.39-basic.apk`，**2.965 GB**（2,964,528,412 B），sha256 `a387bdc671d416ee0af113079234b15db943c8c42caffee56d405d538e9069bc`；= build7 旧 UI `.so`（8,016,752 B）+ 4.39 toolchain/mathlib4；**7 个依赖包 olean 已合并进 `mathlib/olean`（46,235 项）、无 `mathlib/deps`**（build7 不扫描 deps；第一版 `50f954e1…` 因缺 deps 不可用，已被覆盖）；60,686 条目；`apksigner verify` → Verifies（v3）；旧 UI 有少量豆腐块、无 hover/补全/函数库/新字体；需先卸载旧版再安装；**尚未真机验证**。详见 `docs/rust-app-basic-fallback.md`。
- **真机验证（2026-12-28，PFZM10 / Android 15）——通过**：`adb uninstall` 清旧数据后流式安装最终包 332 s；首次启动 UI 立即渲染，资源释放 21.9 s，`LSP compile done errs=0 warns=0 secs=49.73 ok=true was_ready=false`，进程启动到就绪 71.7 s，界面 `✓ mathlib4 已就绪 · 49.7s`；默认代码输出两条 `#check` 签名、`Goals accomplished!`、`45`；语法高亮 / 中文与数学字体 / 15 类符号 / 函数库（341,190 条；`Real.sin` → 100 条结果、详情与 `插入 #check`）/ 补全弹窗（`Real.sin` → 120 项）/ hover（117–139 字符）/ 符号插入 / `\to `→`→` / 错误红色下划线 / 增量编译（0.27–0.44 s）均验证通过。**温启动**：按 Home 后 ColorOS 在约 2.5 s 内回收进程，返回会重新预热（实测 52.13 s，无重新释放资源）；保持前台/进程存活期间服务常驻。详见 `docs/rust-app-verification.md` 与 `docs/rust-app-device-summary.md`。
- **安装最终完整包前请先卸载旧版**（`adb uninstall com.leanandroid.runner`），以清除旧 rc1 数据标记；否则旧的 `rc1-v6` 标记会让释放逻辑跳过 4.39 资源。
- 详见 `docs/rust-app-verification.md`；真机操作步骤与日志判读见 `docs/rust-app-device-runbook.md`。
