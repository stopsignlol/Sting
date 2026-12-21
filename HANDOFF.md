# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M14 passed (2026-12-21). This pass added field assignment and a
conservative `&mut T` slice. **D3 is open;** the borrow checker can change.

Tests: **163** passed. `examples/field_assign.sting` exits **7**.
`examples/mut_ref_field.sting` exits **7**. Assignment to an immutable
field and overlapping `&` / `&mut` are compile errors (sting **1**, no exe).
`return_42` exits **42**.

The checker rejects overlapping shared and mutable borrows, use of a
binding while it is mutably borrowed, `&mut` of an immutable binding, and
any case it cannot prove (no silent aliasing). It does **not** implement
NLL, reborrows, field-level loans, or `*r = expr`.

M9 generics/traits/comptime remain provisional (D6 open). M10 was an MSVC
driver fix. M11 is a minimal contract checker. Bounded M12/M13 I/O and
DNS remain; not `std.net`, not TLS.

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

1. Enum variant payloads / tuples.
2. A larger traits or comptime slice.
3. NLL / reborrow / field-level loans (only with a clear D3-compatible plan).
4. PLAN.md M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/check.rs` | Types, moves, `&`/`&mut`, field assign, contracts, builtins |
| `compiler/src/codegen.rs` | C11 + bounds/overflow/div helpers + file/TCP/HTTP + `getaddrinfo` |
| `compiler/src/parse.rs` | `p.x = …`, `&mut T` types and borrows |
| `compiler/tests/m15.rs` | Field assign, `&mut`, immutable assign, overlapping borrows |
| `examples/field_assign.sting` | `p.x = 7`, exits 7 |
| `examples/mut_ref_field.sting` | mutate through `&mut Point`, exits 7 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
