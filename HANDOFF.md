# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M20 passed (2026-12-21). This pass added string escapes `\n` `\r` `\t`
`\\` `\"`, and closed the HTTP header-injection gap: after decoding,
`http_get_header` / `http_post_header` reject CR or LF in the name or value
with `error: invalid http header` and do not send the request.

Tests: **201** passed. A compiled header value `"abc\r\nX-Inject: 1"` exits
**1** (`error: invalid http header`); no request was sent. A normal
`X-Sting: yes` GET still exits **200**. `return_42` still **42**.

M9 generics/traits/comptime remain provisional (D6 open). Bounded M12/M13
I/O and DNS remain; not `std.net`, not TLS. Field assign / `&mut T` remain
(D3 open). Enum payloads, `file_write`, POST, and extra headers remain.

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
| `compiler/src/lex.rs` | String escapes `\n` `\r` `\t` `\\` `\"` |
| `compiler/src/codegen.rs` | HTTP extra header; CR/LF reject on decoded bytes before send |
| `compiler/tests/m21.rs` | Decoded `\r\n` header rejected, no request; `\n` is byte 10 |
| `compiler/tests/m20.rs` | Same injection check; `X-Sting: yes` still observed |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
