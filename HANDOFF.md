# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M11 passed (2026-12-21). M9 generics/traits/comptime remain provisional
(D6 open). M10 was an MSVC driver fix (vcvars not reloaded per compile);
remeasured cold compile is overhead removal, not a 10x language result.
M11 is a **minimal** contract checker: `requires` / `ensures` on functions,
compile-time check of constant calls, runtime `exit(1)` otherwise. It is not
Lean, SMT, or dependent types.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\contract_abs.sting -o ..\contract_abs.exe
..\contract_abs.exe; echo $LASTEXITCODE
```

Expected: tests all pass (106); `contract_abs` exits **7**;
`contract_runtime_fail` exits **1**.

CLI: `sting [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`.

## Next task

Do **not** start std.net, a GC, SMT, or a backend swap unless the owner
unblocks them. D3 and D6 are open. Do not add more performance work unless
asked. Do not declare the generics model final.

Reasonable next language work, only if the owner asks:

1. `&mut T`, or field assignment.
2. Enum variant payloads / tuples.
3. A larger traits or comptime slice.
4. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/check.rs` | Types, moves, FFI, generics, traits, comptime, contracts |
| `compiler/src/link.rs` | MSVC once-per-process; direct `cl.exe` |
| `compiler/tests/m11.rs` | Passing contract, const fail, runtime abort |
| `examples/contract_abs.sting` | Exit 7 |
| `examples/contract_runtime_fail.sting` | Runtime `requires` abort |
| `compiler/tests/fail/contract_const.sting` | Compile-time `requires` fail |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
