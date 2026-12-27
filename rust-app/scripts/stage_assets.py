#!/usr/bin/env python3
"""Stage the Lean 4.39 Android toolchain and local mathlib4 oleans into an assets dir.

The final APK build (scripts/pack_apk.py --assets-dir <assets-nightly>) expects:

    assets-nightly/
      toolchain/            extracted 4.39 Android toolchain (bin/lean, lib/lean/*.so + *.olean)
      mathlib/olean/        C:/apps/mathlib4/.lake/build/lib/lean (only .olean* / .ir / .sig)
      mathlib/deps/<pkg>/   each mathlib dependency's .lake/build/lib/lean (7 packages)

Usage:
    python scripts/stage_assets.py --verify-only        # validate an existing staging dir
    python scripts/stage_assets.py                      # hardlink/update assets-nightly in place
    python scripts/stage_assets.py --clean --copy       # rebuild from scratch as real copies

Fallback (old-UI) variant: build7-era engines only put `toolchain/lib/lean` and
`mathlib/olean` on LEAN_PATH (no `mathlib/deps/*` entries). Pass `--merge-deps`
to merge every dependency package's oleans into `mathlib/olean` and omit
`mathlib/deps`; the resulting tree works for both the old and the current engine,
and is used for the 4.39 fallback APK (`lean4-android-4.39-basic.apk`).

Sources:
    --toolchain-dir  default: <adb>/artifacts/nightly-toolchain (extract of the Actions artifact)
    --mathlib-root   default: C:/apps/mathlib4
    --out            default: <adb>/assets-nightly
"""
from __future__ import annotations

import argparse
import os
import shutil
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ADB = HERE.parents[2]
OLEAN_SUFFIXES = ('.olean', '.olean.private', '.olean.server', '.ir', '.sig')
EXPECT_LEAN = '4.39.0-nightly-2026-12-17'
EXPECT_COMMIT = '9afc056e21744a3cefba1dc459201b4f3e881c72'
EXPECT_COUNTS = {'toolchain': 14446, 'olean': 44100, 'deps': 2135}
MERGED_OLEAN_COUNT = EXPECT_COUNTS['olean'] + EXPECT_COUNTS['deps']
SKIP_PACKAGES = {'Cli'}  # Lake-only tool; has no .lake/build/lib/lean


def iter_olean(root: Path):
    for dirpath, _dirnames, filenames in os.walk(root):
        for fn in filenames:
            if fn.endswith(OLEAN_SUFFIXES):
                yield Path(dirpath) / fn


def copy_file(src: Path, dst: Path, copy: bool) -> str:
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists():
        try:
            if os.path.samefile(src, dst):
                return 'same'
        except OSError:
            pass
        dst.chmod(0o666)
        dst.unlink()
    if not copy:
        try:
            os.link(src, dst)
            return 'link'
        except OSError:
            pass
    shutil.copy2(src, dst)
    return 'copy'


def count_files(root: Path) -> tuple[int, int]:
    n = 0
    size = 0
    if not root.exists():
        return 0, 0
    for dirpath, _dirnames, filenames in os.walk(root):
        for fn in filenames:
            try:
                size += (Path(dirpath) / fn).stat().st_size
                n += 1
            except OSError:
                pass
    return n, size


def check_header(path: Path, label: str) -> bool:
    try:
        head = path.read_bytes()[:192]
    except OSError as e:
        print(f'ERROR: cannot read {label} ({path}): {e}')
        return False
    ok = EXPECT_LEAN.encode() in head and EXPECT_COMMIT.encode() in head
    print(f'{label}: {"OK" if ok else "MISMATCH"} ({EXPECT_LEAN} / {EXPECT_COMMIT[:12]})')
    return ok


def verify(out: Path, allow_extra: bool = False, merge_deps: bool = False) -> bool:
    ok = True
    t0 = time.time()
    if merge_deps:
        expected = [
            ('toolchain', 'toolchain', EXPECT_COUNTS['toolchain']),
            ('mathlib/olean (merged deps)', 'mathlib/olean', MERGED_OLEAN_COUNT),
        ]
    else:
        expected = [
        ('toolchain', 'toolchain', EXPECT_COUNTS['toolchain']),
        ('mathlib/olean', 'mathlib/olean', EXPECT_COUNTS['olean']),
        ('mathlib/deps', 'mathlib/deps', EXPECT_COUNTS['deps']),
        ]
    for label, sub, expect in expected:
        n, b = count_files(out / sub)
        good = (n == expect) or (allow_extra and n >= expect)
        print(f'{label}: {n} files, {b/1e9:.2f} GB' + ('' if good else f'  (expected {expect})'))
        ok = ok and good
    if merge_deps and (out / 'mathlib/deps').exists():
        print('ERROR: mathlib/deps should be absent in merged mode')
        ok = False
    ok = check_header(out / 'toolchain/lib/lean/Init.olean', 'Init.olean') and ok
    ok = check_header(out / 'mathlib/olean/Mathlib.olean', 'Mathlib.olean') and ok
    for p, label in [
        (out / 'toolchain/bin/lean', 'toolchain/bin/lean'),
        (out / 'toolchain/lib/lean/libc++_shared.so', 'libc++_shared.so'),
        (out / 'mathlib/olean/Mathlib.olean', 'Mathlib.olean'),
    ]:
        if not p.exists():
            print(f'ERROR: missing {label}')
            ok = False
    if ok:
        print(f'assets OK ({time.time()-t0:.1f}s)')
    return ok


def stage_toolchain(src: Path, out: Path, copy: bool) -> dict:
    stats = {'files': 0, 'link': 0, 'copy': 0, 'same': 0}
    if not (src / 'bin/lean').exists():
        raise SystemExit(f'toolchain dir missing bin/lean: {src}')
    for dirpath, _dirnames, filenames in os.walk(src):
        for fn in filenames:
            s = Path(dirpath) / fn
            rel = s.relative_to(src)
            r = copy_file(s, out / 'toolchain' / rel, copy)
            stats['files'] += 1
            stats[r] += 1
    return stats


def stage_tree(src: Path, dst: Path, copy: bool, stats: dict) -> None:
    for s in iter_olean(src):
        rel = s.relative_to(src)
        r = copy_file(s, dst / rel, copy)
        stats['files'] += 1
        stats[r] += 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--toolchain-dir', default=str(ADB / 'artifacts' / 'nightly-toolchain'))
    ap.add_argument('--mathlib-root', default='C:/apps/mathlib4')
    ap.add_argument('--out', default=str(ADB / 'assets-nightly'))
    ap.add_argument('--copy', action='store_true', help='copy files instead of hardlinks')
    ap.add_argument('--clean', action='store_true', help='delete --out before staging')
    ap.add_argument('--verify-only', action='store_true')
    ap.add_argument('--allow-extra', action='store_true', help='do not fail when counts exceed expected')
    ap.add_argument('--merge-deps', action='store_true',
                    help='merge dependency oleans into mathlib/olean and omit mathlib/deps (old-UI fallback)')
    args = ap.parse_args()

    out = Path(args.out).resolve()
    if args.verify_only:
        return 0 if verify(out, args.allow_extra, args.merge_deps) else 1

    tc = Path(args.toolchain_dir).resolve()
    ml = Path(args.mathlib_root).resolve()
    olean_root = ml / '.lake' / 'build' / 'lib' / 'lean'
    if not (olean_root / 'Mathlib.olean').exists():
        raise SystemExit(f'mathlib oleans not found: {olean_root / "Mathlib.olean"}')
    if args.clean and out.exists():
        shutil.rmtree(out, onerror=lambda f, p, e: (os.chmod(p, 0o666), f(p)))
    t0 = time.time()
    if not args.merge_deps:
        (out / 'mathlib' / 'deps').mkdir(parents=True, exist_ok=True)

    print(f'toolchain: {tc} -> {out / "toolchain"}')
    ts = stage_toolchain(tc, out, args.copy)
    print(f'  files={ts["files"]} linked={ts["link"]} copied={ts["copy"]} already={ts["same"]}')

    total = {'files': 0, 'link': 0, 'copy': 0, 'same': 0}
    print(f'mathlib oleans: {olean_root} -> {out / "mathlib" / "olean"}')
    before = total['files']
    stage_tree(olean_root, out / 'mathlib' / 'olean', args.copy, total)
    print(f'  oleans={total["files"] - before}')

    for pkg in sorted((ml / '.lake' / 'packages').iterdir()):
        if not pkg.is_dir() or pkg.name in SKIP_PACKAGES:
            continue
        lib = pkg / '.lake' / 'build' / 'lib' / 'lean'
        if not lib.is_dir() or not any(iter_olean(lib)):
            continue
        before = total['files']
        dst = out / 'mathlib' / 'olean' if args.merge_deps else out / 'mathlib' / 'deps' / pkg.name
        stage_tree(lib, dst, args.copy, total)
        print(f'  dep {pkg.name}: {total["files"] - before} files' + (' (merged)' if args.merge_deps else ''))

    (out / 'mathlib' / 'COMMIT.txt').write_text(
        f'source: {ml}\nlean: {EXPECT_LEAN} commit {EXPECT_COMMIT}\n', encoding='utf-8')
    print(f'staged {ts["files"] + total["files"]} files in {time.time()-t0:.1f}s')
    return 0 if verify(out, args.allow_extra, args.merge_deps) else 1


if __name__ == '__main__':
    sys.exit(main())
