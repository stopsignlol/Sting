# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M6 passed on 2026-12-21. `sting` compiles a Rust-like subset (functions,
control flow, structs, unit enums, `match`, arrays, slices, modules, moves,
shared `&T`) to a native Windows exe by emitting C and invoking `cl.exe`.
Use-after-move does not reach `cl.exe`. D3 is still open; the ownership checker
is a foundation and can change.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\borrow_point.sting -o ..\borrow_point.exe
..\borrow_point.exe; echo $LASTEXITCODE
```

Expected: tests all pass (60); last command prints `8`.

CLI shape: `sting <input.sting> -o <output.exe>`.

`mod util;` loads `util.sting` next to the file that contains the `mod` item.

## Next task

Do **not** start generics (M9), a stdlib, net, a GC, or a backend swap unless
the owner unblocks them. D3 is open; do not treat M6 as the final memory model.

Reasonable next language work, only if the owner asks:

1. `&mut T` with a correct borrow stack, or field assignment (`p.x = …`).
2. Enum variant payloads / tuples.
3. Runtime bounds checks on non-constant indexes; definite-return analysis.
4. M9 generics, when unblocked.
5. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/check.rs` | Types, moves, shared borrows, visibility, exhaustiveness |
| `compiler/tests/m6.rs` | Ownership acceptance; use-after-move must not hit cl.exe |
| `compiler/tests/fail/use_after_move.sting` | Move then read `p.x` |
| `examples/borrow_point.sting` | `&Point` field read, exit 8 |
| `compiler/tests/m2.rs` / `m3.rs` / `m4.rs` / `m5.rs` | Earlier acceptance |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`.
