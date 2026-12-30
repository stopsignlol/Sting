#!/usr/bin/env python3
"""Reproducible Linux release comparison using the existing checked workloads."""
import argparse
import datetime
import hashlib
import json
import os
import platform
import random
import statistics
import struct
import subprocess
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORK = HERE / "workloads"
SEED = 104
WARMUP = 3
SAMPLES = 31


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def measure(actions, rnd):
    raw = {k: [] for k in actions}
    rounds = []
    for i in range(WARMUP + SAMPLES):
        order = list(actions)
        rnd.shuffle(order)
        for name in order:
            elapsed = actions[name](i)
            if i >= WARMUP:
                raw[name].append(elapsed)
        if i >= WARMUP:
            rounds.append(order)
    return {
        "rounds": rounds,
        "samples_ns": raw,
        "median_ms": {k: statistics.median(v) / 1e6 for k, v in raw.items()},
        "p95_ms": {k: sorted(v)[29] / 1e6 for k, v in raw.items()},
    }


def checked_run(binary, cwd, expected):
    start = time.perf_counter_ns()
    result = subprocess.run([binary], cwd=cwd, capture_output=True)
    elapsed = time.perf_counter_ns() - start
    if result.returncode != expected or result.stdout or result.stderr:
        raise RuntimeError((binary, expected, result))
    return elapsed


def compare(sting, tmp):
    rnd = random.Random(SEED)
    data = {
        "utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "platform": platform.platform(),
        "cpu": next(l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines()
                    if l.startswith("model name")),
        "affinity": sorted(os.sched_getaffinity(0)),
        "versions": {k: subprocess.check_output([v, "--version"], text=True).splitlines()[0]
                     for k, v in [("gcc", "gcc"), ("rustc", "rustc"), ("sting", sting)]},
        "compiler_bytes": sting.stat().st_size, "compiler_sha256": sha(sting),
        "warmup": WARMUP, "samples": SAMPLES, "random_seed": SEED,
        "commands": {}, "source_sha256": {}, "exe_bytes": {}, "measurements": {},
    }
    for workload in ("hello", "compute"):
        binaries = {}
        for lang, ext, compiler in [
            ("c", "c", ["gcc", "-std=c11", "-O3", "-Wall", "-Wextra", "-Werror"]),
            ("rust", "rs", ["rustc", "--edition=2021", "-Copt-level=3", "-Coverflow-checks=yes"]),
            ("sting", "sting", [str(sting), "--release"]),
        ]:
            stem = "compute_checked" if workload == "compute" and lang != "sting" else workload
            source = WORK / workload / f"{stem}.{ext}"
            exe = tmp / f"{workload}-{lang}"
            binaries[lang] = exe
            cmd = [*compiler, str(source), "-o", str(exe)]
            subprocess.run(cmd, cwd=tmp, check=True)
            data["commands"][exe.name] = [*compiler, str(source.relative_to(HERE)), "-o", exe.name]
            data["source_sha256"][exe.name] = sha(source)
            data["exe_bytes"][exe.name] = exe.stat().st_size
        for n in ([0] if workload == "hello" else [500, 3000, 10000, 25000]):
            (tmp / "input.bin").write_bytes(struct.pack("<H", n))
            expected = 42 if not n else subprocess.run([binaries["c"]], cwd=tmp).returncode
            if not 0 <= expected <= 250:
                raise RuntimeError(("invalid checksum", n, expected))
            for exe in binaries.values():
                checked_run(exe, tmp, expected)
            key = f"{workload}_{n}" if n else "hello"
            data.setdefault("verified_exit", {})[key] = expected
            if n in (0, 3000, 25000):
                actions = {k: lambda i, path=v: checked_run(path, tmp, expected)
                           for k, v in binaries.items()}
                data["measurements"][key] = measure(actions, rnd)

    # Unique edits prevent both whole-executable hits and repeated versions
    # of the edited object. Only the checksum weight changes between rounds.
    source = (WORK / "compute/compute.sting").read_text()
    if source.count("p * 31") != 1:
        raise ValueError("workload changed")
    exits = {}

    def edit(i, use_cache):
        mode = "cached" if use_cache else "whole"
        path = tmp / (mode + ".sting")
        path.write_text(source.replace("p * 31", f"p * {i + 32}"))
        exe = tmp / mode
        env = os.environ.copy()
        if use_cache:
            env.update(STING_FUNC_CACHE=str(tmp / "cache"), STING_CACHE_STATS="1")
        start = time.perf_counter_ns()
        p = subprocess.run([sting, "--release", path, "-o", exe], cwd=tmp,
                           capture_output=True, env=env, check=True, text=True)
        elapsed = time.perf_counter_ns() - start
        if use_cache:
            if "function cache:" not in p.stderr or (i and ", 1 compiled" not in p.stderr):
                raise RuntimeError(("unexpected cache outcome", i, p.stderr))
            data.setdefault("cache_log", []).append(p.stderr.strip())
        status = subprocess.run([exe], cwd=tmp).returncode
        if not 0 <= status <= 250 or exits.setdefault(i, status) != status:
            raise RuntimeError(("edited program differs", i, status))
        return elapsed

    data["measurements"]["compute_edit_build"] = measure(
        {"whole": lambda i: edit(i, False), "cache": lambda i: edit(i, True)}, rnd)
    data["verified_edits"] = list(exits.values())
    return data


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--sting", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args()
    for var in ("STING_FUNC_CACHE", "STING_CACHE_STATS"):
        os.environ.pop(var, None)
    with tempfile.TemporaryDirectory() as d:
        report = compare(args.sting.resolve(), Path(d))
    args.out.write_text(json.dumps(report, indent=2) + "\n")
    for key, result in report["measurements"].items():
        print(key, result["median_ms"])
