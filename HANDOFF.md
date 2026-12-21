# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M11 passed (2026-12-21). **Bounded M12 slice** (file/TCP/thread builtins)
is implemented on this machine; it is **not** full M12, not `std.net`, and
not the PLAN.md backend swap.

M9 generics/traits/comptime remain provisional (D6 open). M10 was an MSVC
driver fix; remeasured cold compile is overhead removal, not a 10x language
result. M11 is a **minimal** contract checker, not Lean/SMT/dependent types.

See PROGRESS.md for commands and exit codes. Tests: **121** passed.
`file_byte` example exits **65**; localhost `tcp_ask("127.0.0.1", …)`
exits **77**; `thread_val` exits **9**. Missing file, connection refused,
empty host, and invalid host exit **1**. The program names the TCP host;
the helper does not hardcode 127.0.0.1.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\thread_val.sting -o ..\thread_val.exe
..\thread_val.exe; echo $LASTEXITCODE
```

File I/O: the compiler does not hardcode a filename. Tests write a temp file
and generate source with that path. `examples/file_byte.sting` reads
`file_byte.txt` relative to the process CWD (run from `examples/` for the
checked-in example).

CLI: `sting [--error-format=human|json] <input.sting> [-o <output.exe>]`
and `sting fmt <input.sting>`.

## Next task

Do **not** start HTTP/2, HTTP/3, a browser, a GC, SMT, or a backend swap
unless the owner unblocks them. D3, D4, and D6 are open. Do not add more
performance work unless asked. Do not declare the generics model final.
Do not add scanners, fuzzers, proxies, credential attacks, load generators,
or TLS impersonation.

Reasonable next language work, only if the owner asks:

1. `&mut T`, or field assignment.
2. Enum variant payloads / tuples.
3. A larger traits or comptime slice.
4. PLAN.md M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/check.rs` | Types, moves, FFI, generics, traits, comptime, contracts, M12 builtins |
| `compiler/src/codegen.rs` | C11 + `file_byte` / `tcp_ask` / `thread_val` helpers |
| `compiler/src/link.rs` | MSVC once-per-process; `cl.exe` + `ws2_32.lib` |
| `compiler/tests/m12.rs` | Temp-file read, localhost TCP, refused/missing errors |
| `examples/file_byte.sting` | Local file byte (CWD-relative path) |
| `examples/thread_val.sting` | Join-thread returns 9 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
