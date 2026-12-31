# Lean Live v5.1 — Lean 4.39 nightly + mathlib4（Android / PFZM10 真机验证通过）

> GitHub Release：https://github.com/liyiliuxingyu/2026-12-20-lean4-mathlib4-android/releases/tag/v5.1-rust-4.39
> 对应提交：`66cbd5b`（main）。本文件同步自 Release 资产 `README-4.39.md`。

纯 Rust（eframe/egui + NativeActivity，无 Java/Kotlin/Gradle/DEX）的 Lean 4 编辑器：内置 Lean **4.39.0-nightly-2026-12-17**（`9afc056e`）工具链与本地 mathlib4 预编译 olean，常驻 `lean --server` LSP。
2026-12-28 已在 **PFZM10（Android 15 / API 35 / arm64-v8a）** 上完成全新安装与真机验证。

## 下载与合并（最终包被拆为 45 卷）

GitHub Release 单文件上限 2 GiB，最终 APK 为 2,998,744,073 B（2.86 GiB），因此按 64 MiB 分卷：

- `lean4-android-4.39-rust.apk.part01` … `.part45`（前 44 卷各 67,108,864 B；第 45 卷 45,954,057 B）
- `lean4-android-4.39-rust.apk.sha256`、`SHA256SUMS.txt`（含每卷与合并后 APK 的 SHA-256）、`README-4.39.md`（本文件）
- `dev-build17.apk`（40.3 MiB，build17 shell 包；复用已释放数据，供调试/复现，**不是**完整包）

合并命令（把 45 个 part 与校验文件下载到同一目录）：

```bash
# Linux / macOS
cat lean4-android-4.39-rust.apk.part* > lean4-android-4.39-rust.apk
sha256sum lean4-android-4.39-rust.apk
```

```bat
:: Windows（cmd；part01..part45 字典序即正确顺序）
copy /b lean4-android-4.39-rust.apk.part* lean4-android-4.39-rust.apk
certutil -hashfile lean4-android-4.39-rust.apk SHA256
```

合并后校验：**2,998,744,073 B**，sha256 `c94ff72503c4822624608676c1dbc9517decbec1330c6b1803af42f2cf850f78`（已用同一 45 卷流式重算验证一致）。

## 包信息

| 项 | 值 |
| --- | --- |
| 文件名 | `lean4-android-4.39-rust.apk` |
| 大小 | 2,998,744,073 B（2.999 GB / 2.86 GiB） |
| sha256 | `c94ff72503c4822624608676c1dbc9517decbec1330c6b1803af42f2cf850f78` |
| versionName / versionCode | `5.1-rust-4.39` / `7` |
| minSdk / targetSdk | 30 / 28 |
| ABI | arm64-v8a |
| 签名 | APK Signature Scheme v3（`apksigner verify` → Verifies；debug 证书 SHA-256 `869095c12555374abe7e8ad2d9c371340404e1fc7cdddede4225be6dd3d6459d`） |
| 条目 | 60,698（assets 60,695；`rust_assets.tsv` 60,682 行；`decls.tsv` 341,190 条） |
| 构建 | Lean 4.39.0-nightly-2026-12-17 + 本地 mathlib4；NDK r30、build-tools 37.0、platform 37.2、Rust 1.100；打包 772.1 s |

## 安装

> **卸载前请先备份 Lean 代码。** 卸载旧版会删除应用专属存储，包括编辑器自动保存的 `last.lean`。请先将编辑器中的代码复制到应用专属目录之外（例如共享的 Documents 或 Download 文件夹）另存为独立的 `.lean` 文件，并重新打开确认内容完整可读，再执行下面的卸载命令。应用内自动保存不能代替备份。

```powershell
# 必须先卸载旧版（旧数据带 rc1-v6 标记，会让释放逻辑跳过 4.39 资源）
adb uninstall com.leanandroid.runner
adb install -r -d .\lean4-android-4.39-rust.apk    # 实测流式安装约 332 s
adb shell am start -n com.leanandroid.runner/android.app.NativeActivity
```

- 首次启动：UI 立即渲染；约 22 s 释放 9.4 GB 资源；约 50 s 完成 mathlib4 预热（进程启动到就绪 **71.7 s**），顶部显示 `✓ mathlib4 已就绪 · 49.7s`。期间请保持前台。
- 之后就绪状态下增量编译约 0.3–0.4 s；但本机 ColorOS 在按 Home 后约 2.5 s 回收后台进程，重新打开需再次预热（实测 52.13 s，数据不会重新释放）。

## 真机验证摘要（PFZM10，2026-12-28）

- 默认代码输出：`Real.sin_sq_add_cos_sq (x : ℝ) : Real.sin x ^ 2 + Real.cos x ^ 2 = 1`、`Nat.add_comm (n m : ℕ) : n + m = m + n`、`Goals accomplished!`、`45`。
- 界面/字体：中文、`ℝ`/`ℕ`/`≤`/`→` 无豆腐块；语法高亮、15 类符号面板、运行/提示/清空/示例按钮、消息卡片正常。
- 函数库：341,190 条声明；`Real.sin` → 100 条结果；详情 `nonrec def sin (x : ℝ) : ℝ` + 文档 + 模块；`插入 #check` 后输出 `Real.sin (x : ℝ) : ℝ`（0.36 s）。
- 补全：`Real.sin` → 120 项候选弹窗；hover：117–139 字符内容；符号按钮插入 `→`；`\to `+空格 → `→`；错误范围红色下划线；增量 0.27–0.44 s。
- 黑屏根因已修复：`layout_code` 中 `#` 命令高亮分支死循环（`let mut j = i;` 遇 `#check`/`#eval` 不推进），build17 改为 `styles[i] = 5; let mut j = i + 1;`。

## 已知限制

- 首次/被系统回收后启动需约 50–72 s 预热（上游 lean4#17500 使快照不可用，`lean --server` 不转发 `--incr-load`）；后台常驻在本机不可行（ColorOS 回收；纯 Rust 无前台服务）。
- 函数库页部分长文本横向裁切未换行；补全弹窗打开时可能遮挡 hover 卡片。
- 默认 debug 签名（未发布正式签名密钥）。

## 源码与复现

- 仓库：https://github.com/liyiliuxingyu/2026-12-20-lean4-mathlib4-android （`main` = `66cbd5b`）
- 构建/验证文档：`rust-app/README.md`、`docs/rust-app-verification.md`、`docs/rust-app-device-summary.md`、`docs/rust-app-ui-audit.md`、`docs/rust-app-device-runbook.md`
- 可复现脚本：`rust-app/scripts/stage_assets.py`（`--merge-deps`）、`pack_apk.py`、`build_decl_index.py`、`device_test.py`、`build_local.ps1`
- 本 release 的 `SHA256SUMS.txt` 包含每一卷与合并后 APK 的校验和；合并后与仓库记录的 APK 哈希一致。
