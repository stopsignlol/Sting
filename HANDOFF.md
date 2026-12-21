# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M23 passed (2026-12-21). This pass added an **optional, incomplete**
Cranelift backend. C remains the default. `--backend=cranelift` uses Cranelift
0.138.2 and MSVC `link.exe` (same discovery as the C path). It accepts only
crate-root `fn name() -> i32 { return <expr>; }` with decimal `i32` literals,
unary `-`, and `+` `-` `*` `/`. Unsupported constructs are a Sting diagnostic
and no exe; there is no silent C fallback. LLVM is not used. This is not a
complete backend and not a production swap.

Tests: **218** passed. Cranelift `return_42` exits **42**. Cranelift `add`
(`2+3*4`) exits **14**. Unsupported `let` with `--backend=cranelift` exits **1**
with `error: cranelift backend does not yet support \`let\`` and writes no exe.
Default (no flag) `return_42` still **42** via C.

M9 generics/traits/comptime remain provisional (D6 open). Bounded M12/M13
I/O and DNS remain; not `std.net`, not TLS. Field assign / `&mut T` remain
(D3 open). Enum payloads, `file_write`, POST, headers, string escapes,
chunked HTTP, and `spawn`/`join` remain.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

CLI: `sting [--backend=c|cranelift] [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`. Default backend is C.

## Next task

Do **not** start HTTP/2, HTTP/3, TLS, a browser, a GC, SMT, or a production
backend swap unless the owner unblocks them. D3, D4, and D6 are open. Do not
add scanners, fuzzers, proxies, credential attacks, load generators, or TLS
impersonation. Do not edit `experiments/` (including `cranelift-link` and
`d11`).

Reasonable next language work, only if the owner asks:

1. Nested / literal patterns, `..` rest, or tuple types as a language type.
2. A larger traits or comptime slice.
3. NLL / reborrow / field-level loans (only with a clear D3-compatible plan).
4. A larger Cranelift subset (`let`, `if`, calls) behind `--backend=cranelift`,
   still with C as default and no silent fallback.

## File map

| Path | Role |
|---|---|
| `compiler/src/cranelift.rs` | Optional Cranelift subset + COFF emit |
| `compiler/src/link.rs` | `cl.exe` C path; `link.exe` for Cranelift objects |
| `compiler/src/main.rs` | `--backend=c\|cranelift` (default C) |
| `compiler/tests/m24.rs` | Cranelift 42 / 14 / reject `let` / no C reuse |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary + backend |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
