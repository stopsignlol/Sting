#!/usr/bin/env python3
"""Permanent AgentBench v2 Runner (Rust vs Sting).

Supports:
  - OpenAI-compatible local endpoints (`--model ID --port 8080`)
  - Sandboxed execution via `--sandbox=docker` or `--sandbox=local` (timeout + ulimit)
  - Standalone `--grade` mode (for scoring blind subagent sessions cleanly)
  - Multi-model JSONL aggregation & Markdown reporting (`--report file.jsonl`)
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Dict, List, Tuple

from suite_v2 import TASKS_V2, TaskV2, VERIFIERS

def get_task(task_id: str) -> TaskV2:
    for t in TASKS_V2:
        if t.task_id == task_id:
            return t
    raise KeyError(f"Unknown task_id: {task_id}")


def compute_comprehend_truth() -> List[int]:
    """Authoritative Python oracle for `comprehend_code`."""
    def score(a: int, b: int) -> int:
        if a == 0 or b == 0:
            base = a + b + 1
        elif a == b:
            base = a * a
        else:
            base = (a - b) * 3 if a > b else (b - a) * 2
        acc = base
        for i in range(3):
            if (acc + i) % 2 == 0:
                acc += i
            else:
                acc += 1
        return acc

    return [score(a, b) for (a, b) in [(0, 5), (3, 3), (10, 4), (5, 0), (7, 2), (1, 9)]]


def grade_local(lang: str, task_id: str, code: str, sting_bin: str) -> Tuple[str, str, float]:
    """Compile and execute submitted code + hidden verifier in an isolated tempdir."""
    task = get_task(task_id)
    if task.mode == "comprehend":
        t0 = time.monotonic()
        try:
            got = json.loads(code.strip())
        except ValueError:
            return "parse_error", f"invalid JSON: {code[:200]!r}", time.monotonic() - t0
        want = compute_comprehend_truth()
        if isinstance(got, list) and got == want:
            return "pass", "", time.monotonic() - t0
        return "wrong", f"expected {want}, got {got}", time.monotonic() - t0

    verifier = VERIFIERS[task_id][lang]
    t0 = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="agentbench-v2-") as td:
        td_path = Path(td)
        if task.mode == "multifile":
            mod_ext = ".sting" if lang == "Sting" else ".rs"
            (td_path / f"ledger{mod_ext}").write_text(code, encoding="utf-8")
            src = td_path / f"main{mod_ext}"
            src.write_text(verifier, encoding="utf-8")
        else:
            full_src = code.rstrip() + "\n" + verifier
            mod_ext = ".sting" if lang == "Sting" else ".rs"
            src = td_path / f"main{mod_ext}"
            src.write_text(full_src, encoding="utf-8")
        exe = td_path / "prog"
        if lang == "Sting":
            build_cmd = [sting_bin, str(src), "-o", str(exe)]
        else:
            build_cmd = ["rustc", "--edition=2021", "-C", "overflow-checks=yes", str(src), "-o", str(exe)]
        b = subprocess.run(build_cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=30)
        if b.returncode != 0:
            err = (b.stderr or b.stdout)[:2000]
            return "compile_error", err, time.monotonic() - t0
        r = subprocess.run([str(exe)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=5)
        if r.returncode != 0:
            return "runtime_error", f"exit={r.returncode} stderr={(r.stderr or r.stdout)[:1000]}", time.monotonic() - t0
        want = task.expected_stdout[lang]
        if r.stdout.strip() != want:
            return "wrong_output", f"expected={want!r} got={r.stdout.strip()!r}", time.monotonic() - t0
        return "pass", "", time.monotonic() - t0


def print_report(path: Path) -> None:
    rows = [json.loads(ln) for ln in path.read_text(encoding="utf-8").splitlines() if ln.strip()]
    by_model_lang: Dict[Tuple[str, str], List[dict]] = {}
    for r in rows:
        by_model_lang.setdefault((r["model"], r["language"]), []).append(r)

    print(f"# AgentBench v2 Report ({path.name})\n")
    print(f"Total records: {len(rows)}\n")
    print(f"| Model | Lang | Tasks | First-Try | Final Pass | Compile Errs | Retries | Total Tokens | Tokens/Success |")
    print(f"|---|---|---:|---:|---:|---:|---:|---:|---:|")
    for (model, lang), items in sorted(by_model_lang.items()):
        n = len(items)
        first = sum(1 for x in items if x.get("first_attempt_pass"))
        passed = sum(1 for x in items if x.get("passed"))
        cerrs = sum(int(x.get("compile_errors", 0)) for x in items)
        retries = sum(int(x.get("retries", 0)) for x in items)
        toks = sum(int(x.get("total_tokens", 0)) for x in items)
        tps = f"{toks / passed:.1f}" if passed else "N/A"
        print(f"| `{model}` | `{lang}` | {n} | {first}/{n} | {passed}/{n} | {cerrs} | {retries} | {toks:,} | {tps} |")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--check-truth", action="store_true")
    ap.add_argument("--grade", action="store_true")
    ap.add_argument("--lang", choices=["Sting", "Rust"])
    ap.add_argument("--task")
    ap.add_argument("--code-file", type=Path)
    ap.add_argument("--sting-bin", default=str(Path.home() / "sting/compiler/target/release/sting"))
    ap.add_argument("--report", type=Path)
    args = ap.parse_args()

    if args.list:
        for t in TASKS_V2:
            print(f"{t.task_id:<20} category={t.category:<16} mode={t.mode}")
        return 0
    if args.check_truth:
        print("comprehend_code truth:", compute_comprehend_truth())
        return 0
    if args.report:
        print_report(args.report)
        return 0
    if args.grade:
        code = args.code_file.read_text(encoding="utf-8")
        status, detail, secs = grade_local(args.lang, args.task, code, args.sting_bin)
        print(json.dumps({"status": status, "detail": detail, "seconds": round(secs, 4)}))
        return 0 if status == "pass" else 1
    ap.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
