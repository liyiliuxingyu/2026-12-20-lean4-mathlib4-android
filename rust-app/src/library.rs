//! Offline index of Lean and mathlib4 declarations for the in-app function browser.
//! The index is generated at build time by scripts/build_decl_index.py and shipped in
//! the APK as `assets/decls.tsv`. It is parsed on a background thread so the editor
//! stays responsive while the index loads.

use crate::extract;
use ndk::asset::AssetManager;
use std::sync::{Arc, Mutex};

pub const INDEX_ASSET: &str = "decls.tsv";

#[derive(Clone, Debug, Default)]
pub struct Decl {
    pub name: String,
    pub kind: String,
    pub module: String,
    pub line: u32,
    pub signature: String,
    pub doc: String,
    pub name_lower: String,
}

#[derive(Default)]
pub struct Library {
    pub loading: bool,
    pub error: Option<String>,
    pub decls: Vec<Decl>,
}

pub type SharedLibrary = Arc<Mutex<Library>>;

pub fn spawn_loader(assets: Arc<AssetManager>) -> SharedLibrary {
    let shared = Arc::new(Mutex::new(Library { loading: true, ..Default::default() }));
    let out = Arc::clone(&shared);
    let _ = std::thread::Builder::new().name("decl-index".into()).spawn(move || {
        let started = std::time::Instant::now();
        let result = extract::read_asset_bytes(&assets, INDEX_ASSET).map(|b| parse_index(&b));
        match result {
            Ok(decls) => {
                let total = decls.len();
                if let Ok(mut g) = out.lock() {
                    g.decls = decls;
                    g.loading = false;
                    g.error = None;
                }
                log::info!("decl index loaded: {total} declarations in {:.1}s", started.elapsed().as_secs_f32());
            }
            Err(e) => {
                log::warn!("decl index unavailable: {e}");
                if let Ok(mut g) = out.lock() {
                    g.loading = false;
                    g.error = Some(e);
                }
            }
        }
    });
    shared
}

pub fn parse_index(bytes: &[u8]) -> Vec<Decl> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') { continue; }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 5 { continue; }
        let name = unescape(cols[0]);
        if name.is_empty() { continue; }
        let kind = unescape(cols[1]);
        let module = unescape(cols[2]);
        let line_no: u32 = cols[3].trim().parse().unwrap_or(0);
        let signature = unescape(cols[4]);
        let doc = if cols.len() > 5 { unescape(cols[5]) } else { String::new() };
        let name_lower = name.to_ascii_lowercase();
        out.push(Decl { name, kind, module, line: line_no, signature, doc, name_lower });
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => { out.push('\\'); out.push(other); }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Relevance-ranked name search. All whitespace-separated terms must match the
/// fully qualified name (case-insensitive).
pub fn search(lib: &Library, query: &str, limit: usize) -> Vec<usize> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() { return Vec::new(); }
    let terms: Vec<&str> = q.split_whitespace().collect();
    let mut hits: Vec<(u8, usize, usize)> = Vec::new();
    for (i, d) in lib.decls.iter().enumerate() {
        let name = &d.name_lower;
        if !terms.iter().all(|t| name.contains(t)) { continue; }
        let score = if *name == q {
            0
        } else if name.starts_with(&q) {
            1
        } else {
            match name.rfind('.') {
                Some(pos) if name[pos + 1..].starts_with(&q) => 2,
                _ => 3,
            }
        };
        hits.push((score, d.name.len(), i));
    }
    hits.sort_unstable();
    hits.truncate(limit);
    hits.into_iter().map(|(_, _, i)| i).collect()
}
