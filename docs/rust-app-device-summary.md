# 真机诊断与最终验证汇总（2026-12-28，PFZM10 / Android 15 / API 35）

手机于 2026-12-27 21:03–2026-12-28 18:32（Asia/Shanghai）断开后重新连接；以下测试均在重连后进行。测试期间用户也在使用手机（切换视频/X/Clash 等），个别截图拍到的是用户正在使用的其它 App，以日志与对应说明为准。ADB 连接偶发闪断，`adb kill-server/start-server` 或重插后恢复。

## 1. 黑屏根因定位（build16 诊断包，保留 rc1 4.38 数据）

| 测试 | flags | 日志（`artifacts/device-test/<label>/ui.log`） | 结论 |
| --- | --- | --- | --- |
| T1 `b16-full` | （无） | 停在 `editor: before textedit`；无 `after textedit`/`frame 1 done`；黑屏 | 首帧卡在 TextEdit 内 |
| T2 `b16-nopopup` | `no_popup` | 同样停在 `editor: before textedit` | 补全弹窗无关 |
| T3 `b16-nolayout` | `no_layouter` | `editor: after textedit` → `after editor card` → `symbols/actions/output done` → `ui: view rendered` → `ui: frame 1 done` → `ui: frame 2 got update` → `frame 2 done` | **自定义 layouter 是原因**（默认 layouter 正常） |

根因（`src/lib.rs` `layout_code` 的 `#` 命令高亮分支）：

```rust
let mut j = i;   // chars[i] == '#'，while 条件 is_ascii_alphanumeric 不成立 → 循环体不执行
i = j;           // j == i → i 不前进 → 遇到第一个 #check/#eval 即死循环
```

修复（build17）：`styles[i] = 5; let mut j = i + 1;`。详见 `artifacts/ui-audit/REPORT.md` 的 POST-AUDIT 小节与 `docs/rust-app-ui-audit.md`。

## 2. build17（修复后）在 rc1 数据上的真机结果

- 包：`rust-app/build/dev-build17.apk`（42 MB，versionCode 7 / 5.1-rust-4.39，sha256 `488b9e5d51ec0ff9b8f3f11ecf2a780897e25aacc6f02e5b7103b908282ddad6`），保留旧 rc1 4.38 数据安装（`adb install -r -d`）。
- 启动（`b17-default`）：`ui.log`：`new: fonts done (small_fonts=false; julia=embedded, math=1015396B, cjk=NotoSansSC-Regular.ttf:10596368B)` → `first frame` → `editor: before textedit` → `editor: after textedit` → `ui: view rendered` → `ui: frame 1 done` → `frame 2 got update` → `frame 2 done`。
- 预热：`LSP compile done errs=0 warns=0 secs=56.53 ok=true was_ready=false`（rc1 4.38 数据）。
- 增量：`LSP compile done errs=0 ... secs=0.28 ... was_ready=true`；界面 `✓ 通过 0.3s`。
- 默认代码输出（`b17-editor/screenshot.png`）：`Real.sin_sq_add_cos_sq (x : ℝ) : Real.sin x ^ 2 + Real.cos x ^ 2 = 1`、`Nat.add_comm (n m : ℕ) : n + m = m + n`、`Goals accomplished!`、`45`；issue 条 `3:1 …`、`4:1 …`；状态 `● mathlib4 已就绪`、`✓ 通过 0.3s`。
- 界面：语法高亮、15 个符号分类与符号行、运行/提示/清空/示例、消息卡片正常；中文与 `ℝ`/`ℕ`/`≤` 无豆腐块。
- 函数库（`b17-ready/screenshot.png`）：`Real.sin` → 100 条结果、`Real.sin_le` 详情、`插入名称`/`插入 #check`。

## 3. 4.39 最终包真机验证（通过）

- 包：`rust-app/build/lean4-android-4.39-rust.apk`，2,998,744,073 B，sha256 `c94ff72503c4822624608676c1dbc9517decbec1330c6b1803af42f2cf850f78`，构建 772.1 s；versionName 5.1-rust-4.39 / versionCode 7；60,698 条目；`.so` 9,921,520 B（build17）；`apksigner verify` → Verifies（v3）。
- 安装：`adb uninstall`（清旧数据，7.4 s）→ `adb install -r -d` 流式安装 332.3 s → Success；新数据生成 `.lean-toolchain-ready-rc1-v6`（19:18）与 `.lean-mathlib-ready-rc1-v6`（19:19）。
- 首次启动（`artifacts/device-test/final439/`）：`ui.log` 两帧在 0.54 s 内完成（`first frame` → `editor: after textedit` → `ui: view rendered` → `ui: frame 1 done` → `frame 2 done`）；资源释放 21.9 s；`lean.log`：`LSP initialized; didOpen doc_version=1 chars=167` → `LSP compile done errs=0 warns=0 secs=49.73 ok=true was_ready=false`；进程启动到就绪 **71.7 s**（含 am start 等待/轮询共 91.1 s）；界面 `✓ mathlib4 已就绪 · 49.7s`。
- 默认代码输出（`screenshot_ready.png`）：两条 `#check` 签名、`Goals accomplished!`、`45`；issue 条 `3:1 Real.sin_sq_add_cos_sq …`、`4:1 Nat.add_comm …`。
- 函数库（`screenshot_library.png`、`screenshot_insert_check.png`）：`共索引 341190 条`；`Real.sin` → 100 条结果；详情 `nonrec def sin (x : ℝ) : ℝ` + 英文文档 + 模块；`插入 #check` → `#check Real.sin` 加入编辑器，输出 `Real.sin (x : ℝ) : ℝ`，0.36 s。
- 补全（`screenshot_hover9.png`）：`Real.sin_sq_add_cos_sq` 词中触发候选列表（`Real.summable_nat_pow_inv`、`Real.instInv`、`Real.eulerMascheroniConstant`、`Real.sInf_le_sSup`…）；`LSP completion token=10 prefix="Real.sin" items=120`（token=14 同 120）。
- hover：`LSP hover token=11 chars=117 at 2:14`、`token=13 chars=139 at 9:14`（合法 `#check` 代码返回内容）。
- 符号/缩写：`→` 按钮插入（chars 167→168，`screenshot_symbol2.png`）；`\to ` + 空格 → `→`（chars 167→169，`screenshot_abbrev.png`，0.33 s）。
- 错误：`× 2 个错误 0.3s` + 红色下划线（`screenshot_hover5.png`）；`Test.lean:10:2: error: unexpected end of input`。
- 增量/强制运行：`运行` → `force=true` → 0.35 s，`✓ 通过 0.4s`；其余编辑 0.27–0.44 s。
- 温启动/后台：Home 后 2.5 s 内进程被 ColorOS 回收（`ps` 为空）；返回为新进程重新预热 `secs=52.13`（未重新释放资源，`lean_reopen.log`）。`force-stop` 后冷启动测试被用户切 App 中断，未取得完整计时。
- 已知小问题：函数库长文本横向裁切；补全弹窗在点按钮后可能停留；hover 卡片在弹窗打开时被遮挡。

## 4. 证据索引（`artifacts/device-test/`）

- `b16-full/`、`b16-nopopup/`、`b16-nolayout/`：黑屏二分（ui.log、lean.log、screenshot）。
- `b17-default/`、`b17-editor/`、`b17-ready/`、`b17-hover/`、`b17-completion/`：build17 在 rc1 数据上的验证。
- `final439/`：最终 4.39 包全部日志与截图（`ui.log`、`lean*.log`、`screenshot_*.png`、`crop_*.png`、`launch_epoch.txt`）。
- 关键截图：`final439/screenshot_ready.png`（就绪+输出）、`screenshot_library.png`（函数库）、`screenshot_hover9.png`（补全弹窗）、`screenshot_hover5.png`（错误下划线）、`screenshot_symbol2.png`（符号插入）、`screenshot_insert_check.png`（插入 #check）、`screenshot_abbrev.png`（缩写→）、`screenshot_warm_resume.png`（被回收后重新加载）。