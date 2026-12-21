# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M24 passed (2026-12-21). This pass extended the **optional, incomplete**
Cranelift backend with `let` / `let mut` of `i32`, assignment, returning a
local, and checked overflow / division by zero (same runtime messages as C).
C remains the default. `--backend=cranelift` still rejects `if`, `while`,
calls, structs, I/O, and the rest. No silent C fallback. LLVM is not used.

Tests: **225** passed. Cranelift `return_42` exits **42**. Default C
`return_42` exits **42**. Cranelift `let x: i32 = 7 * 7; return x;` exits
**49**. Cranelift `overflow_add` exits **1** with `error: arithmetic overflow`.
Cranelift `div_zero` exits **1** with `error: division by zero`.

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
4. A larger Cranelift subset (`if`, calls) behind `--backend=cranelift`,
   still with C as default and no silent fallback.

## File map

| Path | Role |
|---|---|
| `compiler/src/cranelift.rs` | Optional Cranelift subset: i32 locals + checked arith |
| `compiler/src/link.rs` | `cl.exe` C path; `link.exe` for Cranelift objects |
| `compiler/src/main.rs` | `--backend=c\|cranelift` (default C) |
| `compiler/tests/m24.rs` | Cranelift 42 / 14 / 49 / reject `if` / no C reuse |
| `compiler/tests/m25.rs` | Cranelift locals, overflow, `/0`, default C 42 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary + backend |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
