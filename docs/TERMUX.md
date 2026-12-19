# Termux 安装与使用

本页面对应已经在本机执行并验证过的安装：`~/lean4`。

## 安装目录

```text
~/lean4/
├── bin/lean, bin/lake        包装脚本（设置 LD_LIBRARY_PATH / LEAN_PATH）
├── env.sh                    把 bin/ 加入 PATH
├── toolchain/                aarch64 bionic 工具链（bin、lib/lean、include、share）
├── mathlib4/                 mathlib4 master 源码 + .lake 缓存（olean、server、private、ir、依赖包）
├── test/basic.lean, medium.lean, demo.lean
├── README.md, VERSION.txt
```

`~/lean4/bin/lean` 的内容概要：

- `LD_LIBRARY_PATH` 加入 `toolchain/lib/lean`；
- `LEAN_PATH` 指向 `mathlib4/.lake/build/lib/lean`，并遍历
  `mathlib4/.lake/packages/*/.lake/build/lib/lean`；
- 然后 `exec toolchain/bin/lean`。

`bin/lake` 同样设置 `LD_LIBRARY_PATH`，并把 `toolchain/bin` 放到 `PATH` 前面后执行 `toolchain/bin/lake`。

## 安装命令（本次实际执行）

安装脚本：`termux/termux-install-lean4.sh`（原文件在 `/sdcard/Download/DSH-Go/`）。
它完成：

1. 检查 `/sdcard/Download/DSH-Go/lean4-termux.tar.gz` 及其 `.sha256`；
2. 解压到 `$HOME` 生成 `~/lean4`；
3. 把 `fixed/*.lean`（修正后的测试文件）复制到 `~/lean4/test/`；
4. 向 `~/.bashrc`、`~/.zshrc`、`~/.profile`（存在时）追加加载 `lean4/env.sh` 的一行；
5. 运行 `lean --version`、`lake --version`、基础测试和完整 `import Mathlib` 测试，日志写到
   `/sdcard/Download/DSH-Go/termux-lean4-install.log`。

在 Termux 中手动执行（需要存储权限）：

```sh
bash /sdcard/Download/DSH-Go/termux-install-lean4.sh
```

注意：脚本会在 `~/lean4` 已存在时拒绝覆盖；tar 和 `fixed/` 目录应放在
`/sdcard/Download/DSH-Go/`（脚本当前硬编码了该路径）。

## 日常使用

新开 Termux 会自动加载 `env.sh`；也可以手动：

```sh
. ~/lean4/env.sh
lean --version
lean ~/lean4/test/basic.lean
lean ~/lean4/test/medium.lean
lean ~/lean4/test/demo.lean
```

在任意目录写 Lean 文件后直接 `lean file.lean` 即可；文件里可以 `import Mathlib`。

## 测试结果

来自安装/测试日志（完整文件在 `docs/verification/`）：

- `lean --version` → `Lean (version 4.38.0, aarch64-unknown-linux-android30, commit f0762daa..., Release)`
- `lake --version` → `Lake version 5.0.0-src+f0762da (Lean version 4.38.0)`
- `basic.lean`：exit 0（18.630 s）
- `medium.lean`：exit 0（16.268 s，`#check Real.sin_sq_add_cos_sq` + `ring`）
- `demo.lean`（完整 `import Mathlib`）：exit 0（1m32.401 s，#eval = 45）

## 内存与性能提示

- 完整 `import Mathlib` 首次加载需要约 1.5 分钟，内存占用高；在手机上建议前台运行并关闭其他大应用，
  日常可改为 `import Mathlib.Analysis...` 等按需导入。
- 本机有 12 GB 内存，验证时后台应用被系统回收过；这属于内存压力，不是安装损坏。
- `~/lean4` 不含 `.git`，占空间主要是 `mathlib4/.lake` 的预编译文件（约 8 GB）。

## 卸载

```sh
rm -rf ~/lean4
# 再手动删除 ~/.zshrc / ~/.bashrc 中这一行：
# [ -f "$HOME/lean4/env.sh" ] && . "$HOME/lean4/env.sh"
```

## 其它脚本

- `termux/termux-fix-tests.sh`：把 `fixed/` 下修正后的测试文件复制到 `~/lean4/test/` 并重跑 basic/medium。
- `termux/termux-run-demo.sh`：只跑完整 `import Mathlib` 的 `demo.lean`，日志在 `/sdcard/Download/DSH-Go/termux-lean4-demo.log`。
- `termux/termux-diag.sh`：检查 Termux 环境（`HOME`、`PREFIX`、zsh/bash 配置、已有目录等）。
- `termux/legacy/`：早期 rc1 阶段的测试脚本，仅作历史记录，请勿用于当前 rc2 安装。
