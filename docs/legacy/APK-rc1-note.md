# Lean4 Android APK 说明（最新版）

文件：/sdcard/Download/DSH-Go/lean4-android.apk（约 3.19GB，debug 签名）

## 内容
- 内置纯安卓(bionic)版 Lean 4.38.0-rc1 工具链（lean/lake/leanc 等）
- 完整 Init/Std/Lake 标准库 olean（含 .olean.private/.server/.ir/.sig，14338 个文件）
- mathlib4 master 的 olean 缓存（46241 个独立文件）以 assets/mathlib/** 预置在 APK
  首次启动从 APK 并行复制到应用私有目录（可续传，完成后写 mathlib/.complete）
- 实时编译（1.2s 防抖，顶栏显示 通过/错误数/耗时）
- Lean 特殊符号栏（∀∃→↔λℕℝ⊆⟨⟩⊢ 等 80+ 符号，点按插入光标处）
- JuliaMono 编程字体；界面仿 live.lean-lang.org（λ Lean Live 风格）

## 关键修复
1. targetSdk 28（与 Termux 一致）允许从应用数据目录执行 lean
2. 顶部 WindowInsets 边距，代码不被状态栏遮挡
3. Lean 运行时 MTE 兼容补丁：object.cpp 删除工作队列改用 std::vector（lean4#13113）
4. 工具链 assets 补齐 Init/Std/Lake 全部子模块文件

## 已验证（真机 Termux，bionic + MTE 环境）
- lean --version -> Lean (version 4.38.0, aarch64-unknown-linux-android30, commit 4b0b4e96...)
- 编译 #eval/(List.range 10).sum 与 #check Nat.add_comm -> 输出 45 与 Nat.add_comm 类型，EXIT_CODE=0
- 证明 MTE 补丁有效、标准库完整、Lean 可在真机安卓环境编译文件

## 待完成
- APK 安装与界面内最终验证（Shizuku 停止中，可手动点 APK 安装或重启 Shizuku）
- Termux 中 mathlib 测试（脚本 termux-mathlib-test.sh 已备好，Termux 正被另一会话占用）
