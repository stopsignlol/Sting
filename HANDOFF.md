# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M31 passed (2026-12-21). This pass extended the **optional, incomplete**
Cranelift backend with `http_post` and `http_post_byte` (same status, body,
Content-Length, and error behavior as C). Checked overflow and `/ 0` remain.
C remains the default. Extra headers, TLS, HTTP/2, traits, methods, and
`spawn` are still rejected. No silent C fallback of the Sting program. LLVM
is not used.

Tests: **256** passed. Local Cranelift and C `http_post` both exit **201**.
The server saw `POST /submit`, `Content-Length: 4`, body `wxyz` on both
backends. Cranelift `http_post_byte` of `"K"` exits **75**. Cranelift
`return_42` exits **42**. `--backend=cranelift` on
`examples/trait_answer.sting` exits **1** with no exe.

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
4. A larger Cranelift subset (headers, methods, spawn) behind `--backend=cranelift`,
   still with C as default and no silent fallback.

## File map

| Path | Role |
|---|---|
| `compiler/src/cranelift.rs` | Optional Cranelift: i32 locals, if/while, calls, structs, enums/match, modules, file I/O, HTTP GET/POST |
| `compiler/src/http_rt.c` | Cranelift-linked HTTP GET/POST runtime (same logic as C helpers) |
| `compiler/src/link.rs` | `cl.exe` C path; `link.exe` for Cranelift objects; optional HTTP obj |
| `compiler/src/main.rs` | `--backend=c\|cranelift` (default C) |
| `compiler/tests/m31.rs` | Cranelift http_get / http_get_byte match C; reject traits |
| `compiler/tests/m32.rs` | Cranelift http_post / http_post_byte match C; reject headers/traits |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary + backend |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
