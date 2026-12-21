# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M5 passed on 2026-12-21. `sting` compiles a Rust-like subset (functions,
control flow, structs, unit enums, `match`, arrays, slices, modules) to a native
Windows exe by emitting C and invoking `cl.exe`. The checker rejects type
errors, including slice returns, with `file:line:col` and does not invoke
`cl.exe` for those programs.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\struct_point.sting -o ..\struct_point.exe
..\struct_point.exe; echo $LASTEXITCODE
```

Expected: tests all pass (48); last command prints `7`.

CLI shape: `sting <input.sting> -o <output.exe>`.

`mod util;` loads `util.sting` next to the file that contains the `mod` item.

## Next task

Do **not** start ownership/borrowing (M6), generics (M9), a stdlib, net, or
proof unless the owner unblocks them. Do not swap the C backend unless asked.

Reasonable next language work, only if the owner asks:

1. Enum variant payloads / tuples, or field assignment (`p.x = …`).
2. Runtime bounds checks on non-constant indexes; definite-return analysis.
3. M6 ownership, or M9 generics, when unblocked.
4. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/check.rs` | Types, visibility, exhaustiveness, slice-return ban |
| `compiler/tests/m5.rs` | Type-error diagnostics; no cl.exe leak |
| `compiler/tests/fail/return_slice.sting` | Regression: slice return |
| `compiler/tests/m2.rs` / `m3.rs` / `m4.rs` | Earlier acceptance |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`.
