# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M11 passed (2026-12-21). **Bounded M12 slice** (file/TCP/HTTP GET/thread
builtins) is implemented on this machine; it is **not** full M12, not
`std.net`, and not the PLAN.md backend swap.

M9 generics/traits/comptime remain provisional (D6 open). M10 was an MSVC
driver fix; remeasured cold compile is overhead removal, not a 10x language
result. M11 is a **minimal** contract checker, not Lean/SMT/dependent types.

See PROGRESS.md for commands and exit codes. Tests: **125** passed.
`http_get("127.0.0.1", port, "/")` exits **200**. `tcp_ask` exits **77**.
`file_byte` exits **65**. `thread_val` exits **9**. Non-HTTP replies and
connection refused exit **1**, not a fake 200.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

HTTP/1.1 GET: `http_get(host, port, path) -> i32` returns the status code.
Host and path come from the program. Tests start a local listener on
127.0.0.1. No TLS, HTTP/2, cookies, or redirects.

CLI: `sting [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`.

## Next task

Do **not** start HTTP/2, HTTP/3, TLS, a browser, a GC, SMT, or a backend
swap unless the owner unblocks them. D3, D4, and D6 are open. Do not add
scanners, fuzzers, proxies, credential attacks, load generators, or TLS
impersonation.

Reasonable next language work, only if the owner asks:

1. `&mut T`, or field assignment.
2. Enum variant payloads / tuples.
3. A larger traits or comptime slice.
4. PLAN.md M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/check.rs` | Types, moves, FFI, generics, traits, comptime, contracts, M12 builtins |
| `compiler/src/codegen.rs` | C11 + `file_byte` / `tcp_ask` / `http_get` / `thread_val` |
| `compiler/src/link.rs` | MSVC once-per-process; `cl.exe` + `ws2_32.lib` |
| `compiler/tests/m12.rs` | File, TCP, HTTP GET, refused/non-HTTP errors |
| `examples/file_byte.sting` | Local file byte (CWD-relative path) |
| `examples/thread_val.sting` | Join-thread returns 9 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
