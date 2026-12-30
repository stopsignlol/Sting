#!/usr/bin/env python3
"""Honest source-density & AI-token comparison (Sting vs Rust vs C).

Counts:
- total lines
- non-blank non-comment lines (nbnc)
- bytes
- lexer/regex tokens (code tokens excluding whitespace and comments)
- approx BPE subword tokens (conservative splitter mirroring cl100k/o200k-style
  identifier/punctuation/number chunking, clearly labeled as proxy when tiktoken
  is not installed)
"""
import os
import re
import sys

try:
    import tiktoken
    _ENC_O200K = tiktoken.get_encoding("o200k_base")
    _ENC_CL100K = tiktoken.get_encoding("cl100k_base")
    TOKENIZER_NAME = "tiktoken:o200k_base+cl100k_base"
except Exception:
    _ENC_O200K = None
    _ENC_CL100K = None
    TOKENIZER_NAME = "approx_bpe_proxy"

TOKEN_RE = re.compile(
    r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|0[xXbBoO][0-9a-fA-F_]+|\d+(?:[._]\d+)*(?:[eE][+-]?\d+)?|[A-Za-z_][A-Za-z0-9_]*|::|->|=>|<<=|>>=|<<|>>|\.\.=|\.\.|&&|\|\||==|!=|<=|>=|[+\-*/%&|^]=|[^\s]'
)
BPE_PROXY_RE = re.compile(r"[A-Za-z]+|\d{1,3}|[ \t]+|\n|[^\sA-Za-z\d]+")


def strip_comments(src: str) -> str:
    # Remove // line comments and /* ... */ block comments (preserving strings)
    out = []
    i = 0
    n = len(src)
    while i < n:
        c = src[i]
        if c == '"':
            j = i + 1
            while j < n:
                if src[j] == '\\':
                    j += 2
                    continue
                if src[j] == '"':
                    j += 1
                    break
                j += 1
            out.append(src[i:j])
            i = j
        elif c == '/' and i + 1 < n and src[i + 1] == '/':
            while i < n and src[i] != '\n':
                i += 1
        elif c == '/' and i + 1 < n and src[i + 1] == '*':
            depth = 1
            i += 2
            while i < n and depth > 0:
                if src[i:i+2] == '/*':
                    depth += 1
                    i += 2
                elif src[i:i+2] == '*/':
                    depth -= 1
                    i += 2
                else:
                    i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def measure_text(src: str):
    clean = strip_comments(src)
    lines = src.splitlines()
    nbnc = [ln for ln in clean.splitlines() if ln.strip()]
    code_toks = TOKEN_RE.findall(clean)
    if _ENC_O200K is not None:
        o200k = len(_ENC_O200K.encode(src))
        cl100k = len(_ENC_CL100K.encode(src))
    else:
        o200k = len(BPE_PROXY_RE.findall(src))
        cl100k = o200k
    return {
        "lines": len(lines),
        "nbnc": len(nbnc),
        "bytes": len(src.encode("utf-8")),
        "code_toks": len(code_toks),
        "o200k": o200k,
        "cl100k": cl100k,
    }


def measure_files(paths):
    combined = "\n".join(open(p, "r", encoding="utf-8").read() for p in paths)
    return measure_text(combined)


def main():
    import json
    root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
    pairs = [
        ("compute", [
            ("sting", [f"{root}/bench/suite/workloads/compute/compute.sting"]),
            ("rust_checked", [f"{root}/bench/suite/workloads/compute/compute_checked.rs"]),
            ("rust_release", [f"{root}/bench/suite/workloads/compute/compute_release.rs"]),
            ("c_checked", [f"{root}/bench/suite/workloads/compute/compute_checked.c"]),
            ("c_unchecked", [f"{root}/bench/suite/workloads/compute/compute_unchecked.c"]),
        ]),
        ("kv_store", [
            ("sting_v2", [f"{root}/examples/kv_store.sting"]),
            ("sting_m63", [f"{root}/examples/kv_store_m63.sting"]),
            ("sting_m66", [f"{root}/examples/kv_store_m66.sting"]),
            ("sting_m68", [f"{root}/examples/kv_store_m68.sting"]),
            ("rust", [f"{root}/bench/suite/workloads/incremental_edit/kv_store_rs/src/main.rs"]),
        ]),
        ("bmp_decode", [
            ("sting_v2", [f"{root}/examples/bmp.sting", f"{root}/examples/binary.sting"]),
            ("sting_m63", [f"{root}/examples/bmp_m63.sting"]),
            ("sting_m66", [f"{root}/examples/bmp_m66.sting"]),
            ("sting_m68", [f"{root}/examples/bmp_m68.sting"]),
            ("sting_m70", [f"{root}/examples/bmp_m70.sting"]),
            ("rust", [f"{root}/bench/suite/workloads/incremental_edit/bmp_rs/src/main.rs"]),
        ]),
        ("showcase_m63", [
            ("sting_m63", [f"{root}/examples/showcase_m63.sting"]),
        ]),
    ]
    rows = []
    print(f"Tokenizer: {TOKENIZER_NAME}\n")
    print(f"{'Task':<14} {'Variant':<16} {'Lines':>6} {'NBNC':>6} {'Bytes':>7} {'CodeTok':>8} {'o200k':>7} {'cl100k':>7}")
    print("-" * 79)
    for task, variants in pairs:
        for label, paths in variants:
            if not all(os.path.exists(p) for p in paths):
                continue
            m = measure_files(paths)
            print(f"{task:<14} {label:<16} {m['lines']:>6} {m['nbnc']:>6} {m['bytes']:>7} {m['code_toks']:>8} {m['o200k']:>7} {m['cl100k']:>7}")
            rows.append({"task": task, "variant": label, "files": [os.path.relpath(p, root) for p in paths], **m})
    if "--json" in sys.argv:
        idx = sys.argv.index("--json")
        out_path = sys.argv[idx + 1]
        with open(out_path, "w", encoding="utf-8") as f:
            json.dump({"tokenizer": TOKENIZER_NAME, "results": rows}, f, indent=2)
        print(f"\nWrote {out_path}")


if __name__ == "__main__":
    main()
