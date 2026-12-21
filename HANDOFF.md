# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M9 passed (2026-12-21). M9 is a **provisional** slice: generic `fn` /
`struct` with required turbofish, one trait with one method plus one impl and
a bound/method call, and `comptime(expr)` folded to an `i32` runtime constant.
D6 is open; this is not the final generics or traits model. Incremental cache
keys are `whole-source-v2` plus the running compiler binary's bytes.

M10 measurement (debug `sting.exe`, n=21) found cold compile of
`return_42.sting` slower than Phase 0 `cl.exe`. Cause in the driver: every
cold compile wrote a temp `.bat` that `call`ed `vcvars64.bat` then `cl.exe`.
The driver now resolves `cl.exe` and INCLUDE/LIB **once per process** from the
MSVC / Windows SDK directories and runs `cl.exe` directly. Do not treat that
as a measured speedup; a separate pass will time it.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\generic_id.sting -o ..\generic_id.exe
..\generic_id.exe; echo $LASTEXITCODE
cargo run --jobs 1 -- ..\examples\trait_answer.sting -o ..\trait_answer.exe
..\trait_answer.exe; echo $LASTEXITCODE
cargo run --jobs 1 -- ..\examples\comptime_int.sting -o ..\comptime_int.exe
..\comptime_int.exe; echo $LASTEXITCODE
```

Expected: tests all pass (99); exits **10**, **11**, **14**.

CLI: `sting [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`.

## Next task

Do **not** start std.net, contracts, a GC, or a backend swap unless the owner
unblocks them. D3 and D6 are open. Do not declare the generics model final.

Reasonable next language work, only if the owner asks:

1. `&mut T`, or field assignment.
2. Enum variant payloads / tuples.
3. A larger traits or comptime slice (this one is one method / integer fold).
4. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/link.rs` | MSVC once-per-process; direct `cl.exe` |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |
| `compiler/src/check.rs` | Types, moves, FFI, generic inst, one trait, comptime fold |
| `compiler/tests/m9.rs` | `id<T>` + Wrapper; trait+bound; comptime; negatives |
| `examples/generic_id.sting` | Exit 10 |
| `examples/trait_answer.sting` | Exit 11 |
| `examples/comptime_int.sting` | Exit 14 |
| `compiler/tests/m8.rs` | JSON, fmt, inc hit/miss including compiler identity |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
