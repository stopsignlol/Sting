# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M13 passed (2026-12-21). **Bounded M12 slice** (file/TCP/HTTP GET + one
body byte/thread builtins) and the M13 bounds/`str`/DNS slice are in;
they are **not** full M12, not `std.net`, and not the PLAN.md backend swap.

This pass fixed three confirmed defects: a function path that can finish
without `return` is a Sting compile error; runtime signed overflow on
`+` `-` `*` and unary `-` aborts (`error: arithmetic overflow`); runtime
`/ 0` aborts (`error: division by zero`). Constant overflow and constant
`/ 0` are compile errors. Remainder `%` is not in the language.

M9 generics/traits/comptime remain provisional (D6 open). M10 was an MSVC
driver fix; remeasured cold compile is overhead removal, not a 10x language
result. M11 is a **minimal** contract checker, not Lean/SMT/dependent types.

See PROGRESS.md for commands and exit codes. Tests: **153** passed.
`return_42` exits **42**. `str_hi` exits **11**. Missing-return sting
exits **1** (no exe). Runtime overflow and `/ 0` exit **1**.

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
| `compiler/src/check.rs` | Types, moves, FFI, generics, traits, comptime, contracts, M12 builtins, return-path and const overflow/`/0` |
| `compiler/src/codegen.rs` | C11 + bounds/overflow/div helpers + file/TCP/HTTP/thread builtins + `getaddrinfo` |
| `compiler/src/link.rs` | MSVC once-per-process; `cl.exe` + `ws2_32.lib` |
| `compiler/tests/m12.rs` | File, TCP, HTTP GET/body, refused/non-HTTP errors |
| `compiler/tests/m13.rs` | Runtime index abort, `str`, localhost hostname, unresolved host |
| `compiler/tests/m14.rs` | Missing return, overflow, division by zero |
| `examples/index_oob.sting` | Runtime array index abort |
| `examples/overflow_add.sting` | Runtime `i32` add overflow |
| `examples/div_zero.sting` | Runtime `/ 0` |
| `examples/str_hi.sting` | `str` local / param / return, exits 11 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
