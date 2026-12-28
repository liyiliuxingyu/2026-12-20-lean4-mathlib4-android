# 4.39 兜底基础包（旧 UI build7）—— 依赖路径问题与修复

> **2026-12-28 注**：黑屏根因已定位并修复（`layout_code` `#` 分支死循环，build17）；4.39 最终包已通过真机验证。本兜底包不再必需，仅作应急备份；仍未真机验证。

## 目的

新 UI（build11–14）在 PFZM10 上曾出现窗口全黑（`docs/rust-app-ui-audit.md`），而旧 build7 简单 UI
（`dev-lsp.apk`，`liblean4_android.so` 8,016,752 B，sha256 `ec3b04bb9d68b288e238cefc2fe76faa67e44135c5b426922a11b908edc67689`）
在同一手机可正常渲染（`artifacts/old_01.png`）。为在手机接回后能先验证 4.39 工具链 + mathlib4 的加载/编译，
把 build7 `.so` 与 4.39 的 toolchain / mathlib4 / deps 打成一个兜底 APK：
`rust-app/build/lean4-android-4.39-basic.apk`。

## 第一次打包的问题（2026-12-27 15:42 UTC）

- 第一版基础包 `lean4-android-4.39-basic.apk`（2,964,561,681 B，sha256 `50f954e15af1dba5d49ab4295749d73d97e1ef58f60c468832bf5b7559c0d09e`）
  仅用 `--assets-dir assets-nightly`（标准布局：toolchain/ + mathlib/olean/ + mathlib/deps/<pkg>/，无 overlay），
  已通过 zip 完整性、`apksigner verify`（v3）。
- 但静态检查发现 **build7 `.so` 的 `LEAN_PATH` 只包含 `toolchain/lib/lean` 与 `mathlib/olean`，不扫描 `mathlib/deps/*`**：
  - `strings` 检查：build7 `.so` 中 `aesop`/`batteries`/`importGraph`/`LeanSearchClient`/`plausible`/`proofwidgets` 出现次数均为 0；
    `mathlib/deps` 不存在；`deps` 仅有 1 处无关出现（字体/常量区）。引擎字符串区为 `toolchain`、`mathlib`、`olean`、`bin`、`tmp`。
  - 对比：旧 Java v3.2 的 `MainActivity.leanPath()`（git `8750687`）明确把 `mathlib/olean` 与 `mathlib/deps/*` 每个目录都加入 `LEAN_PATH`；
    当前 Rust 新引擎（`src/engine.rs`）也会 `read_dir(mathlib.join("deps"))` 并逐个加入。
  - 主机复现（host Lean 4.39.0-nightly-2026-12-17，`LEAN_PATH=<hostLib>;<abs>/assets-nightly/mathlib/olean`，不含 deps）：
    `import Mathlib` / `import Batteries` 均失败：`error: unknown module prefix 'Batteries'`（exit 1）。
    `LEAN_PATH=<hostLib>;<merged-olean>`（把 7 个依赖包内容合并进 olean 根）时，`import Batteries` + `import Aesop` + `#check Nat.add_comm` 通过（17.3 s，exit 0）。

## 修复：把依赖 olean 合并进 `mathlib/olean`

- `scripts/stage_assets.py` 新增 `--merge-deps`：把 7 个依赖包的 `.lake/build/lib/lean` 内容硬链接进 `mathlib/olean/`（顶层无冲突），
  并省略 `mathlib/deps`。生成 `assets-basic-merged/`：toolchain 14,446 文件 / 2.84 GB，`mathlib/olean` 46,235 文件 / 6.55 GB，`mathlib/deps` 不存在。
  - `--verify-only --merge-deps` 通过（`Init.olean` / `Mathlib.olean` 头均 4.39.0-nightly-2026-12-17 / 9afc056e…）。
  - 该合并布局同时兼容旧 build7 引擎与当前新 UI 引擎（`mathlib/olean` 根即可解析所有模块；deps 目录不存在时新引擎只是不加额外路径）。
- 用 build7 `.so` + `assets-basic-merged` 重新打包 `lean4-android-4.39-basic.apk`（`--sevenzip --skip-verify`，无 overlay；旧 UI 用系统字体、内置符号表与内置 UTC）。
- 结论：**第一次基础包不能作为可用兜底（`import Mathlib` 会缺依赖）；以重新打包的第二版为准**。

## 第二版（当前兜底包）校验结果

- 路径：`rust-app/build/lean4-android-4.39-basic.apk`
- 字节数：2,964,528,412 B；sha256 `a387bdc671d416ee0af113079234b15db943c8c42caffee56d405d538e9069bc`；打包耗时 751.5 s（7-Zip + zipalign + apksigner，含 `--skip-verify`）。
- 条目：60,686；`assets/mathlib/olean` 46,235 项（含 `Aesop.olean`、`Batteries.olean`、`Qq.olean` 等），`assets/mathlib/deps/` 0 项；`assets/rust_assets.tsv` 60,682 行；`lib/arm64-v8a/liblean4_android.so` 8,016,752 B（build7）；`testzip()` 无坏项。
- 签名：`apksigner verify --verbose --print-certs` → **Verifies**（v1/v2 false，v3 true；V3.0 Signer CN=Android Debug，cert SHA-256 `869095c12555374abe7e8ad2d9c371340404e1fc7cdddede4225be6dd3d6459d`）。
- 日志：`artifacts/pack-basic2.log`、`artifacts/apk-verify-basic2.log`。
- 未真机验证（手机仍断开）。

## 已知限制（兜底包）

- 旧 build7 简单 UI：无 hover/补全/函数浏览器/新字体/完整符号面板（只有少量内置符号按钮），部分中文为豆腐块（`artifacts/old_01.png`），并显示过时的“增量快照”文案。
- 旧 build7 引擎使用 rc1 的 LSP 逻辑（`didChange`、TZ 修复），无 4.39 的新诊断/阶段日志；仅用于验证 4.39 工具链/mathlib 加载与编译。
- 仍需先 `adb uninstall com.leanandroid.runner` 再安装（旧数据 `rc1-v6` 标记会让释放逻辑跳过 4.39 资源）。
- 尚未真机验证（手机自 2026-12-27 13:03 UTC 起断开）。