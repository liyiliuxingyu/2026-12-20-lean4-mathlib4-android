#!/usr/bin/env python3
"""One-shot device smoke / black-screen diagnostic runner for Lean Live.

Requires a connected, authorized ADB device (PFZM10). Runs on Windows/Linux/macOS.

Typical use (keep existing app data, test new UI with diagnostics):
    python scripts/device_test.py --apk build/dev-build16-full.apk --wait 20

Bisect a black screen without rebuilding (flags are read at process start):
    python scripts/device_test.py --apk build/dev-build16-full.apk --flags no_popup
    python scripts/device_test.py --apk build/dev-build16-full.apk --flags no_layouter
    python scripts/device_test.py --apk build/dev-build16-full.apk --flags small_fonts
    python scripts/device_test.py --apk build/dev-build16-full.apk --flags safe_ui

Final 4.39 package (destructive: uninstalls the old app first to clear old data markers):
    python scripts/device_test.py --apk build/lean4-android-4.39-rust.apk --uninstall --wait 80 --label final439

Every run saves files/ui.log, files/lean.log, window/top activity dump and a
screenshot under artifacts/device-test/<label>/ and prints a short summary.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
APP = HERE.parent
REPO = APP.parent
ADB_ROOT = REPO.parent
PKG = 'com.leanandroid.runner'
ACTIVITY = PKG + '/android.app.NativeActivity'
FLAGS = ('safe_ui', 'no_popup', 'no_layouter', 'small_fonts')


def run(args, timeout=120, check=False):
    p = subprocess.run([str(a) for a in args], capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=timeout)
    if check and p.returncode != 0:
        raise SystemExit(f'command failed ({p.returncode}): {args}\n{p.stdout}\n{p.stderr}')
    return p


def adb(*args, timeout=120, check=False):
    return run(['adb', *args], timeout=timeout, check=check)


def shell(cmd, timeout=60):
    return adb('shell', cmd, timeout=timeout)


def devices():
    p = adb('devices', '-l', timeout=20)
    lines = [l.strip() for l in p.stdout.splitlines() if l.strip() and not l.startswith('List of devices')]
    return lines


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--apk', default=str(APP / 'build' / 'dev-build16-full.apk'))
    ap.add_argument('--label', default=None)
    ap.add_argument('--wait', type=int, default=20, help='seconds to wait after launch (use 80 for first 4.39 warmup)')
    ap.add_argument('--flags', default='', help='comma list of ' + ','.join(FLAGS) + ' (empty = clear all)')
    ap.add_argument('--uninstall', action='store_true', help='adb uninstall first (clears app data; needed for final 4.39 install)')
    ap.add_argument('--no-install', action='store_true')
    ap.add_argument('--align', action='store_true', help='install with -r (default) else -r -d')
    args = ap.parse_args()

    flags = [f.strip() for f in args.flags.split(',') if f.strip()]
    bad = [f for f in flags if f not in FLAGS]
    if bad:
        raise SystemExit(f'unknown flags: {bad}; allowed: {FLAGS}')
    apk = Path(args.apk).resolve()
    if not apk.exists():
        raise SystemExit(f'APK not found: {apk}')
    label = args.label or (apk.stem + ('-' + '-'.join(flags) if flags else ''))
    outdir = ADB_ROOT / 'artifacts' / 'device-test' / label
    outdir.mkdir(parents=True, exist_ok=True)

    devs = devices()
    print('devices:', devs)
    if not devs or any('unauthorized' in d or 'offline' in d for d in devs):
        print('ERROR: no authorized adb device. Reconnect the phone USB and allow USB debugging.')
        return 2

    log = []

    def say(msg, data=''):
        print(msg)
        if data:
            print(data)
        log.append(msg)
        if data:
            log.append(data)

    if args.uninstall:
        say('uninstall:', adb('uninstall', PKG, timeout=120).stdout.strip())
    if not args.no_install:
        r = adb('install', '-r', '-d', apk, timeout=1200)
        say('install exit', r.stdout.strip() + ' ' + r.stderr.strip())

    # clear diagnostic flags, then set the requested ones; reset logs
    # NOTE: files/ lives in the app's private data dir, so every command must go through run-as.
    clear = 'run-as ' + PKG + ' rm -f ' + ' '.join('files/' + f for f in FLAGS)
    shell(clear, timeout=30)
    if flags:
        shell('run-as ' + PKG + ' sh -c "' + '; '.join('touch files/' + f for f in flags) + '"', timeout=30)
    shell('run-as ' + PKG + ' rm -f files/ui.log files/lean.log', timeout=30)

    say('flags:', ' '.join(flags) or '(none)')
    adb('logcat', '-c', timeout=20)
    r = adb('shell', 'am', 'start', '-W', '-n', ACTIVITY, timeout=60)
    say('launch:', (r.stdout + r.stderr).strip().splitlines()[-1] if (r.stdout + r.stderr).strip() else '')
    time.sleep(args.wait)

    ui = shell('run-as ' + PKG + ' cat files/ui.log 2>&1', timeout=30)
    lean = shell('run-as ' + PKG + ' cat files/lean.log 2>&1', timeout=30)
    ps = shell('ps -A -o PID,PPID,STAT,RSS,TIME,NAME | grep -E " lean$|runner$"', timeout=30)
    top = shell('dumpsys activity activities | grep -E "topResumedActivity|mLastReportedPictureInPictureMode=true|rootPinnedTask" | head -5', timeout=30)
    (outdir / 'ui.log').write_text(ui.stdout, encoding='utf-8')
    (outdir / 'lean.log').write_text(lean.stdout, encoding='utf-8')
    (outdir / 'state.txt').write_text(ps.stdout + '\n---\n' + top.stdout, encoding='utf-8')
    shot = outdir / 'screenshot.png'
    run(['adb', 'exec-out', 'screencap', '-p'], timeout=30)
    # exec-out binary capture: use a file on device for portability
    shell('screencap -p /sdcard/lean_live_shot.png', timeout=30)
    adb('pull', '/sdcard/lean_live_shot.png', str(shot), timeout=60)

    say('--- ui.log (tail) ---', '\n'.join(ui.stdout.splitlines()[-18:]))
    say('--- lean.log (tail) ---', '\n'.join(lean.stdout.splitlines()[-8:]))
    say('--- state ---', (ps.stdout + top.stdout).strip())
    say('saved:', str(outdir))
    (outdir / 'run.log').write_text('\n'.join(log), encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
