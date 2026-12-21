# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M21 passed (2026-12-21). This pass added HTTP/1.1 chunked transfer
decoding for GET and POST response bodies. `http_get_byte` and
`http_post_byte` see the decoded bytes. A malformed chunk size or
truncated chunk is `error: invalid http chunk` and `exit(1)`, not a
partial byte. `Content-Length` bodies still work. Tests use `127.0.0.1`
only.

Tests: **207** passed. Local chunked body `"Hi"` index 0 exits **72**.
Truncated chunk exits **1**. `Content-Length` `"Hi!"` index 0 still **72**.
`return_42` still **42**.

M9 generics/traits/comptime remain provisional (D6 open). Bounded M12/M13
I/O and DNS remain; not `std.net`, not TLS. Field assign / `&mut T` remain
(D3 open). Enum payloads, `file_write`, POST, headers, and string escapes
remain.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

CLI: `sting [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`.

## Next task

Do **not** start HTTP/2, HTTP/3, TLS, a browser, a GC, SMT, or a backend
swap unless the owner unblocks them. D3, D4, and D6 are open. Do not add
scanners, fuzzers, proxies, credential attacks, load generators, or TLS
impersonation.

Reasonable next language work, only if the owner asks:

1. Nested / literal patterns, `..` rest, or tuple types as a language type.
2. A larger traits or comptime slice.
3. NLL / reborrow / field-level loans (only with a clear D3-compatible plan).
4. PLAN.md M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/codegen.rs` | HTTP GET/POST; chunked decode; CR/LF header reject |
| `compiler/tests/m22.rs` | Chunked `"Hi"` → 72; truncated chunk; Content-Length still 72 |
| `compiler/src/lex.rs` | String escapes `\n` `\r` `\t` `\\` `\"` |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
