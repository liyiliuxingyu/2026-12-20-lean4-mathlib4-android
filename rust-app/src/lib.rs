//! Lean4 Android — a pure-Rust NativeActivity app (no Java/Kotlin/Gradle).
//! UI: eframe/egui. Engine: persistent 'lean --server' LSP worker with mathlib4.
//! Features: diagnostics with inline underlines, hover info, completion popup,
//! VS Code-style \abbreviations, categorized symbol palette and a searchable
//! offline Lean/Mathlib function browser.

mod engine;
mod extract;
mod library;
mod pip;

use eframe::egui::{self, Color32, FontFamily, RichText, Stroke, TextStyle};
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engine::{CompletionState, DEFAULT_CODE, Engine, Issue, Phase, Tone, Update};
use library::{Library, SharedLibrary};

const SURFACE: Color32 = Color32::from_rgb(0xF6, 0xF8, 0xFA);
const BORDER: Color32 = Color32::from_rgb(0xD0, 0xD7, 0xDE);
const TEXT: Color32 = Color32::from_rgb(0x24, 0x29, 0x2F);
const MUTED: Color32 = Color32::from_rgb(0x57, 0x60, 0x6A);
const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
const GREEN: Color32 = Color32::from_rgb(0x1A, 0x7F, 0x37);
const RED: Color32 = Color32::from_rgb(0xCF, 0x22, 0x2E);
const AMBER: Color32 = Color32::from_rgb(0x9A, 0x67, 0x00);

static LAST_CODE: Mutex<Option<String>> = Mutex::new(None);

const FALLBACK_SYMBOLS: &[&str] = &[
    "∀", "∃", "∃!", "→", "↔", "⇒", "⇐", "∧", "∨", "¬", "λ", "≠", "≤", "≥", "∈", "∉", "⊆", "⊂", "⊃",
    "∪", "∩", "×", "·", "∑", "∏", "∫", "√", "∞", "π", "ℕ", "ℤ", "ℝ", "ℚ", "ℂ", "⟨", "⟩", "‖", "⌊", "⌋", "⌈", "⌉",
    "∂", "∘", "⊢", "⊨", "∣", "∤", "≈", "≡", "≃", "≅", "⊗", "⊕", "∅", "α", "β", "γ", "δ", "ε", "ι", "σ", "τ", "φ", "ψ", "ω",
    "ℵ", "⁻¹", "²", "³", "⊤", "⊥", "⟦", "⟧",
];

const FALLBACK_ABBREVS: &[(&str, &str)] = &[
    ("to", "→"), ("forall", "∀"), ("exists", "∃"), ("fun", "λ"), ("lambda", "λ"),
    ("and", "∧"), ("or", "∨"), ("not", "¬"), ("le", "≤"), ("ge", "≥"), ("ne", "≠"),
    ("R", "ℝ"), ("N", "ℕ"), ("Z", "ℤ"), ("Q", "ℚ"), ("C", "ℂ"), ("sum", "∑"),
    ("prod", "∏"), ("int", "∫"), ("infty", "∞"), ("alpha", "α"), ("beta", "β"),
    ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("sigma", "σ"), ("pi", "π"),
    ("phi", "φ"), ("omega", "ω"), ("subset", "⊆"), ("in", "∈"), ("empty", "∅"),
    ("times", "×"), ("circ", "∘"), ("top", "⊤"), ("bot", "⊥"),
];

#[derive(Clone)]
struct Abbrev {
    input: String,
    symbol: String,
    name: String,
}

struct SymCategory {
    name: String,
    symbols: Vec<(String, String)>,
}

struct SymbolDb {
    categories: Vec<SymCategory>,
    abbrevs: Vec<Abbrev>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Editor,
    Library,
}

#[derive(Clone)]
struct HoverView {
    text: String,
    manual: bool,
    pending: bool,
}

fn ui_log(data_dir: &std::path::Path, msg: &str) {
    use std::io::Write;
    let path = data_dir.join("ui.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let _ = writeln!(f, "[{ts:.3}] {msg}");
    }
}

fn tone_color(t: Tone) -> Color32 {
    match t {
        Tone::Muted => MUTED,
        Tone::Accent => ACCENT,
        Tone::Green => GREEN,
        Tone::Red => RED,
        Tone::Amber => AMBER,
    }
}

#[cfg(target_os = "android")]
use ndk::asset::AssetManager;
#[cfg(target_os = "android")]
use winit::platform::android::activity::AndroidApp;

struct LeanApp {
    engine: Engine,
    android_app: AndroidApp,
    data_dir: PathBuf,
    library: SharedLibrary,
    symbols: SymbolDb,
    abbrevs: Arc<Vec<Abbrev>>,
    sym_cat: usize,
    view: View,
    code: String,
    dirty: bool,
    last_edit: Option<Instant>,
    version: u64,
    editor_id: egui::Id,
    cursor: Option<CCursorRange>,
    cursor_idx: usize,
    edit_seq: u64,
    hover_due: Option<Instant>,
    hover_token: u64,
    hover_manual: bool,
    last_hover_sent: Option<(u64, usize)>,
    comp_due: Option<Instant>,
    comp_token: u64,
    last_comp_sent: Option<(u64, usize)>,
    was_busy: bool,
    next_token: u64,
    pip_enabled: bool,
    pip_msg: Option<String>,
    first_frame: bool,
    frame_no: u64,
    no_popup: bool,
    no_layouter: bool,
    search_query: String,
    search_results: Vec<usize>,
    selected_decl: Option<usize>,
    last_search_query: String,
}

impl LeanApp {
    fn new(cc: &eframe::CreationContext<'_>, engine: Engine, android_app: AndroidApp, assets: Arc<AssetManager>, data_dir: PathBuf) -> Self {
        ui_log(&data_dir, "new: start");
        let small_fonts = data_dir.join("small_fonts").exists();
        let font_desc = install_fonts(&cc.egui_ctx, &assets, small_fonts);
        ui_log(&data_dir, &format!("new: fonts done (small_fonts={small_fonts}; {font_desc})"));
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        let symbols = load_symbol_db(&assets);
        ui_log(&data_dir, &format!("new: symbols done ({} abbrevs, {} cats)", symbols.abbrevs.len(), symbols.categories.len()));
        let abbrevs = Arc::new(symbols.abbrevs.clone());
        let library = library::spawn_loader(assets.clone());
        ui_log(&data_dir, "new: library loader spawned");
        // Diagnostic switches (files/safe_ui, files/no_popup, files/no_layouter).
        // They let us bisect a startup hang on-device without rebuilding.
        let safe_ui = data_dir.join("safe_ui").exists();
        let no_layouter = safe_ui || data_dir.join("no_layouter").exists();
        let no_popup = safe_ui || data_dir.join("no_popup").exists();
        if safe_ui || no_layouter || no_popup {
            ui_log(&data_dir, &format!("new: diagnostic mode safe_ui={safe_ui} no_layouter={no_layouter} no_popup={no_popup}"));
        }
        let saved = std::fs::read_to_string(data_dir.join("last.lean")).ok();
        let initial = LAST_CODE.lock().ok().and_then(|g| g.clone())
            .or_else(|| saved.filter(|s| s.contains("import Mathlib")))
            .unwrap_or_else(|| DEFAULT_CODE.to_string());
        let cursor_idx = initial.chars().count();
        ui_log(&data_dir, "new: returning");
        Self {
            engine,
            android_app,
            data_dir,
            library,
            symbols,
            abbrevs,
            sym_cat: 0,
            view: View::Editor,
            code: initial,
            dirty: false,
            last_edit: None,
            version: 0,
            editor_id: egui::Id::new("lean_code_editor"),
            cursor: None,
            cursor_idx,
            edit_seq: 0,
            hover_due: None,
            hover_token: 0,
            hover_manual: false,
            last_hover_sent: None,
            comp_due: None,
            comp_token: 0,
            last_comp_sent: None,
            was_busy: false,
            next_token: 1,
            pip_enabled: false,
            pip_msg: None,
            first_frame: true,
            frame_no: 0,
            no_popup,
            no_layouter,
            search_query: String::new(),
            search_results: Vec::new(),
            selected_decl: None,
            last_search_query: String::new(),
        }
    }

    fn next_token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }

    fn send_compile(&mut self, force: bool) {
        self.version = self.version.wrapping_add(1);
        self.dirty = false;
        self.last_edit = None;
        if let Ok(mut g) = LAST_CODE.lock() { *g = Some(self.code.clone()); }
        let _ = std::fs::write(self.data_dir.join("last.lean"), &self.code);
        self.engine.send_compile(self.code.clone(), self.version, force);
    }

    fn mark_edit(&mut self) {
        let now = Instant::now();
        self.dirty = true;
        self.last_edit = Some(now);
        self.edit_seq += 1;
        self.comp_due = Some(now + Duration::from_millis(320));
        self.hover_due = Some(now + Duration::from_millis(850));
        self.hover_token = 0;
        self.hover_manual = false;
        self.last_hover_sent = None;
        self.comp_token = 0;
        self.last_comp_sent = None;
    }

    fn set_editor_cursor(&mut self, ctx: &egui::Context, char_idx: usize) {
        let range = CCursorRange::one(CCursor::new(char_idx));
        self.cursor = Some(range);
        self.cursor_idx = char_idx;
        if let Some(mut state) = egui::TextEdit::load_state(ctx, self.editor_id) {
            state.cursor.set_char_range(Some(range));
            egui::TextEdit::store_state(ctx, self.editor_id, state);
        }
    }

    fn insert_symbol(&mut self, ctx: &egui::Context, sym: &str) {
        let chars = self.code.chars().count();
        let (a, b) = self
            .cursor
            .map(|r| {
                let rr = r.as_sorted_char_range();
                (rr.start.0.min(chars), rr.end.0.min(chars))
            })
            .unwrap_or((chars, chars));
        let byte_a = char_to_byte(&self.code, a);
        let byte_b = char_to_byte(&self.code, b);
        self.code.replace_range(byte_a..byte_b, sym);
        let new_pos = a + sym.chars().count();
        self.cursor_idx = new_pos;
        self.set_editor_cursor(ctx, new_pos);
        self.mark_edit();
        ctx.memory_mut(|m| m.request_focus(self.editor_id));
        self.android_app.show_soft_input(true);
    }

    fn append_to_editor(&mut self, ctx: &egui::Context, text: &str) {
        if !self.code.is_empty() && !self.code.ends_with('\n') { self.code.push('\n'); }
        self.code.push_str(text);
        self.cursor_idx = self.code.chars().count();
        self.set_editor_cursor(ctx, self.cursor_idx);
        self.view = View::Editor;
        self.mark_edit();
        ctx.memory_mut(|m| m.request_focus(self.editor_id));
        self.android_app.show_soft_input(false);
    }

    fn hover_target(&self) -> Option<usize> {
        let chars: Vec<char> = self.code.chars().collect();
        let cur = self.cursor_idx.min(chars.len());
        if cur > 0 && is_token_char(chars[cur - 1]) { return Some(cur - 1); }
        if cur < chars.len() && is_token_char(chars[cur]) { return Some(cur); }
        None
    }

    fn best_abbreviation<'a>(&'a self, key: &str) -> Option<&'a Abbrev> {
        if let Some(a) = self.abbrevs.iter().find(|a| a.input == key) {
            return Some(a);
        }
        // VS Code Lean also completes a known prefix: \alp7 -> α7.
        let mut best: Option<&Abbrev> = None;
        for a in self.abbrevs.iter() {
            if !a.input.is_empty() && key.starts_with(&a.input) {
                if best.map(|b| a.input.len() > b.input.len()).unwrap_or(true) {
                    best = Some(a);
                }
            }
        }
        best
    }

    fn try_expand_abbreviation(&mut self, ctx: &egui::Context) -> bool {
        let chars: Vec<char> = self.code.chars().collect();
        let cur = self.cursor_idx.min(chars.len());
        if cur == 0 { return false; }
        let last = chars[cur - 1];
        if last != ' ' && last != '\n' && last != '\t' { return false; }
        // Find the non-whitespace run just before the typed space/newline. Abbreviation
        // inputs may contain punctuation (<=, >=, =>, :=, -> ...), so whitespace alone
        // delimits the run; the last backslash leader inside it starts the abbreviation.
        let mut run_start = cur - 1;
        while run_start > 0 && !chars[run_start - 1].is_whitespace() { run_start -= 1; }
        let run_end = cur - 1;
        if run_start >= run_end { return false; }
        let mut leader = None;
        for j in (run_start..run_end).rev() {
            if chars[j] == '\\' { leader = Some(j); break; }
        }
        let Some(start) = leader else { return false; };
        let key: String = chars[start + 1..run_end].iter().collect();
        if key.is_empty() { return false; }
        let Some(a) = self.best_abbreviation(&key) else { return false; };
        let symbol = a.symbol.clone();
        let consumed = a.input.chars().count() + 1;
        let replacement_end = (start + consumed).min(run_end);
        let mut new_code: String = chars[..start].iter().collect();
        new_code.push_str(&symbol);
        new_code.extend(chars[replacement_end..].iter());
        self.code = new_code;
        let new_cursor = cur - (replacement_end - start) + symbol.chars().count();
        self.cursor_idx = new_cursor;
        self.set_editor_cursor(ctx, new_cursor);
        self.mark_edit();
        true
    }

    fn maybe_send_hover(&mut self, up: &Update) {
        let Some(due) = self.hover_due else { return; };
        if Instant::now() < due { return; }
        if !up.mathlib_ready || matches!(up.phase, Phase::Error) { return; }
        if self.hover_target().is_none() {
            self.hover_due = None;
            return;
        }
        let ci = self.hover_target().unwrap();
        if self.last_hover_sent == Some((self.edit_seq, ci)) {
            self.hover_due = None;
            return;
        }
        self.hover_due = None;
        let (line, col) = line_col_at(&self.code, ci);
        let token = self.next_token();
        self.hover_token = token;
        self.last_hover_sent = Some((self.edit_seq, ci));
        self.engine.send_hover(self.code.clone(), line, col, token);
    }

    fn maybe_send_completion(&mut self, up: &Update) {
        let Some(due) = self.comp_due else { return; };
        if Instant::now() < due { return; }
        if !up.mathlib_ready || matches!(up.phase, Phase::Error) { return; }
        self.comp_due = None;
        let word = current_word(&self.code, self.cursor_idx);
        if word.starts_with('\\') || word.is_empty() { return; }
        if !word.chars().any(is_token_char) { return; }
        if self.last_comp_sent == Some((self.edit_seq, self.cursor_idx)) { return; }
        let (line, col) = line_col_at(&self.code, self.cursor_idx);
        let token = self.next_token();
        self.comp_token = token;
        self.last_comp_sent = Some((self.edit_seq, self.cursor_idx));
        self.engine.send_completion(self.code.clone(), line, col, token, word);
    }

    fn run_search(&mut self, lib: &Library) {
        if self.search_query.trim().is_empty() {
            self.search_results.clear();
            self.selected_decl = None;
            self.last_search_query.clear();
            return;
        }
        let res = library::search(lib, &self.search_query, 100);
        self.selected_decl = res.first().copied();
        self.search_results = res;
        self.last_search_query = self.search_query.clone();
    }

    fn quick_search(&mut self, lib: &Library, q: &str) {
        self.search_query = q.to_string();
        self.run_search(lib);
    }
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map(|(i, _)| i).unwrap_or(s.len())
}

fn line_col_at(code: &str, char_idx: usize) -> (u32, u32) {
    let mut line = 0u32;
    let mut col = 0u32;
    let mut count = 0usize;
    for ch in code.chars() {
        if count >= char_idx { break; }
        if ch == '\n' { line += 1; col = 0; } else { col += ch.len_utf16() as u32; }
        count += 1;
    }
    (line, col)
}

fn position_to_char(code: &str, line: u32, col: u32) -> usize {
    let mut cur_line = 0u32;
    let mut cur_col = 0u32;
    let mut idx = 0usize;
    for ch in code.chars() {
        if cur_line == line {
            if cur_col >= col { return idx; }
            if ch == '\n' { return idx; }
        }
        if cur_line > line { break; }
        if ch == '\n' { cur_line += 1; cur_col = 0; } else { cur_col += ch.len_utf16() as u32; }
        idx += 1;
    }
    idx
}

fn is_token_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '_' | '.' | '\'' | '!' | '?')
        || ('\u{0370}'..='\u{03FF}').contains(&c)
        || ('\u{1D400}'..='\u{1D7FF}').contains(&c)
}

fn is_word_boundary(c: char) -> bool {
    c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '⟨' | '⟩')
}

fn current_word(code: &str, cursor_idx: usize) -> String {
    let chars: Vec<char> = code.chars().collect();
    let cur = cursor_idx.min(chars.len());
    let mut start = cur;
    while start > 0 && !is_word_boundary(chars[start - 1]) { start -= 1; }
    chars[start..cur].iter().collect()
}

fn is_keyword(w: &str) -> bool {
    matches!(w,
        "import" | "example" | "theorem" | "lemma" | "def" | "abbrev" | "structure" | "class" | "inductive"
        | "instance" | "axiom" | "opaque" | "namespace" | "section" | "end" | "open" | "variable" | "universe"
        | "where" | "by" | "fun" | "let" | "have" | "show" | "from" | "at" | "with" | "match" | "if" | "then"
        | "else" | "do" | "return" | "mutual" | "deriving" | "extends" | "noncomputable" | "private" | "protected"
        | "partial" | "unsafe" | "attribute" | "local" | "scoped" | "notation" | "infix" | "prefix" | "postfix"
        | "macro" | "syntax" | "elab" | "set_option" | "calc" | "suffices" | "obtain" | "rcases" | "exact"
        | "apply" | "intro" | "intros" | "simp" | "ring" | "omega" | "linarith" | "rfl" | "sorry" | "admit"
        | "native_decide" | "decide" | "constructor" | "cases" | "induction" | "Type" | "Prop" | "Sort"
        | "true" | "false"
    )
}

fn code_format(font_id: &egui::FontId, line_height: f32, syn: u8, sev: u8) -> TextFormat {
    let color = match syn {
        1 => Color32::from_rgb(0x7C, 0x3A, 0xED),
        2 => Color32::from_rgb(0x6A, 0x73, 0x7D),
        3 => Color32::from_rgb(0xA3, 0x5A, 0x00),
        4 => Color32::from_rgb(0x0B, 0x6E, 0x99),
        5 => ACCENT,
        _ => TEXT,
    };
    let underline = match sev {
        2 => Stroke::new(1.8, RED),
        1 => Stroke::new(1.5, AMBER),
        _ => Stroke::NONE,
    };
    TextFormat {
        font_id: font_id.clone(),
        color,
        line_height: Some(line_height),
        underline,
        ..Default::default()
    }
}

/// Custom TextEdit layouter: lightweight Lean syntax highlighting plus diagnostic
/// underlines. Byte ranges must match the exact text passed to the layout job.
fn layout_code(ui: &egui::Ui, text: &str, issues: &[Issue], wrap_width: f32) -> Arc<egui::Galley> {
    let font_id = TextStyle::Monospace.resolve(ui.style());
    let row_height = ui.fonts_mut(|f| f.row_height(&font_id));
    let line_height = row_height + ui.spacing().extra_text_line_spacing;
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut styles = vec![0u8; n];
    let mut sevs = vec![0u8; n];
    let mut i = 0usize;
    while i < n {
        let c = chars[i];
        if c == '-' && i + 1 < n && chars[i + 1] == '-' {
            let mut j = i;
            while j < n && chars[j] != '\n' { styles[j] = 2; j += 1; }
            i = j;
            continue;
        }
        if c == '/' && i + 1 < n && chars[i + 1] == '-' {
            let mut depth = 1;
            styles[i] = 2;
            styles[i + 1] = 2;
            let mut j = i + 2;
            while j < n && depth > 0 {
                if chars[j] == '/' && j + 1 < n && chars[j + 1] == '-' {
                    depth += 1;
                    styles[j] = 2; styles[j + 1] = 2; j += 2;
                } else if chars[j] == '-' && j + 1 < n && chars[j + 1] == '/' {
                    depth -= 1;
                    styles[j] = 2; styles[j + 1] = 2; j += 2;
                } else {
                    styles[j] = 2; j += 1;
                }
            }
            i = j;
            continue;
        }
        if c == '"' {
            styles[i] = 3;
            let mut j = i + 1;
            while j < n {
                styles[j] = 3;
                if chars[j] == '\\' && j + 1 < n { styles[j + 1] = 3; j += 2; continue; }
                if chars[j] == '"' { j += 1; break; }
                if chars[j] == '\n' { break; }
                j += 1;
            }
            i = j;
            continue;
        }
        if c == '#' && i + 1 < n && chars[i + 1].is_ascii_alphabetic() {
            // BUGFIX: start at i + 1 and style the '#' itself. Starting j at i made
            // the loop body never run ('#' is not alphanumeric), so i = j left i
            // unchanged and this looped forever on the first '#check' / '#eval'.
            styles[i] = 5;
            let mut j = i + 1;
            while j < n && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') { styles[j] = 5; j += 1; }
            i = j;
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let mut j = i;
            while j < n && (chars[j].is_ascii_alphanumeric() || matches!(chars[j], '_' | '\'' | '!')) { j += 1; }
            let word: String = chars[i..j].iter().collect();
            if is_keyword(&word) { for k in i..j { styles[k] = 1; } }
            i = j;
            continue;
        }
        if c.is_ascii_digit() {
            let mut j = i;
            while j < n && (chars[j].is_ascii_alphanumeric() || chars[j] == '_' || chars[j] == '.') { styles[j] = 4; j += 1; }
            i = j;
            continue;
        }
        i += 1;
    }
    for iss in issues {
        if iss.severity > 2 { continue; }
        let a = position_to_char(text, iss.start_line, iss.start_col).min(n);
        let b = position_to_char(text, iss.end_line, iss.end_col).min(n).max(a + 1).min(n);
        if a >= n { continue; }
        let sev = if iss.severity == 1 { 2 } else { 1 };
        for k in a..b { if sevs[k] < sev { sevs[k] = sev; } }
    }
    let mut offsets: Vec<usize> = Vec::with_capacity(n + 1);
    let mut off = 0usize;
    for ch in &chars { offsets.push(off); off += ch.len_utf8(); }
    offsets.push(off);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    job.keep_trailing_whitespace = true;
    let mut i = 0usize;
    while i < n {
        let syn = styles[i];
        let sev = sevs[i];
        let mut j = i + 1;
        while j < n && styles[j] == syn && sevs[j] == sev { j += 1; }
        let fmt = code_format(&font_id, line_height, syn, sev);
        job.append(&text[offsets[i]..offsets[j]], 0.0, fmt);
        i = j;
    }
    if n == 0 {
        job.append("", 0.0, code_format(&font_id, line_height, 0, 0));
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

fn build_suggestions(query: &egui::CompletionQuery<'_>, abbrevs: &[Abbrev], comp: Option<&CompletionState>) -> Vec<egui::Suggestion> {
    let word = query.word;
    if word.starts_with('\\') {
        let prefix = &word[1..];
        let mut matches: Vec<&Abbrev> = abbrevs.iter().filter(|a| a.input.starts_with(prefix)).collect();
        matches.sort_by(|a, b| {
            let ea = a.input == prefix;
            let eb = b.input == prefix;
            eb.cmp(&ea)
                .then_with(|| a.input.len().cmp(&b.input.len()))
                .then_with(|| a.input.cmp(&b.input))
        });
        matches.truncate(40);
        return matches.into_iter().map(|a| {
            let mut desc = format!("\\{}", a.input);
            if !a.name.is_empty() {
                desc.push_str(" · ");
                let mut nm = a.name.clone();
                if nm.chars().count() > 26 { nm = nm.chars().take(25).collect::<String>() + "…"; }
                desc.push_str(&nm);
            }
            egui::Suggestion::new(a.symbol.clone()).description(desc)
        }).collect();
    }
    let Some(comp) = comp else { return Vec::new(); };
    if comp.token == 0 { return Vec::new(); }
    let lower_word = word.to_ascii_lowercase();
    let lower_prefix = comp.prefix.to_ascii_lowercase();
    if !lower_prefix.is_empty() && !lower_word.starts_with(&lower_prefix) { return Vec::new(); }
    let extra = if lower_word.len() > lower_prefix.len() { &lower_word[lower_prefix.len()..] } else { "" };
    // Lean's completion labels are atomic suffixes only (e.g. after typing
    // "Real.si" the item label is "sin_sq_add_cos_sq"). The popup replaces the
    // whole current word, so re-attach the leading punctuation (":=", "@", ...)
    // and the namespace prefix up to the last dot.
    let wchars: Vec<char> = word.chars().collect();
    let mut lead_len = 0usize;
    while lead_len < wchars.len() && !is_token_char(wchars[lead_len]) { lead_len += 1; }
    let lead_prefix: String = wchars[..lead_len].iter().collect();
    let rest: String = wchars[lead_len..].iter().collect();
    let rest_prefix = match rest.rfind('.') {
        Some(pos) if pos + 1 == rest.len() || rest[pos + 1..].chars().all(|c| is_token_char(c)) => &rest[..=pos],
        _ => "",
    };
    let ns_prefix = format!("{lead_prefix}{rest_prefix}");
    let mut out = Vec::new();
    for it in &comp.items {
        let label_l = it.label.to_ascii_lowercase();
        let insert_l = it.insert.to_ascii_lowercase();
        if !extra.is_empty() && !label_l.contains(extra) && !insert_l.contains(extra) { continue; }
        let mut desc = String::new();
        if !it.detail.is_empty() {
            desc.push_str(&it.detail);
        } else if !it.doc.is_empty() {
            desc.push_str(it.doc.lines().next().unwrap_or(""));
        }
        if desc.chars().count() > 70 { desc = desc.chars().take(69).collect::<String>() + "…"; }
        let insert = if !ns_prefix.is_empty() && !it.insert.contains('.') && !it.insert.starts_with(&ns_prefix) {
            format!("{ns_prefix}{}", it.insert)
        } else {
            it.insert.clone()
        };
        let mut s = egui::Suggestion::new(insert);
        if !desc.is_empty() { s = s.description(desc); }
        out.push(s);
        if out.len() >= 60 { break; }
    }
    out
}

impl eframe::App for LeanApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame_no += 1;
        let trace = self.frame_no <= 2;
        if self.first_frame {
            self.first_frame = false;
            ui_log(&self.data_dir, "first frame: ui() running");
        }
        let up: Update = self.engine.shared.lock().map(|g| g.clone()).unwrap_or_default();
        if trace { ui_log(&self.data_dir, &format!("ui: frame {} got update", self.frame_no)); }
        let busy = matches!(up.phase, Phase::Files | Phase::Mathlib | Phase::Compiling);
        if self.dirty {
            let due = self.last_edit.map(|t| t.elapsed() >= Duration::from_millis(1100)).unwrap_or(true);
            if due { self.send_compile(false); }
        }
        if self.was_busy && !busy && up.phase == Phase::Ready {
            self.last_hover_sent = None;
            if self.hover_target().is_some() {
                self.hover_due = Some(Instant::now() + Duration::from_millis(120));
            }
            if !current_word(&self.code, self.cursor_idx).is_empty() {
                self.last_comp_sent = None;
                self.comp_due = Some(Instant::now() + Duration::from_millis(180));
            }
        }
        self.was_busy = busy;

        // Hover card content is decided before layout so the editor can make room.
        let hover_view: Option<HoverView> = if self.hover_token != 0 {
            match up.hover.as_ref().filter(|h| h.token == self.hover_token) {
                Some(h) if !h.text.is_empty() => Some(HoverView { text: h.text.clone(), manual: self.hover_manual, pending: false }),
                Some(_) => {
                    if self.hover_manual {
                        Some(HoverView { text: "（此位置没有提示；把光标放在函数名、变量或定理名上再试）".into(), manual: true, pending: false })
                    } else { None }
                }
                None => {
                    if self.hover_manual {
                        Some(HoverView { text: "正在查询提示…".into(), manual: true, pending: true })
                    } else { None }
                }
            }
        } else { None };

        egui::Panel::top("status_bar_space").show(ui, |ui| { ui.set_height(34.0); });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);

            // ---- header
            ui.horizontal(|ui| {
                ui.label(RichText::new("λ").family(FontFamily::Monospace).size(28.0).strong().color(ACCENT));
                ui.label(RichText::new("Lean Live").family(FontFamily::Monospace).size(20.0).strong().color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&up.status).family(FontFamily::Monospace).size(12.5).strong().color(tone_color(up.tone)));
                });
            });

            // ---- tabs + mathlib badge
            let tab_btn = |ui: &mut egui::Ui, label: &str, selected: bool| -> bool {
                let btn = egui::Button::new(RichText::new(label).size(13.0).strong().color(if selected { ACCENT } else { MUTED }))
                    .fill(if selected { Color32::from_rgb(0xE8, 0xF0, 0xFE) } else { Color32::TRANSPARENT })
                    .stroke(if selected { Stroke::new(1.0, ACCENT) } else { Stroke::new(0.0, Color32::TRANSPARENT) })
                    .corner_radius(6.0)
                    .min_size(egui::vec2(64.0, 30.0));
                ui.add(btn).clicked()
            };
            ui.horizontal(|ui| {
                if tab_btn(ui, "编辑器", self.view == View::Editor) { self.view = View::Editor; }
                if tab_btn(ui, "函数库", self.view == View::Library) { self.view = View::Library; }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if up.mathlib_ready {
                        ui.label(RichText::new("● mathlib4 已就绪").size(11.0).strong().color(GREEN));
                    } else if let Some((done, total)) = up.progress {
                        let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                        ui.add(egui::ProgressBar::new(frac).desired_width(120.0).show_percentage());
                    } else {
                        ui.label(RichText::new("○ 加载 mathlib4…").size(11.0).color(AMBER));
                    }
                });
            });
            if !up.mathlib_ready && up.phase != Phase::Error {
                ui.label(RichText::new("首次启动约需 1 分钟预热 mathlib4；就绪后编辑为增量编译，服务常驻不重载。").size(10.5).color(MUTED));
            }
            match self.view {
                View::Editor => self.editor_ui(ui, &up, hover_view.as_ref()),
                View::Library => self.library_ui(ui),
            }
        });

        if trace { ui_log(&self.data_dir, "ui: view rendered"); }
        self.maybe_send_hover(&up);
        self.maybe_send_completion(&up);

        let lib_loading = self.library.try_lock().map(|g| g.loading).unwrap_or(false);
        let hover_pending = self.hover_token != 0 && up.hover.as_ref().map(|h| h.token) != Some(self.hover_token);
        let comp_pending = self.comp_token != 0 && up.completion.as_ref().map(|c| c.token) != Some(self.comp_token);
        if busy || self.dirty || self.hover_due.is_some() || self.comp_due.is_some() || hover_pending || comp_pending || lib_loading || self.view == View::Library {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
        if trace { ui_log(&self.data_dir, &format!("ui: frame {} done", self.frame_no)); }
    }
}

impl LeanApp {
    fn editor_ui(&mut self, ui: &mut egui::Ui, up: &Update, hover_view: Option<&HoverView>) {
        let trace = self.frame_no <= 2;
        if trace { ui_log(&self.data_dir, "editor: start"); }
        let issue_snapshot: Vec<Issue> = up.issues.clone();
        let comp_snapshot: Option<CompletionState> = if self.comp_token != 0 {
            up.completion.as_ref().filter(|c| c.token == self.comp_token).cloned()
        } else { None };
        let abbrevs = Arc::clone(&self.abbrevs);

        // ---- editor card
        let avail = ui.available_height();
        let editor_h = (avail * if hover_view.is_some() { 0.29 } else { 0.40 }).clamp(145.0, 330.0);
        let prev_code = self.code.clone();
        let mut new_cursor: Option<usize> = None;
        let mut editor_clicked = false;
        {
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                layout_code(ui, buf.as_str(), &issue_snapshot, wrap_width)
            };
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("editor_scroll")
                        .max_height(editor_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if trace { ui_log(&self.data_dir, "editor: before textedit"); }
                            let no_popup = self.no_popup;
                            let no_layouter = self.no_layouter;
                            let mut cursor_range: Option<egui::text::CCursorRange> = None;
                            let mut clicked = false;
                            let mut gained = false;
                            if no_popup {
                                let mut te = egui::TextEdit::multiline(&mut self.code)
                                    .id(self.editor_id)
                                    .font(TextStyle::Monospace)
                                    .text_color(TEXT)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(10);
                                if !no_layouter { te = te.layouter(&mut layouter); }
                                let out = te.show(ui);
                                cursor_range = out.cursor_range;
                                clicked = out.response.clicked();
                                gained = out.response.gained_focus();
                            } else {
                                let mut te = egui::TextEdit::multiline(&mut self.code)
                                    .id(self.editor_id)
                                    .font(TextStyle::Monospace)
                                    .text_color(TEXT)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(10);
                                if !no_layouter { te = te.layouter(&mut layouter); }
                                let output = egui::CompletionPopup::new(self.editor_id)
                                    .word_boundary(is_word_boundary)
                                    .max_height(220.0)
                                    .show(ui, te, |q| build_suggestions(q, &abbrevs, comp_snapshot.as_ref()));
                                cursor_range = output.text_edit.cursor_range;
                                clicked = output.text_edit.response.clicked();
                                gained = output.text_edit.response.gained_focus();
                            }
                            if trace { ui_log(&self.data_dir, "editor: after textedit"); }
                            if let Some(cr) = cursor_range {
                                self.cursor = Some(cr);
                                new_cursor = Some(cr.primary.index.0);
                            }
                            if clicked || gained {
                                editor_clicked = true;
                            }
                        });
                });
        }
        if let Some(ci) = new_cursor {
            if ci != self.cursor_idx {
                self.cursor_idx = ci;
                self.hover_token = 0;
                self.hover_manual = false;
                self.last_hover_sent = None;
                self.hover_due = Some(Instant::now() + Duration::from_millis(650));
                self.comp_token = 0;
                self.last_comp_sent = None;
                self.comp_due = Some(Instant::now() + Duration::from_millis(260));
            }
        }
        if self.code != prev_code {
            self.mark_edit();
            self.try_expand_abbreviation(ui.ctx());
        }
        if trace { ui_log(&self.data_dir, "editor: after editor card"); }
        if editor_clicked {
            self.android_app.show_soft_input(true);
        }

        // ---- hover card
        if let Some(hv) = hover_view {
            let mut close = false;
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("提示").family(FontFamily::Monospace).size(11.5).strong().color(ACCENT));
                        if hv.manual { ui.label(RichText::new("点击“提示”查询").size(10.0).color(MUTED)); }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("关闭").size(10.5).color(MUTED)).frame(false)).clicked() {
                                close = true;
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("hover_scroll")
                        .max_height(if hv.pending { 26.0 } else { 118.0 })
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&hv.text).family(FontFamily::Monospace).size(12.0).color(if hv.pending { MUTED } else { TEXT }))
                                    .selectable(!hv.pending)
                                    .wrap(),
                            );
                        });
                });
            if close {
                self.hover_token = 0;
                self.hover_manual = false;
                self.hover_due = None;
            }
        }

        // ---- symbol categories + chips
        let cat_names: Vec<String> = self.symbols.categories.iter().map(|c| c.name.clone()).collect();
        if self.sym_cat >= cat_names.len() { self.sym_cat = 0; }
        egui::ScrollArea::horizontal().id_salt("sym_cats").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, name) in cat_names.iter().enumerate() {
                    let selected = i == self.sym_cat;
                    let btn = egui::Button::new(RichText::new(name).size(11.5).color(if selected { ACCENT } else { MUTED }).strong())
                        .fill(if selected { Color32::from_rgb(0xE8, 0xF0, 0xFE) } else { Color32::TRANSPARENT })
                        .stroke(if selected { Stroke::new(1.0, ACCENT) } else { Stroke::new(1.0, BORDER) })
                        .corner_radius(12.0)
                        .min_size(egui::vec2(0.0, 26.0));
                    if ui.add(btn).clicked() { self.sym_cat = i; }
                }
            });
        });
        let syms: Vec<(String, String)> = self.symbols.categories.get(self.sym_cat).map(|c| c.symbols.clone()).unwrap_or_default();
        egui::ScrollArea::horizontal().id_salt("symbols_scroll").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (sym, name) in &syms {
                    let btn = egui::Button::new(RichText::new(sym).family(FontFamily::Monospace).size(15.0).color(TEXT))
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(6.0)
                        .min_size(egui::vec2(34.0, 32.0));
                    let resp = ui.add(btn);
                    if resp.clicked() { self.insert_symbol(ui.ctx(), sym); }
                    if !name.is_empty() { resp.on_hover_text(name); }
                }
            });
        });
        ui.label(RichText::new("符号：点按插入；也可输入 \\to、\\forall、\\R 等缩写，空格/回车确认（VS Code Lean 全部输入表）").size(10.0).color(MUTED));

        if trace { ui_log(&self.data_dir, "editor: symbols done"); }
        // ---- action row
        let gap = 6.0;
        let w_all = ui.available_width();
        let usable = (w_all - gap * 3.0).max(120.0);
        let w_run = usable * 0.28;
        let w_hint = usable * 0.21;
        let w_small = (usable - w_run - w_hint) / 2.0;
        ui.horizontal(|ui| {
            let run_btn = egui::Button::new(RichText::new("运行").size(15.0).strong().color(Color32::WHITE))
                .fill(GREEN).stroke(Stroke::new(1.0, GREEN)).corner_radius(6.0);
            if ui.add_sized([w_run, 38.0], run_btn).clicked() { self.send_compile(true); }
            let hint_btn = egui::Button::new(RichText::new("提示").size(14.0).strong().color(if up.mathlib_ready { ACCENT } else { MUTED }))
                .fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(6.0);
            if ui.add_sized([w_hint, 38.0], hint_btn).clicked() && up.mathlib_ready {
                self.hover_manual = true;
                self.hover_token = 0;
                self.last_hover_sent = None;
                self.hover_due = Some(Instant::now());
                self.android_app.hide_soft_input(true);
            }
            let clear_btn = egui::Button::new(RichText::new("清空").size(14.0).color(TEXT))
                .fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(6.0);
            if ui.add_sized([w_small, 38.0], clear_btn).clicked() {
                self.code.clear();
                self.cursor_idx = 0;
                self.set_editor_cursor(ui.ctx(), 0);
                self.mark_edit();
            }
            let sample_btn = egui::Button::new(RichText::new("示例").size(14.0).color(TEXT))
                .fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(6.0);
            if ui.add_sized([w_small, 38.0], sample_btn).clicked() {
                self.code = DEFAULT_CODE.to_string();
                self.cursor_idx = self.code.chars().count();
                self.set_editor_cursor(ui.ctx(), self.cursor_idx);
                self.send_compile(true);
            }
        });

        if trace { ui_log(&self.data_dir, "editor: actions done"); }
        // ---- output / diagnostics card
        let out_h = (ui.available_height() - 8.0).max(100.0);
        let mut jump_to: Option<usize> = None;
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_min_height(out_h);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&up.header).family(FontFamily::Monospace).size(12.0).strong().color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if up.mathlib_ready {
                            ui.label(RichText::new("mathlib4 已就绪").size(10.5).color(GREEN));
                        }
                    });
                });
                if !issue_snapshot.is_empty() {
                    let mut shown = 0;
                    egui::ScrollArea::horizontal().id_salt("issue_chips").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for iss in &issue_snapshot {
                                if shown >= 8 { break; }
                                shown += 1;
                                let col = if iss.severity == 1 { RED } else { AMBER };
                                let mut first = iss.message.lines().next().unwrap_or("").to_string();
                                if first.chars().count() > 34 { first = first.chars().take(33).collect::<String>() + "…"; }
                                let label = format!("{}:{} {}", iss.start_line + 1, iss.start_col + 1, first);
                                let btn = egui::Button::new(RichText::new(label).size(10.5).color(col))
                                    .fill(Color32::WHITE)
                                    .stroke(Stroke::new(1.0, col))
                                    .corner_radius(10.0);
                                if ui.add(btn).clicked() {
                                    jump_to = Some(position_to_char(&self.code, iss.start_line, iss.start_col));
                                }
                            }
                        });
                    });
                }
                ui.separator();
                let shown: &str = if up.output.is_empty() {
                    "修改代码后自动编译（约 1.1 秒防抖）；点击“运行”可立即编译；点“提示”查看函数签名。"
                } else { &up.output };
                egui::ScrollArea::vertical()
                    .id_salt("output_scroll")
                    .max_height((out_h - 64.0).max(50.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(shown).family(FontFamily::Monospace).size(12.0).color(TEXT))
                                .selectable(true)
                                .wrap(),
                        );
                    });
            });
        if trace { ui_log(&self.data_dir, "editor: output done"); }
        if let Some(ci) = jump_to {
            let ci = ci.min(self.code.chars().count());
            self.cursor_idx = ci;
            self.set_editor_cursor(ui.ctx(), ci);
            self.hover_token = 0;
            self.hover_due = Some(Instant::now() + Duration::from_millis(350));
            ui.ctx().memory_mut(|m| m.request_focus(self.editor_id));
        }
    }

    fn library_ui(&mut self, ui: &mut egui::Ui) {
        let shared = Arc::clone(&self.library);
        let guard = shared.lock().ok();
        let lib: Option<&Library> = guard.as_deref();

        // Search row
        let mut do_search = false;
        ui.horizontal(|ui| {
            let avail = ui.available_width();
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("搜索函数名，如 Real.sin、Nat.add_comm、List.sum")
                    .desired_width((avail - 68.0).max(120.0)),
            );
            if resp.changed() { do_search = true; }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { do_search = true; }
            let btn = egui::Button::new(RichText::new("搜索").size(13.0).strong().color(Color32::WHITE))
                .fill(ACCENT)
                .corner_radius(6.0)
                .min_size(egui::vec2(58.0, 32.0));
            if ui.add(btn).clicked() { do_search = true; }
        });
        let mut quick_click: Option<&'static str> = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("试试：").size(10.5).color(MUTED));
            for q in ["Real.sin", "Nat.add_comm", "List.sum", "Finset.sum", "MeasureTheory", "Tendsto"] {
                let btn = egui::Button::new(RichText::new(q).family(FontFamily::Monospace).size(10.5).color(ACCENT))
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(10.0);
                if ui.add(btn).clicked() { quick_click = Some(q); }
            }
        });

        if let Some(l) = lib {
            if do_search { self.run_search(l); }
            if let Some(q) = quick_click { self.quick_search(l, q); }

            if l.loading {
                ui.label(RichText::new("正在载入函数库索引（首次约数秒）…").size(12.0).color(AMBER));
                return;
            }
            if let Some(err) = &l.error {
                egui::Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, BORDER)).corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.label(RichText::new("函数库索引不可用").size(13.0).strong().color(RED));
                        ui.add(egui::Label::new(RichText::new(err).size(11.0).color(MUTED)).wrap());
                        ui.add(egui::Label::new(RichText::new("完整安装包内置 Lean + Mathlib 声明索引；开发 shell 包不含该文件。").size(11.0).color(MUTED)).wrap());
                    });
                return;
            }
            if l.decls.is_empty() {
                ui.label(RichText::new("函数库为空").size(12.0).color(MUTED));
                return;
            }
            if self.search_query.trim().is_empty() {
                ui.add(egui::Label::new(RichText::new(format!(
                    "共索引 {} 条 Lean / Mathlib 声明。输入名称或命名空间片段搜索，支持 Real.sin 这类子串。",
                    l.decls.len()
                )).size(11.0).color(MUTED)).wrap());
                return;
            }
            ui.label(RichText::new(format!(
                "找到 {} 条结果，显示前 {} 条{}",
                self.search_results.len(), self.search_results.len(),
                if self.search_results.len() >= 100 { "（可输入更精确的名称）" } else { "" }
            )).size(10.5).color(MUTED));

            let mut clicked: Option<usize> = None;
            let mut detail_insert: u8 = 0;
            let selected_now = self.selected_decl;
            egui::ScrollArea::vertical()
                .id_salt("decl_results")
                .max_height((ui.available_height() * 0.36).clamp(120.0, 240.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for &idx in &self.search_results {
                        let Some(d) = l.decls.get(idx) else { continue; };
                        let is_sel = Some(idx) == selected_now;
                        let row = egui::Button::new(
                            RichText::new(&d.name).family(FontFamily::Monospace).size(12.0).color(if is_sel { ACCENT } else { TEXT })
                        )
                        .fill(if is_sel { Color32::from_rgb(0xE8, 0xF0, 0xFE) } else { Color32::WHITE })
                        .stroke(Stroke::new(1.0, if is_sel { ACCENT } else { BORDER }))
                        .corner_radius(5.0)
                        .min_size(egui::vec2(ui.available_width(), 30.0));
                        if ui.add(row).clicked() { clicked = Some(idx); }
                    }
                });
            if let Some(idx) = clicked { self.selected_decl = Some(idx); }
            let detail_idx = self.selected_decl.or_else(|| self.search_results.first().copied());
            if let Some(idx) = detail_idx {
                if let Some(d) = l.decls.get(idx) {
                    let name = d.name.clone();
                    let kind = d.kind.clone();
                    let module = d.module.clone();
                    let line = d.line;
                    let sig = d.signature.clone();
                    let doc = d.doc.clone();
                    egui::Frame::new()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(egui::Label::new(RichText::new(&name).family(FontFamily::Monospace).size(13.0).strong().color(TEXT)).wrap());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{} · {}:{}", kind, module, line)).size(10.0).color(MUTED));
                                });
                            });
                            ui.separator();
                            egui::ScrollArea::vertical().id_salt("decl_detail").max_height((ui.available_height() - 88.0).max(80.0)).auto_shrink([false, false]).show(ui, |ui| {
                                if !sig.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(&sig).family(FontFamily::Monospace).size(11.5).color(TEXT)).selectable(true).wrap());
                                    ui.add_space(4.0);
                                }
                                if !doc.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(&doc).size(11.5).color(MUTED)).selectable(true).wrap());
                                } else {
                                    ui.label(RichText::new("（无文档字符串）").size(11.0).color(MUTED));
                                }
                            });
                            ui.horizontal(|ui| {
                                let b1 = egui::Button::new(RichText::new("插入名称").size(12.0).color(Color32::WHITE)).fill(ACCENT).corner_radius(6.0);
                                if ui.add_sized([110.0, 32.0], b1).clicked() { detail_insert = 1; }
                                let b2 = egui::Button::new(RichText::new("插入 #check").size(12.0).color(TEXT)).fill(Color32::WHITE).stroke(Stroke::new(1.0, BORDER)).corner_radius(6.0);
                                if ui.add_sized([110.0, 32.0], b2).clicked() { detail_insert = 2; }
                            });
                        });
                    if detail_insert == 1 {
                        self.append_to_editor(ui.ctx(), &name);
                    } else if detail_insert == 2 {
                        self.append_to_editor(ui.ctx(), &format!("#check {name}"));
                    }
                }
            }
        }
    }
}

fn load_symbol_db(assets: &AssetManager) -> SymbolDb {
    let mut categories: Vec<SymCategory> = Vec::new();
    if let Ok(bytes) = extract::read_asset_bytes(assets, "symbols.tsv") {
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') { continue; }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 { continue; }
            let cat = cols[0].trim();
            let sym = cols[1].trim();
            let name = cols.get(2).map(|s| s.trim()).unwrap_or("");
            if cat.is_empty() || sym.is_empty() { continue; }
            if let Some(existing) = categories.iter_mut().find(|c| c.name == cat) {
                if !existing.symbols.iter().any(|(s, _)| s == sym) {
                    existing.symbols.push((sym.to_string(), name.to_string()));
                }
            } else {
                categories.push(SymCategory { name: cat.to_string(), symbols: vec![(sym.to_string(), name.to_string())] });
            }
        }
    }
    if categories.is_empty() {
        categories.push(SymCategory {
            name: "常用".into(),
            symbols: FALLBACK_SYMBOLS.iter().map(|s| (s.to_string(), String::new())).collect(),
        });
    }
    let mut abbrevs: Vec<Abbrev> = Vec::new();
    if let Ok(bytes) = extract::read_asset_bytes(assets, "abbreviations.tsv") {
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') { continue; }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 { continue; }
            let input = cols[0].trim().trim_start_matches('\\').to_string();
            let sym = cols[1].trim().trim_start_matches('\u{fe0f}').to_string();
            let name = cols.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
            if !input.is_empty() && !sym.is_empty() {
                abbrevs.push(Abbrev { input, symbol: cols[1].trim().to_string(), name });
            }
        }
    }
    if abbrevs.is_empty() {
        for (input, sym) in FALLBACK_ABBREVS {
            abbrevs.push(Abbrev { input: input.to_string(), symbol: sym.to_string(), name: String::new() });
        }
    }
    abbrevs.sort_by(|a, b| a.input.cmp(&b.input));
    abbrevs.dedup_by(|a, b| a.input == b.input);
    SymbolDb { categories, abbrevs }
}

fn install_fonts(ctx: &egui::Context, assets: &AssetManager, small_fonts: bool) -> String {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "julia".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!("../assets/JuliaMono-Regular.ttf"))),
    );
    let mut mono_prefix: Vec<String> = vec!["julia".to_owned()];
    let mut prop_prefix: Vec<String> = Vec::new();
    let mut desc = String::from("julia=embedded");
    if !small_fonts {
        if let Ok(bytes) = extract::read_asset_bytes(assets, "NotoSansMath-Regular.ttf") {
            desc.push_str(&format!(", math={}B", bytes.len()));
            fonts.font_data.insert("notomath".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            mono_prefix.push("notomath".to_owned());
            prop_prefix.push("notomath".to_owned());
        } else {
            desc.push_str(", math=missing");
        }
    }
    let cjk_bytes: Vec<u8> = if small_fonts {
        desc.push_str(", cjk=embedded-ui-cjk");
        include_bytes!("../assets/ui-cjk.ttf").to_vec()
    } else if let Ok(bytes) = extract::read_asset_bytes(assets, "NotoSansSC-Regular.ttf") {
        desc.push_str(&format!(", cjk=NotoSansSC-Regular.ttf:{}B", bytes.len()));
        bytes
    } else if let Ok(bytes) = extract::read_asset_bytes(assets, "NotoSansSC-Regular.otf") {
        desc.push_str(&format!(", cjk=NotoSansSC-Regular.otf:{}B", bytes.len()));
        bytes
    } else {
        desc.push_str(", cjk=fallback-ui-cjk(asset missing)");
        include_bytes!("../assets/ui-cjk.ttf").to_vec()
    };
    fonts.font_data.insert("cjk".to_owned(), Arc::new(egui::FontData::from_owned(cjk_bytes)));
    mono_prefix.push("cjk".to_owned());
    prop_prefix.push("cjk".to_owned());
    prop_prefix.push("julia".to_owned());
    let mono_rest = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let prop_rest = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    mono_prefix.extend(mono_rest);
    prop_prefix.extend(prop_rest);
    fonts.families.insert(FontFamily::Monospace, mono_prefix);
    fonts.families.insert(FontFamily::Proportional, prop_prefix);
    ctx.set_fonts(fonts);
    desc
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    let data_dir = app.internal_data_path().unwrap_or_else(|| std::path::PathBuf::from("/data/local/tmp"));
    let assets = Arc::new(app.asset_manager());
    log::info!("lean4-android: android_main data={} assets=ndk", data_dir.display());
    ui_log(&data_dir, "android_main: start");
    let engine = engine::get_or_spawn(assets.clone(), data_dir.clone());
    let android_app = app.clone();
    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Lean Live",
        options,
        Box::new(move |cc| Ok(Box::new(LeanApp::new(cc, engine, android_app, assets, data_dir)))),
    );
    if let Err(e) = result {
        log::error!("eframe::run_native failed: {e}");
    }
}
