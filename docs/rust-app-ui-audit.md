# UI 黑屏审计报告（build13 对比 build7）

## 0.5 POST-AUDIT 结论更新（2026-12-28，真机定位，已推翻“未找到 bug”）

**根因已找到并修复**：`src/lib.rs` 自定义 layouter `layout_code` 的 `#` 命令高亮分支存在**死循环**：

```rust
if c == '#' && i + 1 < n && chars[i + 1].is_ascii_alphabetic() {
    let mut j = i;                                   // ← j 从 i 开始
    while j < n && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') { styles[j] = 5; j += 1; }
    i = j;                                           // ← chars[i] 是 #，循环体不执行，j == i → i 不变，死循环
    continue;
}
```

- 默认代码包含 `#check Real.sin_sq_add_cos_sq`、`#check Nat.add_comm`、`#eval (List.range 10).sum`，因此**首帧第一次排版到 `#` 就永久循环**，UI 线程卡在 `editor: before textedit` 与 `after textedit` 之间；进程与 Lean 后台线程正常，所以表现为黑屏但进程存活。
- 修复：`styles[i] = 5; let mut j = i + 1;`（`#` 自身与后续字母数字都按命令着色，且保证推进）。

**真机 A/B 证据（build16 诊断包，PFZM10；日志在 `artifacts/device-test/`）**：

| 测试 | flags | 结果 |
| --- | --- | --- |
| T1 | （无） | `ui.log` 停在 `editor: before textedit`，无 `after textedit` / `frame 1 done`；屏幕黑 |
| T2 | `no_popup` | 同样停在 `editor: before textedit` → **补全弹窗无关** |
| T3 | `no_layouter`（默认 layouter，弹窗仍开） | `editor: after textedit` → `ui: view rendered` → `ui: frame 1 done` → `ui: frame 2 got update` 全部出现 → **自定义 layouter 是唯一原因** |

- 由此排除：字体（TTF/OTF/大小）、Manifest PiP/缩放属性、`decls` 后台加载、CompletionPopup、EGL/呈现路径。旧 build7 能渲染是因为它没有自定义 layouter。
- 审计原 H1（首帧 UI 线程卡在编辑器文本栈，30–35%）方向正确，但漏掉了 `#` 分支的推进错误；H2/H3/H4/H5 均被真机 A/B 排除。
- 修复版本 **build17**（`versionName 5.1-rust-4.39` / `versionCode 7`）；真机验证结果见 `docs/rust-app-verification.md`。
- **最终 4.39 包验证（2026-12-28）**：用 build17 重打的最终包已全新安装并通过真机验证（UI/预热/输出/字体/符号/hover/补全/函数库/错误下划线/缩写），详见 `docs/rust-app-verification.md` 与 `docs/rust-app-device-summary.md`。

---

日期：2026-12-27 23:xx（Asia/Shanghai）。范围：只读审计 `lean4-mathlib4-android/rust-app/` 源码、APK 构建产物、截图/日志记录与 cargo registry 中的 egui/epaint/skrifa 源码；未修改 Rust 源、清单或资产；未使用 adb/手机。本报告写入 `artifacts/ui-audit/`。

## 0. 结论摘要（TL;DR）

1. **没有找到能坐实“首帧必然卡死/死锁/无限循环/panic”的代码级 bug。** `ui()` 前的初始化（engine、字体读取、符号表、函数库线程）全部有日志并完成；`ui()` 内会阻塞 UI 线程的调用只有 engine `shared` 互斥锁（极短）、`ui_log` 文件追加、egui 布局/字体排版；未发现与后台线程的锁反转或无限循环。
2. **“卡在 ui() 首帧”与“首帧完成但窗口/渲染黑屏”在 build13 的日志里无法区分**：build13 只在 `ui()` 开头打了一行 `first frame: ui() running`，没有任何“帧完成”日志。背景 Lean 线程继续跑、进程存活、`hasDrawn=true` 都不能证明 egui 帧完成，也不能证明 UI 线程卡死。build14/15 的阶段日志（frame 1/2）是决定性证据：只要看到 `ui: frame 2 got update` / `ui: view rendered`，就说明 `ui()` 返回了，问题在渲染/窗口层；若停在 `editor: before textedit`，才说明卡在 TextEdit/排版/字体。
3. **重要事实修正：epaint 0.38.1 在 Android 上根本不用 ab_glyph。** 它用 `harfrust 0.15`（shaping）+ `skrifa 0.49`（字体解析/outline）+ `vello_cpu 0.4`（CPU 光栅化）；`ab_glyph` 只被 `sctk-adwaita`（Wayland 窗口装饰）依赖。README/`assets/fonts/README.md` 里“ab_glyph 的 CFF 兼容风险”的前提是错的，CFF OTF（build13 的 `NotoSansSC-Regular.otf`）由 skrifa 解析，本身支持 CFF。因此“CFF 字体导致黑屏、换 TTF 就修好”的推理链不成立；build14 的 TTF 更换最多只改变了首个中文字形触发时的 face 初始化路径，且可能更慢（见 H2）。
4. **build10–12 的黑屏早于 build13，且不是移除 PiP JNI 就能消除**：`dev-features.apk`/`dev-features2.apk` 的 `.so` 中含 `setAutoEnterEnabled`（PiP JNI），截图 `feat_02/03`（20:49/20:50）已黑屏；`dev-features3.apk`（build13）`.so` 中该字符串为 0 次（JNI 调用已移除），但 21:00:15 的 `feat_04.png` 仍黑屏。也就是说：**PiP JNI 调用不是黑屏的必要条件**；剩下与 build7 的差异中，PiP 清单属性、完整 CFF 字体、新 UI（CompletionPopup/自定义 layouter）、decls 后台加载四者都仍未被单独排除。
5. **截图里的“只有电池+视频画中画”值得注意**：三张黑屏截图（1080×2412）里，状态栏区域全黑，只有右上角绿色电池 77 可见，时间/信号/Wi-Fi/充电图标都没有，底部手势条可见；而旧 build7 正常截图是浅色状态栏+深色图标，app 内容从状态栏下方开始。当前主题是 `Theme.Material.Light.NoActionBar` + 白色 `windowBackground` + `statusBarColor=#FFFFFFFF` + `windowLightStatusBar=true`。若只是 egui 中央面板没画出来，更可能看到白色启动窗/白底与正常状态栏；全屏连状态栏一起黑、且深色状态栏图标不可见（绿色电池和浅色手势条仍可见），更像是**应用窗口覆盖了状态栏并呈黑色**，或 ColorOS 的窗口/全屏/PiP 合成状态异常。此点支持“窗口/清单/PiP 交互”或“应用窗口已经显示但内容全黑”，而不是单纯 `ui()` 卡住。
6. **build15 的 safe 开关与日志本身没有逻辑 bug，但 build14（最终 4.39 APK 所用 `.so`）没有 safe 开关**，且最终 APK 是完整 3GB 安装包；真机二分请用 `dev-build15.apk`。`trace = frame_no <= 2` 意味着首帧完成且 `busy=true` 时（预热期 `request_repaint_after(120ms)`），约 120ms 后必有第 2 帧日志；看不到第 2 帧才说明首帧没返回或重绘没被调度。

## 1. 各 APK 实际内容（从 APK 字节核验，不依赖文档）

见脚本 `artifacts/ui-audit/inspect_builds.py`、`inspect_old_builds.py`、`diff_apks.py`。

| APK | 时间 | `.so` | 关键内容（`.so` 字符串 / assets） | 对照 build13 的差异 |
|---|---|---|---|---|
| `dev-lsp.apk`（build7，正常） | 19:35 | 8,016,752 B | 无 `CompletionPopup`、无 `editor:*`/`ui: frame` 日志、无 `first frame` 日志、无 `decls.tsv`、无 PiP JNI；`.so` 引用 `NotoSansSC-Regular.otf` 但 APK 未带字体资产 → 实际走 `include_bytes!("../assets/ui-cjk.ttf")`（当时为 95 KB YaHei TrueType 子集）+ JuliaMono；默认 TextEdit layouter | 旧 UI |
| `dev-features.apk`（build10/11） | 20:32 | 9,929,728 B | `setAutoEnterEnabled`×2（PiP JNI 存在）、`CompletionPopup`、OTF 资产（8.3 MB CFF）、`decls.tsv`、`NotoSansMath`；无 `first frame` 日志 | PiP JNI + 新 UI + CFF + decls |
| `dev-features2.apk`（build11/12） | 20:48 | 9,930,168 B | 同上（PiP JNI 存在、OTF、新 UI、decls） | 同上；`feat_02/03` 截图来自此版本（20:49/20:50） |
| `dev-features3.apk`（build13） | 20:59 | 9,917,912 B | **不含** `setAutoEnterEnabled`（PiP JNI 已移除）；**不含** `ui: frame`、`editor:*` 阶段日志、`diagnostic mode`/safe 开关；只有一行 `first frame: ui() running`；字体只引用 `NotoSansSC-Regular.otf`（无 TTF 引用）；assets 只有 OTF（无 TTF） | 基线 |
| `dev-nopip.apk` | 21:02 | 9,917,912 B（与 build13 相同） | 与 build13 **仅** `AndroidManifest.xml` 不同（zip 条目 CRC 比对确认）；assets 完全相同 | 单变量：清单 PiP/resizeable 属性 |
| `dev-ttf.apk` | 21:09 | 9,917,912 B（build13 `.so`） | 与 build13 差 `AndroidManifest.xml` + `assets/NotoSansSC-Regular.otf`（内容换成 10.6 MB TrueType 字节但仍叫 `.otf`）；`dev-nopip`→`dev-ttf` 是单变量：CFF→TTF | 清单 + 字体 |
| `dev-none.apk` | 21:10 | 9,917,912 B（build13 `.so`） | 无 `NotoSansSC*`、无 `NotoSansMath`；回退到内嵌 1.85 MB `ui-cjk.ttf`（**CFF 字节、仅扩展名 .ttf**）+ JuliaMono | 清单 + 去掉完整 Noto 字体 |
| `dev-mini.apk` | 21:11 | 9,917,912 B（build13 `.so`） | 无 `decls.tsv`，其余字体/资产同 build13 | 清单 + 去掉 decls |
| `dev-empty.apk` | 21:12 | 9,917,912 B（build13 `.so`） | 仅 `assets/rust_assets.tsv`，无任何字体/TSV/decls | 清单 + 空资产（验证内置字体常量与错误路径） |
| `dev-build14.apk` | 21:27 | 9,918,584 B | TTF 优先（`.so` 同时含 `.ttf` 与 `.otf` 字符串）；**含阶段日志**（`ui: frame `、`editor: start/before textedit/after textedit/symbols done/actions done/output done`、`ui: view rendered`）；无 `diagnostic mode`/safe 开关；assets 同时含 OTF 与 TTF；清单无 PiP 属性 | 构建 14 |
| `dev-build15.apk` | 22:41 | 9,920,104 B | build14 + safe 开关（`diagnostic mode`、`safe_ui`×2、`no_popup`×2、`no_layouter`×2）；assets 同 build14 | 构建 15（诊断包） |

注意：`dev-ttf`/`dev-none`/`dev-mini`/`dev-empty` 相对 build13 同时改了清单（`AndroidManifest.xml` 不同）；它们彼此比较或与 `dev-nopip` 比较才是单变量。`dev-none` 的 fallback `ui-cjk.ttf` 仍是 CFF 字节（见 `assets/fonts/README.md`），不是 TrueType 对照。

另：`docs/rust-app-verification.md` 第 45 行把 build13 写成“移除 PiP 运行时调用、加入 UI 阶段日志、TTF 偏好”，与 APK 字节不符（阶段日志/TTF 偏好是 build14 才加入）；该文档记录不准确。

## 2. 截图与窗口状态解读

- `old_01.png`（build7，21:01）：状态栏浅色背景、深色时间/网速/双 5G/Wi-Fi/电池+充电图标；下方是 `λ Lean Live`、`正在加载 mathlib4…`、编辑器卡片、符号行、运行/清空/示例按钮、输出卡片；中间悬浮系统视频 PiP。应用 targetSdk 28，内容从状态栏下方开始。
- `feat_02.png`/`feat_03.png`（build11/12，20:49/20:50）与 `feat_04.png`（build13，21:00:15）：1080×2412 全黑；**状态栏区域也黑，只剩右上绿色电池 77**；中央悬浮同一个系统视频 PiP；底部手势条（浅灰）可见。无任何 app 像素、无启动窗白底。
- 当前主题 `res/values/styles.xml`：`windowBackground=#FFFFFFFF`、`statusBarColor=#FFFFFFFF`、`windowLightStatusBar=true`、`navigationBarColor=#FFFFFFFF`、`windowLightNavigationBar=true`。即“正常首帧未出现”时，理论上至少应看到白色启动/窗口背景与白底状态栏；全黑并把浅色状态栏区域一起覆盖，说明要么 native window 已显示了黑色缓冲（egui 清屏色/未初始化 EGL surface）且窗口延伸到状态栏区域，要么任务窗口被系统以异常方式合成/裁切。深色状态栏图标（时间/信号）在黑底上不可见、绿色电池与浅色手势条可见，正好符合“黑色应用窗口盖住状态栏区域”。
- `dumpsys` 的 `hasDrawn=true`/`firstWindowDrawn=true` 只说明 WindowManager 侧窗口已报告绘制/显示，不能证明 egui 完成并提交了一帧；`gfxinfo Total frames rendered: 0` 对 NativeActivity + 原生 EGL SurfaceView 通常不计数（HWUI 统计），不能作为“0 帧”的直接证据。两者都不改变“需要设备上的阶段日志”的结论。
- `mLastReportedPictureInPictureMode=false` + `topResumedActivity=本 App` + 全屏 bounds：不是真正的 PiP 模式；但 ColorOS 在已有视频 PiP 时对 `supportsPictureInPicture`/`resizeableActivity` 的处理、以及窗口过渡/合成仍可能有 OEM 特异行为（项目 README 已记录 PiP JNI 真机上导致过窗口异常）。不能仅凭清单属性断言“只是清单问题”，也不能完全排除。

## 3. 代码级审查结果（首帧路径，逐项）

### 3.1 初始化阶段（已由日志证明完成）
- `android_main`（lib.rs:1249-1273）→ `engine::get_or_spawn`（spawn 后台线程）→ `eframe::run_native` → `LeanApp::new`。
- `LeanApp::new`（142-203）：`install_fonts` 读取资产 + `ctx.set_fonts`；`load_symbol_db` 读 2 个 TSV；`library::spawn_loader` 只 spawn 线程（读 77 MB 在后台）；读 `last.lean`；返回。`ui.log` 已记录 `new: fonts done`、`new: symbols done`、`new: library loader spawned`、`new: returning`，说明这段没有卡住。
- `install_fonts`（1220-1247）：`FontData::from_owned` 不解析字体，`ctx.set_fonts` 只重建 `FontsImpl`（`FontsImpl::new` 不创建任何 FontFace，见 epaint fonts.rs:511-529）；**真正的字体 face 解析是惰性的**，在首次排版解析某字符所属字体时由 `FaceStore` 调 `FontFace::new`（face_store.rs:66）。因此首个中文字符（状态栏/标题里的 `加载 mathlib4…`、`Lean Live` 之后的 `已就绪` 等）会在**首帧 `ui()` 内**首次创建 CJK face，这是 build7 与 build13 的一个真实差异点（build7 用内嵌 95 KB TrueType 子集；build13 用 8.3 MB CFF）。

### 3.2 锁 / 死锁 / 阻塞
- `ui()` 首行后取 `self.engine.shared.lock().map(|g| g.clone())`（lib.rs:658）。后台 `Helper::set/patch`（engine.rs:160-169）只在写入时短暂持锁，`helper.log`、`rx.recv_timeout(25ms)`、LSP I/O 都不持锁。没有锁反转；事件循环每轮 `try_recv` + 25 ms 超时，不会永久持锁。
- `library`：UI 只在 `self.library.try_lock()`（lib.rs:743，非阻塞）取 loading；`library_ui` 才 `lock()`（1028，选中函数库页时）；后台线程（library.rs:35-56）只在最后 `lock()` 替换 `decls`，不会跨 I/O 持锁。首帧 view=Editor，不进入 `library_ui`。`spawn_loader` 的线程即使解析 341k 行数秒，也不会阻塞 UI 线程；最多争抢 CPU。`AAssetManager` 在后台线程读取、UI 线程在 `new()` 之后不再碰资产（`ui()` 无资产调用），没有 AAssetManager 并发问题；Android NDK 的 `AAssetManager_open/read` 支持多线程。
- `LAST_CODE` 静态锁只在 `send_compile` / 初始化读一次，短暂。无死锁点。
- 唯一可能长时间占 UI 线程的是：egui 首帧排版/字体初始化、`ui_log` 文件 I/O（f2fs 上每次 open+append+close 通常 <1 ms，可排除永久卡死）、`show_soft_input`/JNI（首帧不触发；只有点击才调用）。

### 3.3 自定义 layouter（lib.rs:479-579、769-771）
- `ui.fonts_mut(|f| f.row_height(...))` 与 `ui.fonts_mut(|f| f.layout_job(job))`：**与 egui 自带 default layouter 完全相同的用法**（egui 0.38.1 `text_edit/builder.rs:575-576, 586-602`，default layouter 内部也调 `ui.fonts_mut(|f| f.layout_job(...))`，并同样设置 `keep_trailing_whitespace=true`、`line_height=Some(row_height+extra)`）。`layouter` 由 atom closure 调用（builder.rs:771/786），并非在持有 fonts 锁时调用；default layouter 是反证。**“layouter 里 ui.fonts_mut 自锁”不成立。**
- `layout_code` 的循环均严格前进（注释、字符串、`#` 命令、关键字、数字），无无限循环；字节偏移由 `chars()` 的 `len_utf8` 构造，`&text[offsets[i]..offsets[j]]` 边界合法；`i<j<=n`；空文本走 `job.append("", ...)`。样式段数虽多（≈ 每字符 run），但线性、数据量仅默认代码 ~200 字符。未发现越界/panic/死循环。
- `TextFormat { line_height: Some(...), ..Default::default() }` 与 egui default layouter 一致；未见 epaint 0.38.1 在 `line_height`/`keep_trailing_whitespace` 组合下的明显死循环。自定义 layouter 仍是“新且复杂”的差异点，但不是已证实的 bug。

### 3.4 CompletionPopup（lib.rs:809-812；egui 0.38.1 `widgets/text_edit/completion.rs`）
- 首帧：`comp_token == 0` → `comp_snapshot = None`（lib.rs:757-759）；默认代码不含 `\`，光标在末尾（空词）→ `build_suggestions` 返回空（581-647）；`is_open = response.has_focus() && !suggestions.is_empty() && ...`（completion.rs:344）→ 首帧未聚焦、suggestions 为空，**弹出层不会打开**。
- `request_discard` 仅在 `resize = is_open && state.open && suggestions.len() != state.num_suggestions`（completion.rs:346-352）时触发；首帧 `state.open=false`，不会触发。即使后续弹层打开，discard 后下一 pass 的 `num_suggestions` 已更新为同值，不会死循环。`word_range_before_cursor` 等均为线性遍历。
- 没有发现首帧可触发的 `request_discard` 循环、panic 或死锁。CompletionPopup 仍是差异点（旧 build7 没有），但静态看首帧不活跃。

### 3.5 字体/文本栈（最重要的认知修正）
- `epaint-0.38.1/Cargo.toml:124-125,157-163,179-186`：`harfrust 0.15.0`、`skrifa 0.49.0`、`vello_cpu 0.4.0`、`font-types 0.12.7`；`Cargo.lock:503-526` 的 epaint 依赖列表无 `ab_glyph`。`Cargo.lock:1731-1742` 显示 `ab_glyph` 仅由 `sctk-adwaita`（Wayland）使用。**Android 上不存在 ab_glyph/CFF 兼容问题。**
- `FontFace::new`（epaint font_face.rs:421-484）：`harfrust::Font::new` 解析、`skrifa::FontRef::from_index`、`Hinting::new`。对 CFF（`OutlineCollectionKind` 非 Glyf/Varc），`OutlineGlyphCollection::prefer_interpreter()` 返回 `true`（skrifa-0.49.0 outline/mod.rs:711-717 的 `_ => true`），因此 CFF 走 `Engine::Interpreter`，**不会**做自动 hinter 的全字体扫描。
- 对 build14 的 TTF：`NotoSansSC-Regular.ttf` 是可变字体实例化出的 glyf 字体；若它没有 TrueType 指令（CJK 可变字体通常没有），`glyf.prefer_interpreter()` 为 false → `hinting_engine` 走 `Engine::Auto(Some(GlyphStyles::new(outlines)))`（font_face.rs:339-347）；`GlyphStyles::new`（skrifa autohint/instance.rs:44-61）会按 glyph_count 建表、遍历 cmap 与 OpenType 特性覆盖，即**对 6 万多字形做一次全量扫描**，在手机上可能是数百 ms 到数秒，甚至比 CFF 的解释器路径更慢。也就是说：**TTF 更换并不显然“更安全/更快”，不应把 build14 当确定修复。**
- 字体 face 创建后每个新字形走 `rasterize_glyph`（font_face.rs:105-195）→ skrifa outline + `vello_cpu` 光栅化（`RenderContext`/`Pixmap` 每字形分配）。首帧需要光栅化 UI 上所有中英文/符号字形（几十到上百个）。这是有界工作量，但在 2 核手机 + `opt-level="s"` 下可能造成明显启动延迟；若字体表/字形触发 skrifa/vello_cpu 异常，则不属于静态可判定的“已证实 bug”。
- 没有缺字 panic：`MissingGlyphPolicy` 默认 `Tofu`（fonts.rs:56-68），egui 未设 `Panic`；`FontDefinitions` 的 `panic!`（font_definitions.rs:249）只在字体族引用不存在字体名时触发，而本代码先把 `julia`/`notomath`/`cjk` 插入 `font_data` 再构建 families，名字均存在。
- 结论：字体/首帧首次 face 初始化仍是一个**合理嫌疑**（build7 用 95 KB 小 TrueType 子集；build13 用 8.3 MB CFF 全量；build14 换 10.6 MB TTF 可能更慢），但原因不是 ab_glyph，也不是已确认的代码 bug。需要用 `dev-ttf` / `dev-none` / `safe_ui` 实测区分“字体初始化慢/卡”与“TextEdit/弹层”及“清单/窗口”。

### 3.6 后台 decls 加载（library.rs / extract.rs）
- 77,365,459 B `decls.tsv`、341,190 行；`read_asset_bytes` 全量读入 `Vec<u8>` → `String::from_utf8_lossy` → 按行 split → `Vec<Decl>`（每行多 String），可能占数百 MB 内存、CPU 数秒。发生在 `decl-index` 线程；UI 仅 `try_lock`。
- 风险：内存压力（低端/后台限制下可能 OOM 杀进程，但进程存活→不是 OOM）；与首帧 CPU 争抢；`AAssetManager` 读 77 MB（APK 内未压缩 stored）在后台线程，UI 线程不再用 asset manager。无锁竞争。**可解释“首帧启动变慢几秒”，不能解释“永久黑屏+进程存活”**。仍建议 dev-mini 对照验证。

### 3.7 eframe/egui 首帧与窗口
- eframe 0.38.1 `App::ui(&mut self, ui, frame)` 是新 API；`egui::Panel::top(...).show(ui, ...)` + `CentralPanel::default().show(ui, ...)` 在 `ui` 根内使用是 0.38 的正常写法（编译通过；旧 build7 是旧 UI 写法）。没有“在 CentralPanel 内又套 Panel”的误用。
- 未发现 `ui()` 内主动 `request_discard`、`ctx.request_repaint` 死循环；`request_repaint_after(120ms)` 仅在 `busy || ...` 时调用（预热期 busy=true → 会持续重绘，所以首帧若完成，第 2 帧必然在 ~120 ms 后出现；这是 build14/15 日志能区分“卡首帧”与“帧完成”的关键）。
- 若日志证明帧持续完成而屏幕黑：检查 eframe/egui_glow 的 EGL surface/present 路径、ColorOS 窗口合成、以及清单/resizeable/PiP 属性。旧 build7 在同环境正常，说明 GL 硬件/驱动基本可用；差异更可能在清单属性引发的窗口尺寸/全屏/PiP 过渡或应用首帧内容。

## 4. 排序假设（置信度）

| 排名 | 假设 | 置信度 | 支持证据 | 反证/待验证 |
|---|---|---|---|---|
| H1 | **`ui()` 首帧未返回 / 卡在首帧某处**（TextEdit+自定义 layouter+CompletionPopup+首帧字体 face 初始化/Build UI 的新文本栈），或首帧耗时远超测量窗口 | 30–35% | build13 只有 `first frame: ui() running`；旧 build7 用默认 layouter、无 CompletionPopup、95 KB TrueType；新 UI 首帧要首次解析 8.3 MB CFF 并光栅化大量字形；`hasDrawn=true` 不能证明 egui 帧完成；`gfxinfo 0 frames` 方向一致（但不可靠） | 静态未找到 bug；layouter 的 `fonts_mut` 用法同 default；CompletionPopup 首帧不打开；engine/library 无死锁；若 build14/15 出现 `ui: frame 2` 则此假设被推翻 |
| H2 | **首次中文/CJK 字体 face 初始化或首帧新文本栈（harfrust/skrifa/vello_cpu）工作导致长时间停顿/异常**（CFF vs TTF 认知已修正；TTF 可能更慢） | 20–25% | face 惰性创建，首帧才触发；build13 OTF 8.3 MB vs build7 内嵌 95 KB TTF；epaint 0.38 新文本栈+每字形 vello_cpu 光栅化；`dev-ttf`/`dev-none` 可直接测 | 不是 ab_glyph/CFF 兼容 bug；CFF 走 interpreter（无自动 hint 扫描）；face 创建成本有界；build14 换 TTF 反而可能增加 auto-hint 全量扫描；空字体资产 `dev-empty` 仍可验证渲染管线 |
| H3 | **PiP 清单属性/ColorOS 窗口合成异常**（`supportsPictureInPicture`+`resizeableActivity`，在已有视频 PiP 时） | 20–25% | 黑屏覆盖状态栏、只剩绿色电池+手势条+视频 PiP，不像单纯 egui 面板未绘制；README 记录 PiP JNI 真机窗口异常；build10–12（JNI+清单）黑屏、build13 去 JNI 后仍黑屏（清单属性仍在）；旧 build7 无这些属性且正常；`dev-nopip` 精确单变量 | `topResumed`、全屏 1080×2412、`mLastReportedPictureInPictureMode=false`、`hasDrawn=true` 与真正 PiP 矛盾；仅清单属性通常不应隐藏 app 内容；build13 黑屏时 JNI 已移除，说明要至少叠加其他因素（或历史任务状态/窗口过渡残留） |
| H4 | **`ui()` 完成且 egui 帧提交，但渲染/合成/窗口层显示为黑**（GL/EGL/eframe 首帧、surface 尺寸/PiP 过渡、paint 输出为空等） | 15% | 进程存活、Lean 完成；build13 日志无“帧完成”无法排除；全黑含状态栏更像窗口/合成问题；`hasDrawn=true` | 旧 build7 同设备同 GL 正常；若首帧真完成，预热期间 `request_repaint_after` 应有大量帧；`gfxinfo 0` 虽不可靠；需 build14/15 的 frame 2 日志验证 |
| H5 | **decls.tsv 后台加载/AAssetManager 并发**导致黑屏 | <5% | 新增 77 MB 读取+341k 行解析、内存/CPU 开销大 | UI 用 try_lock，不持锁；后台线程独立；不阻塞 UI 事件循环；最多 OOM/变慢；进程存活；`dev-mini` 可验证 |

综合：**没有已证实的确定性 bug。** 若必须现在给出一个最可能的原因排序：H1/H2（首帧内的新 UI+新文本栈/字体 face）与 H3（清单/PiP/窗口）各占约 1/3；build14 同时移除了清单属性并换 TTF，因此“build14 是否修复”无法区分这两类，必须用 `dev-nopip` / `dev-ttf` / build15 的 safe 开关做单变量测试。**build14 的清单移除是正确方向；TTF 更换动机不成立且可能更慢，不能当作确定修复。**

## 5. build14 评估与 build15 开关

- build14（`dev-build14.apk` / 最终 4.39 APK 的 `.so`）：移除清单 PiP/resizeable 属性 + TTF 优先 + 阶段日志。
  - 如果根因是清单/PiP 窗口问题：build14 的清单移除**可能修复**（与 `dev-nopip` 等效）；
  - 如果根因是新 UI（layouter/CompletionPopup）或字体/文本栈慢：build14 **不会修复**（TTF 甚至可能更慢）；
  - 如果根因是渲染/窗口层与清单无关：不会修复。
  - 最终 4.39 APK 用的是 build14 `.so`，**没有 safe 开关**，真机定位请用 `dev-build15.apk`。
- build15 开关实现核对（lib.rs:152-159、784-816）：`safe_ui` ⇒ `no_layouter=true,no_popup=true`；`no_popup` ⇒ 不创建 CompletionPopup，仍按 `!no_layouter` 决定是否用自定义 layouter；`no_layouter` ⇒ 仍走 CompletionPopup，但 TextEdit 不设自定义 layouter。逻辑与 README 一致，没有发现开关互相覆盖/失效的 bug。`ui.log` 记录 `diagnostic mode safe_ui=… no_layouter=… no_popup=…`（仅当任一为真），可用来确认开关被读取。
- 开关的注意点：只在 `LeanApp::new` 读取一次（进程重启才生效），文件必须位于 `app.internal_data_path()/safe_ui`（即 `files/safe_ui`，与 `ui.log`、`lean.log` 同目录）；`run-as` 需 `debuggable=true`（manifest 有）。`no_popup` 与 `no_layouter` 可同时放（等价 safe_ui）。
- 日志核对：`trace = frame_no <= 2`；`first frame: ui() running` 在 `ui()` 最开头（engine 锁之前）；`ui: frame N got update` 在 engine 锁之后；`ui: view rendered` 在面板渲染之后（但 `maybe_send_hover/completion` 与 `request_repaint_after` 之前）；`editor: before textedit` 在 ScrollArea 内、TextEdit 之前；`editor: after textedit` 在 CompletionPopup/TextEdit 返回之后；随后 `symbols done`、`actions done`、`output done`。没有“ui() 返回”的最终日志（建议补，见 §7）。因此：**若停在 `editor: before textedit` 与 `editor: after textedit` 之间，即 TextEdit/布局/弹层/字体排版；若日志到 `ui: view rendered` 之后没有 `ui: frame 2 got update`，则可能卡在 hover/completion 发送（仅当有 due）或 repaint 调度/eframe 渲染路径，而不在布局本身。**

## 6. 手机接回后的测试矩阵（优先顺序）

前置：同一 debug 签名；保留数据安装（覆盖安装）或按需清数据；关闭系统视频 PiP 后再测一轮、开着视频 PiP 再测一轮（对应 H3）。每次启动后等待 10–20 s，采集：`adb shell run-as com.leanandroid.runner cat files/ui.log`、`files/lean.log`、`adb exec-out screencap -p > shot.png`、`adb logcat -d -b all | grep -iE 'lean4|egui|panicked|FATAL|EGL|Surface|NativeActivity|AndroidRuntime'`。不可只看截图。

| 步骤 | 操作 | 观察 | 判读 |
|---|---|---|---|
| T1 | 直接安装并启动 `dev-build15.apk`（无开关） | `ui.log` | ① 只有 `first frame: ui() running`、无 `ui: frame 1 got update` → 卡在 `engine.shared.lock()` 或 `ui_log`（极不可能；再查是否 ui.log 写入失败）；② 有 `got update`、停在 `editor: before textedit` → TextEdit/layouter/CompletionPopup/首次字体 face 初始化；③ 停在 `after textedit` 之后某阶段 → 对应编辑器后段；④ 到 `ui: view rendered` 且有 `ui: frame 2 got update` → `ui()` 已完成并持续重绘 → 转 H3/H4（窗口/渲染），不是 `ui()` 卡死。 |
| T2 | 若 T1 停在 TextEdit 前/中：`touch files/no_popup`，强停重启 | `ui.log` 的 `diagnostic mode` 行与阶段 | 若仍停在同一位置 → 不是 CompletionPopup；继续 T3。若恢复 → CompletionPopup（egui 0.38.1 新组件）或与弹层相关布局；可考虑默认关闭弹层。 |
| T3 | 移除 no_popup，`touch files/no_layouter`，强停重启 | 同上 | 若仍停 → 不是自定义 layouter；若恢复 → 自定义 layouter（或 `layout_code` 触发的排版/字体路径）。 |
| T4 | `touch files/safe_ui`（同时关闭 layouter+popup），强停重启 | 同上 | 若仍停 → 问题在默认 TextEdit/字体/文本栈/更后阶段，不在两个新 UI 组件；若恢复 → 用 T2/T3 定位到具体组件。 |
| T5 | 与 build13 变体交叉（注意均带无 PiP 清单，以 `dev-nopip` 为基线）：`dev-nopip`（build13 代码，无清单 PiP）、`dev-ttf`（build13 代码+TTF 字节）、`dev-none`（无 Noto 全量，回退内嵌 CFF 子集）、`dev-mini`（无 decls）、`dev-empty`（空资产） | 截图+logcat | `dev-nopip` 正常 → 清单属性/PiP 是主因（H3），build14 的清单移除即修复；`dev-nopip` 黑而 `dev-ttf` 正常 → 字体（H2）但注意 TTF 可能只是改变首帧耗时；`dev-nopip` 黑而 `dev-mini`/`dev-none`/`dev-empty` 变化 → 看 decls/字体；`dev-empty` 能正常显示错误页 → 渲染/窗口/GL 正常。 |
| T6 | 若日志显示帧完成但屏幕黑（H4）：关闭视频 PiP 后重启、切到最近任务再回来、旋转屏幕、点一下屏幕强制重绘、`adb shell dumpsys window windows | grep -E 'mCurrentFocus|mFocusedApp|isVisible|mHasSurface|mDrawState'`、`dumpsys SurfaceFlinger --list`、`dumpsys activity activities` | 是否恢复显示；窗口/surface 状态 | 关闭 PiP 后恢复 → ColorOS PiP 交互（H3）；始终黑且窗口正常 → eframe/EGL/present 或 egui 输出问题（H4）；窗口异常/无 surface → 清单/窗口（H3）。 |
| T7 | 若 T1 显示 `ui()` 确实完成：在 `dev-build15` 上 `safe_ui`/`no_layouter` 仍黑则说明不是新 UI 的布局循环；重点转向字体、清单、窗口和渲染。 | | |

说明：`dev-build14` 与最终 4.39 APK 只有阶段日志，无 safe 开关；`dev-build15` 是唯一能运行时二分的 dev 包。`dev-ttf`/`dev-none`/`dev-mini`/`dev-empty` 的清单已改为无 PiP（与 build13 仅清单不同），因此它们和 `dev-nopip` 比较才是单变量；与 build13 比较会混入清单变化。

## 7. 建议的代码改动（补丁建议；本次未改 src）

### 7.1 诊断增强（build16 可选；成本低、直接决定结论）
1. 在 `ui()` 最末尾（`request_repaint_after` 之后）加 `if trace { ui_log(&self.data_dir, &format!("ui: frame {} done", self.frame_no)); }`，并在 `first_frame` 日志处同时记录 `ui.ctx().screen_rect()`、`pixels_per_point`；这样可区分“ui() 返回”与“卡在 ui() 内”。
2. 在 `install_fonts` 记录实际选中的 CJK 字体来源/字节数与 `ctx.set_fonts` 前后时间戳（`fonts: cjk <- NotoSansSC-Regular.ttf 10596368 B`、`fonts: set_fonts done`）；可确认 build14/15 真的用了 TTF，而非 TTF 读取失败静默回退 OTF。
3. 在 `layout_code` 的 `row_height` 与 `layout_job` 前后临时加一次性日志（或通过全局 `Once` 计数）可定位是否卡在字体 face 创建/首帧排版；若不便传 `data_dir`，可在 `editor_ui` 的 `before textedit` 前后再细分为 `before row_height`/`after row_height`/`after layout`（或把 `data_dir` 传入 `layout_code` 仅 trace 用）。
4. 在帧循环里每 ~2 s（仅 busy 或每 60 帧）追加一行 `ui: frame N alive`，避免 build13 那种“首帧后无日志”无法判断帧是否在跑。

### 7.2 若 T1–T4 指向字体/文本栈（H2）
- **不要**再以“ab_glyph CFF 风险”为理由；若实测 `dev-ttf` 正常，再保留 TTF。注意当前 `install_fonts` 的 TTF 优先是“`.ttf` 读取失败才回退 `.otf`，再回退内嵌 `ui-cjk.ttf`”；内嵌 `ui-cjk.ttf` 仍是 CFF 字节（仅扩展名 `.ttf`），若真正要“纯 TrueType 回退”，需要用 fontTools 从 NotoSansSC TTF 重新子集化一个 TrueType `ui-cjk.ttf`（覆盖 GB2312+UI/符号，约 2–3 MB），而不是当前 CFF 子集。
- 建议默认使用**小尺寸内嵌 TrueType 子集**（或把大字体加载移出首帧关键路径：先以嵌入小字体渲染首帧/显示加载中，再异步读取大字体或提供 `small_fonts` 安全开关），把“首帧 + 10 MB 字体初始化”解耦。当前 `assets/ui-cjk.ttf` 1.85 MB 已覆盖 GB2312/UI/符号，可作为“小字体优先”的现成回退；但它现在是 CFF，建议重建为 TrueType 子集以彻底消除格式不确定性。
- 若定位到 `vello_cpu` 光栅化特定字形（如 math/emoji）卡住，可临时在首帧只显示 ASCII/简化 UI（`safe_ui` 之外再加一个 `minimal_ui` 开关）逐步缩小。

### 7.3 若 T1–T4 指向 CompletionPopup / 自定义 layouter（H1）
- 最小可发布降级：先默认关闭 CompletionPopup（`let no_popup = true` 或把 `CompletionPopup::show` 换回直接 `te.show(ui)`），保留默认 layouter 或仅保留自定义 layouter 的语法高亮；等黑屏问题定位后再恢复。CompletionPopup 是 egui 0.38 新组件，且旧 build7 无此功能仍满足核心使用。
- 自定义 layouter 若被单独指向，可先用默认 layouter 发布，再逐段排查 `layout_code`（可先去掉 `line_height: Some(...)`、`keep_trailing_whitespace`、诊断 underline、或 `issues` 循环做二分）。注意默认 layouter 也设置这两项，所以更可能是字体/文案内容而非格式字段本身。

### 7.4 若 T5 指向清单/PiP（H3）
- 保持当前（build14/15/最终）清单：移除 `android:supportsPictureInPicture="true"` 与 `android:resizeableActivity="true"`；当前 `AndroidManifest.xml` 已无这两项。`dev-nopip` 与 build13 仅清单不同，是直接验证。
- 可选：在 application 上显式 `android:resizeableActivity="false"`（targetSdk 28 默认即 false；显式声明可减少 OEM 误判），但需真机验证；若 ColorOS 仍异常，测试关闭系统视频 PiP 后启动、切换最近任务/旋转、`am force-stop` 后从桌面冷启动（排除历史任务/PiP 过渡残留）。

### 7.5 若 T6 指向渲染/窗口（H4）
- 在 eframe/egui 层：确认首帧 `NativeOptions` 默认为 glow + `android-native-activity`；可在 `ui()` 首页显式 `ctx.set_visuals(light)` 已做；检查 `NativeOptions` 的 `viewport`/surface 设置与 Android 15 edge-to-edge。可临时把首帧 UI 简化为单个大红色 `CentralPanel` 作“是否画出任何像素”的探针。
- 也可增加“首帧完成即写 `files/frame_done`”的日志（见 7.1），先确定是否真的有帧提交，再排查 GL/present。

## 8. 附：本次审计产出/证据文件

- `artifacts/ui-audit/inspect_builds.py`：列出 build13–15 各 APK 的 assets、`.so` 关键字符串/字体引用/开关引用。
- `artifacts/ui-audit/inspect_old_builds.py`：build7–13 的 `.so` 关键字符串（`setAutoEnterEnabled`、`CompletionPopup`、`NotoSansSC-Regular.*`、阶段日志等）。
- `artifacts/ui-audit/diff_apks.py`：zip 条目 CRC 对比（`dev-nopip` 仅 `AndroidManifest.xml` 不同；`dev-ttf` 另含 OTF 资产；`dev-mini` 另含 decls.tsv）。
- 关键源码位置：`rust-app/src/lib.rs`（`install_fonts` 1220-1247、`layout_code` 479-579、`ui()` 650-749、`editor_ui` 753-1024、`android_main` 1249-1273、safe 开关 152-159/784-816）；`src/library.rs` 32-58；`src/engine.rs` 160-169/195-567；`AndroidManifest.xml` 1-29；`res/values/styles.xml` 1-11；`Cargo.toml`；`Cargo.lock` epaint 503-526、sctk-adwaita 1731-1742。
- egui/epaint 源码：`egui-0.38.1/src/widgets/text_edit/completion.rs`（257-423、346-352）、`builder.rs`（575-604、771、786）；`epaint-0.38.1/src/text/fonts.rs`（511-529、610-632）、`face_store.rs`（66）、`font_face.rs`（105-195、339-347、421-484）、`font_definitions.rs`（249）、`epaint-0.38.1/Cargo.toml`（124-186）；`skrifa-0.49.0/src/outline/mod.rs`（700-717）、`outline/autohint/instance.rs`（44-61）。

## 9. 供 lead 的简明结论

- **没有找到首帧必然卡死/死锁/无限循环/panic 的代码级 bug。** build13 仅一行 `first frame: ui() running` 不足以判断 `ui()` 是否返回；build14/15 的 `ui: frame 2` 日志是分水岭。
- **主要修正**：epaint 0.38.1 在 Android 用 harfrust+skrifa+vello_cpu，不用 ab_glyph；CFF OTF 不是已知不兼容项；TTF 更换可能反而触发 skrifa 自动 hint 的全字形扫描，不能当作确定修复。
- **build13 实际内容是**：去掉了 PiP JNI 调用、仍是 CFF OTF、无阶段日志、清单仍有 PiP 属性；`dev-nopip` 与其仅差清单；`dev-ttf` 与 `dev-nopip` 仅差字体字节。
- **最可能排序**：H1 首帧内新 UI/文本栈（30–35%）≈ H2 字体/首帧首次 face 初始化（20–25%）≈ H3 清单/PiP/ColorOS 窗口（20–25%）> H4 帧完成但渲染黑（15%）> H5 decls（<5%）。**build14 的清单移除方向正确；TTF 更换理由不成立。**
- **下一步**：手机接回后先装 `dev-build15.apk`，读 `ui.log`：有无 `ui: frame 2 got update` / `ui: view rendered`，以及停在哪个阶段；再按 §6 的 T2–T7 用 `safe_ui`/`no_popup`/`no_layouter` 和 `dev-nopip`/`dev-ttf`/`dev-none`/`dev-mini`/`dev-empty` 做单变量二分。
