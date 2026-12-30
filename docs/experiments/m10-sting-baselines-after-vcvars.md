# M10 Sting baselines after vcvars change

Date: 2026-12-21. Independent remasure of git `27cdf8f` (`27cdf8fe892f122f6abff5b0cb08e0d227209b41`) ran locally at about 03:36:31–03:36:41 (UTC-5). The compiler is still a debug build. This pass did not edit compiler source and did not commit.

Raw samples: `docs/experiments/m10-sting-baselines-after-vcvars.json`. Median and sample variance below were recomputed from those samples in Python and matched the timer.

Previous Sting medians (same machine, same calendar date, before this change) are from `docs/experiments/m10-sting-baselines.md`. Phase 0 C/Rust/Go numbers were **not** re-run. They are quoted from `docs/experiments/phase-0-baselines.md`.

## Machine

- OS: Microsoft Windows 10 Home, version 10.0.18363, build 18363, 64-bit
- CPU: Intel(R) Core(TM) i3-6100U CPU @ 2.30GHz, 2 cores, 4 logical processors. WMI `MaxClockSpeed` is 2301 MHz. Frequency was not pinned during the run.
- RAM: 12,770,508,800 bytes (11.89 GiB)
- Host: windows, AMD64

## Toolchains

- Timed Sting binary: `C:\Users\Crusher\Desktop\Sting\compiler\target\debug\sting.exe`, **debug** profile, 1,199,104 bytes, last write 2026-12-21 03:31:33. Newer than `compiler/src/link.rs` (03:30:35). No `compiler/target/release/sting.exe` existed.
- Untimed test run, from `compiler/`: `$env:CARGO_BUILD_JOBS="1"; cargo test --jobs 1`. Cargo reported `Finished test profile in 0.11s` (already built). **99 passed, 0 failed, 0 ignored** (lib 44, m2 6, m3 6, m4 10, m5 7, m6 6, m7 5, m8 7, m9 8). Wall clock ~21 s. That run is not a sample.
- Untimed binary build, from `compiler/`: `$env:CARGO_BUILD_JOBS="1"; cargo build --jobs 1`. Cargo reported `Finished dev profile in 0.05s` (already built). That build is not a sample. `cargo test` uses the test profile; this `sting.exe` is the timed binary.
- `cl.exe` is not on `PATH`. On this host, unit test `link::tests::layout_discovers_cl_and_stdint` passed. Sting resolves `cl.exe` and INCLUDE/LIB from the MSVC / Windows SDK directories once per process and invokes `cl.exe` directly. `vcvars64.bat` is a fallback and was not on this compile path.
- Python 3.12.10 ran the timer (`time.perf_counter_ns` + `subprocess.run(..., shell=False)`). It is not a baseline.
- rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).

Phase 0 toolchains, unchanged and not re-timed:

- rustc 1.98.1 (48a229cea 2026-09-01), host `x86_64-pc-windows-msvc`, LLVM 22.1.8
- go version go1.27.1 windows/amd64
- C: Microsoft (R) C/C++ Optimizing Compiler Version 19.44.35228 for x64, MSVC 14.44.35207

## Method

- Timer: Python 3.12 `time.perf_counter_ns` immediately before `subprocess.run` of an `.exe` and after the child is reaped. On this CPython, `perf_counter` reads `QueryPerformanceCounter`. The argument list is a Python list; `shell=False`, so the timed program is started with `CreateProcessW`. `cmd.exe` is not on the timer path. PowerShell `Measure-Command` was not used.
- Sting's compile pipeline on this host runs `cl.exe` directly with INCLUDE/LIB set in the child environment. That inner `cl.exe` is part of the **workload**, not the timer. `vcvars64.bat` is not invoked on each cold compile when layout discovery succeeds.
- `n = 21` measured runs. One warmup is excluded from the median and the variance. The run count is odd, so the median is the 11th value of the sorted sample.
- Variance is the sample variance with Bessel's correction: `sum((x - mean)^2) / (n - 1)`, in nanoseconds squared.
- Compile samples pipe stdout and stderr. Startup samples null stdin, stdout, and stderr.
- Cold compile: each sample writes a distinct `return-sting-{n}.exe`. A stderr line containing `incremental: reused` would abort the series. None of the 21 samples reused.
- Warm compile: one untimed seed compile created the sidecar, then every timed run was required to print `note: incremental: reused`. All 21 samples reused. A miss would not have been labeled warm.
- The warmup binary for each compile series, and the startup binary, were run once untimed and had to exit **42**.

## Programs and flags

Input: `examples/return_42.sting`

```
fn main() -> i32 {
    return 42;
}
```

Copied into the work directory before timing. Command:

`compiler\target\debug\sting.exe return_42.sting -o <out.exe>`

No extra Sting flags. Incremental format observed in the sidecar: `whole-source-v2`, compiler id `0.1.0:whole-source-v2:1199104:14e3b4829c0a27b4`.

Process startup used the already-built `return_42.exe` from a separate untimed compile. Startup time is wall time from spawn through process exit. It includes runtime startup and exit. It is not the kernel's process-creation latency alone.

`dumpbin /dependents` on that startup binary: `KERNEL32.dll`.

Work directory: `%TEMP%\sting-m10-vcvars-measure\work`. Timer: `%TEMP%\sting-m10-vcvars-measure\timer.py` (not in `compiler/` or `harness/`).

## Results

| Workload | Class | Baseline | n | Median | Sample variance | Stddev | Min | Max | Mean | Warmup excluded |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `return_42` compile, Sting cold | compile | sting debug + cl | 21 | 298.282 ms | 661510586596285.8 ns² | 25.720 ms | 277.875 ms | 364.005 ms | 307.455 ms | 360.142 ms |
| `return_42` compile, Sting warm (cache hit) | compile | sting debug reuse | 21 | 22.814 ms | 24102670707285.71 ns² | 4.909 ms | 21.392 ms | 41.287 ms | 25.223 ms | 24.099 ms |
| Process startup, Sting | serial | sting `return_42` | 21 | 10.592 ms | 63298663476.190475 ns² | 0.252 ms | 10.273 ms | 11.162 ms | 10.646 ms | 11.090 ms |

Median nanoseconds: Sting cold compile 298282100, Sting warm compile 22813700, Sting startup 10591800.

Every cold sample was a cache miss. Every warm sample was a cache hit. The warm median is **not** a compile-through-cl.exe time.

The warm sample has a spread: standard deviation 4.909 ms against a 22.814 ms median (max 41.287 ms). The cause of that spread was not isolated. It is not a cold-compile result.

## Versus previous Sting medians (same machine, earlier today)

Previous, before `27cdf8f`, debug `sting.exe`, n=21, from `docs/experiments/m10-sting-baselines.md`:

| Workload | Previous median | New median | New / previous |
|---|---:|---:|---:|
| Cold compile | 3389.157 ms | 298.282 ms | **0.088** |
| Warm reuse | 22.923 ms | 22.814 ms | 0.995 |
| Startup | 11.459 ms | 10.592 ms | 0.924 |

Cold new / previous = 298282100 / 3389156600 = **0.088**. The new cold median is lower by 3090.875 ms (previous / new = 11.362). This is a measured drop in wall time for this 3-line program. The implementer did not claim a speedup; the remasure found one.

Warm and startup are within ordinary run-to-run noise of the previous series. They do not go through `vcvars64.bat` or `cl.exe` on a cache hit / already-built exe.

## Phase 0 medians quoted (not re-run)

Source: `docs/experiments/phase-0-baselines.md`.

| Workload | n | Median | Median ns |
|---|---:|---:|---:|
| Hello compile, Rust | 21 | 602.525 ms | 602525000 |
| Hello compile, Go | 21 | 1271.479 ms | 1271478900 |
| Hello compile, C | 21 | 327.196 ms | 327195800 |
| Process startup, Rust | 21 | 10.390 ms | 10390000 |
| Process startup, Go | 21 | 13.774 ms | 13774500 |
| Process startup, C | 21 | 10.216 ms | 10215600 |

## Ratios (Sting median / Phase 0 median)

Ratio > 1 means Sting took longer. These are measured wall-time ratios, not speedup claims.

Cold compile (sting + direct cl.exe, cache miss):

- vs C compile: 298282100 / 327195800 = **0.912**
- vs Rust compile: 298282100 / 602525000 = **0.495**
- vs Go compile: 298282100 / 1271478900 = **0.235**

The new cold median is **faster** than the Phase 0 Rust median 602.525 ms (ratio 0.495). It is also slightly under the Phase 0 C median 327.196 ms (ratio 0.912). That C comparison is not evidence that Sting's frontend is free: Phase 0 timed `cl.exe` only, with vcvars outside the sample, on a hello-world that prints `hello`, with different `cl` flags, at a different minute, with CPU frequency not pinned.

Warm compile (incremental reuse, no cl.exe):

- vs C compile: 22813700 / 327195800 = **0.070**
- vs Rust compile: 22813700 / 602525000 = **0.038**
- vs Go compile: 22813700 / 1271478900 = **0.018**

The warm ratios compare a cache-hit of a 3-line program to a full hello-world compile of another toolchain. They are recorded because the second Sting run is not a cold compile. They are not evidence that Sting's compiler is faster than rustc, go, or cl.

Process startup (`return_42.exe` vs Phase 0 empty mains):

- vs C `/MT`: 10591800 / 10215600 = **1.037**
- vs Rust `crt-static`: 10591800 / 10390000 = **1.019**
- vs Go cgo off: 10591800 / 13774500 = **0.769**

## Comparison limits

1. Sting currently shells out to `cl.exe` after generating C. The timed cold compile is sting frontend + `cl.exe` (direct, INCLUDE/LIB already resolved in-process). rustc is a different pipeline. Phase 0 C timed `cl.exe` only; vcvars capture was **outside** that sample. Sting no longer pays vcvars on every cold compile on this host.
2. Phase 0 hello programs print `hello`. Sting `return_42` returns 42 and prints nothing. Startup Phase 0 programs were empty `main` with exit 0.
3. The Sting compiler binary is an unoptimized debug build.
4. Incremental reuse is whole-source-v2 of this one file plus a fingerprint of `sting.exe`. It is not function-level incremental and not a 100k-line workload.
5. CPU frequency was not pinned. The same machine and date as Phase 0 and the previous Sting run, but not the same minute.
6. "Once per process" still means once per `sting.exe` invocation. Each cold sample is a new process, so each still does layout discovery. The measured drop is from skipping `vcvars64.bat` / `cmd.exe`, not from sharing MSVC state across compiles.

## Claims

No 10x or 100x speed claim versus rustc is supported as a language-wide result. For this one 3-line program on this debug binary, cold Sting/rustc = 0.495 (Sting faster than the quoted Phase 0 rustc hello compile). That does not make PLAN.md hello-world compile 2.5x vs rustc a general claim: different programs, Sting still uses `cl.exe`, debug `sting.exe`, frequency not pinned.

PLAN.md process-startup 1.5x vs Rust static is not supported (measured Sting/Rust = 1.019, Sting slower). Warm-cache ratios are not a compile-speed result.

The implementer claimed no speedup. The remasure found a cold-compile wall-time drop versus 3389.157 ms (ratio 0.088). That is a measured change for this workload, not a claimed 10x language result.

## Samples (nanoseconds)

`return_42` compile, Sting cold:

`316752500, 282052200, 297795000, 346890300, 277874800, 291851200, 295320100, 315594100, 298282100, 292173500, 279011400, 357987500, 364004600, 317869800, 287055800, 336656900, 322536800, 297688800, 300884800, 278521400, 299745400`

`return_42` compile, Sting warm (all reused):

`24241800, 21427600, 21738400, 22467900, 21392500, 21925500, 27563700, 31232500, 32733400, 41287100, 28085000, 22603100, 24799100, 25996500, 22813700, 22051500, 21867500, 21779000, 26269100, 22150500, 25251600`

Process startup, Sting:

`10823700, 10522900, 11033300, 10631000, 10638100, 10674000, 11161900, 10702600, 10952800, 10591800, 10475800, 10351400, 11061000, 10564000, 10555800, 10329500, 10406500, 10402000, 10577600, 10273200, 10841400`
