# Benchmarks

Date: 2026-12-21. Host: Microsoft Windows 10 Home 10.0.18363, Intel Core i3-6100U @ 2.30 GHz (2 cores / 4 threads, WMI MaxClockSpeed 2301 MHz, frequency not pinned), 12,770,508,800 bytes RAM.

Sting was measured on this date. C, Rust, and Go were **not** re-measured; Phase 0 medians are quoted from `docs/experiments/phase-0-baselines.md`. Full Sting samples: `docs/experiments/m10-sting-baselines.md` and `docs/experiments/m10-sting-baselines.json`.

No 10x or 100x claim is supported by this measurement. Ratios are Sting median divided by the quoted Phase 0 median. A ratio above 1 means Sting took longer.

## Commands

Untimed compiler build (debug; no release binary existed):

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo build --jobs 1
```

Cargo finished the already-built `dev` profile in 0.04s. Timed binary: `compiler\target\debug\sting.exe` (1,113,088 bytes).

Official samples used a one-off Python 3.12.10 timer at `%TEMP%\sting-m10-measure\timer.py` (not in `compiler/` or `harness/`). Clock: `time.perf_counter_ns` around `subprocess.run` of an `.exe` with `shell=False` (`CreateProcessW`). No PowerShell `Measure-Command`. `n = 21`, one warmup excluded, sample variance with Bessel's correction. Cold compiles used a distinct `-o` so a cache hit could not be labeled cold. Warm compiles required stderr `note: incremental: reused`.

Timed compile:

`compiler\target\debug\sting.exe return_42.sting -o <exe>`

Input: `examples/return_42.sting` (`fn main() -> i32 { return 42; }`). The timer includes sting plus the `cl.exe` link that sting shells out to.

## Sting medians

| Workload | Class | n | Median | Variance | Stddev |
|---|---|---:|---:|---:|---:|
| `return_42` compile, cold (cache miss) | compile | 21 | 3389.157 ms | 2.2391142440441904e+16 ns² | 149.637 ms |
| `return_42` compile, warm (cache hit) | compile | 21 | 22.923 ms | 2618254529142.857 ns² | 1.618 ms |
| Process startup of `return_42.exe` | serial | 21 | 11.459 ms | 7804983740476.19 ns² | 2.794 ms |

Median ns: cold 3389156600, warm 22923300, startup 11459000.

## Phase 0 medians (quoted)

From `docs/experiments/phase-0-baselines.md`, 2026-12-21, same machine, n = 21:

| Workload | Median |
|---|---:|
| Hello compile, C (`cl`) | 327.196 ms |
| Hello compile, Rust (`rustc`) | 602.525 ms |
| Hello compile, Go | 1271.479 ms |
| Process startup, C `/MT` | 10.216 ms |
| Process startup, Rust `crt-static` | 10.390 ms |
| Process startup, Go cgo off | 13.774 ms |

## Ratios and limits

Cold Sting compile / Phase 0 compile: **10.358** vs C, **5.625** vs Rust, **2.666** vs Go.

Warm Sting compile / Phase 0 compile: 0.070 vs C, 0.038 vs Rust, 0.018 vs Go. These warm figures are incremental **reuse** of an unchanged 3-line file (no `cl.exe`). They are not a rustc-equivalent compile and must not be read as Sting compiling faster than rustc.

Startup Sting / Phase 0 startup: **1.122** vs C, **1.103** vs Rust, **0.832** vs Go.

Limits:

- Sting codegen is C via `cl.exe`. Cold compile also reloads `vcvars64.bat` inside sting. Phase 0 C timed `cl.exe` with the MSVC environment already captured and **not** in the sample. rustc is a different pipeline.
- Phase 0 hello programs print `hello`; Sting `return_42` only returns 42. Phase 0 startup programs were empty `main` / exit 0.
- Sting binary is debug, not release.
- PLAN.md hello-world 2.5x vs rustc and startup 1.5x vs Rust static are **not** supported. Compiler source was not changed for this measurement.

## After 27cdf8f (2026-12-21 ~03:36 local)

Independent remasure of git `27cdf8f` (direct `cl.exe`, vcvars fallback). Same host, debug `sting.exe` (1,199,104 bytes), n = 21, one warmup excluded, Python 3.12.10 `perf_counter_ns` / `shell=False`. Full samples: `docs/experiments/m10-sting-baselines-after-vcvars.md`. Previous numbers above are not replaced.

`cargo test --jobs 1`: 99 passed. `examples/return_42.sting` exits 42.

| Workload | Class | n | Median | Variance | Stddev |
|---|---|---:|---:|---:|---:|
| `return_42` compile, cold (cache miss) | compile | 21 | 298.282 ms | 661510586596285.8 ns² | 25.720 ms |
| `return_42` compile, warm (cache hit) | compile | 21 | 22.814 ms | 24102670707285.71 ns² | 4.909 ms |
| Process startup of `return_42.exe` | serial | 21 | 10.592 ms | 63298663476.190475 ns² | 0.252 ms |

Cold new / previous 3389.157 ms = **0.088** (lower by 3090.875 ms). Warm 0.995× previous. Startup 0.924× previous.

Cold / quoted Phase 0 compile: **0.912** vs C, **0.495** vs Rust, **0.235** vs Go. The new cold median is faster than Phase 0 rustc 602.525 ms on this microbenchmark. That is sting frontend plus direct `cl.exe` of a 3-line `return 42`, debug `sting.exe`, frequency not pinned; it is not a language-wide 2.5x claim.

Startup / quoted Phase 0 startup: **1.037** vs C, **1.019** vs Rust, **0.769** vs Go. PLAN.md startup 1.5x vs Rust static is still not supported.

The implementer did not claim a speedup. This remasure found the cold drop.
