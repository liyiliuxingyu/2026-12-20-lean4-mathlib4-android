# Local build helper for Lean Live (pure Rust + NativeActivity, no Gradle).
# Usage:  powershell -ExecutionPolicy Bypass -File scripts\build_local.ps1 -Task check|build|dev-apk|full-apk
param(
    [ValidateSet('check','build','dev-apk','full-apk')]
    [string]$Task = 'build',
    [string]$RustRoot = 'C:\apps\rust',
    [string]$AndroidToolchain = '',
    [string]$AssetsDir = '',
    [string]$OutDir = ''
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$app = (Resolve-Path (Join-Path $here '..')).Path
$repo = (Resolve-Path (Join-Path $app '..')).Path
$base = (Resolve-Path (Join-Path $repo '..')).Path
if (-not $AndroidToolchain) { $AndroidToolchain = Join-Path $base 'toolchain\android' }
if (-not $AssetsDir) { $AssetsDir = Join-Path $base 'assets-nightly' }
if (-not $OutDir) { $OutDir = Join-Path $app 'build' }
$env:RUSTUP_HOME = Join-Path $RustRoot 'rustup'
$env:CARGO_HOME = Join-Path $RustRoot 'cargo'
$env:PATH = (Join-Path $RustRoot 'cargo\bin') + ';' + $env:PATH
$tmp = Join-Path $base 'artifacts\tmp'
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
$env:TMP = $tmp; $env:TEMP = $tmp; $env:TMPDIR = $tmp   # clang link needs a writable temp dir on Windows
$env:ANDROID_NDK_HOME = Join-Path $AndroidToolchain 'ndk\android-ndk-r30'
$so = Join-Path $app 'target\aarch64-linux-android\release\liblean4_android.so'
$packer = Join-Path $here 'pack_apk.py'
$assets = Join-Path $app 'assets'
Set-Location $app
switch ($Task) {
    'check' { & cargo ndk -t arm64-v8a -P 30 check --release; break }
    'build' { & cargo ndk -t arm64-v8a -P 30 build --release; break }
    'dev-apk' {
        # Shell APK with only the small runtime assets; reuses already-extracted toolchain/mathlib data.
        & python $packer --so $so --assets-dir $assets --skip-align --skip-verify --out (Join-Path $OutDir 'dev-live.apk')
        break
    }
    'full-apk' {
        # Standalone APK with the 4.39 toolchain + mathlib4 oleans from AssetsDir and the small runtime assets overlay.
        & python $packer --so $so --assets-dir $AssetsDir --overlay-dir $assets --skip-verify --out (Join-Path $OutDir 'lean4-android-4.39-rust.apk')
        break
    }
}
