# Phase 0 baselines

Date: 2026-12-21. Official run started 01:43:53 and finished 01:44:55 local time (UTC-5).

Raw samples: `docs/experiments/phase-0-baselines.json`. Median and sample variance below were recomputed from those samples in Python. The recomputation matched the harness.

## Machine

- OS: Microsoft Windows 10 Home, version 10.0.18363, build 18363, 64-bit
- CPU: Intel(R) Core(TM) i3-6100U CPU @ 2.30GHz, 2 cores, 4 logical processors. WMI `MaxClockSpeed` is 2301 MHz. Frequency was not pinned during the run.
- RAM: 12,770,508,800 bytes (11.89 GiB)
- Host triple from the harness: windows, x86_64

## Toolchains

- rustc 1.98.1 (48a229cea 2026-09-01), host `x86_64-pc-windows-msvc`, LLVM 22.1.8. Timed binary: `C:\Users\Crusher\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe`. The `PATH` entry `C:\Users\Crusher\.cargo\bin\rustc.exe` is the rustup proxy and was not the timed compiler.
- go version go1.27.1 windows/amd64, `C:\Program Files\Go\bin\go.exe`
- C: Microsoft (R) C/C++ Optimizing Compiler Version 19.44.35228 for x64, `cl.exe` from MSVC 14.44.35207 under Visual Studio Build Tools 2022
- Python 3.12.10 is installed and was used only to recompute statistics. It is not a baseline.

## Missing toolchains

- `cl` is not on `PATH`
- `clang` is not on `PATH`
- `gcc` is not on `PATH`
- `zig` is not on `PATH`
- `vswhere` is not on `PATH`, but it is installed at `C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe` and found `cl.exe`

C was measured. clang, gcc, and zig were not available to measure.

## Method

- Timer: `std::time::Instant` in the parent process, immediately before `std::process::Command` and after the child is reaped. On this rustc, `Instant` reads `QueryPerformanceCounter`.
- The timed program is always an `.exe`. Rust's Windows `Command` starts that program with `CreateProcessW`. `cmd.exe` ran once, untimed, to capture the MSVC environment for `cl`.
- `n = 21` measured runs. One warmup is excluded from the median and the variance. The run count is odd, so the median is the 11th value of the sorted sample.
- Variance is the sample variance with Bessel's correction: `sum((x - mean)^2) / (n - 1)`, in nanoseconds squared.
- Workloads ran sequentially. No shell timer was used for these numbers.
- Compile samples pipe stdout and stderr. Startup samples null stdin, stdout, and stderr.
- An earlier attempt on this date aborted on rust sample 19 with `LNK1104: cannot open file 'hello-rs.exe'`. That attempt wrote no official JSON and its partial times are not published. The published run writes a distinct output file for each compile sample.

## Programs and flags

Hello-world compile inputs print `hello`:

- Rust: `harness/fixtures/hello.rs`, `rustc -Cincremental=off -Copt-level=0 -o hello-rs-{n}.exe hello.rs`. Other rustc flags are compiler defaults.
- Go: `harness/fixtures/hello.go`, `go build -o hello-go-{n}.exe .`. Before each timed build the source is rewritten with a `// nonce` comment so the main package misses the build cache. Standard library packages stay in `GOCACHE` (`C:\Users\Crusher\AppData\Local\go-build`). Child environment: `CGO_ENABLED=0`, `GOTOOLCHAIN=local`. Before those overrides, `go env` reported `CGO_ENABLED=0`, empty `GOFLAGS`, `GOTOOLCHAIN=auto`, and empty `GO111MODULE`.
- C: `harness/fixtures/hello.c`, `cl /nologo /Od /MT /TC /Fd:hello-c-{n}.pdb /Fo:hello-c-{n}.obj /Fe:hello-c-{n}.exe hello.c`, with the environment from `vcvars64.bat`.

Process startup inputs are empty `main` programs, built once before the startup samples:

- Rust: `rustc -Cincremental=off -Copt-level=0 -Ctarget-feature=+crt-static -o empty-rs.exe empty.rs`
- Go: `go build -o empty-go.exe .` with `CGO_ENABLED=0` and `GOTOOLCHAIN=local`
- C: `cl /nologo /Od /MT /TC /Fd:empty-c.pdb /Fo:empty-c.obj /Fe:empty-c.exe empty.c`

Startup time is wall time from spawn through process exit of that empty program. It includes runtime startup and exit. It is not the kernel's process-creation latency alone.

`dumpbin /dependents` on the startup binaries from this run:

- `empty-rs.exe`: `api-ms-win-core-synch-l1-2-0.dll`, `KERNEL32.dll`, `ntdll.dll`. No `VCRUNTIME` or `MSVCRT`.
- `empty-go.exe`: `kernel32.dll`
- `empty-c.exe`: `KERNEL32.dll`

## Results

| Workload | Class | Baseline | n | Median | Sample variance | Stddev | Min | Max | Mean | Warmup excluded |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Hello compile, Rust | compile | rustc | 21 | 602.525 ms | 57951568966103896 ns² | 240.731 ms | 441.749 ms | 1238.903 ms | 691.281 ms | 439.251 ms |
| Hello compile, Go | compile | go | 21 | 1271.479 ms | 10288485501862476 ns² | 101.432 ms | 1194.817 ms | 1602.045 ms | 1295.483 ms | 1083.926 ms |
| Hello compile, C | compile | cl | 21 | 327.196 ms | 3918260621718333.5 ns² | 62.596 ms | 274.068 ms | 504.428 ms | 351.770 ms | 315.372 ms |
| Process startup, Rust | serial | rustc `crt-static` | 21 | 10.390 ms | 978994761285.714 ns² | 0.989 ms | 9.813 ms | 13.472 ms | 10.643 ms | 10.089 ms |
| Process startup, Go | serial | go, cgo off | 21 | 13.774 ms | 620486210619.048 ns² | 0.788 ms | 13.024 ms | 16.699 ms | 13.940 ms | 14.417 ms |
| Process startup, C | serial | cl `/MT` | 21 | 10.216 ms | 91198882476.190 ns² | 0.302 ms | 9.713 ms | 10.964 ms | 10.236 ms | 10.282 ms |

Median nanoseconds: Rust compile 602525000, Go compile 1271478900, C compile 327195800, Rust startup 10390000, Go startup 13774500, C startup 10215600.

The Rust compile sample has a large spread: standard deviation 240.731 ms against a 602.525 ms median. The cause of that spread was not isolated.

## Samples (nanoseconds)

Hello compile, Rust:

`456004700, 819918400, 868676200, 931299900, 521343000, 502191100, 1025338300, 806499900, 1238902600, 497075300, 441749300, 699906000, 546647900, 602525000, 607933600, 510233400, 500208300, 453850700, 598900100, 1179520900, 708182900`

Hello compile, Go:

`1249022100, 1304628800, 1274371400, 1537465800, 1224429400, 1242059100, 1304336400, 1263919600, 1194816800, 1370579700, 1602044600, 1253166900, 1232309400, 1323334900, 1284534800, 1271478900, 1316203500, 1293348900, 1209270400, 1201690200, 1252140600`

Hello compile, C:

`277843100, 357115000, 448277400, 316659500, 293747800, 504428100, 459061700, 324008800, 359496500, 389725800, 343482500, 385195100, 322046000, 379830600, 304167300, 305390300, 309207900, 327195800, 297695800, 274068400, 408519600`

Process startup, Rust:

`10027000, 10396000, 10713800, 13472200, 13458800, 10666800, 10106400, 9973200, 10417100, 10440300, 10297200, 10547900, 10390000, 10125800, 9886800, 10270500, 9813000, 11070900, 10378500, 10186300, 10868400`

Process startup, Go:

`14200500, 13741900, 14423000, 13856100, 14523900, 13781400, 13774500, 14305400, 13701500, 13291600, 13052000, 13660300, 14095100, 16698600, 13024000, 13722800, 13391100, 13430500, 14722000, 13249600, 14088300`

Process startup, C:

`10869500, 10264400, 10457800, 10328700, 10340300, 10107000, 10010500, 10074700, 9712700, 10215600, 10515900, 10180900, 10258300, 10159400, 10174100, 10049400, 10284800, 9719000, 10964400, 9995500, 10266700`

## Phase 0 test

Passed. The harness reproduced C, Rust, and Go hello-world compile and process-startup baselines with in-process native timing, median of 21 runs, and sample variance. Shell timing was not used for these numbers.
