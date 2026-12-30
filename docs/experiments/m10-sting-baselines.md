# M10 Sting baselines

Date: 2026-12-21. Official Sting measurement ran locally at about 03:20–03:22 (UTC-5). The compiler was not optimized for this run.

Raw samples: `docs/experiments/m10-sting-baselines.json`. Median and sample variance below were recomputed from those samples in Python and matched the timer.

Phase 0 C/Rust/Go numbers were **not** re-run. They are quoted from `docs/experiments/phase-0-baselines.md` (raw: `docs/experiments/phase-0-baselines.json`), same machine, same calendar date, official run 01:43:53–01:44:55 local time.

## Machine

- OS: Microsoft Windows 10 Home, version 10.0.18363, build 18363, 64-bit
- CPU: Intel(R) Core(TM) i3-6100U CPU @ 2.30GHz, 2 cores, 4 logical processors. WMI `MaxClockSpeed` is 2301 MHz. Frequency was not pinned during the run.
- RAM: 12,770,508,800 bytes (11.89 GiB)
- Host: windows, AMD64

## Toolchains

- Timed Sting binary: `C:\Users\Crusher\Desktop\Sting\compiler\target\debug\sting.exe`, **debug** profile, 1,113,088 bytes, last write 2026-12-21 03:13:34. No `compiler/target/release/sting.exe` existed.
- Untimed build, from `compiler/`: `$env:CARGO_BUILD_JOBS="1"; cargo build --jobs 1`. Cargo reported `Finished dev profile in 0.04s` (already built). That build is not a sample.
- Sting still invokes MSVC to emit the exe. `cl.exe` is not on `PATH`. Sting loads `vcvars64.bat` itself on each cold compile.
- Python 3.12.10 ran the timer (`time.perf_counter_ns` + `subprocess.run(..., shell=False)`). It is not a baseline.

Phase 0 toolchains, unchanged and not re-timed:

- rustc 1.98.1 (48a229cea 2026-09-01), host `x86_64-pc-windows-msvc`, LLVM 22.1.8
- go version go1.27.1 windows/amd64
- C: Microsoft (R) C/C++ Optimizing Compiler Version 19.44.35228 for x64, MSVC 14.44.35207

## Method

- Timer: Python 3.12 `time.perf_counter_ns` immediately before `subprocess.run` of an `.exe` and after the child is reaped. On this CPython, `perf_counter` reads `QueryPerformanceCounter`. The argument list is a Python list; `shell=False`, so the timed program is started with `CreateProcessW`. `cmd.exe` is not on the timer path. PowerShell `Measure-Command` was not used.
- Sting's own compile pipeline still runs `cmd.exe` / `vcvars64.bat` / `cl.exe` inside the timed `sting.exe` process. That inner shell is part of the **workload**, not the timer.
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

No extra Sting flags. Incremental format observed in the sidecar: `whole-source-v2`, compiler id `0.1.0:whole-source-v2:1113088:872c168b98f6e394`.

Process startup used the already-built `return_42.exe` from a separate untimed compile. Startup time is wall time from spawn through process exit. It includes runtime startup and exit. It is not the kernel's process-creation latency alone.

`dumpbin /dependents` on that startup binary: `KERNEL32.dll`.

Work directory: `%TEMP%\sting-m10-measure\work`. Timer: `%TEMP%\sting-m10-measure\timer.py` (not in `compiler/` or `harness/`).

## Results

| Workload | Class | Baseline | n | Median | Sample variance | Stddev | Min | Max | Mean | Warmup excluded |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `return_42` compile, Sting cold | compile | sting debug + cl | 21 | 3389.157 ms | 22391142440441904 ns² | 149.637 ms | 3309.687 ms | 3852.127 ms | 3450.859 ms | 3796.784 ms |
| `return_42` compile, Sting warm (cache hit) | compile | sting debug reuse | 21 | 22.923 ms | 2618254529142.857 ns² | 1.618 ms | 21.040 ms | 26.473 ms | 23.050 ms | 26.773 ms |
| Process startup, Sting | serial | sting `return_42` | 21 | 11.459 ms | 7804983740476.19 ns² | 2.794 ms | 10.343 ms | 22.633 ms | 12.402 ms | 22.777 ms |

Median nanoseconds: Sting cold compile 3389156600, Sting warm compile 22923300, Sting startup 11459000.

Every cold sample was a cache miss. Every warm sample was a cache hit. The warm median is **not** a compile-through-cl.exe time.

The startup sample has a spread: standard deviation 2.794 ms against an 11.459 ms median (max 22.633 ms). The cause of that spread was not isolated.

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

Cold compile (sting + vcvars + cl, cache miss):

- vs C compile: 3389156600 / 327195800 = **10.358**
- vs Rust compile: 3389156600 / 602525000 = **5.625**
- vs Go compile: 3389156600 / 1271478900 = **2.666**

Warm compile (incremental reuse, no cl.exe):

- vs C compile: 22923300 / 327195800 = **0.070**
- vs Rust compile: 22923300 / 602525000 = **0.038**
- vs Go compile: 22923300 / 1271478900 = **0.018**

The warm ratios compare a cache-hit of a 3-line program to a full hello-world compile of another toolchain. They are recorded because the second Sting run is not a cold compile. They are not evidence that Sting's compiler is faster than rustc, go, or cl.

Process startup (`return_42.exe` vs Phase 0 empty mains):

- vs C `/MT`: 11459000 / 10215600 = **1.122**
- vs Rust `crt-static`: 11459000 / 10390000 = **1.103**
- vs Go cgo off: 11459000 / 13774500 = **0.832**

## Comparison limits

1. Sting currently shells out to `cl.exe` after generating C. The timed cold compile is sting frontend + `cmd.exe` + `vcvars64.bat` + `cl.exe`. rustc is a different pipeline. Phase 0 C timed `cl.exe` only; vcvars capture was **outside** that sample. Sting pays vcvars on every cold compile.
2. Phase 0 hello programs print `hello`. Sting `return_42` returns 42 and prints nothing. Startup Phase 0 programs were empty `main` with exit 0.
3. The Sting compiler binary is an unoptimized debug build.
4. Incremental reuse is whole-source-v2 of this one file plus a fingerprint of `sting.exe`. It is not function-level incremental and not a 100k-line workload.
5. CPU frequency was not pinned. The same machine and date as Phase 0, but not the same minute.

## Claims

No 10x or 100x speed claim is supported. PLAN.md hello-world compile 2.5x vs rustc is not supported (measured cold Sting/rustc = 5.625, Sting slower). PLAN.md process-startup 1.5x vs Rust static is not supported (measured Sting/Rust = 1.103, Sting slower). Warm-cache ratios are not a compile-speed result.

## Samples (nanoseconds)

`return_42` compile, Sting cold:

`3453792200, 3418114400, 3360661500, 3390627800, 3316957900, 3434867200, 3372781700, 3333765400, 3309686900, 3353200000, 3326119200, 3587805600, 3389156600, 3339077400, 3365446600, 3378882100, 3621788300, 3852126500, 3609501100, 3510460600, 3743219800`

`return_42` compile, Sting warm (all reused):

`24354700, 23403000, 26473100, 25669600, 25280500, 22080300, 24265700, 23730000, 21670300, 21606600, 21583100, 21221700, 24405300, 22923300, 23290600, 21703100, 21848200, 24231200, 21693600, 21040100, 21574500`

Process startup, Sting:

`13243500, 11022500, 13318100, 16717800, 13002700, 12210100, 11642000, 11286400, 12988200, 13432200, 22632600, 12182600, 10841600, 10342800, 10777500, 10945800, 10393100, 10428000, 10473600, 11459000, 11094300`
