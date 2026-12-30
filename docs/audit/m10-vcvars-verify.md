# M10 vcvars / direct cl.exe independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `27cdf8f` (`27cdf8fe892f122f6abff5b0cb08e0d227209b41`) `Resolve MSVC once per process and invoke cl.exe directly.`
This pass did not commit. No compiler source was edited. Owned writes: this file, `docs/experiments/m10-sting-baselines-after-vcvars.md`, `docs/experiments/m10-sting-baselines-after-vcvars.json`, and an appended section of `BENCHMARKS.md`. Previous BENCHMARKS numbers were not deleted.

**Verdict: implementer claims verified. Independent remasure found a cold-compile drop that the implementer did not claim.**

Implementer claims and this pass:

| Claim | Result |
|---|---|
| `cl.exe` and INCLUDE/LIB resolved once per process | Confirmed in `compiler/src/link.rs`: `OnceLock<Result<Msvc, String>>`, `msvc()` via `get_or_init(discover_msvc)` |
| `vcvars64.bat` is only a fallback | Confirmed. `compile_c_to_exe` runs `Command::new(&msvc.cl)` with INCLUDE/LIB/PATH. `capture_vcvars_once` runs only if `discover_msvc_layout` fails. Unit test `layout_discovers_cl_and_stdint` passed, so this host uses the layout path |
| `cargo test --jobs 1`: 99 passed | **99 passed, 0 failed, 0 ignored** |
| git `27cdf8f` | `git log -1 --oneline` is exactly that commit |
| no speedup claimed | HANDOFF.md says not to treat the change as a measured speedup. This pass still timed it |

Previous cold median 3389.157 ms → new **298.282 ms**. Ratio new/previous = **0.088**. The new median is lower by 3090.875 ms. It is **faster** than the Phase 0 Rust median 602.525 ms (ratio 0.495), not slower.

---

## 1. Source inspection (`link.rs`)

Files read: `compiler/src/link.rs` (full), `compiler/src/lib.rs` (call site), `HANDOFF.md`, `KNOWN_ISSUES.md`, `docs/experiments/m10-sting-baselines.md`, `docs/experiments/m10-sting-baselines.json`, `BENCHMARKS.md`, `examples/return_42.sting`. `PLAN.md` was not edited. `compiler/` source was not edited.

Cold path `compile_c_to_exe`:

1. `msvc()?` loads a process-wide `OnceLock`.
2. `discover_msvc` tries `discover_msvc_layout()` first (filesystem locate of Hostx64 `cl.exe`, `stdint.h`, `libcmt.lib`, Windows SDK ucrt/um/shared). It does not run `vcvars64.bat`.
3. Only on layout failure does it call `capture_vcvars_once()`, which writes a helper bat, runs `cmd /d /c`, and keeps INCLUDE/LIB/PATH.
4. Each compile then `Command::new(&msvc.cl)` with `/nologo /std:c11 /TC /Fe /Fo`. No bat is written on this path.

This is not the old behavior. The pre-change driver wrote a temp `.bat` that `call`ed `vcvars64.bat` then `cl.exe` on every cold compile (`git show 27cdf8f` removes that `Command::new("cmd")` from `compile_c_to_exe`).

It does **not** still call vcvars every compile. On this host the fallback is unused.

Limitation of the inspection: this pass did not attach a process monitor. Evidence that vcvars was not used is the source, the passing layout unit test, and the absence of `%TEMP%\sting-vcvars-*` after a successful compile. Each timed cold sample is still a new process, so layout discovery still runs once per CLI invocation. That is cheap next to vcvars.

`lib.rs` still does `link::compile_c_to_exe(&c, out_exe)?` after C emit. Incremental hits never reach that function (warm series required `note: incremental: reused`).

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.11s (crate already built). Wall clock for the run was ~21 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **44** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 99 passed, 0 failed.** Matches the implementer claim. The extra lib test versus the earlier 98 is `link::tests::layout_discovers_cl_and_stdint`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Then:

```
$env:CARGO_BUILD_JOBS = "1"
cargo build --jobs 1
```

Finished `dev` profile in 0.05s (already built). Timed binary is `compiler\target\debug\sting.exe` (1,199,104 bytes), not a test-profile dep exe.

---

## 3. Functional compile

```
compiler\target\debug\sting.exe examples\return_42.sting -o %TEMP%\sting-m10-vcvars-verify\return_42.exe
```

Sting exit 0. Running the produced exe: exit **42**. No `sting-vcvars-*` leftover under `%TEMP%`.

---

## 4. Remeasure (same rules as `docs/experiments/m10-sting-baselines.md`)

Timer: Python 3.12.10, `time.perf_counter_ns`, `subprocess.run` list + `shell=False`. `n = 21`, one warmup excluded, sample variance with Bessel's correction. Cold: distinct `-o`, abort on `incremental: reused`. Warm: seed then require reuse. No `cmd.exe` on the timer path.

Full samples: `docs/experiments/m10-sting-baselines-after-vcvars.md` and `.json`. Stats recomputed independently from the sample arrays; they matched the timer.

| Workload | Previous (n=21) | New (n=21) | New / previous |
|---|---:|---:|---:|
| Cold compile | 3389.157 ms | **298.282 ms** | **0.088** |
| Warm reuse | 22.923 ms | 22.814 ms | 0.995 |
| Startup | 11.459 ms | 10.592 ms | 0.924 |

Cold new/previous = 298282100 / 3389156600 = 0.088. Lower by 3090.875 ms.

Versus Phase 0 Rust compile median 602.525 ms: 298282100 / 602525000 = **0.495**. New cold Sting is **faster** than that quoted rustc hello compile, not slower.

Versus Phase 0 C 327.196 ms: ratio **0.912**. Versus Go 1271.479 ms: ratio **0.235**. Those C/Go numbers were not re-run. The C comparison is sting+cl versus cl-only with vcvars outside the sample.

Warm and startup did not move in a way that needs the vcvars change as an explanation. Warm is incremental reuse (no cl). One warm sample was 41.287 ms; median stayed ~23 ms.

---

## 5. Defects

None that contradict the implementer.

Observed, not claim-failures:

1. Debug `sting.exe` only. No release binary.
2. CPU frequency not pinned. Same machine and date as 3389.157 ms and as Phase 0, different minute.
3. Each cold sample is a new process, so "once per process" is once per compile for the CLI. The saving is skipping vcvars, not amortizing across compiles.
4. Warm max 41.287 ms (stddev 4.909 ms). All 21 still reused. Not labeled as a cold result.
5. Host `LNK4044` on the Rust link of `sting.exe` itself. Pre-existing.
6. No process-monitor proof that `cmd.exe` was absent from the sting child tree. Source + layout test + no `sting-vcvars-*` leftovers.
7. Nested `cmd.exe /C call "path with spaces"` quoting remains broken per `KNOWN_ISSUES.md`. The compile path no longer relies on it.
8. `PLAN.md` was not re-opened. A 0.495 ratio versus a quoted rustc hello compile of a different program is not a language-wide 2.5x claim.

---

## 6. Git

```
27cdf8f Resolve MSVC once per process and invoke cl.exe directly.
```

No commit from this pass.
