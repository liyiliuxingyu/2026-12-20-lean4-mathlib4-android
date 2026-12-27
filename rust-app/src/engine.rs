//! Persistent Lean language server worker.
//! One `lean --server` process is kept alive: mathlib4 is loaded once and later edits
//! are re-elaborated incrementally. A process-wide singleton prevents duplicate
//! servers when the NativeActivity is recreated.
//!
//! Besides diagnostics the worker also serves VS Code-like features:
//!   * textDocument/hover        -> type signature + docstring at the cursor
//!   * textDocument/completion   -> identifiers from Lean + Mathlib
//! Requests are asynchronous; responses are tagged with a UI token so stale
//! answers can be ignored safely.

use crate::extract;
use ndk::asset::AssetManager;
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_CODE: &str = "import Mathlib\n\n#check Real.sin_sq_add_cos_sq\n#check Nat.add_comm\n\nexample (x y : ℝ) : (x + y) ^ 2 = x ^ 2 + 2 * x * y + y ^ 2 := by\n  ring\n\n#eval (List.range 10).sum\n";
pub const MAX_COMPLETION_ITEMS: usize = 120;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Files,
    Mathlib,
    Compiling,
    Ready,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Muted,
    Accent,
    Green,
    Red,
    Amber,
}

/// One diagnostic, positions 0-based UTF-16 code units as sent by the LSP server.
#[derive(Clone, Debug)]
pub struct Issue {
    pub severity: u8,
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct HoverInfo {
    pub token: u64,
    pub text: String,
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug, Default)]
pub struct CompletionItem {
    pub label: String,
    pub kind: u32,
    pub detail: String,
    pub doc: String,
    pub insert: String,
}

#[derive(Clone, Debug, Default)]
pub struct CompletionState {
    pub token: u64,
    pub prefix: String,
    pub items: Vec<CompletionItem>,
}

#[derive(Clone)]
pub struct Update {
    pub phase: Phase,
    pub mathlib_ready: bool,
    pub status: String,
    pub tone: Tone,
    pub header: String,
    pub output: String,
    pub progress: Option<(usize, usize)>,
    pub issues: Vec<Issue>,
    pub hover: Option<HoverInfo>,
    pub completion: Option<CompletionState>,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            phase: Phase::Files,
            mathlib_ready: false,
            status: "准备运行环境…".into(),
            tone: Tone::Amber,
            header: "准备中".into(),
            output: String::new(),
            progress: None,
            issues: Vec::new(),
            hover: None,
            completion: None,
        }
    }
}

pub enum Cmd {
    Compile { code: String, version: u64, force: bool },
    Hover { code: String, line: u32, character: u32, token: u64 },
    Completion { code: String, line: u32, character: u32, token: u64, prefix: String },
}

#[derive(Clone)]
pub struct Engine {
    pub tx: Sender<Cmd>,
    pub shared: Arc<Mutex<Update>>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

impl Engine {
    pub fn send_compile(&self, code: String, version: u64, force: bool) {
        let _ = self.tx.send(Cmd::Compile { code, version, force });
    }
    pub fn send_hover(&self, code: String, line: u32, character: u32, token: u64) {
        let _ = self.tx.send(Cmd::Hover { code, line, character, token });
    }
    pub fn send_completion(&self, code: String, line: u32, character: u32, token: u64, prefix: String) {
        let _ = self.tx.send(Cmd::Completion { code, line, character, token, prefix });
    }
}

/// Get the process-wide engine, starting it on first use.
pub fn get_or_spawn(assets: Arc<AssetManager>, data_dir: PathBuf) -> Engine {
    let mut guard = ENGINE.lock().unwrap();
    if let Some(e) = guard.as_ref() {
        return e.clone();
    }
    let shared = Arc::new(Mutex::new(Update::default()));
    let (tx, rx) = mpsc::channel::<Cmd>();
    let shared_worker = Arc::clone(&shared);
    let _ = thread::Builder::new()
        .name("lean-worker".into())
        .spawn(move || worker_main(assets, data_dir, shared_worker, rx));
    let engine = Engine { tx, shared };
    *guard = Some(engine.clone());
    engine
}

struct Helper {
    shared: Arc<Mutex<Update>>,
    log_path: PathBuf,
}

impl Helper {
    fn set(&self, u: Update) {
        if let Ok(mut g) = self.shared.lock() { *g = u; }
    }
    fn patch(&self, f: impl FnOnce(&mut Update)) {
        if let Ok(mut g) = self.shared.lock() { f(&mut g); }
    }
    fn snapshot(&self) -> Update {
        self.shared.lock().map(|g| g.clone()).unwrap_or_default()
    }
    fn log(&self, msg: &str) {
        append_log(&self.log_path, msg);
        log::info!("{msg}");
    }
}

pub fn append_log(path: &Path, msg: &str) {
    if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let _ = writeln!(f, "[{ts:.3}] {msg}");
    }
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.to_string_lossy())
}

#[derive(Clone, Copy)]
enum ReqKind {
    Compile,
    Hover { token: u64, line: u32, character: u32 },
    Completion { token: u64, line: u32, character: u32 },
}

fn worker_main(assets: Arc<AssetManager>, data: PathBuf, shared: Arc<Mutex<Update>>, rx: Receiver<Cmd>) {
    let log_path = data.join("lean.log");
    let helper = Helper { shared, log_path: log_path.clone() };
    let _ = fs::create_dir_all(&data);
    helper.log(&format!("worker start pid={} data={}", std::process::id(), data.display()));
    helper.set(Update {
        phase: Phase::Files,
        mathlib_ready: false,
        status: "准备运行环境…".into(),
        tone: Tone::Amber,
        header: "准备中".into(),
        output: "正在检查 Lean 工具链与 mathlib4 数据…\n".into(),
        progress: None,
        ..Default::default()
    });

    let data2 = data.clone();
    let helper2 = &helper;
    let extract_result = extract::ensure_assets(&assets, &data2, |stage, done, total| {
        let (status_prefix, text_prefix) = match stage {
            "toolchain" => ("释放工具链", "首次启动：正在从安装包释放 Lean 工具链"),
            _ => ("释放 mathlib4", "首次启动：正在从安装包释放 mathlib4 olean 缓存（约 6 GB，可续传）"),
        };
        helper2.set(Update {
            phase: Phase::Files,
            mathlib_ready: false,
            status: format!("{status_prefix}… {done}/{total}"),
            tone: Tone::Amber,
            header: "准备中".into(),
            output: format!("{text_prefix}… {done}/{total} 个文件\n"),
            progress: Some((done, total)),
            ..Default::default()
        });
    });
    if let Err(e) = extract_result {
        helper.log(&format!("asset extraction failed: {e}"));
        helper.set(Update {
            phase: Phase::Error,
            mathlib_ready: false,
            status: "✗ 资源释放失败".into(),
            tone: Tone::Red,
            header: "错误".into(),
            output: format!("资源释放失败：{e}\n请确认安装包完整，然后重新打开 App（已复制的文件会自动跳过）。\n"),
            progress: None,
            ..Default::default()
        });
        return;
    }
    if !data.join("toolchain/bin/lean").exists() {
        helper.set(Update {
            phase: Phase::Error,
            mathlib_ready: false,
            status: "✗ 缺少 Lean 工具链".into(),
            tone: Tone::Red,
            header: "错误".into(),
            output: "找不到 toolchain/bin/lean\n".into(),
            progress: None,
            ..Default::default()
        });
        return;
    }

    let work = data.join("work");
    let _ = fs::create_dir_all(&work);
    let uri = file_uri(&work.join("Test.lean"));
    let root_uri = file_uri(&work);
    let mut mathlib_ready = false;
    let mut latest_code = DEFAULT_CODE.to_string();

    helper.set(Update {
        phase: Phase::Mathlib,
        mathlib_ready: false,
        status: "加载 mathlib4…".into(),
        tone: Tone::Accent,
        header: "预热中".into(),
        output: "正在启动 Lean 服务并预热 mathlib4（首次约需 1 分钟）…\n".into(),
        progress: None,
        ..Default::default()
    });

    loop {
        // Pick up edits that arrived during preparation or while the server was down.
        let mut carry: Vec<Cmd> = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            match &cmd {
                Cmd::Compile { code, .. } | Cmd::Hover { code, .. } | Cmd::Completion { code, .. } => latest_code = code.clone(),
            }
            carry.push(cmd);
        }
        carry.reverse();

        let mut srv = match LeanServer::spawn(&data, &log_path, &work) {
            Ok(s) => s,
            Err(e) => {
                helper.log(&format!("spawn lean server failed: {e}"));
                helper.set(Update {
                    phase: Phase::Error,
                    mathlib_ready: false,
                    status: "✗ Lean 服务启动失败".into(),
                    tone: Tone::Red,
                    header: "错误".into(),
                    output: format!("无法启动 Lean 服务：{e}\n稍后自动重试…\n"),
                    progress: None,
                    ..Default::default()
                });
                thread::sleep(Duration::from_millis(1200));
                continue;
            }
        };
        let init = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "processId": null,
                "rootUri": root_uri.clone(),
                "workspaceFolders": [{"uri": root_uri.clone(), "name": "lean-work"}],
                "capabilities": {
                    "textDocument": {
                        "synchronization": {"didSave": true},
                        "publishDiagnostics": {"relatedInformation": true},
                        "hover": {"contentFormat": ["markdown", "plaintext"]},
                        "completion": {
                            "completionItem": {
                                "snippetSupport": false,
                                "documentationFormat": ["markdown", "plaintext"],
                                "insertReplaceSupport": false
                            },
                            "contextSupport": true
                        }
                    },
                    "window": {"workDoneProgress": true},
                    "lean": {"silentDiagnosticSupport": true, "incrementalDiagnosticSupport": false}
                }
            }
        });
        if let Err(e) = srv.send(&init) {
            helper.log(&format!("send initialize failed: {e}"));
            srv.kill();
            continue;
        }
        helper.log("LSP initialize sent");

        let mut initialized = false;
        let mut doc_open = false;
        let mut doc_version: i64 = 0;
        let mut last_sent_code = String::new();
        let mut diag_received = false;
        let mut progress_done = false;
        let mut diagnostics: Vec<Value> = Vec::new();
        let mut compile_started = Instant::now();
        let mut next_req_id: i64 = 2;
        let mut hover_pending: Option<(i64, u64, u32, u32)> = None;
        let mut comp_pending: Option<(i64, u64, String)> = None;

        'session: loop {
            // Handle user edits/run/hover/completion requests.
            loop {
                let cmd = match carry.pop() {
                    Some(c) => c,
                    None => match rx.try_recv() { Ok(c) => c, Err(_) => break },
                };
                let (code, force, kind, prefix) = match cmd {
                    Cmd::Compile { code, force, .. } => (code, force, ReqKind::Compile, String::new()),
                    Cmd::Hover { code, line, character, token } => (code, false, ReqKind::Hover { token, line, character }, String::new()),
                    Cmd::Completion { code, line, character, token, prefix } => (code, false, ReqKind::Completion { token, line, character }, prefix),
                };
                latest_code = code.clone();
                let pre = !mathlib_ready;
                let changed = code != last_sent_code;
                let want_sync = initialized && doc_open && (changed || force);
                if want_sync {
                    doc_version += 1;
                    if let Err(e) = srv.send(&did_change(&uri, doc_version, &code)) {
                        helper.log(&format!("send edit failed: {e}"));
                        break 'session;
                    }
                    last_sent_code = code.clone();
                    compile_started = Instant::now();
                    diag_received = false;
                    progress_done = false;
                    diagnostics.clear();
                    let trigger = match kind { ReqKind::Compile => "compile", ReqKind::Hover { .. } => "hover", ReqKind::Completion { .. } => "completion" };
                    helper.log(&format!(
                        "LSP sync trigger={trigger} doc_version={doc_version} force={force} chars={}",
                        code.chars().count()
                    ));
                    helper.patch(|u| {
                        u.phase = if pre { Phase::Mathlib } else { Phase::Compiling };
                        u.status = if pre { "加载 mathlib4…".into() } else { "编译中…".into() };
                        u.tone = Tone::Accent;
                        u.header = if pre { "预热中".into() } else { "消息".into() };
                        if pre { u.output = "正在预热 mathlib4…\n".into(); }
                        u.progress = None;
                        u.issues.clear();
                        u.hover = None;
                        u.completion = None;
                    });
                }
                if !(initialized && doc_open) { continue; }
                match kind {
                    ReqKind::Compile => {}
                    ReqKind::Hover { token, line, character } => {
                        next_req_id += 1;
                        let req = json!({
                            "jsonrpc": "2.0",
                            "id": next_req_id,
                            "method": "textDocument/hover",
                            "params": {
                                "textDocument": {"uri": uri},
                                "position": {"line": line, "character": character}
                            }
                        });
                        if let Err(e) = srv.send(&req) {
                            helper.log(&format!("send hover failed: {e}"));
                            break 'session;
                        }
                        hover_pending = Some((next_req_id, token, line, character));
                    }
                    ReqKind::Completion { token, line, character } => {
                        next_req_id += 1;
                        let req = json!({
                            "jsonrpc": "2.0",
                            "id": next_req_id,
                            "method": "textDocument/completion",
                            "params": {
                                "textDocument": {"uri": uri},
                                "position": {"line": line, "character": character},
                                "context": {"triggerKind": 1}
                            }
                        });
                        if let Err(e) = srv.send(&req) {
                            helper.log(&format!("send completion failed: {e}"));
                            break 'session;
                        }
                        comp_pending = Some((next_req_id, token, prefix));
                    }
                }
            }

            let event = srv.events.recv_timeout(Duration::from_millis(25));
            match event {
                Ok(ServerEvent::Msg(v)) => {
                    let method = v.get("method").and_then(|m| m.as_str()).map(|s| s.to_string());
                    if let Some(m) = method {
                        if v.get("id").is_some() {
                            // Server-to-client request.
                            if let Err(e) = srv.respond_request(&v, &m) {
                                helper.log(&format!("respond request failed: {e}"));
                                break 'session;
                            }
                            continue;
                        }
                        match m.as_str() {
                            "textDocument/publishDiagnostics" => {
                                let params = &v["params"];
                                let ver = params.get("version").and_then(|x| x.as_i64()).unwrap_or(doc_version);
                                if doc_open && ver == doc_version {
                                    diagnostics = params.get("diagnostics").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                                    diag_received = true;
                                    if progress_done {
                                        finish_compile(&helper, &diagnostics, compile_started, &mut mathlib_ready);
                                        diag_received = false;
                                        progress_done = false;
                                    }
                                }
                            }
                            "$/lean/fileProgress" => {
                                let params = &v["params"];
                                let ver = params["textDocument"].get("version").and_then(|x| x.as_i64()).unwrap_or(doc_version);
                                if doc_open && ver == doc_version {
                                    let empty = params.get("processing").and_then(|x| x.as_array()).map(|a| a.is_empty()).unwrap_or(false);
                                    progress_done = empty;
                                    if empty && diag_received {
                                        finish_compile(&helper, &diagnostics, compile_started, &mut mathlib_ready);
                                        diag_received = false;
                                        progress_done = false;
                                    }
                                }
                            }
                            _ => {}
                        }
                    } else if let Some(id) = v.get("id").and_then(|x| x.as_i64()) {
                        if id == 1 && !initialized {
                            if let Some(err) = v.get("error") {
                                helper.log(&format!("LSP initialize error: {err}"));
                                break 'session;
                            }
                            initialized = true;
                            if let Err(e) = srv.send(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}})) {
                                helper.log(&format!("send initialized failed: {e}"));
                                break 'session;
                            }
                            doc_open = true;
                            doc_version = 1;
                            last_sent_code = latest_code.clone();
                            helpers_reset(&mut compile_started, &mut diag_received, &mut progress_done, &mut diagnostics);
                            hover_pending = None;
                            comp_pending = None;
                            if let Err(e) = srv.send(&did_open(&uri, doc_version, &latest_code)) {
                                helper.log(&format!("send didOpen failed: {e}"));
                                break 'session;
                            }
                            helper.log(&format!("LSP initialized; didOpen doc_version={doc_version} chars={}", latest_code.chars().count()));
                            let pre = !mathlib_ready;
                            helper.set(Update {
                                phase: if pre { Phase::Mathlib } else { Phase::Compiling },
                                mathlib_ready,
                                status: if pre { "加载 mathlib4…".into() } else { "编译中…".into() },
                                tone: Tone::Accent,
                                header: if pre { "预热中".into() } else { "消息".into() },
                                output: if pre {
                                    "正在加载 mathlib4（首次约需 1 分钟）…\n".into()
                                } else {
                                    "Lean 服务已重启，正在恢复…\n".into()
                                },
                                progress: None,
                                ..Default::default()
                            });
                        } else if let Some((hid, token, line, character)) = hover_pending {
                            if hid == id {
                                hover_pending = None;
                                let raw = v.get("result").and_then(parse_hover_result).unwrap_or_default();
                                let text = clean_hover(&raw);
                                helper.log(&format!("LSP hover token={token} chars={} at {line}:{character}", text.chars().count()));
                                helper.patch(|u| u.hover = Some(HoverInfo { token, text, line, col: character }));
                            }
                        } else if let Some((cid, token, prefix)) = comp_pending.clone() {
                            if cid == id {
                                comp_pending = None;
                                let items = v.get("result").map(parse_completion_result).unwrap_or_default();
                                helper.log(&format!("LSP completion token={token} prefix={prefix:?} items={}", items.len()));
                                helper.patch(|u| {
                                    u.completion = Some(CompletionState { token, prefix: prefix.clone(), items: items.clone() });
                                });
                            }
                        }
                    }
                }
                Ok(ServerEvent::Eof) => {
                    helper.log("lean server stdout EOF");
                    break 'session;
                }
                Ok(ServerEvent::Err(e)) => {
                    helper.log(&format!("lean server protocol error: {e}"));
                    break 'session;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    helper.log("lean server event channel closed");
                    break 'session;
                }
            }
            if let Ok(Some(st)) = srv.child.try_wait() {
                helper.log(&format!("lean server exited: {:?}", st.code()));
                break 'session;
            }
        }
        srv.kill();
        mathlib_ready = false;
        helper.set(Update {
            phase: Phase::Mathlib,
            mathlib_ready: false,
            status: "重启 Lean 服务…".into(),
            tone: Tone::Amber,
            header: "预热中".into(),
            output: "Lean 服务已断开，正在自动重启并重新加载 mathlib4…\n".into(),
            progress: None,
            ..Default::default()
        });
        thread::sleep(Duration::from_millis(700));
    }
}

fn helpers_reset(started: &mut Instant, diag: &mut bool, progress: &mut bool, diagnostics: &mut Vec<Value>) {
    *started = Instant::now();
    *diag = false;
    *progress = false;
    diagnostics.clear();
}

fn finish_compile(helper: &Helper, diagnostics: &[Value], started: Instant, mathlib_ready: &mut bool) {
    let (output, errs, warns) = format_diagnostics(diagnostics);
    let issues = parse_issues(diagnostics);
    let secs = started.elapsed().as_secs_f64();
    let was_ready = *mathlib_ready;
    *mathlib_ready = true;
    let ok = errs == 0;
    let header = build_header(errs, warns);
    let (status, tone) = if !was_ready {
        if ok {
            (format!("✓ mathlib4 已就绪 · {secs:.1}s"), Tone::Green)
        } else {
            (format!("✗ {} 个错误 · {secs:.1}s", errs.max(1)), Tone::Red)
        }
    } else if ok {
        (format!("✓ 通过 {secs:.1}s"), Tone::Green)
    } else {
        (format!("✗ {} 个错误 {secs:.1}s", errs.max(1)), Tone::Red)
    };
    helper.log(&format!(
        "LSP compile done errs={errs} warns={warns} secs={secs:.2} ok={ok} was_ready={was_ready}"
    ));
    helper.patch(|u| {
        u.phase = Phase::Ready;
        u.mathlib_ready = true;
        u.status = status;
        u.tone = tone;
        u.header = header;
        u.output = output;
        u.progress = None;
        u.issues = issues;
    });
}

fn build_header(errs: usize, warns: usize) -> String {
    let mut s = String::from("消息");
    if errs > 0 { s.push_str(&format!(" · {errs} 错误")); }
    if warns > 0 { s.push_str(&format!(" · {warns} 警告")); }
    s
}

fn parse_issues(diags: &[Value]) -> Vec<Issue> {
    let mut out = Vec::new();
    for d in diags {
        let sev = d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) as u8;
        let msg = d.get("message").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let sl = d.pointer("/range/start/line").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let sc = d.pointer("/range/start/character").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let el = d.pointer("/range/end/line").and_then(|v| v.as_u64()).unwrap_or(sl as u64) as u32;
        let ec = d.pointer("/range/end/character").and_then(|v| v.as_u64()).unwrap_or(sc as u64) as u32;
        out.push(Issue { severity: sev, start_line: sl, start_col: sc, end_line: el, end_col: ec, message: msg });
    }
    out
}

fn format_diagnostics(diags: &[Value]) -> (String, usize, usize) {
    let mut parts: Vec<String> = Vec::new();
    let mut errs = 0usize;
    let mut warns = 0usize;
    for d in diags {
        let sev = d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1);
        let msg = d.get("message").and_then(|v| v.as_str()).unwrap_or("");
        let line = d.pointer("/range/start/line").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
        let col = d.pointer("/range/start/character").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
        let text = match sev {
            1 => { errs += 1; format!("Test.lean:{line}:{col}: error: {msg}") }
            2 => { warns += 1; format!("Test.lean:{line}:{col}: warning: {msg}") }
            _ => msg.to_string(),
        };
        parts.push(text);
    }
    let mut out = parts.join("\n");
    if out.is_empty() {
        out = "（无输出）\n".into();
    } else {
        out.push('\n');
    }
    (out, errs, warns)
}

fn parse_hover_result(result: &Value) -> Option<String> {
    if result.is_null() { return None; }
    let contents = result.get("contents")?;
    if let Some(s) = contents.as_str() { return Some(s.to_string()); }
    if let Some(v) = contents.get("value").and_then(|x| x.as_str()) { return Some(v.to_string()); }
    if let Some(arr) = contents.as_array() {
        let mut parts: Vec<String> = Vec::new();
        for c in arr {
            if let Some(s) = c.as_str() { parts.push(s.to_string()); }
            else if let Some(v) = c.get("value").and_then(|x| x.as_str()) { parts.push(v.to_string()); }
        }
        if !parts.is_empty() { return Some(parts.join("\n\n")); }
    }
    None
}

fn clean_hover(md: &str) -> String {
    let mut out = String::new();
    for line in md.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") { continue; }
        if trimmed == "---" || trimmed == "***" {
            if !out.ends_with("\n\n") { out.push('\n'); }
            continue;
        }
        let mut t = line.trim_end().to_string();
        if let Some(stripped) = t.strip_prefix("# ") { t = stripped.to_string(); }
        t = t.replace("**", "").replace("`", "");
        out.push_str(&t);
        out.push('\n');
    }
    out.trim().to_string()
}

fn text_of(v: &Value) -> String {
    if let Some(s) = v.as_str() { return s.to_string(); }
    if let Some(s) = v.get("value").and_then(|x| x.as_str()) { return s.to_string(); }
    String::new()
}

fn parse_completion_result(result: &Value) -> Vec<CompletionItem> {
    let arr = result.get("items").and_then(|x| x.as_array())
        .or_else(|| result.as_array());
    let Some(arr) = arr else { return Vec::new(); };
    let mut out = Vec::new();
    for it in arr {
        if out.len() >= MAX_COMPLETION_ITEMS { break; }
        let label = it.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if label.is_empty() { continue; }
        let kind = it.get("kind").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        let detail = it.get("detail").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let doc = it.get("documentation").map(text_of).unwrap_or_default();
        let mut insert = it.get("insertText").and_then(|x| x.as_str()).map(|s| s.to_string());
        if insert.is_none() {
            if let Some(te) = it.get("textEdit") {
                insert = te.get("newText").and_then(|x| x.as_str()).map(|s| s.to_string());
            }
        }
        let insert = insert.unwrap_or_else(|| label.clone());
        let insert = strip_snippet(&insert);
        out.push(CompletionItem { label, kind, detail, doc, insert });
    }
    out
}

fn strip_snippet(s: &str) -> String {
    if !s.contains('$') { return s.to_string(); }
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' {
            match chars.peek().copied() {
                Some('{') => {
                    chars.next();
                    let mut inner = String::new();
                    let mut depth = 1;
                    for d in chars.by_ref() {
                        if d == '{' { depth += 1; }
                        if d == '}' { depth -= 1; if depth == 0 { break; } }
                        inner.push(d);
                    }
                    if let Some((_, text)) = inner.split_once(':') { out.push_str(text); }
                }
                Some(d) if d.is_ascii_digit() => { chars.next(); }
                _ => out.push('$'),
            }
        } else { out.push(c); }
    }
    out
}

fn did_open(uri: &str, version: i64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": {"textDocument": {
            "uri": uri, "languageId": "lean4", "version": version, "text": text
        }}
    })
}

fn did_change(uri: &str, version: i64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "method": "textDocument/didChange",
        "params": {
            "textDocument": {"uri": uri, "version": version},
            "contentChanges": [{"text": text}]
        }
    })
}

enum ServerEvent {
    Msg(Value),
    Eof,
    Err(String),
}

struct LeanServer {
    child: Child,
    stdin: ChildStdin,
    events: Receiver<ServerEvent>,
}

impl LeanServer {
    fn spawn(data: &Path, log_path: &Path, work: &Path) -> Result<Self, String> {
        let toolchain = data.join("toolchain");
        let mathlib = data.join("mathlib");
        let lean_bin = toolchain.join("bin/lean");
        let mut paths = vec![toolchain.join("lib/lean"), mathlib.join("olean")];
        if let Ok(rd) = fs::read_dir(mathlib.join("deps")) {
            let mut deps: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            deps.sort();
            paths.extend(deps);
        }
        let lean_path = env::join_paths(paths).unwrap_or_default();
        let lib_dir = toolchain.join("lib/lean");
        let tool_bin = toolchain.join("bin");
        let sys_path = env::var_os("PATH").unwrap_or_default();
        let mut path_val = std::ffi::OsString::from(format!("{}:", tool_bin.display()));
        path_val.push(sys_path);
        let tmp = data.join("tmp");
        let _ = fs::create_dir_all(&tmp);
        let _ = fs::create_dir_all(work);
        // Lean 4.39 --server Watchdog reads localtime; Android has no /etc/localtime,
        // so provide a bundled TZif and point TZ at it (absolute path is honored).
        let tz_dir = data.join("zoneinfo");
        let tz_path = tz_dir.join("UTC");
        if !tz_path.exists() {
            let _ = fs::create_dir_all(&tz_dir);
            let _ = fs::write(&tz_path, include_bytes!("../assets/UTC"));
        }
        let mut cmd = Command::new(&lean_bin);
        cmd.arg("--server")
            .current_dir(work)
            .env("LEAN_PATH", lean_path)
            .env("LD_LIBRARY_PATH", &lib_dir)
            .env("HOME", data)
            .env("TMPDIR", &tmp)
            .env("TZ", &tz_path)
            .env("PATH", path_val)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("spawn {}: {e}", lean_bin.display()))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (tx, rx) = mpsc::channel::<ServerEvent>();
        let log_path2 = log_path.to_path_buf();
        thread::Builder::new().name("lsp-reader".into()).spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_lsp_message(&mut reader) {
                    Ok(Some(v)) => { if tx.send(ServerEvent::Msg(v)).is_err() { break; } }
                    Ok(None) => { let _ = tx.send(ServerEvent::Eof); break; }
                    Err(e) => { let _ = tx.send(ServerEvent::Err(e)); break; }
                }
            }
        }).map_err(|e| format!("spawn lsp-reader: {e}"))?;
        thread::Builder::new().name("lsp-stderr".into()).spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                append_log(&log_path2, &format!("lean-stderr: {line}"));
            }
        }).map_err(|e| format!("spawn lsp-stderr: {e}"))?;
        Ok(Self { child, stdin, events: rx })
    }

    fn send(&mut self, value: &Value) -> Result<(), String> {
        let body = serde_json::to_vec(value).map_err(|e| format!("json: {e}"))?;
        write!(self.stdin, "Content-Length: {}\r\n\r\n", body.len()).map_err(|e| format!("write header: {e}"))?;
        self.stdin.write_all(&body).map_err(|e| format!("write body: {e}"))?;
        self.stdin.flush().map_err(|e| format!("flush: {e}"))?;
        Ok(())
    }

    fn respond_request(&mut self, v: &Value, method: &str) -> Result<(), String> {
        let Some(id) = v.get("id").cloned() else { return Ok(()); };
        let result = if method == "workspace/configuration" {
            let n = v.pointer("/params/items").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
            Value::Array(vec![Value::Null; n])
        } else {
            Value::Null
        };
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_lsp_message(reader: &mut BufReader<ChildStdout>) -> Result<Option<Value>, String> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).map_err(|e| format!("read header: {e}"))?;
        if n == 0 { return Ok(None); }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() { break; }
        if let Some(value) = trimmed.strip_prefix("Content-Length:") {
            content_length = value.trim().parse::<usize>().ok();
        }
    }
    let len = content_length.ok_or_else(|| "missing Content-Length".to_string())?;
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).map_err(|e| format!("read body: {e}"))?;
    serde_json::from_slice::<Value>(&body)
        .map(Some)
        .map_err(|e| format!("invalid json body: {e}"))
}
