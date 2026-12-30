# Phase 0 prior art: benchmark harness

Phase 0 needs a native timer for hello-world compile time and process startup on C, Rust, and Go. Section 15 requires the timer to run in-process, with no shell in the measured path, a median of at least 21 runs, and variance reported. This survey was checked against the current project sources on 2026-12-21.

| Candidate | Licence | Verdict |
|---|---|---|
| [Criterion.rs](https://github.com/criterion-rs/criterion.rs) 0.8.2 | Apache-2.0 OR MIT | Borrow the idea |
| [Google Benchmark](https://github.com/google/benchmark) | Apache-2.0 | Borrow the idea |
| Native `QueryPerformanceCounter` / `std::time::Instant` harness | OS API; Rust std is MIT OR Apache-2.0 | Build |
| [Hyperfine](https://github.com/sharkdp/hyperfine) 2.0.0 | MIT OR Apache-2.0 | Ignore as the official timer |

Reading these sources for ideas is safe. None of them is GPL. No code from them is copied into the harness.

## Criterion.rs

- **Licence.** `Cargo.toml` on `criterion-rs/criterion.rs` declares `Apache-2.0 OR MIT`. The README says the same dual licence. GitHub's API reports Apache-2.0 as the detected licence; the project files are the declaration used here. Safe to study and reimplement.
- **Maintenance.** The old `bheisler/criterion.rs` README says development moved to the `criterion-rs` organization. That repository's last push, from the GitHub API on 2026-12-21, was 2026-12-07. `Cargo.toml` version is 0.8.2.
- **Dependency weight.** Default features are `rayon`, `plotters`, `cargo_bench_support`, and `alloca`. Direct dependencies also include `criterion-plot`, `serde_json`, `clap`, `regex`, `ciborium`, `tinytemplate`, and `walkdir`. The README still tells users to install gnuplot for plots. That is a large graph for a timing loop.
- **What it got right.** The README benchmark is an in-process `iter` loop. `std::hint::black_box` stops the optimizer from deleting the work. The published result is a confidence interval, and the sample output counts mild and severe outliers. The `alloca` feature comment says it randomizes memory layout to reduce alignment and cache bias. The useful rule for Phase 0 is the same one: do not publish a single run; publish a center and a spread over many samples.
- **What it got wrong.** It times a Rust closure inside the benchmark process. It does not spawn `rustc`, `go`, or `cl` and wait for the child. Pulling it in would add the default crate graph and still leave the process-timing loop unwritten.
- **Verdict.** Borrow the idea. Do not bind. A hello-world compile is one child process per sample, not an in-process microbenchmark.

## Google Benchmark

- **Licence.** The repository `LICENSE` file is the Apache License 2.0. GitHub's API agrees. Safe to study and reimplement.
- **Maintenance.** GitHub API `pushed_at` on 2026-12-21 was 2026-12-14. Not archived.
- **Dependency weight.** A C++ library built with CMake. It needs a C++ toolchain. This machine has MSVC Build Tools, so it could be built, but the library is still the wrong weight for one wall-clock loop.
- **What it got right.** `src/benchmark_register.cc` registers mean, median, stddev, and coefficient of variation. `Repetitions` runs the benchmark more than once and reports those statistics. `UseManualTime` plus `SetIterationTime` lets the caller supply the duration of one operation. `UseRealTime` switches the reported time from CPU time to wall clock. `ChronoClockNow` in `src/timers.h` uses `std::chrono::steady_clock` or `high_resolution_clock`. Those are the mechanisms worth copying: repeat, time the wall clock, report median and spread.
- **What it got wrong.** The user guide says that without `UseRealTime`, CPU time is used by default. On Windows, `ThreadCPUUsage` in `src/timers.cc` calls `GetThreadTimes`, which measures the calling thread, not the wall time of a child compiler. The cycle clock in `src/cycleclock.h` is `rdtsc`, and that header says the counter is not guaranteed to run at a constant rate or to stay synchronized across CPUs. A laptop that changes frequency cannot treat cycles as compile wall time. The iteration loop also assumes the work can be repeated inside the process until a minimum time has passed.
- **Verdict.** Borrow the idea. Do not bind. The harness will use wall time, a fixed odd sample, and a median plus sample variance. It will not use the default CPU timer or `rdtsc`.

## Native QueryPerformanceCounter / clock harness

- **Licence.** `QueryPerformanceCounter` and `QueryPerformanceFrequency` are Windows APIs. No third-party source is required. This harness calls them only through Rust's standard library. Rust is MIT OR Apache-2.0. The harness copies no standard-library source.
- **Dependency weight.** One Rust binary, standard library only. No crates.
- **What it got right.** In rustc 1.98.1, commit `48a229ceaefd4985c50990b14116b6d856af0985`, `Instant::now` in `library/std/src/sys/time/windows.rs` reads `perf_counter::now` and `perf_counter::frequency`. Those functions in `library/std/src/sys/pal/windows/time.rs` call `QueryPerformanceCounter` and `QueryPerformanceFrequency`. The clock is monotonic. `std::process::Command` on the same compiler, in `library/std/src/sys/process/windows.rs`, starts an ordinary program with `CreateProcessW`. It rewrites the launch through `cmd.exe` only when the program is a `.bat` or `.cmd` file. Timing an `.exe` with `Command` therefore keeps the shell out of the measured path. The parent records `Instant` immediately before the spawn and after the child has been waited on.
- **What it got wrong.** A raw counter is one duration. It has no median, no variance, and no warmup. Wall time includes scheduling, antivirus, and other load on the machine. That is the user-visible cost, and it is noisy. Process startup is short enough that the noise is a large fraction of the median, so the spread has to be published with the median. The harness also does not subtract a shell-startup estimate, because there is no shell to subtract.
- **Verdict.** Build. This is the official timer. Borrow warmup-then-sample from the tools above, and borrow the median and dispersion report. Do not add Criterion, Google Benchmark, or Hyperfine as a dependency.

## Hyperfine

- **Licence.** `Cargo.toml` version 2.0.0 declares `MIT OR Apache-2.0`. GitHub's API reports Apache-2.0 as the detected licence. Safe to study. Not a copy source for this harness.
- **Maintenance.** GitHub API `pushed_at` on 2026-12-21 was 2026-11-01. Not archived. Hyperfine is not installed on this machine.
- **Dependency weight.** A separate binary. Direct dependencies include `clap`, `serde_json`, `indicatif`, `uom`, `rust_decimal`, and, on Windows, `windows-sys`. Using it would mean installing or vendoring that binary.
- **What it got right.** The README says warmup runs exist, and `--runs` sets an exact sample count. Version 2.0.0 runs the benchmarked command directly by default (`--shell=none`), which avoids shell startup for a plain executable.
- **What it got wrong.** `-S` / `--shell=default` runs the command through `cmd.exe /C` on Windows and subtracts a measured shell-startup time. That subtraction is an estimate, and the shell is still in the path. `--setup`, `--prepare`, `--conclude`, and `--cleanup` always run through a shell, even when the benchmarked command does not. The command is a string split with shell-like quoting, not an argv vector the parent owns. Before 2.0, the shell was the default. Official Sting numbers cannot come from this tool.
- **Verdict.** Ignore as the official timer. The warmup and fixed-run ideas are already taken. Do not install it for the Phase 0 numbers.

## Test plan

1. The harness self-tests the median and the sample variance against closed-form samples before any compiler runs. Median of `0..=10` is `5`. Sample variance of `1..=11` is `11`. An even sample count is rejected, so the median is one observed sample.
2. The official run measures hello-world compile and empty-main process startup for Rust and Go, and for C when `cl`, `clang`, `gcc`, `zig cc`, or `vswhere` finds a compiler. Each workload uses one excluded warmup and then 21 measured runs. The timer is `std::time::Instant` in the parent. The timed program is an `.exe`. `cmd.exe` may run once, untimed, only to capture the MSVC environment for `cl`.
3. Compile and startup are separate workloads. Compile times the compiler process. Startup times a previously built empty program from spawn through exit, with standard I/O nulled. The hello program that prints is the compile input, not the startup input.
4. Every sample is saved. Median and sample variance are recomputed from those samples outside the timing path. A mismatch invalidates the run.
5. Criterion and Google Benchmark are not run as acceptance timers. They time in-process work, and Google Benchmark defaults to CPU time. The comparison is that this harness publishes the statistics those tools exist to produce, on the actual compiler and process, with a native wall clock and no shell.
6. Hyperfine is not an acceptance check and is not the official timer.
