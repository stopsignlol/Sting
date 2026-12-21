# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M18 passed (2026-12-21). This pass added
`http_post_byte(host, port, path, body, index)`: the same HTTP/1.1 POST as
`http_post`, returning one response-body byte from that same response.
An index past the body is `exit(1)`, not 0. Tests use `127.0.0.1` only.

Tests: **187** passed. Local POST whose response body is `"OK"` exits **79**
for index 0. Index 2 exits **1**. `http_post` still **201**. `http_get` still
**200**. `return_42` still **42**.

M9 generics/traits/comptime remain provisional (D6 open). Bounded M12/M13
I/O and DNS remain; not `std.net`, not TLS. Field assign / `&mut T` remain
(D3 open). Enum payloads, `file_write`, and `http_post` remain.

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
| `compiler/src/check.rs` | Types, moves, builtins including `http_post_byte` |
| `compiler/src/codegen.rs` | C11 HTTP GET/POST + POST-byte + file/TCP helpers |
| `compiler/tests/m19.rs` | POST-byte 79, past-body 1, GET/POST regressions |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
