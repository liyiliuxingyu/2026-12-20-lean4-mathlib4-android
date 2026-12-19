# 纯安卓版 Lean 4 + mathlib4（aarch64 bionic）

本目录是交叉编译产物：不经过 Ubuntu/proot，直接跑在安卓 bionic 上的 Lean 工具链。

## 版本
- Lean 4.38.0-rc1（commit 4b0b4e960f，与 mathlib4 master 的 lean-toolchain 完全一致）
- mathlib4 master commit：见 mathlib4/COMMIT.txt
- 目标：aarch64-linux-android（bionic，API 30+；本机为 Android 15）

## 目录
- bin/lean —— 安卓原生 lean 编译器
- lib/lean/ —— Init/Std/Lake 标准库与 libleanshared*.so
- mathlib4/olean/ —— mathlib4 的 .olean（跨平台，无需再编译）
- mathlib4/deps/ —— batteries、aesop 等依赖的 .olean
- lean.sh —— 安卓 shell 启动脚本（自动设置 LEAN_PATH）

## 在手机上运行
需要 Shizuku 或 adb shell（手机侧执行，不能在本机 Ubuntu 里跑 bionic 二进制）：

```sh
cp -r /sdcard/Download/DSH-Go/lean-android /data/local/tmp/
chmod -R +x /data/local/tmp/lean-android/bin
/data/local/tmp/lean-android/bin/lean --version
/data/local/tmp/lean-android/lean.sh /data/local/tmp/lean-android/demo.lean
```

或用 Termux：把整个目录放到 Termux 的 home 里，直接执行 bin/lean。

## 已知限制
- lake 尚未链接成功（mathlib 用 olean + lean 直接运行；新建项目的 lake 工作流暂不可用）
- 整库 `import Mathlib` 内存开销大（手机 12G RAM 建议按需 import）
