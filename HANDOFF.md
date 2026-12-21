# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M17 passed (2026-12-21). This pass added `http_post(host, port, path, body)`:
HTTP/1.1 POST with `Content-Length` matching the `str` body, returning the
status code. Tests use `127.0.0.1` only. Non-HTTP replies and connection
failure `exit(1)`, not a fake 200. GET still works.

Tests: **182** passed. Local POST `"ping"` to `/submit` exits **201**. The
server saw `POST /submit`, `Content-Length: 4`, body `ping`. Local GET
still exits **200**. `return_42` still exits **42**.

M9 generics/traits/comptime remain provisional (D6 open). Bounded M12/M13
I/O and DNS remain; not `std.net`, not TLS. Field assign / `&mut T` remain
(D3 open). Enum payloads and `file_write` remain.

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
| `compiler/src/check.rs` | Types, moves, builtins including `http_post` |
| `compiler/src/codegen.rs` | C11 HTTP GET/POST + file/TCP helpers |
| `compiler/tests/m18.rs` | POST 201 + observed method/body, GET 200, refusals |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
