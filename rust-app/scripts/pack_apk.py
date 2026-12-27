#!/usr/bin/env python3
"""Package a pure-Rust (NativeActivity, hasCode=false) APK with latest Android build-tools.

No Gradle, javac or D8 is used. aapt2 links the manifest, the Rust .so is added,
optional big assets are either reused from a previous APK or staged fresh, and a
rust_assets.tsv manifest is generated for the native AAssetManager extractor.
"""
import argparse, hashlib, os, shutil, subprocess, sys, time, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
APP = HERE.parent
ROOT = APP.parent
DEFAULT_ANDROID = ROOT.parent / 'toolchain' / 'android'

def run(cmd, cwd=None, check=True):
    print('+', ' '.join(str(x) for x in cmd)[:240], flush=True)
    r = subprocess.run([str(x) for x in cmd], cwd=str(cwd) if cwd else None)
    if check and r.returncode != 0:
        raise SystemExit(f'command failed ({r.returncode}): {cmd}')
    return r.returncode

def find_java(android: Path):
    cands = list((android / 'jdk').glob('*/bin/java.exe')) + list((android / 'jdk').glob('*/bin/java'))
    if not cands: raise SystemExit('JDK not found under ' + str(android / 'jdk'))
    return cands[0]

def manifest_lines_from_base(base_apk: str):
    rows = []
    with zipfile.ZipFile(base_apk) as z:
        for i in z.infolist():
            n = i.filename
            if i.is_dir() or not (n.startswith('assets/toolchain/') or n.startswith('assets/mathlib/')):
                continue
            rel = n[len('assets/'):]
            if '..' in rel: continue
            ex = 1 if (rel.startswith('toolchain/bin/') or rel.endswith('.so')) else 0
            rows.append((rel, i.file_size, ex))
    return rows

def manifest_lines_from_dir(assets_dir: Path):
    rows = []
    for top in ('toolchain', 'mathlib'):
        root = assets_dir / top
        if not root.is_dir(): continue
        for dirpath, _dirs, files in os.walk(root):
            for fn in files:
                p = Path(dirpath) / fn
                rel = str(p.relative_to(assets_dir)).replace(os.sep, '/')
                ex = 1 if (rel.startswith('toolchain/bin/') or rel.endswith('.so')) else 0
                rows.append((rel, p.stat().st_size, ex))
    return rows

def write_manifest(path: Path, rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    rows = sorted(rows)
    with open(path, 'w', encoding='utf-8', newline='\n') as f:
        for rel, size, ex in rows:
            f.write(f'{rel}\t{size}\t{ex}\n')
    print(f'wrote {len(rows)} manifest rows -> {path}', flush=True)

def add_assets_tree(unsigned: Path, cwd: Path, sevenzip: Path, zip_exe: Path, use_7z: bool):
    if use_7z:
        # 7-Zip is ~3x faster than Info-ZIP for ~60k files / ~9 GB and produces a
        # slightly smaller APK; existing entries (manifest/resources/lib) are kept.
        run([sevenzip, 'a', '-tzip', '-mx=1', '-mmt=2', '-bd', '-y', unsigned, 'assets'], cwd=cwd)
    else:
        run([zip_exe, '-q', '-1', '-r', unsigned, 'assets'], cwd=cwd)

def _force_rmtree(path: Path):
    """Remove a previous work dir even if hardlinked assets are read-only."""
    import stat
    def onerror(func, p, exc):
        try:
            os.chmod(p, stat.S_IWRITE)
            func(p)
        except Exception:
            raise
    shutil.rmtree(path, onerror=onerror)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--so', required=True)
    ap.add_argument('--out', default=str(APP / 'build' / 'lean4-android.apk'))
    ap.add_argument('--manifest', default=str(APP / 'AndroidManifest.xml'))
    ap.add_argument('--android', default=os.environ.get('ANDROID_TOOLCHAIN', str(DEFAULT_ANDROID)))
    ap.add_argument('--build-tools', default=None)
    ap.add_argument('--platform-jar', default=None)
    ap.add_argument('--base-apk', default=None, help='reuse assets/ from this APK (fast iteration)')
    ap.add_argument('--assets-dir', default=None, help='fresh assets dir containing toolchain/ and mathlib/')
    ap.add_argument('--overlay-dir', default=None, help='extra files copied under assets/')
    ap.add_argument('--no-assets', action='store_true', help='dev build: shell only, reuse already-extracted app data')
    ap.add_argument('--skip-align', action='store_true', help='skip zipalign (dev builds; Android still installs)')
    ap.add_argument('--skip-verify', action='store_true', help='skip apksigner verify')
    ap.add_argument('--sevenzip', action='store_true', help='use 7-Zip for the big assets archive step (~3x faster than Info-ZIP)')
    ap.add_argument('--keystore', default=str(APP / 'keystore' / 'debug.keystore'))
    ap.add_argument('--work', default=str(APP / 'build' / 'apk-pack'))
    ap.add_argument('--version-code', default=None)
    ap.add_argument('--version-name', default=None)
    args = ap.parse_args()

    android = Path(args.android).resolve()
    bt = Path(args.build_tools).resolve() if args.build_tools else (android / 'build-tools' / 'android-37.0')
    aapt2 = bt / 'aapt2.exe'
    zipalign = bt / 'zipalign.exe'
    apksigner_jar = bt / 'lib' / 'apksigner.jar'
    android_jar = Path(args.platform_jar).resolve() if args.platform_jar else next((android / 'platform-37.2').glob('*/android.jar'))
    java = find_java(android)
    zip_exe = Path(os.environ.get('ZIP_EXE', r'C:\apps\texlive\2026\bin\windows\zip.exe'))
    sevenzip = Path(os.environ.get('SEVENZIP_EXE', r'C:\apps\7-Zip\7z.exe'))
    so = Path(args.so).resolve()
    out = Path(args.out).resolve()
    work = Path(args.work).resolve()
    for p, label in [(aapt2, 'aapt2'), (zipalign, 'zipalign'), (apksigner_jar, 'apksigner.jar'), (android_jar, 'android.jar'), (zip_exe, 'zip')]:
        if not p.exists(): raise SystemExit(f'missing {label}: {p}')
    if args.sevenzip and not sevenzip.exists(): raise SystemExit(f'missing 7z: {sevenzip}')
    if not so.exists(): raise SystemExit('missing native library: ' + str(so))
    if not Path(args.keystore).exists(): raise SystemExit('missing keystore: ' + args.keystore)

    t0 = time.time()
    if work.exists(): _force_rmtree(work)
    (work / 'link').mkdir(parents=True)
    (work / 'lib' / 'arm64-v8a').mkdir(parents=True)
    shutil.copy2(so, work / 'lib' / 'arm64-v8a' / 'liblean4_android.so')

    res_args = []
    res_dir = APP / 'res'
    if res_dir.is_dir():
        res_zip = work / 'res.zip'
        run([aapt2, 'compile', '--dir', res_dir, '-o', res_zip])
        res_args = ['-R', res_zip, '--auto-add-overlay']
    link_cmd = [aapt2, 'link', '-o', work / 'base.apk', '-I', android_jar,
                '--manifest', Path(args.manifest).resolve(), '--min-sdk-version', '30', '--target-sdk-version', '28', *res_args]
    if args.version_code: link_cmd += ['--version-code', args.version_code]
    if args.version_name: link_cmd += ['--version-name', args.version_name]
    run(link_cmd)
    with zipfile.ZipFile(work / 'base.apk') as z:
        z.extract('AndroidManifest.xml', work / 'link')
        z.extract('resources.arsc', work / 'link')

    unsigned = work / 'unsigned.apk'
    overlay = work / 'overlay'
    (overlay / 'assets').mkdir(parents=True)
    if args.overlay_dir:
        src = Path(args.overlay_dir).resolve()
        for p in src.rglob('*'):
            if p.is_file():
                d = overlay / 'assets' / p.relative_to(src)
                d.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(p, d)

    if args.no_assets:
        shutil.copy2(work / 'base.apk', unsigned)
    elif args.base_apk:
        if args.assets_dir: raise SystemExit('use either --base-apk or --assets-dir, not both')
        print('reusing base APK assets:', args.base_apk, flush=True)
        rows = manifest_lines_from_base(args.base_apk)
        write_manifest(overlay / 'assets' / 'rust_assets.tsv', rows)
        shutil.copy2(args.base_apk, unsigned)
        run([zip_exe, '-q', '-d', unsigned, 'META-INF/*', 'classes.dex', 'AndroidManifest.xml',
             'resources.arsc', 'lib/*', 'assets/rust_assets.tsv'], check=False)
        shutil.copy2(work / 'link' / 'AndroidManifest.xml', overlay / 'AndroidManifest.xml')
        shutil.copy2(work / 'link' / 'resources.arsc', overlay / 'resources.arsc')
        run([zip_exe, '-q', '-1', unsigned, 'AndroidManifest.xml'], cwd=overlay)
        run([zip_exe, '-q', '-0', unsigned, 'resources.arsc'], cwd=overlay)
    else:
        shutil.copy2(work / 'base.apk', unsigned)
        run([zip_exe, '-q', '-1', unsigned, 'AndroidManifest.xml'], cwd=work / 'link')
        run([zip_exe, '-q', '-0', unsigned, 'resources.arsc'], cwd=work / 'link')

    run([zip_exe, '-q', '-0', unsigned, 'lib/arm64-v8a/liblean4_android.so'], cwd=work)

    if args.no_assets:
        pass
    elif args.assets_dir:
        src = Path(args.assets_dir).resolve()
        rows = manifest_lines_from_dir(src)
        stage = work / 'stage'
        (stage / 'assets').mkdir(parents=True)
        n = 0
        for dirpath, _dirnames, filenames in os.walk(src):
            rel = Path(dirpath).relative_to(src)
            dst_dir = stage / 'assets' / rel
            dst_dir.mkdir(parents=True, exist_ok=True)
            for fn in filenames:
                s = Path(dirpath) / fn; d = dst_dir / fn
                try: os.link(s, d)
                except OSError: shutil.copy2(s, d)
                n += 1
        write_manifest(stage / 'assets' / 'rust_assets.tsv', rows)
        # Overlay files win over the big asset tree.
        for p in overlay.rglob('*'):
            if p.is_file():
                d = stage / 'assets' / p.relative_to(overlay / 'assets')
                d.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(p, d)
        print(f'staged {n} assets (+ overlay) from {src}', flush=True)
        add_assets_tree(unsigned, stage, sevenzip, zip_exe, args.sevenzip)
    else:
        add_assets_tree(unsigned, overlay, sevenzip, zip_exe, args.sevenzip)

    aligned = work / 'aligned.apk'
    if args.skip_align:
        shutil.copy2(unsigned, aligned)
    else:
        print('aligning...', flush=True)
        run([zipalign, '-f', '-p', '4', unsigned, aligned])
    out.parent.mkdir(parents=True, exist_ok=True)
    if out.exists(): out.unlink()
    print('signing...', flush=True)
    run([java, '-jar', apksigner_jar, 'sign', '--ks', args.keystore, '--ks-key-alias', 'androiddebugkey',
         '--ks-pass', 'pass:android', '--key-pass', 'pass:android',
         '--v1-signing-enabled', 'false', '--v2-signing-enabled', 'true', '--v3-signing-enabled', 'true', '--v4-signing-enabled', 'false',
         '--out', out, aligned])
    if not args.skip_verify:
        run([java, '-jar', apksigner_jar, 'verify', out])
    h = hashlib.sha256()
    with open(out, 'rb') as f:
        for b in iter(lambda: f.read(8 << 20), b''): h.update(b)
    print(f'BUILT {out}  {out.stat().st_size/1e9:.3f} GB  sha256={h.hexdigest()}  elapsed={time.time()-t0:.1f}s')

if __name__ == '__main__':
    main()
