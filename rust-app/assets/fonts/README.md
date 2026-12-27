# Bundled fonts — provenance, licenses, usage

All fonts in this directory tree are open-licensed under the SIL Open Font
License 1.1 (including JuliaMono, which was already in the repo and is unchanged).
No Microsoft / proprietary font is bundled any more.

## Files

| file | font | version | format | bytes | SHA-256 | license |
|---|---|---|---:|---:|---|---|
| `../NotoSansSC-Regular.otf` | Noto Sans SC Regular | 2.004 | OpenType CFF (OTF) | 8,331,336 | `faa6c9df652116dde789d351359f3d7e5d2285a2b2a1f04a2d7244df706d5ea9` | SIL OFL 1.1 — `OFL-NotoSansSC.txt` |
| `../NotoSansMath-Regular.ttf` | Noto Sans Math Regular | 3.000 | TrueType (glyf) | 1,015,396 | `3f495fe933c06786e4d5f6d86b8ee70b6753a68ee3b9d87528726de0f6e2c47d` | SIL OFL 1.1 — `OFL-NotoSansMath.txt` |
| `../ui-cjk.ttf` | Noto Sans SC subset (built here) | 2.004 base | OpenType CFF (OTF bytes, .ttf name kept for compatibility) | 1,855,756 | `9689157c97111b675464821cb78fb446e6ec85ed1b93d7f16100a3b144e57121` | SIL OFL 1.1 — `OFL-NotoSansSC.txt` |
| `../JuliaMono-Regular.ttf` | JuliaMono Regular | v0.64.0 | TrueType (glyf) | 3,262,140 | `e93e9eb1084100092412594339f026857b2b8874586718e5d5934319d9db4cd9` | SIL OFL 1.1 (upstream: https://github.com/cormullion/juliamono) |

`ui-cjk.ttf` is not an upstream release: it is generated from
`NotoSansSC-Regular.otf` by `artifacts/fonts/build_subset.py` and covers GB2312
(6763 hanzi), every char in `rust-app/src/*.rs`, all UI/symbol/punctuation
chars, ASCII/Latin-1, Greek and the common symbol/math Unicode blocks
(7,921 glyphs, 7,954 cmap entries; GSUB/GPOS dropped because egui/ab_glyph does
no complex shaping). It replaces the previous 95 KB `ui-cjk.ttf`, which was a
subset of **Microsoft YaHei** (proprietary, only 169 cmap entries, missing 82
chars of the current UI and 6647/6763 GB2312 hanzi). The old file is kept only
as evidence in `artifacts/fonts/baseline/ui-cjk.old.ttf` and is no longer shipped.

## Sources (fetched 2026-12-27)

### Noto Sans SC
- URL: https://github.com/notofonts/noto-cjk/raw/main/Sans/SubsetOTF/SC/NotoSansSC-Regular.otf
  (8,331,336 bytes; downloaded through the jsDelivr mirror
  https://cdn.jsdelivr.net/gh/notofonts/noto-cjk@main/Sans/SubsetOTF/SC/NotoSansSC-Regular.otf
  because the 8.3 MB direct raw.githubusercontent.com transfer timed out here;
  byte content is the same repository path, verified by size and SHA-256)
- Upstream repo: https://github.com/notofonts/noto-cjk
- Last commit touching this path on `main`: `165c01b46ea533872e002e0785ff17e44f6d97d8` (2021-04-30)
- License text: https://github.com/notofonts/noto-cjk/raw/main/Sans/LICENSE
  (`OFL-NotoSansSC.txt`, 4,301 bytes, SHA-256 `6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2`,
  commit `a99a4354c68964f6bfac488d01010b1fb6d9178a`)
- Copyright: © 2014-2021 Adobe (http://www.adobe.com/), with Reserved Font Name
  'Source'. Noto is a trademark of Google LLC.

### Noto Sans Math
- URL: https://raw.githubusercontent.com/google/fonts/main/ofl/notosansmath/NotoSansMath-Regular.ttf
  (1,015,396 bytes; Google Fonts tree; upstream build of https://github.com/notofonts/math)
- Upstream repo: https://github.com/google/fonts (path `ofl/notosansmath/`)
- Last commit touching this path on `main`: `dbd1ab6e65dc59bcda3ca8de9fd372f58f98e0af` (2024-06-27)
- License text: https://raw.githubusercontent.com/google/fonts/main/ofl/notosansmath/OFL.txt
  (`OFL-NotoSansMath.txt`, 4,380 bytes, SHA-256 `403a95275b469061b7d4371c328e0ada3bc7d63328abe2e88aad5cd243b2fe21`,
  commit `5550c02f35bc4563ba213a221be017fdada4039e`)
- Copyright: © 2018-2020 The Noto Project Authors.

## How the app loads them

`rust-app/src/lib.rs` `install_fonts()` reads the fonts at runtime through
`extract::read_asset_bytes(assets, ...)` (AAssetManager, from the APK `assets/`
root), so **all of them must be staged into the APK assets root** by
`scripts/pack_apk.py` (`--overlay-dir` or `--assets-dir`):

- `NotoSansMath-Regular.ttf`
- `NotoSansSC-Regular.otf`
- `ui-cjk.ttf` (embedded fallback via `include_bytes!` if the OTF asset is absent)
- `symbols.tsv`, `abbreviations.tsv`, `decls.tsv`

Current order (prefix then egui defaults):

- Monospace: JuliaMono → NotoSansMath → NotoSansSC (or ui-cjk fallback) → Hack → Ubuntu-Light → egui-icons
- Proportional: NotoSansMath → NotoSansSC (or ui-cjk fallback) → Ubuntu-Light → egui-icons

See `artifacts/fonts/REPORT.md` for the coverage audit, missing-glyph list and
rationale.

## License obligations

The SIL OFL 1.1 permits bundling and redistribution (including subsetting and
embedding in an APK), provided the copyright notice and license text are
included and the reserved font names are not used for modified versions. Keep
`OFL-NotoSansSC.txt` and `OFL-NotoSansMath.txt` with the app/APK notices; the
modified subset `ui-cjk.ttf` must not be presented as "Noto Sans SC" itself.
