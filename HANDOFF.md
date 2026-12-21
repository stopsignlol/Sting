# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M15 passed (2026-12-21). This pass added enum variant payloads: tuple
`A(i32)` / `Dot(Point)` and struct `B { x: i32 }`. `match` binds the payload
and can return it. Non-exhaustive matches and wrong payload shapes are
compile errors with no exe. Unit enums still work.

Tests: **172** passed. `examples/enum_payload.sting` exits **11**.
`examples/enum_payload_struct.sting` exits **6**. `examples/enum_match.sting`
exits **2**. `field_assign` still exits **7**. `return_42` still exits **42**.
Non-exhaustive and wrong-shape payload matches are sting **1**, no exe.

M9 generics/traits/comptime remain provisional (D6 open). M10 was an MSVC
driver fix. M11 is a minimal contract checker. Bounded M12/M13 I/O and
DNS remain; not `std.net`, not TLS. Field assign / conservative `&mut T`
remain (D3 open).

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
| `compiler/src/check.rs` | Types, moves, `&`/`&mut`, field assign, enum payloads, contracts, builtins |
| `compiler/src/codegen.rs` | C11 tagged-union enums + bounds/overflow/div helpers + file/TCP/HTTP |
| `compiler/src/parse.rs` | Variant payloads, payload patterns, `p.x = …`, `&mut T` |
| `compiler/tests/m16.rs` | Payload construct/match, non-exhaustive, wrong shape, regressions |
| `examples/enum_payload.sting` | `Msg::Num` + `Msg::Pair { x }`, exits 11 |
| `examples/enum_payload_struct.sting` | `Shape::Dot(Point)`, exits 6 |
| `examples/enum_match.sting` | unit `Color::Green`, exits 2 |
| `compiler/src/inc.rs` | Whole-source-v2 cache; compiler binary fingerprint |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`,
`BENCHMARKS.md`.
