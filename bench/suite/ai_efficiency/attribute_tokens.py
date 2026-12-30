#!/usr/bin/env python3
"""Exact tiktoken (o200k_base & cl100k_base) attribution for Sting vs Rust.

Produces reproducible JSON comparing:
  1. examples/kv_store_m66.sting vs bench/suite/workloads/incremental_edit/kv_store_rs/src/main.rs
  2. examples/bmp_m66.sting      vs bench/suite/workloads/incremental_edit/bmp_rs/src/main.rs
  3. bench/suite/workloads/compute/compute.sting vs compute_checked.rs vs compute_release.rs
  4. Design prototypes under docs/research/semantic_density/prototypes/

For every file we compute:
  - Exact total token counts (o200k_base, cl100k_base), comment-stripped tokens, lines, nbnc, bytes, code_toks
  - Exact mutually-exclusive section breakdown (verified sum == exact total)
  - Exact mutually-exclusive per-token category attribution via byte offsets (verified sum == exact total)
  - Cross-boundary BPE token count (for full transparency about BPE merges across punctuation/whitespace)
  - Targeted idiom ablation deltas (re-tokenizing full file after surgical transforms to capture real BPE effects)

Usage (on sting-node with tiktoken installed):
    /tmp/tiktoken-venv/bin/python bench/suite/ai_efficiency/attribute_tokens.py \
        --json bench/suite/ai_efficiency/attribution-2026-12-22.json
"""
import argparse
import json
import os
import re
import sys
from collections import Counter
from typing import Dict, List, Tuple

try:
    import tiktoken
except ImportError as exc:
    sys.stderr.write(
        "ERROR: tiktoken is required for exact attribution (no silent proxy fallback).\n"
        "Run on sting-node with /tmp/tiktoken-venv/bin/python.\n"
    )
    raise SystemExit(2) from exc

CODE_TOKEN_RE = re.compile(
    r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|b"(?:\\.|[^"\\])*"|b\'(?:\\.|[^\'\\])*\'|'
    r'0[xXbBoO][0-9a-fA-F_]+|\d+(?:[._]\d+)*(?:[eE][+-]?\d+)?|'
    r'[A-Za-z_][A-Za-z0-9_]*|::|->|=>|<<=|>>=|<<|>>|\.\.=|\.\.|&&|\|\||==|!=|<=|>=|'
    r'[+\-*/%&|^]=|[^\s]'
)

LEX_RE = re.compile(
    r'(?P<COMMENT>//[^\n]*|/\*[\s\S]*?\*/)|'
    r'(?P<ATTR>#\[[^\]]*\])|'
    r'(?P<STR>b?"(?:\\.|[^"\\])*"|b?\'(?:\\.|[^\'\\])*\')|'
    r'(?P<NUM>0[xXbBoO][0-9a-fA-F_]+|\d+(?:[._]\d+)*)|'
    r'(?P<IDENT>[A-Za-z_][A-Za-z0-9_]*)|'
    r'(?P<OP>::|->|=>|<<=|>>=|<<|>>|\.\.=|\.\.|&&|\|\||==|!=|<=|>=|[+\-*/%&|^]=|[+\-*/%&|^<>=!~?])|'
    r'(?P<PUNCT>[(){}\[\],;.:@#])|'
    r'(?P<WS>\s+)'
)

CATEGORY_ORDER = [
    "comments",
    "attributes_vis",
    "free_fn_prefixes",
    "io_and_buf_helpers",
    "eq_helper_calls",
    "checked_math_helpers",
    "resource_defer_drop",
    "receiver_and_slot_refs",
    "error_result_flow",
    "test_assert_macros",
    "types_and_decls",
    "control_flow_kw",
    "operators",
    "identifiers_literals",
    "punctuation",
    "whitespace_newlines",
]

# Priorities when a single BPE token overlaps multiple lexemes (higher wins).
CATEGORY_PRIORITY = {
    "whitespace_newlines": 0,
    "punctuation": 1,
    "operators": 2,
    "identifiers_literals": 3,
    "control_flow_kw": 4,
    "types_and_decls": 5,
    "test_assert_macros": 6,
    "error_result_flow": 7,
    "receiver_and_slot_refs": 8,
    "resource_defer_drop": 9,
    "checked_math_helpers": 10,
    "eq_helper_calls": 11,
    "io_and_buf_helpers": 12,
    "free_fn_prefixes": 13,
    "attributes_vis": 14,
    "comments": 15,
}

PRIMITIVE_TYPES = {
    "i8", "i16", "i32", "i64", "isize",
    "u8", "u16", "u32", "u64", "usize",
    "f32", "f64", "bool", "Self",
}
USER_TYPES = {
    "Entry", "KvResult", "KvStore", "BmpInfo", "Cursor", "Buf", "BmpHeader",
}
CONTROL_KW = {
    "fn", "let", "mut", "if", "else", "for", "in", "while", "loop",
    "return", "break", "continue", "match", "use", "struct", "impl", "enum", "layout",
}
FREE_FN_NAMES = {
    "kv_new", "kv_owner_count", "kv_put", "kv_get", "kv_delete", "kv_err",
    "empty_entry", "decode_bmp", "decode_inner", "fail",
}
IO_BUF_NAMES = {
    "buf_new", "buf_len", "buf_get", "buf_set", "buf_push",
    "read_u8", "read_u16_le", "read_u32_le",
    "put_u16_le", "put_u32_le", "make_bmp", "to_i32",
    "u8", "u16_le", "u32_le", "to_le_bytes", "from_le_bytes", "copy_from_slice",
    "file_byte", "fs", "read",
}
EQ_HELPER_NAMES = {"kv_eq"}
CHECKED_MATH_NAMES = {
    "c_add", "c_sub", "c_mul", "c_div", "rem_checked", "rem",
    "checked_add", "checked_sub", "checked_mul", "checked_div",
}
RESOURCE_NAMES = {"defer", "buf_free"}
ERROR_FLOW_NAMES = {
    "Result", "Option", "Ok", "Err", "Some", "None",
    "try_from", "unwrap_or_else", "unwrap_or_default",
    "is_none", "eprintln", "process", "exit", "MAX",
}
ASSERT_NAMES = {"assert", "assert_eq", "vec"}


def strip_comments(src: str) -> str:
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
                if src[i:i + 2] == '/*':
                    depth += 1
                    i += 2
                elif src[i:i + 2] == '*/':
                    depth -= 1
                    i += 2
                else:
                    i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def classify_lexeme(kind: str, text: str) -> str:
    if kind == "COMMENT":
        return "comments"
    if kind == "WS":
        return "whitespace_newlines"
    if kind == "ATTR":
        return "attributes_vis"
    if kind == "PUNCT":
        return "punctuation"
    if kind == "OP":
        if text == "?":
            return "error_result_flow"
        if text in ("&",):
            return "receiver_and_slot_refs"
        return "operators"
    if kind == "STR":
        if "error:" in text or "arithmetic" in text or "division" in text:
            return "checked_math_helpers"
        return "identifiers_literals"
    if kind == "NUM":
        return "identifiers_literals"
    # IDENT
    if text == "pub":
        return "attributes_vis"
    if text in EQ_HELPER_NAMES:
        return "eq_helper_calls"
    if text in RESOURCE_NAMES:
        return "resource_defer_drop"
    if text in CHECKED_MATH_NAMES:
        return "checked_math_helpers"
    if text in IO_BUF_NAMES:
        return "io_and_buf_helpers"
    if text in FREE_FN_NAMES:
        return "free_fn_prefixes"
    if text in ASSERT_NAMES:
        return "test_assert_macros"
    if text in ERROR_FLOW_NAMES:
        return "error_result_flow"
    if text in ("st", "self", "slots", "c"):
        return "receiver_and_slot_refs"
    if text in PRIMITIVE_TYPES or text in USER_TYPES:
        return "types_and_decls"
    if text in CONTROL_KW:
        return "control_flow_kw"
    return "identifiers_literals"


def token_byte_spans(enc, src: str) -> Tuple[List[int], List[Tuple[int, int]]]:
    tids = enc.encode(src)
    parts = enc.decode_tokens_bytes(tids)
    spans = []
    pos = 0
    for b in parts:
        spans.append((pos, pos + len(b)))
        pos += len(b)
    raw_len = len(src.encode("utf-8"))
    assert pos == raw_len, f"Byte span mismatch: {pos} != {raw_len}"
    return tids, spans


def attribute_by_category(enc, src: str) -> Dict:
    # Build byte-level category array for exact span overlap classification.
    raw = src.encode("utf-8")
    byte_cat = ["identifiers_literals"] * len(raw)

    byte_pos = 0
    for m in LEX_RE.finditer(src):
        kind = m.lastgroup
        text = m.group()
        cat = classify_lexeme(kind, text)
        nbytes = len(text.encode("utf-8"))
        for i in range(byte_pos, byte_pos + nbytes):
            byte_cat[i] = cat
        byte_pos += nbytes
    assert byte_pos == len(raw), f"Lex coverage mismatch: {byte_pos} != {len(raw)}"

    tids, spans = token_byte_spans(enc, src)
    counts = Counter()
    cross_boundary = 0
    for s, e in spans:
        if s == e:
            counts["whitespace_newlines"] += 1
            continue
        cats_in_tok = set(byte_cat[s:e])
        if len(cats_in_tok) > 1:
            cross_boundary += 1
        # Choose highest-priority non-whitespace category if any non-WS exists.
        chosen = max(cats_in_tok, key=lambda c: CATEGORY_PRIORITY[c])
        counts[chosen] += 1

    ordered = {k: counts.get(k, 0) for k in CATEGORY_ORDER}
    assert sum(ordered.values()) == len(tids), "Category sum mismatch!"
    return {
        "total_tokens": len(tids),
        "cross_boundary_tokens": cross_boundary,
        "categories": ordered,
    }


def attribute_sections(enc, src: str, line_ranges: List[Tuple[str, int, int]]) -> Dict:
    """Assign every token to the section containing its start byte (1-based inclusive line numbers)."""
    lines = src.splitlines(True)
    line_of_byte = []
    for lineno, line in enumerate(lines, start=1):
        line_of_byte.extend([lineno] * len(line.encode("utf-8")))
    raw = src.encode("utf-8")
    assert len(line_of_byte) == len(raw)

    # Map line number -> section name
    sec_of_line = {}
    for name, start, end in line_ranges:
        for ln in range(start, end + 1):
            sec_of_line[ln] = name

    tids, spans = token_byte_spans(enc, src)
    counts = Counter()
    for s, e in spans:
        ln = line_of_byte[s]
        sec = sec_of_line.get(ln, "blank_or_between")
        counts[sec] += 1

    # Also compute standalone slice token counts for reference
    assert sum(counts.values()) == len(tids), "Section sum mismatch!"
    return {
        "total_tokens": len(tids),
        "by_span_assignment": dict(counts),
    }


def basic_metrics(src: str, enc_o200k, enc_cl100k) -> Dict:
    clean = strip_comments(src)
    lines = src.splitlines()
    nbnc = [ln for ln in clean.splitlines() if ln.strip()]
    code_toks = CODE_TOKEN_RE.findall(clean)
    return {
        "lines": len(lines),
        "nbnc": len(nbnc),
        "bytes": len(src.encode("utf-8")),
        "code_toks": len(code_toks),
        "o200k": len(enc_o200k.encode(src)),
        "cl100k": len(enc_cl100k.encode(src)),
        "o200k_no_comments": len(enc_o200k.encode(clean)),
        "cl100k_no_comments": len(enc_cl100k.encode(clean)),
    }


def ablation_deltas(enc_o200k, enc_cl100k, root: str) -> Dict:
    """Measure exact full-file BPE token delta for targeted idioms."""
    def delta(name: str, src: str, transformed: str) -> Dict:
        o0, o1 = len(enc_o200k.encode(src)), len(enc_o200k.encode(transformed))
        c0, c1 = len(enc_cl100k.encode(src)), len(enc_cl100k.encode(transformed))
        return {
            "transform": name,
            "o200k_before": o0,
            "o200k_after": o1,
            "o200k_delta": o1 - o0,
            "cl100k_before": c0,
            "cl100k_after": c1,
            "cl100k_delta": c1 - c0,
        }

    kv = open(f"{root}/examples/kv_store_m66.sting", encoding="utf-8").read()
    bmp = open(f"{root}/examples/bmp_m66.sting", encoding="utf-8").read()
    kv_rs = open(f"{root}/bench/suite/workloads/incremental_edit/kv_store_rs/src/main.rs", encoding="utf-8").read()
    bmp_rs = open(f"{root}/bench/suite/workloads/incremental_edit/bmp_rs/src/main.rs", encoding="utf-8").read()
    cmp_rs_chk = open(f"{root}/bench/suite/workloads/compute/compute_checked.rs", encoding="utf-8").read()

    # kv_store surgical ablations
    kv_no_eq_helper = re.sub(r'\nfn kv_eq\([\s\S]*?\n\}\n', '\n', kv)
    kv_no_eq_helper = re.sub(r'kv_eq\(([^,]+),\s*(KvResult \{[^}]+\}|kv_err\([^)]+\))\)', r'\1 == \2', kv_no_eq_helper)

    kv_no_free_prefix = re.sub(r'\bkv_(owner_count|put|get|delete|new|err)\b', r'\1', kv)
    kv_no_ref_st = kv.replace("(&mut st, ", "(").replace("(&st, ", "(")
    kv_no_st_slots = kv.replace("st.slots[i]", "s")
    kv_no_empty_entry = kv.replace("fn empty_entry() -> Entry { Entry { owner: 0, key: 0, value: 0, meta: 0, version: 0 } }\n", "")
    kv_no_empty_entry = kv_no_empty_entry.replace("empty_entry()", "zero")

    # bmp_decode surgical ablations
    bmp_no_defer = re.sub(r'    defer \{ buf_free\([^)]+\); \}\n', '', bmp)
    bmp_no_ref_c = bmp.replace("(&mut c, ", "(").replace("c: &mut Cursor, ", "&mut self, ")
    bmp_no_write_helpers = re.sub(r'\nfn put_u16_le\([\s\S]*?return?[^\n]*\n\}\n', '\n', bmp)
    bmp_no_cursor_helpers = re.sub(r'\nfn read_u8\([\s\S]*?\nfn to_i32\([\s\S]*?\n\}\n', '\n', bmp)
    bmp_no_put_make = re.sub(r'\nfn put_u16_le\([\s\S]*?\nfn make_bmp\([\s\S]*?\n\}\n', '\n', bmp)
    bmp_buf_methods = (
        bmp.replace("buf_get(c.buf, c.pos)", "c.buf[c.pos]")
           .replace("buf_len(c.buf)", "c.buf.len()")
           .replace("buf_len(buf)", "buf.len()")
           .replace("buf_set(", "b.set(")
           .replace("buf_get(", "b.get(")
           .replace("buf_push(", "b.push(")
    )

    # Rust overhead ablations
    kv_rs_no_derive_pub = re.sub(r'#\[derive\([^\]]*\)\]\n', '', kv_rs).replace("pub ", "")
    bmp_rs_no_derive_pub = re.sub(r'#\[derive\([^\]]*\)\]\n', '', bmp_rs).replace("pub ", "")
    cmp_rs_no_checked = re.sub(r'#\[inline\]\nfn c_add[\s\S]*?\nfn rem_checked[^\n]*\n[^\n]*\n\}\n', '', cmp_rs_chk)

    return {
        "kv_store_sting_m66": [
            delta("remove_kv_eq_helper_and_wrappers", kv, kv_no_eq_helper),
            delta("remove_kv_free_fn_prefixes", kv, kv_no_free_prefix),
            delta("remove_callsite_ref_st_args", kv, kv_no_ref_st),
            delta("replace_st_slots_i_with_binding", kv, kv_no_st_slots),
            delta("replace_empty_entry_with_zero", kv, kv_no_empty_entry),
        ],
        "bmp_decode_sting_m66": [
            delta("remove_defer_buf_free_lines", bmp, bmp_no_defer),
            delta("remove_callsite_ref_mut_c", bmp, bmp_no_ref_c),
            delta("remove_cursor_reader_helpers_defs", bmp, bmp_no_cursor_helpers),
            delta("remove_put_and_make_bmp_helpers_defs", bmp, bmp_no_put_make),
            delta("buf_free_fn_to_method_syntax", bmp, bmp_buf_methods),
        ],
        "rust_overhead": [
            delta("kv_rs_remove_derive_and_pub", kv_rs, kv_rs_no_derive_pub),
            delta("bmp_rs_remove_derive_and_pub", bmp_rs, bmp_rs_no_derive_pub),
            delta("compute_rs_remove_checked_wrappers", cmp_rs_chk, cmp_rs_no_checked),
        ],
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..")))
    ap.add_argument("--json", dest="json_out", default=None)
    args = ap.parse_args()
    root = args.root

    enc_o200k = tiktoken.get_encoding("o200k_base")
    enc_cl100k = tiktoken.get_encoding("cl100k_base")

    baselines = [
        ("kv_store", "sting_m66", "examples/kv_store_m66.sting", [
            ("comments", 1, 2),
            ("structs", 4, 6),
            ("helpers_new_err_empty", 8, 13),
            ("core_ops", 15, 67),
            ("kv_eq_helper", 69, 71),
            ("main_tests", 73, 115),
        ]),
        ("kv_store", "rust", "bench/suite/workloads/incremental_edit/kv_store_rs/src/main.rs", [
            ("comments", 1, 2),
            ("structs_and_derives", 4, 19),
            ("impl_kvresult", 21, 25),
            ("struct_kvstore", 27, 30),
            ("impl_kvstore", 32, 96),
            ("main_tests", 98, 142),
        ]),
        ("bmp_decode", "sting_m66", "examples/bmp_m66.sting", [
            ("comments", 1, 2),
            ("structs", 4, 13),
            ("fail_helper", 15, 17),
            ("cursor_helpers", 19, 43),
            ("decode_logic", 45, 78),
            ("write_and_alloc_helpers", 80, 96),
            ("main_tests", 98, 125),
        ]),
        ("bmp_decode", "rust", "bench/suite/workloads/incremental_edit/bmp_rs/src/main.rs", [
            ("comments", 1, 2),
            ("structs_and_derives", 4, 12),
            ("impl_bmpinfo", 14, 18),
            ("struct_cursor", 20, 23),
            ("impl_cursor", 25, 43),
            ("decode_logic", 45, 132),
            ("main_tests", 134, 157),
        ]),
        ("compute", "sting", "bench/suite/workloads/compute/compute.sting", [
            ("rem_helper", 1, 3),
            ("core_math", 5, 90),
            ("main_io", 92, 100),
        ]),
        ("compute", "rust_checked", "bench/suite/workloads/compute/compute_checked.rs", [
            ("imports", 1, 2),
            ("checked_math_wrappers", 4, 42),
            ("core_math", 44, 129),
            ("main_io", 131, 141),
        ]),
        ("compute", "rust_release", "bench/suite/workloads/compute/compute_release.rs", [
            ("imports", 1, 2),
            ("rem_helper", 4, 6),
            ("core_math", 8, 91),
            ("main_io", 93, 103),
        ]),
    ]

    baseline_results = []
    for task, variant, relpath, sections in baselines:
        full_path = os.path.join(root, relpath)
        src = open(full_path, "r", encoding="utf-8").read()
        metrics = basic_metrics(src, enc_o200k, enc_cl100k)
        cat_o200k = attribute_by_category(enc_o200k, src)
        cat_cl100k = attribute_by_category(enc_cl100k, src)
        sec_o200k = attribute_sections(enc_o200k, src, sections)
        sec_cl100k = attribute_sections(enc_cl100k, src, sections)
        baseline_results.append({
            "task": task,
            "variant": variant,
            "file": relpath,
            "metrics": metrics,
            "sections_o200k": sec_o200k,
            "sections_cl100k": sec_cl100k,
            "categories_o200k": cat_o200k,
            "categories_cl100k": cat_cl100k,
        })

    # Measure all prototypes
    proto_dir = os.path.join(root, "docs", "research", "semantic_density", "prototypes")
    proto_results = []
    baseline_map = {
        "kv": (1487, 1387),
        "bmp": (1587, 1465),
        "compute": (718, 1000),
    }
    if os.path.isdir(proto_dir):
        for fname in sorted(os.listdir(proto_dir)):
            if not fname.endswith(".sting"):
                continue
            fpath = os.path.join(proto_dir, fname)
            src = open(fpath, "r", encoding="utf-8").read()
            m = basic_metrics(src, enc_o200k, enc_cl100k)
            prefix = fname.split("_")[0]
            base_s, base_r = baseline_map.get(prefix, (0, 0))
            proto_results.append({
                "file": f"docs/research/semantic_density/prototypes/{fname}",
                "name": fname,
                "suite": prefix,
                "status": "design_prototype_not_compiled",
                "metrics": m,
                "delta_vs_sting_m66_o200k": m["o200k"] - base_s if base_s else None,
                "delta_vs_rust_o200k": m["o200k"] - base_r if base_r else None,
                "pct_vs_rust_o200k": round((m["o200k"] - base_r) / base_r * 100, 1) if base_r else None,
                "under_1000_o200k": m["o200k"] < 1000,
                "under_1000_cl100k": m["cl100k"] < 1000,
            })

    # Measure std::binary helper subset cost explicitly so bmp_03/04 never hide tokens
    bmp_src = open(os.path.join(root, "examples/bmp_m66.sting"), encoding="utf-8").read().splitlines(True)
    std_bin_read = "".join(bmp_src[18:43])
    std_bin_write = "".join(bmp_src[79:90])
    std_bin_total = {
        "reader_helpers_o200k": len(enc_o200k.encode(std_bin_read)),
        "writer_helpers_o200k": len(enc_o200k.encode(std_bin_write)),
        "combined_o200k": len(enc_o200k.encode(std_bin_read + "\n" + std_bin_write)),
        "combined_cl100k": len(enc_cl100k.encode(std_bin_read + "\n" + std_bin_write)),
    }

    ablations = ablation_deltas(enc_o200k, enc_cl100k, root)

    payload = {
        "tiktoken_version": tiktoken.__version__,
        "tokenizers": ["o200k_base", "cl100k_base"],
        "baselines": baseline_results,
        "ablations": ablations,
        "std_binary_helper_cost": std_bin_total,
        "prototypes": proto_results,
    }

    # Print crisp summary tables
    print(f"tiktoken {tiktoken.__version__} (o200k_base & cl100k_base)\n")
    print("=== BASELINE FILES ===")
    print(f"{'Task':<12} {'Variant':<14} {'Lines':>5} {'NBNC':>5} {'Bytes':>6} {'o200k':>6} {'cl100k':>6} {'o200k(nc)':>9} {'CrossBPE':>8}")
    print("-" * 79)
    for b in baseline_results:
        m = b["metrics"]
        cb = b["categories_o200k"]["cross_boundary_tokens"]
        print(f"{b['task']:<12} {b['variant']:<14} {m['lines']:>5} {m['nbnc']:>5} {m['bytes']:>6} {m['o200k']:>6} {m['cl100k']:>6} {m['o200k_no_comments']:>9} {cb:>8}")

    print("\n=== CATEGORY ATTRIBUTION (o200k_base, exact sum == file total) ===")
    header = f"{'Category':<24} {'kv_s':>6} {'kv_r':>6} {'kv_d':>6} | {'bmp_s':>6} {'bmp_r':>6} {'bmp_d':>6} | {'cmp_s':>6} {'cmp_rc':>6} {'cmp_rr':>6}"
    print(header)
    print("-" * len(header))
    by_key = {(b["task"], b["variant"]): b["categories_o200k"]["categories"] for b in baseline_results}
    for cat in CATEGORY_ORDER:
        ks, kr = by_key[("kv_store", "sting_m66")][cat], by_key[("kv_store", "rust")][cat]
        bs, br = by_key[("bmp_decode", "sting_m66")][cat], by_key[("bmp_decode", "rust")][cat]
        cs, crc, crr = by_key[("compute", "sting")][cat], by_key[("compute", "rust_checked")][cat], by_key[("compute", "rust_release")][cat]
        print(f"{cat:<24} {ks:>6} {kr:>6} {ks-kr:>+6} | {bs:>6} {br:>6} {bs-br:>+6} | {cs:>6} {crc:>6} {crr:>6}")

    print("\n=== PROTOTYPE LADDER (DESIGN PROTOTYPES, NOT YET COMPILED) ===")
    print(f"{'Prototype':<36} {'Lines':>5} {'o200k':>6} {'cl100k':>6} {'nc':>5} {'vsM66':>6} {'vsRs':>6} {'%vsRs':>7} {'<1k?':>5}")
    print("-" * 92)
    for p in proto_results:
        m = p["metrics"]
        print(f"{p['name']:<36} {m['lines']:>5} {m['o200k']:>6} {m['cl100k']:>6} {m['o200k_no_comments']:>5} {p['delta_vs_sting_m66_o200k']:>+6} {p['delta_vs_rust_o200k']:>+6} {p['pct_vs_rust_o200k']:>+6.1f}% {'YES' if p['under_1000_o200k'] else 'no':>5}")

    print("\n=== ABLATION DELTAS (FULL-FILE RE-TOKENIZATION) ===")
    for suite, items in ablations.items():
        print(f"\n[{suite}]")
        for it in items:
            print(f"  {it['transform']:<42} o200k: {it['o200k_delta']:>+5} ({it['o200k_before']}->{it['o200k_after']})  cl100k: {it['cl100k_delta']:>+5}")

    print(f"\nstd::binary helper reference cost: reader={std_bin_total['reader_helpers_o200k']}, writer={std_bin_total['writer_helpers_o200k']}, combined={std_bin_total['combined_o200k']} o200k / {std_bin_total['combined_cl100k']} cl100k")

    if args.json_out:
        os.makedirs(os.path.dirname(os.path.abspath(args.json_out)), exist_ok=True)
        with open(args.json_out, "w", encoding="utf-8") as f:
            json.dump(payload, f, indent=2)
        print(f"\nWrote {args.json_out}")


if __name__ == "__main__":
    main()
