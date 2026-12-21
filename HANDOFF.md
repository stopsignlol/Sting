# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M29 passed (2026-12-21). This pass extended the **optional, incomplete**
Cranelift backend with `file_byte` and `file_write` (same behavior as C).
Checked overflow and `/ 0` remain. C remains the default. HTTP, TLS,
traits, methods, and `spawn` are still rejected. No silent C fallback.
LLVM is not used.

Tests: **246** passed. Cranelift and C write-then-read of `"W"` both exit
**87**. Cranelift `return_42` exits **42**. `--backend=cranelift` on a
trait program and on `http_get` exits **1** with no exe.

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
4. A larger Cranelift subset (HTTP, methods, spawn) behind `--backend=cranelift`,
   still with C as default and no silent fallback.

## File map

| Path | Role |
|---|---|
| `compiler/src/cranelift.rs` | Optional Cranelift: i32 locals, if/while, calls, structs, enums/match, modules, file_byte/file_write |
| `compiler/src/link.rs` | `cl.exe` C path; `link.exe` for Cranelift objects |
| `compiler/src/main.rs` | `--backend=c\|cranelift` (default C) |
| `compiler/tests/m24.rs` | Cranelift 42 / 14 / 49 / reject traits / no C reuse |
| `compiler/tests/m25.rs` | Cranelift locals, overflow, `/0`, default C 42 |
| `compiler/tests/m26.rs` | Cranelift if/while match C; reject traits |
| `compiler/tests/m27.rs` | Cranelift struct_point / field_assign match C; reject traits |
| `compiler/tests/m28.rs` | Cranelift enum_match / enum_payload match C; reject traits |
| `compiler/tests/m29.rs` | Cranelift modules match C; reject traits |
| `compiler/tests/m30.rs` | Cranelift file_byte / file_write match C; reject HTTP/traits |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary + backend |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
