# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M4 passed on 2026-12-21. `sting` compiles a Rust-like subset (functions,
control flow, structs, unit enums, `match`, arrays, slices, modules) to a native
Windows exe by emitting C and invoking `cl.exe`. See PROGRESS.md for commands
and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\struct_point.sting -o ..\struct_point.exe
..\struct_point.exe; echo $LASTEXITCODE
```

Expected: tests all pass (38); last command prints `7`.

CLI shape: `sting <input.sting> -o <output.exe>`.

`mod util;` loads `util.sting` next to the file that contains the `mod` item.

## Next task

Do **not** start ownership/borrowing, generics, a stdlib, net, or proof unless
the owner unblocks them. Do not swap the C backend unless asked (D11 is
separate; do not wait on it for language work).

Reasonable next language work, only if the owner asks:

1. Enum variant payloads / tuples, or field assignment (`p.x = …`).
2. Runtime bounds checks on non-constant indexes.
3. M6 ownership, or M9 generics, when unblocked.
4. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/Cargo.toml` | Package `sting` |
| `compiler/src/main.rs` | CLI |
| `compiler/src/lib.rs` | Pipeline |
| `compiler/src/lex.rs` | Lexer |
| `compiler/src/parse.rs` | Parser (including `mod name;` file load) |
| `compiler/src/ast.rs` | AST |
| `compiler/src/span.rs` | Byte spans, line/col |
| `compiler/src/diag.rs` | Diagnostics |
| `compiler/src/check.rs` | Types, visibility, exhaustiveness |
| `compiler/src/codegen.rs` | C11 emitter |
| `compiler/src/link.rs` | vswhere + vcvars + cl.exe |
| `compiler/tests/m2.rs` | M2 acceptance |
| `compiler/tests/m3.rs` | M3 acceptance |
| `compiler/tests/m4.rs` | M4 acceptance |
| `compiler/tests/fail/` | Negative fixtures |
| `examples/*.sting` | Programs that must compile |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`.
