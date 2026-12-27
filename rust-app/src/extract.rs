//! Asset extraction from the installed APK into the app's private data dir.
//! Uses the NDK AAssetManager plus a packed TSV manifest (no JNI, no ZIP parser).
//! Resume is by matching existing file sizes; four threads copy files in parallel.

use ndk::asset::AssetManager;
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

/// Bump this when the packed toolchain/mathlib changes so old data is refreshed.
pub const EXTRACT_VERSION: &str = "rc1-v6";
const TOOLCHAIN_MARKER: &str = ".lean-toolchain-ready";
const MATHLIB_MARKER: &str = ".lean-mathlib-ready";
const MANIFEST: &str = "rust_assets.tsv";

pub fn assets_ready(data: &Path) -> (bool, bool) {
    let tc = data.join("toolchain");
    let ml = data.join("mathlib");
    let tc_ok = data.join(format!("{TOOLCHAIN_MARKER}-{EXTRACT_VERSION}")).exists()
        && tc.join("bin/lean").exists()
        && tc.join("lib/lean/Init.olean").exists();
    let ml_ok = data.join(format!("{MATHLIB_MARKER}-{EXTRACT_VERSION}")).exists()
        && ml.join("olean/Mathlib.olean").exists();
    (tc_ok, ml_ok)
}

pub fn ensure_assets(
    assets: &Arc<AssetManager>,
    data: &Path,
    mut on_progress: impl FnMut(&str, usize, usize),
) -> Result<(), String> {
    fs::create_dir_all(data).map_err(|e| format!("mkdir data: {e}"))?;
    let (tc_ok, ml_ok) = assets_ready(data);
    if tc_ok && ml_ok { return Ok(()); }
    let entries = read_manifest(assets)?;
    if !tc_ok {
        let group: Vec<Entry> = entries.iter().filter(|e| e.rel.starts_with("toolchain/")).cloned().collect();
        extract_group(assets, &group, data, "toolchain", &mut on_progress)?;
        write_marker(data, &format!("{TOOLCHAIN_MARKER}-{EXTRACT_VERSION}"))?;
    }
    if !ml_ok {
        let group: Vec<Entry> = entries.iter().filter(|e| e.rel.starts_with("mathlib/")).cloned().collect();
        extract_group(assets, &group, data, "mathlib", &mut on_progress)?;
        write_marker(data, &format!("{MATHLIB_MARKER}-{EXTRACT_VERSION}"))?;
        let _ = File::create(data.join("mathlib/.complete"));
    }
    Ok(())
}

fn write_marker(data: &Path, name: &str) -> Result<(), String> {
    let mut f = File::create(data.join(name)).map_err(|e| format!("marker {name}: {e}"))?;
    writeln!(f, "{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0)).map_err(|e| format!("marker write {name}: {e}"))?;
    Ok(())
}

#[derive(Clone)]
struct Entry {
    rel: String,
    size: u64,
    exec: bool,
}

/// Read a small/medium asset (font, TSV index) fully into memory.
pub fn read_asset_bytes(assets: &AssetManager, name: &str) -> Result<Vec<u8>, String> {
    let c = CString::new(name).map_err(|e| format!("asset name {name}: {e}"))?;
    let mut f = assets.open(&c).ok_or_else(|| format!("安装包中未找到 {name}"))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(|e| format!("read {name}: {e}"))?;
    Ok(buf)
}

fn read_manifest(assets: &AssetManager) -> Result<Vec<Entry>, String> {
    let name = CString::new(MANIFEST).map_err(|e| format!("manifest name: {e}"))?;
    let mut f = assets.open(&name).ok_or_else(|| format!("安装包缺少资源清单 {MANIFEST}"))?;
    let mut text = String::new();
    f.read_to_string(&mut text).map_err(|e| format!("read {MANIFEST}: {e}"))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() { continue; }
        let mut it = line.split('\t');
        let rel = it.next().unwrap_or("").to_string();
        let size: u64 = it.next().unwrap_or("0").parse().unwrap_or(0);
        let exec = it.next().unwrap_or("0") == "1";
        if rel.is_empty() || rel.contains("..") || rel.starts_with('/') { continue; }
        if !(rel.starts_with("toolchain/") || rel.starts_with("mathlib/")) { continue; }
        out.push(Entry { rel, size, exec });
    }
    Ok(out)
}

fn extract_group(
    assets: &Arc<AssetManager>,
    entries: &[Entry],
    data: &Path,
    stage: &str,
    on_progress: &mut dyn FnMut(&str, usize, usize),
) -> Result<(), String> {
    let t0 = Instant::now();
    let total = entries.len();
    if total == 0 { return Err(format!("empty asset group {stage}")); }
    on_progress(stage, 0, total);
    let entries = Arc::new(entries.to_vec());
    let done = Arc::new(AtomicUsize::new(0));
    let workers = 4usize.min(total);
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    for worker in 0..workers {
        let assets = Arc::clone(assets);
        let entries = Arc::clone(&entries);
        let done = Arc::clone(&done);
        let tx = tx.clone();
        let data_root = data.to_path_buf();
        thread::Builder::new()
            .name(format!("extract-{stage}-{worker}"))
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let mut buf = vec![0u8; 512 * 1024];
                    for idx in (worker..entries.len()).step_by(workers) {
                        let e = &entries[idx];
                        let dst: PathBuf = data_root.join(&e.rel);
                        let already = fs::metadata(&dst).map(|m| m.len() == e.size).unwrap_or(false);
                        if already {
                            done.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        if let Some(parent) = dst.parent() {
                            fs::create_dir_all(parent).map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
                        }
                        let c = CString::new(e.rel.as_str()).map_err(|err| format!("asset name {}: {err}", e.rel))?;
                        let mut src = assets.open(&c).ok_or_else(|| format!("安装包缺少资源 {}", e.rel))?;
                        let fname = dst.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        let tmp = dst.with_file_name(format!("{fname}.part"));
                        let mut out = File::create(&tmp).map_err(|err| format!("create {}: {err}", tmp.display()))?;
                        loop {
                            let n = src.read(&mut buf).map_err(|err| format!("read {}: {err}", e.rel))?;
                            if n == 0 { break; }
                            out.write_all(&buf[..n]).map_err(|err| format!("write {}: {err}", tmp.display()))?;
                        }
                        out.flush().map_err(|err| format!("flush {}: {err}", tmp.display()))?;
                        drop(out);
                        drop(src);
                        fs::rename(&tmp, &dst).map_err(|err| format!("rename {}: {err}", dst.display()))?;
                        let mode = if e.exec { 0o755 } else { 0o644 };
                        let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(mode));
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(())
                })();
                let _ = tx.send(result);
            })
            .map_err(|e| format!("spawn extractor: {e}"))?;
    }
    drop(tx);
    let mut finished = 0usize;
    let mut first_err: Option<String> = None;
    let mut last_emit = Instant::now();
    while finished < workers {
        match rx.recv_timeout(Duration::from_millis(350)) {
            Ok(Ok(())) => finished += 1,
            Ok(Err(e)) => {
                finished += 1;
                first_err.get_or_insert(e);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if last_emit.elapsed() >= Duration::from_millis(350) {
                    on_progress(stage, done.load(Ordering::Relaxed), total);
                    last_emit = Instant::now();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    on_progress(stage, done.load(Ordering::Relaxed), total);
    if let Some(e) = first_err { return Err(e); }
    if done.load(Ordering::Relaxed) != total {
        return Err(format!("incomplete extraction: {}/{}", done.load(Ordering::Relaxed), total));
    }
    log::info!("extract {stage}: {total} files in {:.1}s", t0.elapsed().as_secs_f32());
    Ok(())
}
