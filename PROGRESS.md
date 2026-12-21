# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M15.** Unchanged; independently verified (m15: 163 tests).
- **This slice.** Enum variant payloads: tuple `A(i32)` / `Dot(Point)` and
  struct `B { x: i32 }`. `match` binds the payload and can return it.
  Non-exhaustive payload matches and wrong payload shapes are compile errors
  with no exe. Unit enums still work.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **66** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16. Total **172**, all passed.

| Program | Exit |
|---|---|
| `examples/enum_payload.sting` (`Msg::Num(3)` + `Msg::Pair { x: 8 }`) | **11** |
| `examples/enum_payload_struct.sting` (`Shape::Dot(Point { x: 6, … })`) | **6** |
| `examples/enum_match.sting` (`Color::Green`) | **2** |
| `tests/fail/payload_nonexhaustive.sting` | sting **1**, no exe |
| `tests/fail/payload_wrong_shape.sting` | sting **1**, no exe |
| `examples/field_assign.sting` (`p.x = 7`) | **7** |
| `examples/return_42.sting` | **42** |

## Not done

Nested / literal / `ref` patterns, `..` rest, tuple types as a language type,
enum/`str`/array/slice/ref/generic payloads, `if let`, NLL, reborrows,
field-level loans, `*r = expr`, type inference, where-clauses, generic methods,
multiple methods per trait, trait objects, SMT / dependent types, std.net,
HTTP/2, TLS, D4 automatic parallelism, backend swap. D3 and D6 are open.
