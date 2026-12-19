# Termux 原生 Lean 4 + mathlib4

## 版本
- Lean: `leanprover/lean4` **v4.38.0-rc2**（commit `f0762daa887268d43a6198ba4c4eed7f8e3ad59b`）
- mathlib4: 最新 `master`（commit `094c6c4dd69cbfc98c60cc6559c824c4b975888f`，2026-12-19）

mathlib4 master 的 `lean-toolchain` 要求 `v4.38.0-rc2`，所以 Lean 用这个配套版本。

## 目录
- `toolchain/`  Android bionic aarch64 原生 Lean 工具链（不含 elan / proot）
- `mathlib4/`   mathlib4 仓库源码 + `.lake` 预编译 olean 缓存 + 依赖
- `bin/`        `lean` / `lake` 包装脚本（自动设置 LD_LIBRARY_PATH、LEAN_PATH）
- `env.sh`      把 `bin/` 加入 PATH
- `test/`       `basic.lean` 与 `demo.lean` 示例

## 用法
安装后新开 Termux 会自动加载 `env.sh`；当前会话先执行：

```sh
. ~/lean4/env.sh
lean --version
lean ~/lean4/test/basic.lean
lean ~/lean4/test/demo.lean
```

`lean` 已自动把 mathlib4 及其依赖的 olean 目录加入 `LEAN_PATH`，
所以在任意 `.lean` 文件里直接 `import Mathlib` 即可。

`lake` 包装脚本也可用（`lake --version`），mathlib4 源码在 `~/lean4/mathlib4`。

## 说明
- 为 Android/Termux（bionic，aarch64）交叉编译；已包含 ColorOS/Android MTE 兼容补丁。
- 首次 `import Mathlib` 需要加载大量 olean，内存占用较高（建议前台运行，耐心等一会）。
