# Rust App 验证记录（Lean 4.39 nightly + 本地 mathlib4）

日期：2026-12-27（Asia/Shanghai）。设备：OPPO/OnePlus PFZM10，Android 15（API 35），arm64-v8a，序列号 6DQSPN6HZ9AQUO4X。

> 说明：本文件记录**实际做过**的验证，以及未完成/失败的部分，不代替最终用户验收。

## 构建与环境

- Lean 工具链：`4.39.0-nightly-2026-12-17`，commit `9afc056e21744a3cefba1dc459201b4f3e881c72`（GitHub Actions 交叉编译，NDK r30；artifact 719,886,494 B）。
- mathlib4：`C:\apps\mathlib4` 预编译 oleans，9,247 模块 / 46,235 产物；`Init.olean` 头版本与 commit 匹配。
- Rust：1.100（`C:\apps\rust`），cargo-ndk 4.1.2，NDK r30，build-tools 37.0，platform 37.2，JDK 21。
- 4.39 函数索引：`rust-app/assets/decls.tsv`，341,190 行，77,365,459 B，sha256 `e735f9a3db0a0424dc3963cff0b2447abbd7253d357c9ea7f8e7bcc7ff292e05`（生成 287.85 s；0 duplicate names、0 bad columns；988 source-line checks 全部通过）。
- 字体：Noto Sans SC / Noto Sans Math（OFL）；全量审计见 `artifacts/fonts/REPORT.md`；GB2312 6763/6763、UI 370/370、palette 399/399。
- 符号：官方 vscode-lean4 缩写 1,865 条；符号面板 479 条 / 15 类。
- `cargo ndk -t arm64-v8a -P 30 check --release`：通过（仅 warnings）。
- `cargo ndk ... build --release`：build14 成功，`liblean4_android.so` 9,918,584 B。

## Host 侧验证

- 快照路线（放弃）：本地 mathlib4 仅 1 对模块地址区间重叠（与 leanprover/lean4#17500 一致）：
  `Mathlib.Dynamics.Ergodic.MeasurePreserving` (.olean.private) 与 `Mathlib.Tactic.Inclusion.Extension.IntervalDyadicReal.Series` (.olean)；4.39 host 最小复现 `--incr-load` 报 `region_reader: dep regions have overlapping \`base_addr\` ranges`，不重叠对照加载成功。`lean --server` 在 4.39 不转发 `--incr-load`。
  详见 `artifacts/snapshot-research/REPORT.md`。
- LSP 探针（host，core profile，无 Mathlib）：`artifacts/lsp-probe/REPORT.md`：capabilities、hover=MarkupContent、completion 返回 atomic label（无 insertText/textEdit，需按最后一个点后的部分替换）、workspace/symbol 仅 workspace 内。真实 Mathlib 在 4 GB host 上超时，未取得 host Mathlib 数据。
- 函数索引构建与校验：`artifacts/decl-index/REPORT.md`、`validation.json`；`Real.sin_sq_add_cos_sq`、`Nat.add_comm`、`List.sum` 等验证通过。
- 字体/符号审计：见上述报告。

## 黑屏审计（ui-audit，静态分析，无手机）

真机操作手册：[rust-app-device-runbook.md](rust-app-device-runbook.md)；完整报告：[rust-app-ui-audit.md](rust-app-ui-audit.md)。结论：**未发现确定的死锁/死循环/panic 路径**；按可能性排序：
1. 首个 `ui()` 帧在编辑器文本栈（自定义 layouter / CompletionPopup / 首次字体 face 初始化）中卡住或极慢（~30–35%）；
2. 首次 CJK 字体 face 初始化 / 新 epaint 文本栈异常（~20–25%）。**事实纠正：epaint 0.38 在 Android 用 harfrust + skrifa + vello（不是 ab_glyph）**，所以此前“ab_glyph CFF 风险”的说法不成立；build14 的 TTF 切换不是已证实修复，且 TTF 全量 glyph 扫描可能更慢；
3. Manifest 的 `supportsPictureInPicture` / `resizeableActivity` 与 ColorOS 视频画中画窗口合成异常（~20–25%）。三张黑屏截图共同点：状态栏只剩绿色电池（时间/信号不可见），与“黑色应用窗口盖住状态栏”一致；build7 无 PiP 属性且正常；build11/12/13 带 PiP 属性且黑屏（build11/12 同时有崩溃）。build14 移除 PiP 属性是**有证据支持**的方向（`dev-nopip.apk` 与 build13 仅 manifest 不同）。
4. `ui()` 完成但 EGL 呈现黑屏（~15%）；
5. `decls.tsv` 后台加载（<5%，无锁反转）。
- 现有 build13 日志无法区分“卡在 ui()”与“首帧完成但黑屏”；build15 起记录帧/阶段日志与安全开关，build16 额外记录选中的字体资产、`ui: frame N done`，并支持 `files/small_fonts`。手机接回后按 `artifacts/ui-audit/REPORT.md` §T1–T7 测试矩阵执行（T1 先看 ui.log 最后阶段；frame 2 是否出现直接区分 UI 卡住 vs 窗口/呈现问题）。

## 可复现资产与哈希

- 4.39 工具链 artifact zip：719,886,494 B，sha256 `57e4bd2b4431e5220ce1d7b52a0f31a1c67be2481b888722fbb1e3e1812fb3a7`（Actions run 52095248925 / artifact 17971895246；zip 内 `lean4-rc2-android-toolchain.tar.zst`）。
- `stage_assets.py --verify-only --out assets-nightly`：**通过**（toolchain 14,446 / 2.84 GB；mathlib/olean 44,100 / 6.25 GB；deps 2,135 / 0.29 GB；合计 60,682 文件 9.38 GB；`Init.olean` 与 `Mathlib.olean` 头均为 `4.39.0-nightly-2026-12-17` / `9afc056e2174...`）。
- 运行时资产哈希表见 `rust-app/README.md`“从零复现”一节；`decls.tsv` sha256 `e735f9a3...`；`abbreviations.tsv` 1,865 行；`symbols.tsv` 479 行。
- 最终 APK 内条目校验：60,698 项；`AndroidManifest.xml`、`resources.arsc`、`lib/arm64-v8a/liblean4_android.so`（9,918,584 B）、`assets/rust_assets.tsv`（60,682 行）、`assets/decls.tsv`（77,365,459 B）、Noto 字体、`assets/toolchain/bin/lean`、`assets/mathlib/olean/Mathlib.olean` 均存在且未压缩存储（声明/资源）或按设计压缩。
- `dev-build15.apk` 独立签名校验：`apksigner verify` → `Verifies`（v3 方案 true；v1/v2 false）。

## 真机验证（此前版本，rc1 4.38 数据；已安装过 dev shell 包）

- 旧 v3.2 完整包：`import Mathlib` 冷启动 64.1 s。
- build6（常驻 LSP + TZ 修复）：预热 `LSP compile done errs=0 warns=0 secs=59.41 ok=true was_ready=false`；清空后空文件增量 6.48 s；界面“✓ mathlib4 已就绪”。
- build7（force Run 改为 didChange）：已构建；因手机被切走/ColorOS 回收，未完成整轮真机计时。
- 旧 v3.2 与 build6/7 的截图：`artifacts/lsp_04.png`、`artifacts/lsp_05.png`、`artifacts/rust_06.png`。

## 新功能版本（build10–build16）真机情况

- build10（PiP JNI 首次上机）：启动后 0.6 s 原生崩溃 SIGBUS，pc=0x1；定位为 `JavaVM*` 少解引用一层，已修。
- build11/12（PiP JNI 修复版）：仍带 PiP 清单属性与 OTF/CompletionPopup/decls 加载；上机时窗口黑屏（`artifacts/feat_02/03.png` 时间约 20:49/20:50），但尚未完成 PiP 调用排障。
- build13（**仅**移除 PiP 运行时调用；Manifest 仍有 `supportsPictureInPicture=true`/`resizeableActivity=true`；CFF OTF 字体；无 TTF 偏好；**无阶段日志**，只记录 `first frame: ui() running`）：
  - 进程不崩溃；`files/ui.log` 记录 `android_main → new: fonts/symbols/library → first frame: ui() running`，Lean 后台正常完成预热（rc1 数据 54.80 s）。
  - 但窗口显示全黑（`screencap` 只有黑色 + 系统视频画中画 + 电池；`dumpsys` 显示任务全屏、窗口 HAS_DRAWN、topResumedActivity 为本 App、`pictureInPictureMode=false`）。
  - 同一时刻旧 build7 APK 在相同手机状态下渲染正常（`artifacts/old_01.png`）。
  - 怀疑因素：Manifest 的 `supportsPictureInPicture`/`resizeableActivity`、CFF OTF 字体、`decls.tsv` 后台加载、或新 UI（CompletionPopup/自定义 layouter）。
- build14（移除 Manifest 两个 PiP/缩放属性 + 运行时 TTF 优先 + 逐阶段日志，仍无安全开关）：最终 APK 用的 .so；尚未真机验证。审计核对：dev-nopip 与 build13 仅 Manifest 不同；dev-ttf 与 dev-nopip 仅中文字体字节不同。
- build15（dev-build15.apk，42 MB）：加运行时开关 `safe_ui`/`no_popup`/`no_layouter`；未真机验证。
- build16（dev-build16-*.apk）：在 build15 基础上加 `small_fonts`、选中字体资产日志、`ui: frame N done`；并打出 3 个字体变体用于 A/B：`dev-build16-full.apk`（TTF 10.6MB，sha256 5014ea33…）、`dev-build16-otf.apk`（CFF OTF 8.3MB，sha256 8fbdf129…）、`dev-build16-ttfsub.apk`（TrueType 子集 2.37MB，sha256 8a7583e6…）；均未真机验证。
- 黑屏归因尚未定论，详见 `docs/rust-app-ui-audit.md` 与上面的“黑屏审计”一节（审计纠正：epaint 0.38 用 harfrust/skrifa/vello 而非 ab_glyph；TTF 切换不是已证实修复）。
- **手机在 2026-12-27 21:03 左右 USB/ADB 断开**（`adb devices` 为空；重启 adb 服务、无线 5555 连接均失败），之后无法继续真机操作。

## 兜底基础包（4.39 旧 UI，依赖合并修复）

目的：新 UI 黑屏未定位期间，提供一个已知可渲染（`artifacts/old_01.png`）的 4.39 完整基础包。详见 `docs/rust-app-basic-fallback.md`。

- **关键发现**：旧 build7 `.so` 的 `LEAN_PATH` 只含 `toolchain/lib/lean` 与 `mathlib/olean`，**不扫描 `mathlib/deps/*`**（字符串中 `aesop/batteries/importGraph/LeanSearchClient/plausible/proofwidgets` 计数为 0；`mathlib/deps` 不存在；对照旧 Java v3.2 `MainActivity.leanPath()` 与当前新引擎都包含 deps 目录）。
- 主机复现（host Lean 4.39 nightly）：`LEAN_PATH=<hostLib>;<abs>/assets-nightly/mathlib/olean`（无 deps）时 `import Mathlib` 报 `unknown module prefix 'Batteries'`（exit 1）；把 7 个依赖包 olean 合并进 `mathlib/olean` 后 `import Batteries` + `import Aesop` + `#check Nat.add_comm` 通过（17.3 s，exit 0）。
- 第一版基础包（2,964,561,681 B，sha256 `50f954e15af1dba5d49ab4295749d73d97e1ef58f60c468832bf5b7559c0d09e`）用标准 `assets-nightly` 布局，缺 deps → 不可用，已被覆盖。
- `scripts/stage_assets.py` 新增 `--merge-deps`；`assets-basic-merged` 校验通过：toolchain 14,446 / 2.84 GB；`mathlib/olean` 46,235 / 6.55 GB（44,100 + 2,135 合并）；无 `mathlib/deps`。
- 第二版（当前）：`rust-app/build/lean4-android-4.39-basic.apk`，2,964,528,412 B，sha256 `a387bdc671d416ee0af113079234b15db943c8c42caffee56d405d538e9069bc`，耗时 751.5 s（`--sevenzip --skip-verify`，无 overlay；旧 UI 用系统字体/内置符号/内置 UTC）；60,686 条目；`mathlib/olean` 46,235、`mathlib/deps` 0；`rust_assets.tsv` 60,682 行；`testzip` 通过；`lib/arm64-v8a/liblean4_android.so` 8,016,752 B（build7，sha256 `ec3b04bb…`）；`apksigner verify --verbose --print-certs` → **Verifies**（v3 true；v1/v2 false；signer cert SHA-256 `869095c1…`）。
- 尚未真机验证。安装前必须先 `adb uninstall com.leanandroid.runner`（旧 `rc1-v6` 标记会跳过 4.39 资源）；旧 UI 有少量豆腐块、无 hover/补全/函数库/新字体。
## 待完成

- **最终完整 APK 已构建（2026-12-27 14:11 UTC）**：`rust-app/build/lean4-android-4.39-rust.apk`，2.999 GB（2,998,739,977 B），sha256 `a741a25db25ec6336e760f69e944bb092b433f26810d02a49a2247430b59864c`，elapsed=2551.2 s；versionName 5.0-rust-4.39 / versionCode 6；清单无 `supportsPictureInPicture`/`resizeableActivity`；TTF 中文字体；decls v4；`--skip-verify`（只做了 zipalign + apksigner sign）；随后独立运行 `apksigner verify --verbose --print-certs`：**Verifies**（v3 方案 true；v1/v2 false；V3.0 Signer CN=Android Debug，cert SHA-256 `869095c12555374abe7e8ad2d9c371340404e1fc7cdddede4225be6dd3d6459d`）。
- 待完成（需手机重新连接）：
  - 兜底基础包已就绪（`lean4-android-4.39-basic.apk`，sha256 `a387bdc6…`）：若新 UI 无法快速修复，先卸载旧版 → 安装基础包 → 验证 4.39 预热（约 55–70 s）与 `#check`/`ring` 输出。
  1. 用 build16 dev 包验证黑屏原因（`dev-build16-full/otf/ttfsub.apk`，以及 build13 的 `dev-nopip`/`dev-ttf`/`dev-none`/`dev-mini`/`dev-empty` 在 `rust-app/build/`）；按 `docs/rust-app-ui-audit.md` 的 T1–T7 矩阵，先看 `files/ui.log` 的最后阶段与是否出现 `ui: frame 2`/`frame 1 done`；再试 `no_popup`/`no_layouter`/`small_fonts`/`safe_ui`。
  2. 卸载旧版后安装最终 4.39 完整 APK，验证资源释放、4.39 预热耗时、`#check`/`ring` 输出、字体、符号面板、hover、补全、函数浏览器与错误下划线。
  3. 更新本文件与 README 的实测数字。
- 代码与文档已推送到 GitHub `main`（commit `eabd36b`，父提交 `683463b`）；本文件后续更新会再提交。

## 诊断开关（build15，仅 dev 包，未替换最终 APK）

build15 在应用私有目录 `files/` 下检查以下标记文件（进程启动时生效，可在不重编的情况下二分定位黑屏）：

- `safe_ui`：禁用自定义 TextEdit layouter 与 CompletionPopup（保留 hover、函数库、符号面板、空格自动替换缩写）；
- `no_popup`：只禁用补全弹窗；
- `no_layouter`：只改用 egui 默认 TextEdit layouter（放弃语法高亮/波浪线，其余保留）。

启动时 `files/ui.log` 会记录 `diagnostic mode ...` 与每阶段日志。手机接回后：先安装 `dev-build15.apk`（保留数据）直接观察；若黑屏，`adb shell run-as com.leanandroid.runner sh -c 'touch files/safe_ui'`（或 no_popup / no_layouter）后强制停止再启动，并读取 `files/ui.log`。
