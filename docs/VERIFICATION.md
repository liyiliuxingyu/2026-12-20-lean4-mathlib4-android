# 验证记录（2026-12-20）

设备：Android 15（aarch64），Termux 0.118.0，默认 shell 为 zsh。
安装位置：`/data/data/com.termux/files/home/lean4`。

## 版本

```text
$ lean --version
Lean (version 4.38.0, aarch64-unknown-linux-android30, commit f0762daa887268d43a6198ba4c4eed7f8e3ad59b, Release)
$ lake --version
Lake version 5.0.0-src+f0762da (Lean version 4.38.0)
```

说明：上游版本是 `v4.38.0-rc2`（commit `f0762daa`），但本构建使用默认 version 字符串，
因此 `lean --version` 显示 `4.38.0`。`toolchain/lib/lean/Init.olean` 头部写入的是
`4.38.0-rc2` 与同一个 githash。

## 编译测试

测试文件位于 `termux/test/`（安装后在 `~/lean4/test/`）：

- `basic.lean`：
  ```lean
  import Mathlib.Basic.Real.Basic
  import Mathlib.Tactic.Ring
  example (x y : ℝ) : (x + y) ^ 2 = x ^ 2 + 2 * x * y + y ^ 2 := by ring
  #eval (List.range 10).sum
  ```
  结果：`BASIC_EXIT=0`，real 18.630 s，输出 `45`。
- `medium.lean`：导入 `Mathlib.Analysis.SpecialFunctions.Trigonometric.Basic` 与 `Mathlib.Tactic.Ring`，
  包含 `#check Real.sin_sq_add_cos_sq` 与 `ring` 证明。
  结果：`MEDIUM_EXIT=0`，real 16.268 s；输出 `Real.sin_sq_add_cos_sq (x : ℝ) : Real.sin x ^ 2 + Real.cos x ^ 2 = 1`。
- `demo.lean`：完整 `import Mathlib`，包含 `#check Real.sin_sq_add_cos_sq`、`ring` 证明与 `#eval`。
  结果：`DEMO_EXIT=0`，real 1m32.401 s；输出类型并输出 `45`。

完整日志：

- [verification/termux-diag.log](verification/termux-diag.log)
- [verification/termux-lean4-install.log](verification/termux-lean4-install.log)
- [verification/termux-lean4-tests.log](verification/termux-lean4-tests.log)
- [verification/termux-lean4-demo.log](verification/termux-lean4-demo.log)

## 备注

- 首次完整 `import Mathlib` 内存占用大，本次测试期间后台应用（DSH）曾被系统回收重启，
  但 Termux 中的 Lean 进程最终完成并返回退出码 0。
- 安装包解压、sha256 校验、环境钩子（`~/.zshrc`、`~/.bashrc`）均成功；
  `~/lean4` 中 2890 个标准库 `.olean` 与 mathlib4 的 8821 个 `.olean` 已就位。
