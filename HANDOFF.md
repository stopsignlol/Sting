# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M8 passed. M9 is **partial** (2026-12-21): generic `fn` / `struct` with
required turbofish, monomorphized to C. D6 is open; this is not the final
generics model. `trait` and `comptime` are rejected. Incremental cache keys
include the running compiler binary's bytes.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\generic_id.sting -o ..\generic_id.exe
..\generic_id.exe; echo $LASTEXITCODE
```

Expected: tests all pass (91); last command prints **10**.

CLI: `sting [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`.

## Next task

Do **not** start std.net, contracts, a GC, or a backend swap unless the owner
unblocks them. D3 and D6 are open.

Reasonable next language work, only if the owner asks:

1. `&mut T`, or field assignment.
2. Enum variant payloads / tuples.
3. Traits / comptime, only as a real implementation (do not ignore the syntax).
4. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/inc.rs` | Whole-source cache; compiler binary fingerprint |
| `compiler/src/check.rs` | Types, moves, FFI, generic instantiation |
| `compiler/tests/m9.rs` | `id<T>` + Wrapper; missing/wrong type args; trait/comptime |
| `examples/generic_id.sting` | Exit 10 |
| `compiler/tests/m8.rs` | JSON, fmt, inc hit/miss including compiler identity |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`.
