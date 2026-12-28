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
- `cargo ndk ... build --release`：build14 成功（后由 build17 取代），`liblean4_android.so` 9,918,584 B；build17 修复后 9,921,520 B（构建 5m01s）。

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

## 黑屏根因与修复（2026-12-28，真机确认）

手机 2026-12-28 18:32（Asia/Shanghai）重新连接后，用 build16 诊断包（保留 rc1 4.38 数据）完成二分（日志在 `artifacts/device-test/`，汇总见 `artifacts/device-test/SUMMARY.md`）：

| 测试 | flags | `files/ui.log` 结果 | 结论 |
| --- | --- | --- | --- |
| T1 `b16-full` | （无） | 停在 `editor: before textedit`，无 `after textedit`/`frame 1 done`；黑屏 | 卡在首帧 TextEdit |
| T2 `b16-nopopup` | `no_popup` | 同样停在 `editor: before textedit` | 补全弹窗无关 |
| T3 `b16-nolayout` | `no_layouter` | `editor: after textedit` → `after editor card` → `symbols/actions/output done` → `ui: view rendered` → `ui: frame 1 done` → `frame 2 got update` → `frame 2 done` | **自定义 layouter 是根因** |

- **根因**：`src/lib.rs` `layout_code` 的 `#` 命令高亮分支 `let mut j = i;` + `while ... chars[j].is_ascii_alphanumeric() ...`：`chars[i]` 是 `#` 不满足条件，循环体一次不执行，`j == i`，`i = j` 后 `i` 不前进 → **死循环**。默认代码含 `#check`（两处）与 `#eval`，首帧排版到第一个 `#` 即永久卡住；进程与 Lean 后台线程仍正常，所以是“黑屏但进程存活”。旧 build7 能渲染是因为它没有自定义 layouter。
- **修复（build17）**：`styles[i] = 5; let mut j = i + 1;`（`#` 自身与后续字母数字都按命令着色，保证推进）。
- 由此排除：字体（TTF/OTF/大小）、Manifest PiP/缩放属性、`decls` 后台加载、CompletionPopup、EGL/呈现路径；审计原 H1 方向正确但漏掉了 `#` 分支的推进错误（见 `docs/rust-app-ui-audit.md` 的 POST-AUDIT 小节）。

### build17 在 rc1 数据上的真机结果（dev-build17.apk，versionCode 7 / 5.1-rust-4.39）

- 启动（`b17-default`）：`ui.log`：`new: fonts done (small_fonts=false; julia=embedded, math=1015396B, cjk=NotoSansSC-Regular.ttf:10596368B)` → `first frame` → `editor: before textedit` → `editor: after textedit` → `ui: view rendered` → `ui: frame 1 done` → `frame 2 got update` → `frame 2 done`。
- 预热：`LSP compile done errs=0 warns=0 secs=56.53 ok=true was_ready=false`（rc1 4.38 数据）。
- 增量：恢复默认代码后 `LSP compile done errs=0 ... secs=0.28 ... was_ready=true`；界面显示 `✓ 通过 0.3s`。
- 默认代码输出（`b17-editor/screenshot.png`）：`Real.sin_sq_add_cos_sq (x : ℝ) : Real.sin x ^ 2 + Real.cos x ^ 2 = 1`、`Nat.add_comm (n m : ℕ) : n + m = m + n`、`Goals accomplished!`、`45`；issue 条 `3:1 Real.sin_sq_add_cos_sq (x : ℝ) : ...`、`4:1 Nat.add_comm (n m : …`；状态 `● mathlib4 已就绪`、`✓ 通过 0.3s`。
- 界面：语法高亮（`import`/`#check`/`example`/`by`/数字/`ℝ`）、15 个符号分类与符号行、运行/提示/清空/示例按钮、消息卡片均正常；中文与 `ℝ`/`ℕ`/`≤` 无豆腐块。
- 函数库（`b17-ready/screenshot.png`）：搜索 `Real.sin` → “找到 100 条结果，显示前 100 条”，列表 `Real.sin` / `Real.sinc` / `Real.sinh` / `Real.sin_le` / `Real.sin_lt` / `Real.sin_pi` …；选中 `Real.sin_le` 显示 `lemma Real.sin_le (hx : 0 ≤ x) : sin x ≤ x`、模块 `Mathlib.Analysis.S…`、“无文档字符串”，底部 `插入名称` / `插入 #check`。
- 测试期间用户也在操作手机（切换视频/X），T3 截图拍到的是用户正在播放的视频；`dumpsys` 里的 `mLastReportedPictureInPictureMode=true`/`rootPinnedTask` 属于该视频画中画，不是本 App（清单无 PiP 属性）。
## 新功能版本（build10–build16）真机情况

- build10（PiP JNI 首次上机）：启动后 0.6 s 原生崩溃 SIGBUS，pc=0x1；定位为 `JavaVM*` 少解引用一层，已修。
- build11/12（PiP JNI 修复版）：仍带 PiP 清单属性与 OTF/CompletionPopup/decls 加载；上机时窗口黑屏（`artifacts/feat_02/03.png` 时间约 20:49/20:50），但尚未完成 PiP 调用排障。
- build13（**仅**移除 PiP 运行时调用；Manifest 仍有 `supportsPictureInPicture=true`/`resizeableActivity=true`；CFF OTF 字体；无 TTF 偏好；**无阶段日志**，只记录 `first frame: ui() running`）：
  - 进程不崩溃；`files/ui.log` 记录 `android_main → new: fonts/symbols/library → first frame: ui() running`，Lean 后台正常完成预热（rc1 数据 54.80 s）。
  - 但窗口显示全黑（`screencap` 只有黑色 + 系统视频画中画 + 电池；`dumpsys` 显示任务全屏、窗口 HAS_DRAWN、topResumedActivity 为本 App、`pictureInPictureMode=false`）。
  - 同一时刻旧 build7 APK 在相同手机状态下渲染正常（`artifacts/old_01.png`）。
  - 怀疑因素：Manifest 的 `supportsPictureInPicture`/`resizeableActivity`、CFF OTF 字体、`decls.tsv` 后台加载、或新 UI（CompletionPopup/自定义 layouter）。
- build14（移除 Manifest 两个 PiP/缩放属性 + 运行时 TTF 优先 + 逐阶段日志，仍无安全开关）：曾是 4.39 最终包的 .so（已被 build17 取代）；未真机验证。黑屏根因后证实为 layouter 死循环，与 PiP/字体无关。审计核对：dev-nopip 与 build13 仅 Manifest 不同；dev-ttf 与 dev-nopip 仅中文字体字节不同。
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
- 尚未真机验证（黑屏根因修复后不再必需，仅作应急兜底）。安装前必须先 `adb uninstall com.leanandroid.runner`（旧 `rc1-v6` 标记会跳过 4.39 资源）；旧 UI 有少量豆腐块、无 hover/补全/函数库/新字体。
## 4.39 最终包真机验证（2026-12-28，PFZM10 / Android 15）——通过

完整日志/截图：`artifacts/device-test/final439/`；汇总：`docs/rust-app-device-summary.md`。

真机截图（已纳入仓库 `docs/images/`）：

- 就绪界面与默认代码输出：![ready](images/2026-12-28-final439-ready.png)
- 函数库搜索 `Real.sin`：![library](images/2026-12-28-final439-library.png)
- 补全弹窗（`Real.sin` → 120 项）：![completion](images/2026-12-28-final439-completion.png)
- 错误范围红色下划线：![error](images/2026-12-28-final439-error-underline.png)
- 插入 `#check`：![insert](images/2026-12-28-final439-insert-check.png)
- `\to ` + 空格 → `→`：![abbrev](images/2026-12-28-final439-abbrev.png)

- **GitHub Release**：[v5.1-rust-4.39](https://github.com/liyiliuxingyu/2026-12-20-lean4-mathlib4-android/releases/tag/v5.1-rust-4.39)（APK 拆为 45 个 64 MiB 分卷 + `.sha256` + `SHA256SUMS.txt` + `README-4.39.md` + `dev-build17.apk`；合并后 sha256 与下方一致，各资产 digest 已逐一核对）。
- **包**：`rust-app/build/lean4-android-4.39-rust.apk`，2,998,744,073 B，sha256 `c94ff72503c4822624608676c1dbc9517decbec1330c6b1803af42f2cf850f78`，构建 772.1 s；versionName **5.1-rust-4.39** / versionCode **7**；60,698 条目；`lib/arm64-v8a/liblean4_android.so` 9,921,520 B（build17）；`testzip` 通过；`apksigner verify --verbose --print-certs` → **Verifies**（v3 true；v1/v2 false；cert SHA-256 `869095c1…`）。
- **安装**：`adb uninstall com.leanandroid.runner`（清旧 rc1 数据，7.4 s）→ `adb install -r -d` 流式安装 332.3 s → Success；新数据 uid u0_a321，首次释放后生成 `.lean-toolchain-ready-rc1-v6`（19:18）与 `.lean-mathlib-ready-rc1-v6`（19:19）。
- **首次启动（全新数据）**：`ui.log`：`android_main 1798456718.997 → first frame 1798456719.392 → editor: before/after textedit → ui: view rendered → ui: frame 1 done → frame 2 got update → frame 2 done`（0.54 s 内完成两帧）；资源释放 21.9 s（worker start → `LSP initialize sent`）；`lean.log`：`LSP initialized; didOpen doc_version=1 chars=167` → `LSP compile done errs=0 warns=0 secs=49.73 ok=true was_ready=false`（1798456790.662）；**进程启动到就绪 71.7 s**（另含 `am start` 等待/轮询总计 91.1 s）；界面顶部 `✓ mathlib4 已就绪 · 49.7s`，状态 `● mathlib4 已就绪`。
- **默认代码输出**（`final439/screenshot_ready.png`）：
  ```
  Real.sin_sq_add_cos_sq (x : ℝ) : Real.sin x ^ 2 + Real.cos x ^ 2 = 1
  Nat.add_comm (n m : ℕ) : n + m = m + n
  Goals accomplished!
  45
  ```
  消息区 issue 条：`3:1 Real.sin_sq_add_cos_sq (x : ℝ) : ...`、`4:1 Nat.add_comm (n m : …`。
- **字体**：`new: fonts done (small_fonts=false; julia=embedded, math=1015396B, cjk=NotoSansSC-Regular.ttf:10596368B)`；中文、`ℝ`/`ℕ`/`≤`/`→` 与界面无豆腐块。
- **函数库**（`screenshot_library.png`）：`共索引 341190 条 Lean / Mathlib 声明`；搜索 `Real.sin` → “找到 100 条结果，显示前 100 条”；选中 `Real.sin` 显示 `nonrec def sin (x : ℝ) : ℝ`、英文文档、模块、`插入名称` / `插入 #check`；点 `插入 #check` 后代码追加 `#check Real.sin`，输出新增 `Real.sin (x : ℝ) : ℝ`（`screenshot_insert_check.png`，`compile done secs=0.36 errs=0`）。
- **补全弹窗**（`screenshot_hover9.png`）：光标放在 `Real.sin_sq_add_cos_sq` 中间 → 弹出候选 `Real.summable_nat_pow_inv`、`Real.instInv`、`Real.eulerMascheroniConstant`、`Real.sInf_le_sSup`、`Real.hasDerivAt_qaryEntropy`、`Real.sqrtTwoAddSeries_one`…；`lean.log`：`LSP completion token=10 prefix="Real.sin" items=120`（另有 token=14 同 120）。
- **hover**：`lean.log`：`LSP hover token=11 chars=117 at 2:14`、`token=13 chars=139 at 9:14`（合法 `#check` 代码上返回内容；裸未解析标识符返回 0 属正常）。补全弹窗打开时卡片可能被遮挡。
- **符号与缩写**：点符号面板 `→` → 插入成功（chars 167→168，`screenshot_symbol2.png`；顶层 `→` 触发 `× 1 个错误 0.3s` 属预期）；输入 `\`+`to`+空格 → `→`（chars 167→169，`screenshot_abbrev.png`，0.33 s）。
- **错误显示**：`× 2 个错误 0.3s` + 编辑器内错误范围红色下划线（`screenshot_hover5.png`：`NatReal.sin_sq_add_cos_sq` 词中下划线）；消息区 `Test.lean:10:2: error: unexpected end of input` 等。
- **增量/强制运行**：点 `运行` → `LSP sync trigger=compile doc_version=2 force=true chars=167` → `compile done secs=0.35`，界面 `✓ 通过 0.4s`；后续编辑 0.27–0.44 s。
- **温启动/后台**：`KEYCODE_HOME` 后 2.5 s 内 `ps` 中已无 App/lean 进程（ColorOS 回收）；返回时为新进程（pid 27990）重新预热：`compile done ... secs=52.13`（数据已释放，未重新解压）。**因此本机无法靠“进程常驻”实现秒开**；保持前台时服务常驻。`force-stop` 后冷启动测试因用户切换 App 被系统回收中断，未取得完整计时（参考返回重开 52.13 s）。
- **已知小问题**：函数库页部分长文本（模块/文档/“共索引…”）横向被裁切、未换行；补全弹窗在点击按钮后可能仍停留到输入/失焦；hover 卡片在补全弹窗打开时被遮挡。

## 已完成与遗留限制（更新于 2026-12-28）

- 已完成：
  - 4.39 最终 APK（build17）构建、签名、结构校验与真机全新安装验证（见上）；
  - 黑屏根因定位与修复（`layout_code` `#` 分支死循环；见“黑屏根因与修复”）；
  - 兜底基础包（旧 UI，merged deps）构建与签名校验（根因修复后不再必需，未真机验证）；
  - 可复现脚本与文档：`stage_assets.py`（`--merge-deps`）、`device_test.py`、runbook、审计、哈希与验证记录。
- 遗留限制（非阻塞，已记录）：
  - **首次/被回收后打开需约 50–72 s 预热**：上游 lean4#17500 使快照不可用，且 `lean --server` 不转发 `--incr-load`；ColorOS 在按 Home 后约 2.5 s 回收后台进程，纯 Rust 方案无前台服务（需 Java/Kotlin，与约束冲突）。可选的用户侧缓解：系统设置允许自启动/后台运行、使用期间保持前台。
  - 小 UI 问题（函数库长文本裁切等，见上）。
  - build16 字体变体与兜底基础包未真机验证（已被 build17 方案取代）。
- 提交历史（GitHub `main`）：`eabd36b`（Rust App 功能）→ … → `5a3ceae`（兜底包 merged deps）→ 2026-12-28 黑屏修复、build17 最终包与真机验证（见 `git log`）。

## 诊断开关（build15，仅 dev 包，未替换最终 APK）

build15 在应用私有目录 `files/` 下检查以下标记文件（进程启动时生效，可在不重编的情况下二分定位黑屏）：

- `safe_ui`：禁用自定义 TextEdit layouter 与 CompletionPopup（保留 hover、函数库、符号面板、空格自动替换缩写）；
- `no_popup`：只禁用补全弹窗；
- `no_layouter`：只改用 egui 默认 TextEdit layouter（放弃语法高亮/波浪线，其余保留）。

启动时 `files/ui.log` 会记录 `diagnostic mode ...` 与每阶段日志。手机接回后：先安装 `dev-build15.apk`（保留数据）直接观察；若黑屏，`adb shell run-as com.leanandroid.runner sh -c 'touch files/safe_ui'`（或 no_popup / no_layouter）后强制停止再启动，并读取 `files/ui.log`。
