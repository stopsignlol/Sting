# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M19 passed (2026-12-21). This pass added one extra request header:
`http_get_header(host, port, path, name, value)` and
`http_post_header(host, port, path, body, name, value)`. Name and value
come from the program. CR or LF in either is a Sting or runtime error
(no header injection). Tests use `127.0.0.1` only.

Tests: **193** passed. Local GET sending `X-Sting: yes` exits **200**; the
server saw the header line `X-Sting: yes`. A header value containing a
newline is a compile error. `http_get` still **200**. `http_post` still
**201**. `return_42` still **42**.

M9 generics/traits/comptime remain provisional (D6 open). Bounded M12/M13
I/O and DNS remain; not `std.net`, not TLS. Field assign / `&mut T` remain
(D3 open). Enum payloads, `file_write`, `http_post`, and `http_post_byte`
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
| `compiler/src/check.rs` | Types, moves, builtins including `http_get_header` |
| `compiler/src/codegen.rs` | C11 HTTP GET/POST + one extra header + CR/LF reject |
| `compiler/tests/m20.rs` | `X-Sting: yes` observed; newline rejected; GET/POST still work |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
