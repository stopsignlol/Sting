# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0, M1, M2, and M3 passed on 2026-12-21. `sting` compiles a tiny Rust-like
subset to a native Windows exe by emitting C and invoking `cl.exe`. See
PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\return_42.sting -o ..\return_42.exe
..\return_42.exe; echo $LASTEXITCODE
```

Expected: tests all pass; last command prints `42`.

CLI shape: `sting <input.sting> -o <output.exe>`.

## Next task

Do **not** start structs, enums, ownership, generics, net, proof, or a stdlib
unless the owner unblocks M4+.

The useful next compiler tasks, in order of dependence:

1. Wait for `experiments/d11/` (other agent) if the question is Cranelift vs C.
   Then M12: keep C or swap the backend behind the same AST. Frontend should not
   need a rewrite.
2. If the owner wants more language: M4 structs, still `i32` and no ownership.
3. Tighten diagnostics (semicolon span) only if it is blocking someone.

## File map

| Path | Role |
|---|---|
| `compiler/Cargo.toml` | Package `sting` |
| `compiler/src/main.rs` | CLI |
| `compiler/src/lib.rs` | Pipeline |
| `compiler/src/lex.rs` | Lexer |
| `compiler/src/parse.rs` | Parser |
| `compiler/src/ast.rs` | AST |
| `compiler/src/span.rs` | Byte spans, line/col |
| `compiler/src/diag.rs` | Diagnostics |
| `compiler/src/check.rs` | i32 checker |
| `compiler/src/codegen.rs` | C11 emitter |
| `compiler/src/link.rs` | vswhere + vcvars + cl.exe |
| `compiler/tests/m2.rs` | M2 acceptance |
| `compiler/tests/m3.rs` | M3 acceptance |
| `compiler/tests/fail/` | Negative fixtures |
| `examples/*.sting` | Programs that must compile |

Do not touch: `PLAN.md`, `experiments/d11/**`, `harness/**`, `docs/audit/**`,
`docs/prior-art/d11-core-size.md`, `docs/prior-art/phase-1-compiler-skeleton.md`,
`docs/prior-art/phase-0-benchmark-harness.md`, `docs/experiments/phase-0-baselines.md`,
`docs/experiments/d1-feature-leverage.md`, `docs/prior-art/d2-packet.md`,
`docs/experiments/d2-packet.md`, `experiments/d2/**`.
