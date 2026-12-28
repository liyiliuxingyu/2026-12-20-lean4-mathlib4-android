# 真机验证 Runbook（PFZM10 / Android 15）

环境：手机需解锁、USB 调试已授权，`adb devices -l` 出现 `6DQSPN6HZ9AQUO4X device`。所有命令在 `C:\Users\liyi\Documents\deepseek-harness\adb` 下执行。

## 0. 连接与前置

```powershell
adb devices -l
adb shell getprop ro.build.version.sdk   # 35 = Android 15
```

若列表为空：检查 USB 线/接口与手机“USB 调试”开关；重启 `adb kill-server; adb start-server`；不要用充电线。

当前手机数据：`/data/user/0/com.leanandroid.runner/files` 有旧 rc1（4.38）`toolchain/` + `mathlib/` 与标记 `.lean-*-ready-rc1-v6`，因此 **dev 包**（不含资源）可复用这些数据；**最终 4.39 完整包必须先卸载**（或清数据），否则旧标记会让释放逻辑跳过 4.39 资源。

> **2026-12-28 更新**：黑屏根因已定位并修复（`layout_code` 的 `#` 分支死循环）；build17 已真机验证 UI 正常，4.39 最终包（versionCode 7 / sha256 `c94ff725…`）已在 PFZM10 完成全新安装与验证（见 `docs/rust-app-verification.md` 与 `docs/rust-app-device-summary.md`）。下面的 build16 二分流程保留作记录；`no_popup`/`no_layouter`/`safe_ui`/`small_fonts` 仅作诊断开关。

## 1. 先验证新 UI（保留旧数据）

```powershell
# 基线：build16 全量 TTF（默认 UI）
python .\lean4-mathlib4-android\rust-app\scripts\device_test.py --apk .\lean4-mathlib4-android\rust-app\build\dev-build16-full.apk --wait 20 --label b16-full
```

脚本会安装（`-r -d`）、清空并设置 flags、启动、等待、保存 `ui.log`/`lean.log`/状态/截图到 `artifacts/device-test/b16-full/`。

### 1.1 读 `ui.log` 判断黑屏位置

| 最后出现的日志 | 含义 | 下一步 |
| --- | --- | --- |
| 停在 `first frame: ui() running`（无 `ui: frame 1 got update`） | 卡在 `engine.shared.lock()`（极不可能）或 eframe 调用 `ui` 前后 | 重跑并抓 logcat/ANR；检查 `files/lean.log` 是否正常 |
| 有 `ui: frame 1 got update` / `ui: tabs done`，停在 `editor: before textedit` | 卡在 TextEdit / 自定义 layouter / CompletionPopup / 首次文本排版/字体 face | 做 T2/T3/T4 与字体变体 |
| 有 `editor: after textedit` 但停在 `editor: symbols done` 之前 | 卡在后续符号/按钮文本排版（字体） | 做 `small_fonts` 与字体变体 |
| 有 `editor: output done` / `ui: view rendered` / `ui: frame 1 done`，但**没有** `ui: frame 2 got update` | `ui()` 已返回；问题在 eframe 渲染/窗口呈现或 repaint 未调度 | 做 T6（窗口/GL/PiP），看是否有 `PiP`/EGL 日志 |
| 出现 `ui: frame 2 got update` 等 | UI 帧循环正常；黑屏是窗口/呈现/合成问题 | 做 T6 |

注意：预热期间 `busy=true`，会每 120ms 请求重绘；首帧正常返回后，约 +120ms 应出现帧 2 日志。

### 1.2 二分开关（无需重编；脚本自动清理旧 flag）

```powershell
python .\...\device_test.py --apk .\...\build\dev-build16-full.apk --wait 20 --flags no_popup --label b16-nopopup
python .\...\device_test.py --apk .\...\build\dev-build16-full.apk --wait 20 --flags no_layouter --label b16-nolayout
python .\...\device_test.py --apk .\...\build\dev-build16-full.apk --wait 20 --flags small_fonts --label b16-smallfonts
python .\...\device_test.py --apk .\...\build\dev-build16-full.apk --wait 20 --flags safe_ui --label b16-safeui
```

### 1.3 字体与资源变体（构建自 build16 .so，均无 PiP 清单属性）

```powershell
# CFF OTF 8.3MB（与 TTF 全量对比）
python .\...\device_test.py --apk .\...\build\dev-build16-otf.apk --wait 20 --label b16-otf
# TrueType 子集 2.37MB（7,954 码点；与 ui-cjk 同覆盖）
python .\...\device_test.py --apk .\...\build\dev-build16-ttfsub.apk --wait 20 --label b16-ttfsub
# build13 单变量对照（无阶段日志）：仅去 PiP 清单 / 仅换 TTF / 去掉 decls / 空资产 / 无 Noto 字体
python .\...\device_test.py --apk .\...\build\dev-nopip.apk --wait 20 --label b13-nopip
python .\...\device_test.py --apk .\...\build\dev-ttf.apk --wait 20 --label b13-ttf
python .\...\device_test.py --apk .\...\build\dev-mini.apk --wait 20 --label b13-nodecls
python .\...\device_test.py --apk .\...\build\dev-empty.apk --wait 20 --label b13-empty
python .\...\device_test.py --apk .\...\build\dev-none.apk --wait 20 --label b13-nofonts
```

判定：`dev-nopip` 能渲染 → 清单 PiP 属性是主因（最终包 build14 已移除，通常即修复）；`dev-nopip` 黑、`dev-ttf` 正常 → 字体路径；两者都黑 → 新 UI/文本栈或窗口呈现；`dev-empty` 能显示错误界面 → GL/窗口正常，问题在资源加载/字体/UI。

### 1.4 若 UI 帧循环正常但屏幕黑（T6）

1. 关闭手机里所有视频画中画（设置/通知栏/最近任务），再启动；
2. `dumpsys window` / `SurfaceFlinger --list` 看我们的 Surface 是否可见；
3. `adb logcat -d | Select-String 'EGL|OpenGL|egui|winit|PiP|lean4_android'`；
4. 尝试旋转/最近任务返回/点按一次（强制重绘）；
5. 如果仅“有视频画中画时黑”，记录为 ColorOS PiP/全屏合成兼容问题。

## 2. 新 UI 正常后：安装最终 4.39 包（清数据）

```powershell
python .\...\device_test.py --apk .\...\build\lean4-android-4.39-rust.apk --uninstall --wait 80 --label final439
```

检查项：

- `lean.log`：出现 `LSP initialized; didOpen doc_version=1`，约 55–70s 后 `LSP compile done errs=0 warns=0 secs=... ok=true was_ready=false`；记录实际秒数。
- 首次运行输出：`#check Real.sin_sq_add_cos_sq`、`#check Nat.add_comm`、`ring`、`#eval ... = 45`。
- `files/ui.log`：`new: fonts done (small_fonts=false; julia=embedded, math=...B, cjk=NotoSansSC-Regular.ttf:...B)`；`first frame`、`frame 1/2 done`。
- `dumpsys package` 版本应为 `versionName=5.1-rust-4.39`、`versionCode=7`；APK sha256 `c94ff725…`。
- 截图：`artifacts/device-test/final439/screenshot.png`。

### 2.1 功能逐项验证（真机手动）

1. **字体/中文**：编辑器与“消息”区中文、数学符号（ℝ、∀、∑、⟨⟩、✓）无方框；函数库中文标签正常。
2. **符号输入**：点分类标签（常用/逻辑/箭头/…）→ 点符号插入；输入 `\to `（空格）→ `→`；`\R `→`ℝ`；`\<= `→`≤`；`\alp7 `→`α7`；输入 `\` 后弹出候选（如 build16 正常 UI）。
3. **hover**：把光标放在 `Real.sin_sq_add_cos_sq` 或 `Nat.add_comm` 上（或点“提示”按钮）→ 出现“提示”卡片含类型/文档；把光标放在无关文本 → 无卡片或提示无信息。
4. **补全**：新起一行输入 `Real.si` → 弹窗出现 `Real.sin…` 候选 → 回车/点选 → 文本为 `Real.sin_sq_add_cos_sq`（保留 `Real.`）；`Real.` 后补全同理。若用 `no_popup`/`safe_ui` 则无弹窗，属预期。
5. **错误诊断**：把代码改成 `#check Nat.add_comm` 下一行加 `bad` → 输出区有 `Test.lean:x:y: error:`、顶部问题条可点、编辑器对应位置红色下划线（若未用 `no_layouter`/`safe_ui`）。
6. **函数库**：切到“函数库”页 → 搜索 `Nat.add_comm`、`List.sum`、`Real.sin_sq_add_cos_sq` → 结果有名称/签名/文档；点“插入 #check”回编辑器并运行通过。
7. **增量**：改一处（如 `#eval (List.range 20).sum`）→ 自动编译耗时（秒级，不是 55s）；点“示例”后同样秒级。
8. **温启动**：按 Home 后立即回到 App（或从最近任务返回）→ 进程仍在时 UI 已就绪、无重新预热；若进程被 ColorOS 杀掉，重开会重新预热（记录实际表现）。
9. **退出/重开**：强制停止再开 → 记录冷启动实际预热秒数；`files/last.lean` 保存了上次代码。

## 3. 兜底包

`build/lean4-android-4.39-basic.apk`（2,964,528,412 B，sha256 `a387bdc671d416ee0af113079234b15db943c8c42caffee56d405d538e9069bc`）：build7 简单 UI（已知可渲染）+ 4.39 工具链/mathlib4。**注：黑屏根因已修复，最终 4.39 包已验证通过；本兜底包不再必需，仅作应急备份（未真机验证）。**

- **为什么是“合并布局”**：build7 的 `LEAN_PATH` 只含 `toolchain/lib/lean` 与 `mathlib/olean`，不扫描 `mathlib/deps`；因此兜底包把 7 个依赖包 olean 合并进 `mathlib/olean`（46,235 项），不含 `mathlib/deps`。第一版基础包（sha256 `50f954e1…`）因缺 deps 不可用，已被当前包覆盖。
- 旧 UI 限制：少量中文豆腐块（`artifacts/old_01.png`）、无 hover/补全/函数库/新字体/完整符号面板；仅用于验证 4.39 预热与编译。
- 安装（**必须全新安装**，旧 `rc1-v6` 标记会跳过 4.39 资源释放）：

```powershell
adb uninstall com.leanandroid.runner
adb install -r -d .\build\lean4-android-4.39-basic.apk
adb shell am start -n com.leanandroid.runner/android.app.NativeActivity
Start-Sleep -Seconds 75
adb shell run-as com.leanandroid.runner cat files/lean.log   # 期望 LSP initialized → 约 55–70 s 后 LSP compile done errs=0 ... ok=true
adb exec-out screencap -p > ..\..\artifacts\basic_after.png
```

- 旧 build7 无 `files/ui.log`；启动后应直接看到旧 UI（含少量豆腐块），状态由“正在加载 mathlib4…”变为“mathlib4 已就绪”，`lean.log` 出现 `LSP compile done errs=0 ...`。若 `import Mathlib` 仍报缺模块，优先检查 `mathlib/olean/Aesop.olean` 是否存在及 `files/lean.log` 具体报错。

## 4. 结果记录

把每次 `artifacts/device-test/<label>/` 的 `ui.log`/`lean.log`/截图/耗时填入 `docs/rust-app-verification.md`；黑屏结论回写 `docs/rust-app-ui-audit.md` 的假设状态。
