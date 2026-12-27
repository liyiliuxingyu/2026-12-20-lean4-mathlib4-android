#!/usr/bin/env python3
"""Build an offline Lean 4 + Mathlib declaration index for the in-app function browser.

Output: assets/decls.tsv (UTF-8, LF), one declaration per line, sorted by full name.

Schema (tab-separated, 6 columns):
    full_name  kind  module  line  signature  doc

* kind is one of: theorem, lemma, def, abbrev, structure, class, inductive,
  ctor, axiom, opaque, instance, other (currently: alias).
* module is the Lean module name, derived from the source path relative to the
  library root (e.g. Mathlib.Data.Real.Basic, Init.Data.Nat.Basic).
* line is the 1-based source line of the declaration keyword (or of the
  constructor / alias keyword).
* signature is the one-line declaration header/type, stopping before ':=',
  'where' or an equation-compiler '|' (or before the next command when the
  declaration has no body).
* doc is the attached /-- ... -/ docstring collapsed to one line.
* Backslash, tab, CR and LF inside fields are escaped as \\\\, \\t, \\r, \\n.
* The first line is a comment line beginning with '#' documenting this schema.

The parser is source based: it never imports Mathlib (the host has 4 GB RAM).
It blanks comments and strings while preserving offsets, finds command starts
with a line-anchored regex, tracks namespace/section/mutual/end scopes, and
parses declaration headers character-by-character with bracket-depth tracking.

Usage:
    python scripts/build_decl_index.py                    # default roots, write assets/decls.tsv
    python scripts/build_decl_index.py --no-deps          # skip .lake packages
    python scripts/build_decl_index.py --root core --limit-files 50 --out /tmp/test.tsv
    python scripts/build_decl_index.py --stats artifacts/decl-index/stats.json --log build.log

Roots default to the host layout used to build the APK:
    C:/apps/lean/src/lean        Lean 4 core (Init, Std, Lean + Init/Std/Lean.lean)
    C:/apps/mathlib4             Mathlib (Mathlib/ + Mathlib.lean) and .lake/packages/*
Override with --lean-src / --mathlib-root (mathlib root is the directory that
contains Mathlib/ and .lake/).
"""
from __future__ import annotations

import argparse
import bisect
import json
import re
import sys
import time
from pathlib import Path

# ---------------------------------------------------------------------------
# Schema / constants
# ---------------------------------------------------------------------------

TSV_HEADER = (
    "# Lean 4 + Mathlib declaration index. Columns (TSV): full_name, kind, module, line, "
    "signature, doc. kind in {theorem,lemma,def,abbrev,structure,class,inductive,ctor,"
    "axiom,opaque,instance,other}. Fields escape backslash, tab, CR, LF as \\\\, \\t, \\r, \\n. "
    "Sorted by full_name."
)

DECL_KWS = {
    "theorem", "lemma", "def", "abbrev", "structure", "class", "inductive",
    "instance", "axiom", "opaque",
}
PREFIX_CMDS = {
    "open", "variable", "set_option", "attribute", "include", "omit",
    "universe", "universes",
}
SKIP_CMDS = {
    "example", "deriving", "import", "export", "module", "prelude",
    "initialize", "builtin_initialize", "macro", "macro_rules", "elab",
    "elab_rules", "syntax", "notation", "infix", "infixl", "infixr",
    "prefix", "postfix", "assert_not_exists", "deprecated_module",
    # other commands that can start at column 0 and have bodies / generated decls
    "recommended_spelling", "register_option", "register_builtin_option",
    "register_simp_attr", "register_linter_set", "register_label_attr",
    "register_tag_attr", "declare_syntax_cat", "binder_predicate",
    "add_decl_doc", "run_cmd", "run_elab", "run_meta", "compile_inductive",
    "suppress_compilation", "add_aesop_rules", "register_aesop_rules",
    "erase", "setup",
}
MOD_WORDS = (
    "public", "private", "protected", "noncomputable", "unsafe", "partial",
    "nonrec", "meta", "scoped", "local",
)
STARTER_WORDS = (
    DECL_KWS | PREFIX_CMDS | SKIP_CMDS | set(MOD_WORDS)
    | {"section", "namespace", "end", "mutual", "alias"}
)
_ID_REST = r"[\w'!?\u2080-\u209c\u2070-\u207f\u00b2\u00b3\u00b9]"
_IDENT_PAT = r"«[^»\n]*»|[^\W\d]" + _ID_REST + r"*"
IDENT_RE = re.compile(_IDENT_PAT)
MOD_RE = re.compile(r"(?:public|private|protected|noncomputable|unsafe|partial|nonrec|meta|scoped|local)\b")
KW_RE = re.compile(r"#[A-Za-z_][A-Za-z0-9_]*|[A-Za-z_][A-Za-z0-9_]*")
_starter_alt = "|".join(sorted(STARTER_WORDS, key=len, reverse=True))
CAND_RE = re.compile(
    r"(?m)^(?P<ind>[ \t]*)(?=(?:@\[|(?:" + _starter_alt + r")\b|\#[A-Za-z_][A-Za-z0-9_]*))"
)

# Comments and literals. Alternatives: doc/block open, line comment, string,
# raw string, char literal. The char-literal alternative uses a lookbehind so
# primes inside identifiers (x', x'y') are not mistaken for char literals.
SPECIAL_RE = re.compile(
    r"""
      (?P<g_str>"(?:\\.|[^"\\])*")
    | (?P<g_raw>r(?P<rh>\#*)"(?P<rawbody>.*?)"(?P=rh))
    | (?P<g_char>(?<![\w'!?])'(?:\\.|[^'\\\n])')
    | (?P<g_line>--[^\n]*)
    | (?P<g_block>/-)
    """,
    re.X | re.S,
)
DOC_DELIM_RE = re.compile(r"/-|-/")
WS_CHARS = " \t\r\n\f\v"
OPENERS = "([{⟨⦃⟦⌜"
CLOSERS = ")]}⟩⦄⟧⌝"
MOD_SNIFF_RE = re.compile(r"(?:public|private|protected|noncomputable|unsafe|partial|nonrec|meta|scoped|local)\b")

# Roots: (source_kind, priority, root_dir, dirs, files)
# priority is used only to resolve duplicate full names (real decl > alias,
# then Mathlib > Lean core > dependency packages).
DEP_PACKAGES = [
    ("batteries", ["Batteries"], ["Batteries.lean"]),
    ("Qq", ["Qq"], ["Qq.lean"]),
    ("aesop", ["Aesop"], ["Aesop.lean"]),
    ("plausible", ["Plausible"], ["Plausible.lean"]),
    ("proofwidgets", ["ProofWidgets"], ["ProofWidgets.lean"]),
    ("importGraph", ["ImportGraph", "ImportGraphLake"], ["ImportGraph.lean", "ImportGraphLake.lean"]),
    ("Cli", ["Cli"], ["Cli.lean"]),
    ("LeanSearchClient", ["LeanSearchClient"], ["LeanSearchClient.lean"]),
]


class Cmd:
    __slots__ = (
        "kind", "kw", "kw_pos", "kw_end", "start_pos", "sig_start_pos",
        "mods", "line", "ns", "private", "index",
    )

    def __init__(self, kind, kw, kw_pos, kw_end, start_pos, sig_start_pos, mods, line, ns, private):
        self.kind = kind
        self.kw = kw
        self.kw_pos = kw_pos
        self.kw_end = kw_end
        self.start_pos = start_pos
        self.sig_start_pos = sig_start_pos
        self.mods = mods
        self.line = line
        self.ns = ns
        self.private = private
        self.index = -1


def strip_guillemets(s: str) -> str:
    if len(s) >= 2 and s[0] == "«" and s[-1] == "»":
        return s[1:-1]
    return s


def skip_ws(code: str, i: int, limit: int | None = None) -> int:
    n = len(code) if limit is None else limit
    while i < n and code[i] in WS_CHARS:
        i += 1
    return i


def skip_ws_same_line(code: str, i: int, limit: int) -> int:
    while i < limit and code[i] in " \t":
        i += 1
    return i


def find_attr_end(code: str, i: int) -> int:
    """i points at '@['; return index just after the matching ']' or -1."""
    n = len(code)
    if i + 1 >= n or code[i] != "@" or code[i + 1] != "[":
        return -1
    depth = 0
    j = i + 1
    while j < n:
        c = code[j]
        if c == "[":
            depth += 1
        elif c == "]":
            depth -= 1
            if depth == 0:
                return j + 1
        j += 1
    return -1


def skip_balanced(code: str, i: int, limit: int | None = None) -> int:
    """i points at an opening bracket; return index after its match, or -1."""
    n = len(code) if limit is None else limit
    if i >= n:
        return -1
    o = code[i]
    pairs = {"(": ")", "[": "]", "{": "}", "⟨": "⟩", "⦃": "⦄", "⟦": "⟧", "⌜": "⌝", "‹": "›"}
    if o not in pairs:
        return -1
    close = pairs[o]
    depth = 0
    j = i
    while j < n:
        c = code[j]
        if c == o:
            depth += 1
        elif c == close:
            depth -= 1
            if depth == 0:
                return j + 1
        j += 1
    return -1


def is_ident_char(c: str) -> bool:
    return c.isalnum() or c in "_'!?»"


def is_kw_at(code: str, i: int, kw: str) -> bool:
    if not code.startswith(kw, i):
        return False
    if i > 0 and is_ident_char(code[i - 1]):
        return False
    j = i + len(kw)
    if j < len(code) and is_ident_char(code[j]):
        return False
    return True


def is_line_start(code: str, i: int) -> bool:
    ls = code.rfind("\n", 0, i) + 1
    return code[ls:i].strip(" \t") == ""


def collapse_ws(s: str) -> str:
    return re.sub(r"\s+", " ", s).strip()


def bracket_delta(seg: str) -> int:
    """Net bracket depth change of a cleaned-code segment (strings/comments already blanked)."""
    if not seg:
        return 0
    return (
        seg.count("(") + seg.count("[") + seg.count("{") + seg.count("⟨") + seg.count("⦃")
        + seg.count("⟦") + seg.count("⌜") + seg.count("‹")
        - seg.count(")") - seg.count("]") - seg.count("}") - seg.count("⟩") - seg.count("⦄")
        - seg.count("⟧") - seg.count("⌝") - seg.count("›")
    )


def escape_field(s: str) -> str:
    # Backslash first, then the field separators.
    return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")


# ---------------------------------------------------------------------------
# File cleaning: blank comments/strings, collect docstrings
# ---------------------------------------------------------------------------

def blank_no_newlines(s: str) -> str:
    if not s:
        return s
    return re.sub(r"[^\n]", " ", s)


def clean_source(text: str):
    """Return (code, docs).

    code has the same length/line structure as text, with comment bodies and
    string/char literal bodies replaced by spaces (quotes kept for strings).
    docs is a list of (end_pos, start_line, end_line, raw_content).
    """
    n = len(text)
    newlines = [m.start() for m in re.finditer("\n", text)]

    def line_of(pos: int) -> int:
        return bisect.bisect_left(newlines, pos) + 1

    docs = []
    parts = []
    last = 0
    pos = 0
    search = SPECIAL_RE.search
    while True:
        m = search(text, pos)
        if m is None:
            break
        s0, e0 = m.start(), m.end()
        if m.group("g_block") is not None:
            # Nested block comment; find the matching close.
            depth = 1
            j = s0 + 2
            while depth > 0:
                dm = DOC_DELIM_RE.search(text, j)
                if dm is None:
                    j = n
                    break
                if dm.group(0) == "/-":
                    depth += 1
                else:
                    depth -= 1
                j = dm.end()
            close = j
            if text.startswith("/--", s0) and not text.startswith("/--!", s0):
                raw = text[s0 + 3:max(s0 + 3, close - 2)]
                docs.append((close, line_of(s0), line_of(max(s0, close - 1)), raw))
            parts.append(text[last:s0])
            parts.append(blank_no_newlines(text[s0:close]))
            last = close
            pos = close
            continue
        if m.group("g_line") is not None:
            parts.append(text[last:s0])
            parts.append(" " * (e0 - s0))
            last = e0
            pos = e0
            continue
        # string / raw string / char literal: keep edge chars (quotes), blank interior
        s = text[s0:e0]
        parts.append(text[last:s0])
        if m.group("g_str") is not None or m.group("g_char") is not None:
            if len(s) >= 2:
                parts.append(s[0] + blank_no_newlines(s[1:-1]) + s[-1])
            else:
                parts.append(blank_no_newlines(s))
        else:
            parts.append(blank_no_newlines(s))
        last = e0
        pos = e0
    parts.append(text[last:])
    code = "".join(parts)
    if len(code) != n:  # defensive; should never happen
        code = code[:n].ljust(n)
    return code, docs, newlines


# ---------------------------------------------------------------------------
# Command classification
# ---------------------------------------------------------------------------

def classify(code: str, start: int):
    """Parse attributes/modifiers at 'start' and classify the command.

    Returns a Cmd or None. start_pos is the candidate start (first attribute or
    modifier or keyword); sig_start_pos skips attributes and prefix commands.
    """
    i = start
    mods = []
    mod_start = -1
    while True:
        i = skip_ws(code, i)
        if i >= len(code):
            return None
        if code.startswith("@[", i):
            j = find_attr_end(code, i)
            if j < 0:
                return None
            i = j
            continue
        m = MOD_RE.match(code, i)
        if m:
            if mod_start < 0:
                mod_start = i
            mods.append(m.group(0))
            i = m.end()
            continue
        break
    m = KW_RE.match(code, i)
    if not m:
        return None
    kw = m.group(0)
    kw_pos = i
    kw_end = m.end()
    if kw in DECL_KWS:
        kind = "decl"
    elif kw in ("section", "namespace", "end", "mutual"):
        kind = kw
    elif kw in PREFIX_CMDS:
        kind = "prefix"
    elif kw == "alias":
        kind = "alias"
    elif kw in SKIP_CMDS or kw.startswith("#"):
        kind = "skip"
    else:
        return None
    sig_start = mod_start if mod_start >= 0 else kw_pos
    cmd = Cmd(kind, kw, kw_pos, kw_end, start, sig_start, mods, 0, "", "private" in mods)
    return cmd


def read_dotted_same_line(code: str, i: int, line_end: int):
    """Read a dotted identifier on one line; return (name or '', end index)."""
    i = skip_ws_same_line(code, i, line_end)
    parts = []
    while i < line_end:
        m = IDENT_RE.match(code, i)
        if not m:
            break
        parts.append(strip_guillemets(m.group(0)))
        i = m.end()
        if i < line_end and code[i] == ".":
            i += 1
            continue
        break
    return ".".join(parts), i


# ---------------------------------------------------------------------------
# Declaration parsing
# ---------------------------------------------------------------------------

def parse_decl_name(code: str, i: int):
    """Parse a possibly dotted declaration name (with optional _root_. prefix
    and optional .{...} universe suffix). Returns (root, parts, end) or None."""
    n = len(code)
    i = skip_ws(code, i)
    root = False
    # _root_. prefix (also tolerate whitespace around the dot)
    if code.startswith("_root_", i) and (i + 6 >= n or not is_ident_char(code[i + 6])):
        j = skip_ws(code, i + 6)
        if j < n and code[j] == ".":
            root = True
            i = skip_ws(code, j + 1)
    m = IDENT_RE.match(code, i)
    if not m:
        return None
    parts = [strip_guillemets(m.group(0))]
    i = m.end()
    while i < n and code[i] == ".":
        j = i + 1
        if j < n and code[j] == "{":
            k = skip_balanced(code, j)
            if k < 0:
                return None
            i = k
            break
        m2 = IDENT_RE.match(code, j)
        if not m2:
            break
        parts.append(strip_guillemets(m2.group(0)))
        i = m2.end()
    return root, parts, i


def scan_header(code: str, start: int, is_inductive: bool, is_container: bool, limit: int):
    """Find the end of a declaration header.

    Returns (cut_pos, cut_kind) where cut_kind is one of:
      'assign' (:=), 'where', 'bar' (|), 'deriving', 'limit' (next command/EOF).
    """
    depth = 0
    i = start
    while i < limit:
        c = code[i]
        if c in OPENERS:
            depth += 1
            i += 1
            continue
        if c in CLOSERS:
            if depth > 0:
                depth -= 1
            i += 1
            continue
        if depth == 0:
            if c == ":" and i + 1 < limit and code[i + 1] == "=":
                return i, "assign"
            if c == "|":
                if is_inductive:
                    return i, "bar"
                if is_line_start(code, i):
                    return i, "bar"
            if c == "w" and is_kw_at(code, i, "where"):
                return i, "where"
            if is_container and c == "d" and is_kw_at(code, i, "deriving"):
                return i, "deriving"
        i += 1
    return limit, "limit"


def glue_ok(s: str) -> bool:
    """True iff s (between a doc comment and a declaration keyword) consists
    only of declaration attributes/modifiers and prefix commands ending in 'in'."""
    i = 0
    n = len(s)
    while True:
        while i < n and s[i] in " \t\r\n":
            i += 1
        if i >= n:
            return True
        if s.startswith("@[", i):
            j = find_attr_end(s, i)
            if j < 0:
                return False
            i = j
            continue
        m = KW_RE.match(s, i)
        if not m:
            return False
        w = m.group(0)
        if w in MOD_WORDS:
            i = m.end()
            continue
        if w in PREFIX_CMDS:
            # Only single-line prefix commands are recognised here.
            line_end = s.find("\n", i)
            if line_end < 0:
                line_end = n
            last_in = None
            for mm in re.finditer(r"\bin\b", s[i:line_end]):
                last_in = mm
            if last_in is None:
                return False
            i = i + last_in.end()
            continue
        return False


def find_doc(docs, doc_ends, pos: int, code: str, ws_only: bool = False):
    """Find the doc comment attached to a declaration at keyword pos."""
    idx = bisect.bisect_right(doc_ends, pos) - 1
    if idx < 0:
        return ""
    end_pos = docs[idx][0]
    between = code[end_pos:pos]
    if ws_only:
        if between.strip():
            return ""
    else:
        if not glue_ok(between):
            return ""
    return collapse_ws(docs[idx][3])


class Builder:
    def __init__(self, args):
        self.args = args
        self.rows = {}          # name -> (priority, row tuple)
        self.dups = []          # sample of duplicate names
        self.dup_count = 0
        self.stats = {
            "files": 0, "files_core": 0, "files_mathlib": 0, "files_deps": 0,
            "bytes_source": 0, "lines_source": 0,
            "skipped_private": 0, "skipped_anon_instance": 0, "skipped_anon_alias": 0,
            "unparsed_names": 0, "depth_skipped": 0, "depth_skipped_samples": [],
            "negative_depth_events": 0, "bracket_imbalance_files": 0,
            "bracket_imbalance_samples": [],
            "dups_same_module": 0, "dups_diff_module": 0,
            "read_errors": [], "warnings": [], "stack_mismatch": 0,
            "alias_rows": 0, "ctor_rows": 0, "doc_truncated": 0, "sig_truncated": 0,
            "sig_over_cap": 0, "doc_over_cap": 0, "sig_with_weird_prefix": 0,
            "no_doc": 0, "empty_sig": 0, "ctor_named_structures": 0,
            "max_sig_len_raw": 0, "max_doc_len_raw": 0, "sig_len_sum": 0, "doc_len_sum": 0,
            "skipped_depth_by_kw": {},
            "class_inductive": 0,
        }
        self.rows_by_kind = {}
        self.rows_by_source = {}
        self.ns_counts = {}
        self.t0 = time.time()

    # -- doc/line helpers ---------------------------------------------------
    def note_line(self, c: int, kw: str = ""):
        pass

    def add_row(self, name, kind, module, line, sig, doc, source, rank):
        if not name:
            return
        sig = collapse_ws(sig) if sig else sig
        if not sig:
            self.stats["empty_sig"] += 1
        if not doc:
            self.stats["no_doc"] += 1
        raw_sig_len = len(sig)
        raw_doc_len = len(doc)
        if raw_sig_len > self.stats["max_sig_len_raw"]:
            self.stats["max_sig_len_raw"] = raw_sig_len
        if raw_doc_len > self.stats["max_doc_len_raw"]:
            self.stats["max_doc_len_raw"] = raw_doc_len
        if raw_sig_len > self.args.max_sig:
            self.stats["sig_over_cap"] += 1
            sig = sig[: self.args.max_sig - 1].rstrip() + "\u2026"
            self.stats["sig_truncated"] += 1
        if raw_doc_len > self.args.max_doc:
            self.stats["doc_over_cap"] += 1
            doc = doc[: self.args.max_doc - 1].rstrip() + "\u2026"
            self.stats["doc_truncated"] += 1
        self.stats["sig_len_sum"] += len(sig)
        self.stats["doc_len_sum"] += len(doc)
        row = (name, kind, module, line, sig, doc)
        is_real = kind != "other"
        new_prio = (1 if is_real else 0, rank)
        old = self.rows.get(name)
        if old is not None:
            self.dup_count += 1
            if old[1][2] == module:
                self.stats["dups_same_module"] += 1
            else:
                self.stats["dups_diff_module"] += 1
            if len(self.dups) < 60:
                self.dups.append((name, f"{old[1][1]}@{old[1][2]}:{old[1][3]}", f"{kind}@{module}:{line}", "kept-old" if new_prio <= old[0] else "replaced"))
            if new_prio <= old[0]:
                return
        self.rows[name] = (new_prio, row)

    # -- per-file parse -----------------------------------------------------
    def parse_file(self, path: Path, source: str, module: str, rank: int):
        st = self.stats
        try:
            raw = path.read_bytes()
        except Exception as e:  # pragma: no cover
            st["read_errors"].append(f"{path}: {e}")
            return
        if raw.startswith(b"\xef\xbb\xbf"):
            raw = raw[3:]
        text = raw.decode("utf-8", "replace")
        text = text.replace("\r\n", "\n").replace("\r", "\n")
        code, docs, newlines = clean_source(text)
        if not code:
            return
        doc_ends = [d[0] for d in docs]

        def line_of(pos: int) -> int:
            return bisect.bisect_left(newlines, pos) + 1

        # ---- pass 1: find and classify commands, simulate scopes ----------
        commands = []
        frames = []  # (kind, name) with kind in {'ns','sec','mutual'}

        def cur_ns() -> str:
            return ".".join(name for k, name in frames if k == "ns")

        def in_mutual() -> bool:
            return any(k == "mutual" for k, _ in frames)

        def push_ns(full: str):
            if full:
                for part in full.split("."):
                    if part:
                        frames.append(("ns", part))

        def pop_end(name: str, line: int = 0):
            if not frames:
                st["stack_mismatch"] += 1
                if len(st["warnings"]) < 30:
                    st["warnings"].append(f"{module}:{line}: 'end {name}' with empty stack")
                return
            if not name:
                frames.pop()
                return
            # Match the end name against a dotted suffix of the open frames, e.g.
            # `namespace Finset; section Filter; end Finset.Filter` closes both.
            for start in range(len(frames) - 1, -1, -1):
                if frames[start][0] == "mutual":
                    break
                suffix = ".".join(str(frames[i][1]) for i in range(start, len(frames)) if frames[i][1])
                if suffix == name:
                    del frames[start:]
                    return
            comps = [c for c in name.split(".") if c]
            # Fall back: pop through the nearest matching frame.
            for idx in range(len(frames) - 1, -1, -1):
                if frames[idx][1] == name or frames[idx][1] == comps[0]:
                    del frames[idx:]
                    st["stack_mismatch"] += 1
                    if len(st["warnings"]) < 30:
                        st["warnings"].append(f"{module}:{line}: loose 'end {name}'")
                    return
            st["stack_mismatch"] += 1
            frames.pop()

        def accept(cmd: Cmd, start: int, indent: int, after_prefix: bool):
            """Handle one classified command; may append extra commands and
            update scopes. Returns a queued same-line rest position or None."""
            pos = start
            while True:
                cmd.line = line_of(cmd.kw_pos)
                cmd.ns = cur_ns()
                cmd.index = len(commands)
                if cmd.kind == "namespace":
                    line_end = code.find("\n", cmd.kw_end)
                    if line_end < 0:
                        line_end = len(code)
                    name, _ = read_dotted_same_line(code, cmd.kw_end, line_end)
                    push_ns(name)
                    commands.append(cmd)
                    return None
                if cmd.kind == "section":
                    line_end = code.find("\n", cmd.kw_end)
                    if line_end < 0:
                        line_end = len(code)
                    name, _ = read_dotted_same_line(code, cmd.kw_end, line_end)
                    frames.append(("sec", name or None))
                    commands.append(cmd)
                    return None
                if cmd.kind == "end":
                    line_end = code.find("\n", cmd.kw_end)
                    if line_end < 0:
                        line_end = len(code)
                    name, _ = read_dotted_same_line(code, cmd.kw_end, line_end)
                    pop_end(name)
                    commands.append(cmd)
                    return None
                if cmd.kind == "mutual":
                    frames.append(("mutual", None))
                    commands.append(cmd)
                    return None
                if cmd.kind == "prefix":
                    # Is this a one-line scoping prefix ending in 'in'?
                    line_end = code.find("\n", cmd.kw_end)
                    if line_end < 0:
                        line_end = len(code)
                    line = code[cmd.kw_end:line_end]
                    in_pos = None
                    for mm in re.finditer(r"\bin\b", line):
                        in_pos = mm
                    if in_pos is not None:
                        after = cmd.kw_end + in_pos.end()
                        tail = code[after:line_end]
                        if not tail.strip():
                            commands.append(cmd)
                            return None
                        p2 = skip_ws_same_line(code, after, line_end)
                        cmd2 = classify(code, p2) if p2 < line_end else None
                        if cmd2 is not None and cmd2.kw_pos < line_end and (cmd2.kind != "prefix" or True):
                            # Same-line scoped command: both the prefix and the command.
                            commands.append(cmd)
                            commands[-1].index = cmd.index
                            # process cmd2 inline via loop
                            cmd = cmd2
                            start = p2
                            continue
                    commands.append(cmd)
                    return None
                commands.append(cmd)
                return None

        depth = 0
        scan_pos = 0
        for m in CAND_RE.finditer(code):
            start = m.end()
            # Track global bracket depth. Real top-level commands only occur at
            # depth 0; code inside syntax quotations / macro templates is at
            # depth > 0 and must not be indexed (it may sit at column 0 and look
            # exactly like a declaration, e.g. SInt/UInt macro templates).
            depth += bracket_delta(code[scan_pos:start])
            scan_pos = start
            if depth < 0:
                st["negative_depth_events"] += 1
                depth = 0
            if depth != 0:
                c = classify(code, start)
                if c is not None:
                    st["depth_skipped"] += 1
                    k = c.kw
                    st["skipped_depth_by_kw"][k] = st["skipped_depth_by_kw"].get(k, 0) + 1
                    if len(st["depth_skipped_samples"]) < 30:
                        st["depth_skipped_samples"].append(f"{module}:{line_of(c.kw_pos)}: {c.kw} {code[c.kw_pos:c.kw_pos+70].splitlines()[0]}")
                continue
            cmd = classify(code, start)
            if cmd is None:
                continue
            # A declaration whose attribute/modifier was on an earlier line was
            # already accepted when scanning that attribute line; the candidate at
            # the keyword line is the same command. Skip it.
            if commands and cmd.kw_pos == commands[-1].kw_pos:
                continue
            # Process command; same-line prefix chains are handled inside accept().
            queue = [(cmd, start)]
            while queue:
                c2, s2 = queue.pop(0)
                # handle chains of prefixes by looping inside accept()
                cur_cmd = c2
                cur_start = s2
                while True:
                    # inline prefix->command chain: _accept_one() returns a follow-up
                    # command for same-line 'prefix ... in <command>' chains.
                    res = self._accept_one(
                        code, cur_cmd, cur_start, frames, commands, st,
                        line_of, cur_ns, push_ns, pop_end,
                    )
                    if res is None:
                        break
                    cur_cmd, cur_start = res
                continue

        depth += bracket_delta(code[scan_pos:])
        if depth != 0:
            st["bracket_imbalance_files"] += 1
            if len(st["bracket_imbalance_samples"]) < 20:
                st["bracket_imbalance_samples"].append(f"{module}: end depth {depth}")

        # ---- pass 2: extract declarations ---------------------------------
        for idx, cmd in enumerate(commands):
            if cmd.kind not in ("decl", "alias"):
                continue
            if cmd.private:
                st["skipped_private"] += 1
                continue
            next_cmd_pos = commands[idx + 1].start_pos if idx + 1 < len(commands) else len(code)
            if cmd.kind == "alias":
                self.extract_alias(cmd, code, docs, doc_ends, next_cmd_pos, line_of, module, rank)
            else:
                self.extract_decl(cmd, code, docs, doc_ends, next_cmd_pos, line_of, module, rank)

        st["files"] += 1
        st["lines_source"] += text.count("\n") + 1
        st["bytes_source"] += len(raw)

    def _accept_one(self, code, cmd, start, frames, commands, st, line_of, cur_ns, push_ns, pop_end):
        """Process one classified command (handles section/namespace/end/mutual,
        and same-line 'prefix ... in <command>' chains). Returns a follow-up
        command to process on the same line, or None."""
        cmd.line = line_of(cmd.kw_pos)
        cmd.ns = cur_ns()
        if cmd.kind == "namespace":
            line_end = code.find("\n", cmd.kw_end)
            if line_end < 0:
                line_end = len(code)
            name, _ = read_dotted_same_line(code, cmd.kw_end, line_end)
            push_ns(name)
            commands.append(cmd)
            return None
        if cmd.kind == "section":
            line_end = code.find("\n", cmd.kw_end)
            if line_end < 0:
                line_end = len(code)
            name, _ = read_dotted_same_line(code, cmd.kw_end, line_end)
            frames.append(("sec", name or None))
            commands.append(cmd)
            return None
        if cmd.kind == "end":
            line_end = code.find("\n", cmd.kw_end)
            if line_end < 0:
                line_end = len(code)
            name, _ = read_dotted_same_line(code, cmd.kw_end, line_end)
            pop_end(name, cmd.line)
            commands.append(cmd)
            return None
        if cmd.kind == "mutual":
            frames.append(("mutual", None))
            commands.append(cmd)
            return None
        if cmd.kind == "prefix":
            line_end = code.find("\n", cmd.kw_end)
            if line_end < 0:
                line_end = len(code)
            line = code[cmd.kw_end:line_end]
            in_end = None
            for mm in re.finditer(r"\bin\b", line):
                in_end = cmd.kw_end + mm.end()
            if in_end is not None:
                tail = code[in_end:line_end]
                if not tail.strip():
                    commands.append(cmd)
                    return None
                p2 = skip_ws_same_line(code, in_end, line_end)
                cmd2 = classify(code, p2) if p2 < line_end else None
                if cmd2 is not None and cmd2.kw_pos < line_end:
                    commands.append(cmd)
                    return cmd2, p2
                commands.append(cmd)
                return None
            commands.append(cmd)
            return None
        commands.append(cmd)
        return None

    # -- extraction helpers -------------------------------------------------
    def full_name(self, ns: str, root: bool, parts) -> str:
        comps = []
        if not root and ns:
            comps.extend(ns.split("."))
        comps.extend(parts)
        return ".".join(c for c in comps if c)

    def extract_decl(self, cmd: Cmd, code, docs, doc_ends, next_cmd_pos, line_of, module, rank):
        st = self.stats
        kw = cmd.kw
        i = skip_ws(code, cmd.kw_end)
        is_inductive = kw == "inductive"
        is_container = kw in ("structure", "class", "inductive")
        kind = kw
        if kw == "class":
            if is_kw_at(code, i, "inductive"):
                is_inductive = True
                st["class_inductive"] += 1
                i = skip_ws(code, i + len("inductive"))
            elif is_kw_at(code, i, "abbrev"):
                # 'class abbrev Foo ...' (abbrev typeclass); keep kind 'class'.
                i = skip_ws(code, i + len("abbrev"))
        if kw == "instance":
            # Skip optional (priority := ...) before the optional name.
            while True:
                j = skip_ws_same_line(code, i, next_cmd_pos if next_cmd_pos > i else len(code))
                if j < len(code) and code[j] == "(":
                    e = skip_balanced(code, j)
                    if e > 0 and re.match(r"\(\s*priority\s*:=", code[j:e]):
                        i = skip_ws(code, e)
                        continue
                break
            j = skip_ws_same_line(code, i, next_cmd_pos)
            if j >= len(code) or not IDENT_RE.match(code, j):
                st["skipped_anon_instance"] += 1
                return
            i = j
        name_info = parse_decl_name(code, i)
        if name_info is None:
            st["unparsed_names"] += 1
            if len(st["warnings"]) < 60:
                snippet = code[cmd.kw_pos:min(len(code), cmd.kw_pos + 90)].splitlines()[0]
                st["warnings"].append(f"{module}:{cmd.line}: unparsed {kw} name: {snippet}")
            return
        root, parts, name_end = name_info
        full = self.full_name(cmd.ns, root, parts)
        if not full:
            st["unparsed_names"] += 1
            return
        cut_pos, cut_kind = scan_header(code, name_end, is_inductive, is_container, next_cmd_pos)
        sig = collapse_ws(code[cmd.sig_start_pos:cut_pos])
        doc = find_doc(docs, doc_ends, cmd.kw_pos, code)
        self.add_row(full, kind, module, cmd.line, sig, doc, module.split(".")[0], rank)

        if is_inductive:
            if cut_kind == "bar":
                body_start = cut_pos
            elif cut_kind == "where":
                body_start = cut_pos + len("where")
            else:
                body_start = None
            if body_start is not None:
                self.extract_ctors(full, code, body_start, next_cmd_pos, docs, doc_ends, line_of, module, rank)
        elif kw in ("structure", "class") and cut_kind == "where":
            # New module-system syntax: 'structure Real where ofCauchy ::' names
            # the constructor explicitly.
            p = skip_ws(code, cut_pos + len("where"))
            m = IDENT_RE.match(code, p)
            if m:
                q = skip_ws(code, m.end())
                if code.startswith("::", q):
                    ctor = strip_guillemets(m.group(0))
                    cfull = full + "." + ctor
                    csig = collapse_ws(code[cmd.sig_start_pos:q + 2])
                    self.add_row(cfull, "ctor", module, line_of(p), csig, "", module.split(".")[0], rank)
                    st["ctor_rows"] += 1
                    st["ctor_named_structures"] += 1

    def extract_ctors(self, type_name, code, body_start, next_cmd_pos, docs, doc_ends, line_of, module, rank):
        st = self.stats
        end = next_cmd_pos
        bars = []  # (pos, ident_pos, ident_end, ctor_name)
        depth = 0
        i = body_start
        while i < end:
            c = code[i]
            if c in OPENERS:
                depth += 1
                i += 1
                continue
            if c in CLOSERS:
                if depth > 0:
                    depth -= 1
                i += 1
                continue
            if depth == 0:
                if c == "d" and is_kw_at(code, i, "deriving"):
                    end = i
                    break
                # `inductive ... where ... with <aux decls>`: the `with` clause is
                # not a constructor list (its equations use `|`, and `<|` would
                # otherwise be mistaken for a constructor bar).
                if c == "w" and is_kw_at(code, i, "with") and is_line_start(code, i):
                    end = i
                    break
                if (
                    c == "|"
                    and (i == 0 or code[i - 1] in " \t\n")
                    and (i + 1 >= len(code) or code[i + 1] not in "|>")
                ):
                    j = skip_ws(code, i + 1, end)
                    # Constructors may carry a 'protected' modifier: | protected inl ...
                    while True:
                        mm = MOD_RE.match(code, j)
                        if mm is None:
                            break
                        j = skip_ws(code, mm.end(), end)
                    m = IDENT_RE.match(code, j)
                    if m:
                        bars.append((i, j, m.end(), strip_guillemets(m.group(0))))
                    i += 1
                    continue
            i += 1
        for bi, (bar_pos, npos, nend, cname) in enumerate(bars):
            sig_end = bars[bi + 1][0] if bi + 1 < len(bars) else end
            sig = collapse_ws(code[bar_pos:sig_end])
            doc = find_doc(docs, doc_ends, bar_pos, code, ws_only=True)
            self.add_row(type_name + "." + cname, "ctor", module, line_of(bar_pos), sig, doc, module.split(".")[0], rank)
            st["ctor_rows"] += 1

    def extract_alias(self, cmd: Cmd, code, docs, doc_ends, next_cmd_pos, line_of, module, rank):
        st = self.stats
        after = skip_ws(code, cmd.kw_end)
        limit = next_cmd_pos
        depth = 0
        arrow = None
        i = after
        while i < limit:
            c = code[i]
            if c in OPENERS:
                depth += 1
                i += 1
                continue
            if c in CLOSERS:
                if depth > 0:
                    depth -= 1
                i += 1
                continue
            if depth == 0:
                if c == ":" and i + 1 < limit and code[i + 1] == "=":
                    arrow = i
                    break
                if c == "\u2190":
                    arrow = i
                    break
            i += 1
        if arrow is None:
            st["warnings"].append(f"{module}:{cmd.line}: alias without := or arrow")
            return
        names_text = code[after:arrow]
        sig = collapse_ws(code[cmd.sig_start_pos:limit])
        doc = find_doc(docs, doc_ends, cmd.kw_pos, code)
        names = []
        nt = names_text.strip()
        if nt.startswith("⟨") or nt.startswith("("):
            e = skip_balanced(nt, 0)
            if e < 0:
                e = len(nt)
            inner = nt[1:e - 1]
            # split on top-level commas
            d = 0
            start = 0
            for k, ch in enumerate(inner):
                if ch in OPENERS:
                    d += 1
                elif ch in CLOSERS:
                    d -= 1
                elif ch == "," and d == 0:
                    names.append(inner[start:k])
                    start = k + 1
            names.append(inner[start:])
        else:
            names.append(nt)
        emitted = 0
        for nm in names:
            nm = nm.strip()
            if not nm:
                continue
            ni = parse_decl_name(nm, 0)
            if ni is None:
                continue
            root, parts, _ = ni
            if len(parts) == 1 and parts[0] == "_":
                continue
            full = self.full_name(cmd.ns, root, parts)
            if full:
                self.add_row(full, "other", module, cmd.line, sig, doc, module.split(".")[0], rank)
                emitted += 1
        if emitted == 0:
            st["skipped_anon_alias"] += 1
        else:
            st["alias_rows"] += emitted


# ---------------------------------------------------------------------------
# File discovery and driver
# ---------------------------------------------------------------------------

def discover_files(args):
    files = []  # (path, source_kind, rank, module)
    lean_root = Path(args.lean_src)
    if not args.root or args.root == "core":
        if lean_root.is_dir():
            for sub in ("Init", "Std", "Lean"):
                d = lean_root / sub
                if d.is_dir():
                    for p in sorted(d.rglob("*.lean")):
                        rel = p.relative_to(lean_root).with_suffix("")
                        files.append((p, "core", 2, ".".join(rel.parts)))
            for extra in ("Init.lean", "Std.lean", "Lean.lean"):
                p = lean_root / extra
                if p.is_file():
                    files.append((p, "core", 2, extra[:-5]))
        else:
            print(f"WARNING: Lean source root not found: {lean_root}", file=sys.stderr)
    ml_root = Path(args.mathlib_root)
    if not args.root or args.root == "mathlib":
        md = ml_root / "Mathlib"
        if md.is_dir():
            for p in sorted(md.rglob("*.lean")):
                rel = p.relative_to(ml_root).with_suffix("")
                files.append((p, "mathlib", 3, ".".join(rel.parts)))
            p = ml_root / "Mathlib.lean"
            if p.is_file():
                files.append((p, "mathlib", 3, "Mathlib"))
        else:
            print(f"WARNING: Mathlib source dir not found: {md}", file=sys.stderr)
    if (not args.root or args.root == "deps") and not args.no_deps:
        for pkg, dirs, roots in DEP_PACKAGES:
            base = ml_root / ".lake" / "packages" / pkg
            if not base.is_dir():
                continue
            for sub in dirs:
                d = base / sub
                if d.is_dir():
                    for p in sorted(d.rglob("*.lean")):
                        rel = p.relative_to(base).with_suffix("")
                        files.append((p, "deps", 1, ".".join(rel.parts)))
            for extra in roots:
                p = base / extra
                if p.is_file():
                    files.append((p, "deps", 1, extra[:-5]))
    return files


def write_tsv(out_path: Path, rows):
    out_path.parent.mkdir(parents=True, exist_ok=True)
    n = 0
    with open(out_path, "w", encoding="utf-8", newline="\n") as f:
        f.write(TSV_HEADER + "\n")
        for name, kind, module, line, sig, doc in rows:
            f.write(
                escape_field(name) + "\t" + kind + "\t" + escape_field(module) + "\t"
                + str(line) + "\t" + escape_field(sig) + "\t" + escape_field(doc) + "\n"
            )
            n += 1
    return n


def main(argv=None):
    ap = argparse.ArgumentParser(description="Build assets/decls.tsv: Lean + Mathlib declaration index")
    ap.add_argument("--lean-src", default=r"C:\apps\lean\src\lean", help="Lean source root (contains Init/, Std/, Lean/)")
    ap.add_argument("--mathlib-root", default=r"C:\apps\mathlib4", help="Mathlib checkout root (contains Mathlib/ and .lake/)")
    ap.add_argument("--out", default=None, help="output TSV (default: <script dir>/../assets/decls.tsv)")
    ap.add_argument("--root", choices=["core", "mathlib", "deps"], default=None, help="only scan this root (debug)")
    ap.add_argument("--no-deps", action="store_true", help="skip .lake/packages dependency sources")
    ap.add_argument("--limit-files", type=int, default=0, help="only process the first N files (debug)")
    ap.add_argument("--max-sig", type=int, default=1000, help="max signature length in characters (default 1000)")
    ap.add_argument("--max-doc", type=int, default=1000, help="max docstring length in characters (default 1000)")
    ap.add_argument("--stats", default=None, help="write stats JSON here")
    ap.add_argument("--log", default=None, help="write human-readable build log here")
    args = ap.parse_args(argv)

    here = Path(__file__).resolve().parent
    out_path = Path(args.out) if args.out else (here.parent / "assets" / "decls.tsv")
    files = discover_files(args)
    if args.limit_files:
        files = files[: args.limit_files]
    t0 = time.time()
    b = Builder(args)
    for k, (path, source, rank, module) in enumerate(files):
        st = b.stats
        if source == "core":
            st["files_core"] += 1
        elif source == "mathlib":
            st["files_mathlib"] += 1
        else:
            st["files_deps"] += 1
        try:
            b.parse_file(path, source, module, rank)
        except Exception as e:  # keep going: one bad file must not kill the index
            import traceback
            st["read_errors"].append(f"{path}: {type(e).__name__}: {e}")
            if len(st["warnings"]) < 60:
                st["warnings"].append(f"{path}: parse exception: {e}")
        if (k + 1) % 1000 == 0:
            el = time.time() - t0
            print(f"  parsed {k+1}/{len(files)} files ({el:.1f}s), rows so far {len(b.rows)}", flush=True)

    t_parse = time.time() - t0
    rows = [v[1] for v in b.rows.values()]
    rows.sort(key=lambda r: r[0])
    t1 = time.time()
    n_written = write_tsv(out_path, rows)
    t_write = time.time() - t1
    size = out_path.stat().st_size

    by_kind = {}
    by_source = {}
    top_ns = {}
    final_doc_rows = 0
    final_sig_sum = 0
    final_doc_sum = 0
    for name, kind, module, line, sig, doc in rows:
        by_kind[kind] = by_kind.get(kind, 0) + 1
        root = module.split(".")[0]
        by_source[root] = by_source.get(root, 0) + 1
        first = name.split(".")[0] if "." in name else "(top-level)"
        top_ns[first] = top_ns.get(first, 0) + 1
        if doc:
            final_doc_rows += 1
        final_sig_sum += len(sig)
        final_doc_sum += len(doc)
    st = b.stats
    st_out = {
        "generated_at": time.strftime("%Y-%m-%d %H:%M:%S"),
        "output": str(out_path),
        "output_bytes": size,
        "rows": n_written,
        "rows_by_kind": dict(sorted(by_kind.items(), key=lambda kv: -kv[1])),
        "rows_by_module_root": dict(sorted(by_source.items(), key=lambda kv: -kv[1])),
        "top_namespaces": dict(sorted(top_ns.items(), key=lambda kv: -kv[1])[:60]),
        "duplicates_dropped": b.dup_count,
        "duplicates_same_module": st["dups_same_module"],
        "duplicates_different_module": st["dups_diff_module"],
        "duplicate_samples": [list(x) for x in b.dups],
        "seconds_total": round(time.time() - t0, 2),
        "seconds_parse": round(t_parse, 2),
        "seconds_write": round(t_write, 2),
        "files": len(files),
        "bytes_source": st["bytes_source"],
        "lines_source": st["lines_source"],
        "max_sig_len_raw": st["max_sig_len_raw"],
        "max_doc_len_raw": st["max_doc_len_raw"],
        "avg_sig_len": round(final_sig_sum / max(1, n_written), 1),
        "avg_doc_len": round(final_doc_sum / max(1, n_written), 1),
        "doc_rows": final_doc_rows,
        "doc_coverage_pct": round(100.0 * final_doc_rows / max(1, n_written), 1),
        "truncated_sig": st["sig_truncated"],
        "truncated_doc": st["doc_truncated"],
        "private_skipped": st["skipped_private"],
        "anonymous_instances_skipped": st["skipped_anon_instance"],
        "aliases": st["alias_rows"],
        "ctors": st["ctor_rows"],
        "ctors_named_structures": st["ctor_named_structures"],
        "class_inductive": st["class_inductive"],
        "depth_skipped_candidates": st["depth_skipped"],
        "depth_skipped_by_kw": st["skipped_depth_by_kw"],
        "depth_skipped_samples": st["depth_skipped_samples"],
        "negative_depth_events": st["negative_depth_events"],
        "bracket_imbalance_files": st["bracket_imbalance_files"],
        "bracket_imbalance_samples": st["bracket_imbalance_samples"],
        "stack_mismatches": st["stack_mismatch"],
        "unparsed_names": st["unparsed_names"],
        "empty_signatures": st["empty_sig"],
        "read_errors": st["read_errors"][:40],
        "warnings": st["warnings"][:60],
        "parse_seconds": round(t_parse, 2),
        "write_seconds": round(t_write, 2),
        "max_sig_cap": args.max_sig,
        "max_doc_cap": args.max_doc,
        "roots": {"lean_src": args.lean_src, "mathlib_root": args.mathlib_root, "deps": not args.no_deps},
        "python": sys.version.split()[0],
    }

    log_lines = []
    log_lines.append("Lean + Mathlib declaration index build")
    log_lines.append(f"output: {out_path} ({size/1048576:.2f} MiB, {n_written} rows)")
    log_lines.append(f"files: {len(files)} (core {st['files_core']}, mathlib {st['files_mathlib']}, deps {st['files_deps']})")
    log_lines.append(f"source: {st['bytes_source']/1048576:.1f} MiB, {st['lines_source']} lines")
    log_lines.append(f"time: total {time.time()-t0:.1f}s (parse {t_parse:.1f}s, write {t_write:.1f}s)")
    log_lines.append("rows by kind: " + ", ".join(f"{k}={v}" for k, v in sorted(by_kind.items(), key=lambda kv: -kv[1])))
    log_lines.append("rows by module root: " + ", ".join(f"{k}={v}" for k, v in sorted(by_source.items(), key=lambda kv: -kv[1])))
    log_lines.append(f"docs: {final_doc_rows} rows with doc ({st_out['doc_coverage_pct']}%), avg sig {st_out['avg_sig_len']} chars, avg doc {st_out['avg_doc_len']} chars")
    log_lines.append(f"truncated: sig {st['sig_truncated']} (of {st['sig_truncated']} > {args.max_sig}), doc {st['doc_truncated']} (of {st['doc_truncated']} > {args.max_doc})")
    log_lines.append(f"skipped: private {st['skipped_private']}, anonymous instances {st['skipped_anon_instance']}, unparsed names {st['unparsed_names']}")
    log_lines.append(f"aliases {st['alias_rows']}, ctors {st['ctor_rows']} (explicit named structure ctors {st['ctor_named_structures']}), class inductive {st['class_inductive']}")
    log_lines.append(f"duplicates dropped {b.dup_count}")
    log_lines.append(f"depth-skipped candidates (macro/template code): {st['depth_skipped']} {st['skipped_depth_by_kw']}")
    log_lines.append(f"stack mismatches: {st['stack_mismatch']}")
    log_lines.append(f"negative-depth events: {st['negative_depth_events']}; bracket-imbalance files: {st['bracket_imbalance_files']}")
    if st["depth_skipped_samples"]:
        log_lines.append("depth-skipped samples:")
        log_lines += ["  " + s for s in st["depth_skipped_samples"]]
    if st["bracket_imbalance_samples"]:
        log_lines.append("bracket-imbalance samples:")
        log_lines += ["  " + s for s in st["bracket_imbalance_samples"]]
    if st["warnings"]:
        log_lines.append("warnings:")
        log_lines += ["  " + w for w in st["warnings"][:40]]
    if st["read_errors"]:
        log_lines.append("errors:")
        log_lines += ["  " + w for w in st["read_errors"][:20]]
    log = "\n".join(log_lines) + "\n"

    if args.stats:
        sp = Path(args.stats)
        sp.parent.mkdir(parents=True, exist_ok=True)
        sp.write_text(json.dumps(st_out, ensure_ascii=False, indent=2), encoding="utf-8")
    if args.log:
        lp = Path(args.log)
        lp.parent.mkdir(parents=True, exist_ok=True)
        lp.write_text(log, encoding="utf-8")
    print(log)
    return 0


if __name__ == "__main__":
    sys.exit(main())
