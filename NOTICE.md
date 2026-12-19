# NOTICE

本仓库中的脚本、补丁、Java 源码和文档由项目作者编写。
以下第三方组件未被直接打包进仓库，但构建/运行过程中会使用或修改它们，其原始许可继续适用：

- **Lean 4**（leanprover/lean4）v4.38.0-rc2，Apache-2.0；
  本仓库的 `build/patches/` 包含针对该版本的补丁。
- **mathlib4**（leanprover-community/mathlib4），Apache-2.0；
- **libuv** 1.53.0，MIT；
- **OpenSSL** 3.5.0，Apache-2.0；
- **CaDiCaL** 3.0.1，MIT；
- **leantar** v0.1.22-pre3（leanprover-community），许可见上游仓库；
- **libandroid-spawn**（Termux termux-packages），BSD-2-Clause；
  本仓库 `build/libandroid-spawn/` 中的源码来自 Termux 包补丁。
- **JuliaMono** 字体（APK 资源，未包含在本仓库中），SIL Open Font License 1.1。

完整的上游许可证文本请以对应仓库为准。
