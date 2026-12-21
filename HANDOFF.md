# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M8 passed on 2026-12-21. `sting` compiles a Rust-like subset to a native
Windows exe (C + `cl.exe`). `--error-format=json` emits structured diagnostics.
`sting fmt` rewrites parseable programs. Incremental compile reuses the exe
when crate-root and loaded module **bytes** plus compiler version match. D3 is
still open.

See PROGRESS.md for commands and the JSON example.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- --error-format=json tests\fail\use_after_move.sting
cargo run --jobs 1 -- fmt ..\examples\fmt_messy.sting
```

Expected: tests all pass (81). JSON has `"line":9,"column":12`. fmt is idempotent.

CLI: `sting [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`.

## Next task

Do **not** start generics (M9), std.net, crypto, a GC, or a backend swap unless
the owner unblocks them. D3 is open; do not treat M6 as the final memory model.
Do not claim function-level incremental compile; the cache is whole-source.

Reasonable next language work, only if the owner asks:

1. `&mut T` with a correct borrow stack, or field assignment (`p.x = …`).
2. Enum variant payloads / tuples.
3. Runtime bounds checks on non-constant indexes; definite-return analysis.
4. M9 generics, when unblocked.
5. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/diag.rs` | Human + JSON diagnostics |
| `compiler/src/fmt.rs` | Canonical printer (`sting fmt`) |
| `compiler/src/inc.rs` | Whole-source fingerprint sidecar |
| `compiler/tests/m8.rs` | JSON, fmt idempotence, inc hit/miss |
| `examples/fmt_messy.sting` | Messy input for fmt |
| `compiler/tests/m2.rs` … `m7.rs` | Earlier acceptance |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`.
