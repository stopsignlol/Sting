# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M11 passed (2026-12-21). **Bounded M12 slice** (file/TCP/HTTP GET + one
body byte/thread builtins) is implemented on this machine; it is **not**
full M12, not `std.net`, and not the PLAN.md backend swap.

This pass added: runtime bounds checks for non-constant array/slice indexes,
a real `str` type (locals, parameters, returns of string literals), and
system DNS (`getaddrinfo`, IPv4) for `tcp_ask` / `http_get` /
`http_get_byte`. Tests use `localhost` or `127.0.0.1` only.

M9 generics/traits/comptime remain provisional (D6 open). M10 was an MSVC
driver fix; remeasured cold compile is overhead removal, not a 10x language
result. M11 is a **minimal** contract checker, not Lean/SMT/dependent types.

See PROGRESS.md for commands and exit codes. Tests: **140** passed.
`http_get_byte` on body `Hi!` index 0 exits **72** (`H`). `http_get` with
hostname `localhost` exits **200**. `examples/str_hi.sting` exits **11**.
Runtime `a[i]` oob exits **1**. `return_42` still exits **42**. `tcp_ask`
exits **77**. `file_byte` exits **65**. `thread_val` exits **9**.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

HTTP/1.1 GET: `http_get(host, port, path) -> i32` is the status.
`http_get_byte(host, port, path, index) -> i32` is one body byte from the
same response. `host` is dotted IPv4 or a resolvable hostname. Tests start
a local listener on 127.0.0.1. No TLS, HTTP/2, cookies, redirects, or
chunked decoding.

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
| `compiler/src/codegen.rs` | C11 + bounds helper + `file_byte` / `tcp_ask` / `http_get` / `http_get_byte` / `thread_val` + `getaddrinfo` |
| `compiler/src/link.rs` | MSVC once-per-process; `cl.exe` + `ws2_32.lib` |
| `compiler/tests/m12.rs` | File, TCP, HTTP GET/body, refused/non-HTTP errors |
| `compiler/tests/m13.rs` | Runtime index abort, `str`, localhost hostname, unresolved host |
| `examples/index_oob.sting` | Runtime array index abort |
| `examples/str_hi.sting` | `str` local / param / return, exits 11 |
| `examples/file_byte.sting` | Local file byte (CWD-relative path) |
| `examples/thread_val.sting` | Join-thread returns 9 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
