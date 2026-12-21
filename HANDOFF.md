# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M16 passed (2026-12-21). This pass added `file_write(path, data)`:
create or truncate a local file and write the bytes of a `str`. Read-back
is `file_byte`. Failed open or write is `exit(1)`, not silent success.
Tests use a temp path. No example filename is compiled into the helper.

Tests: **177** passed. Write `"X"` then read index 0 exits **88**. Write to
a missing directory exits **1**. `enum_payload` still exits **11**.
`return_42` still exits **42**.

M9 generics/traits/comptime remain provisional (D6 open). M10 was an MSVC
driver fix. M11 is a minimal contract checker. Bounded M12/M13 I/O and
DNS remain; not `std.net`, not TLS. Field assign / conservative `&mut T`
remain (D3 open). Enum payloads remain.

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
| `compiler/src/check.rs` | Types, moves, builtins including `file_write` |
| `compiler/src/codegen.rs` | C11 `file_write` create/truncate + existing helpers |
| `compiler/tests/m17.rs` | Write+read 88, invalid path, empty path, regressions |
| `examples/enum_payload.sting` | payload match, exits 11 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
