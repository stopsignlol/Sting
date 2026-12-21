# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M14.** Unchanged; independently verified (m14: 153 tests).
- **This slice.** Field assignment `p.x = 7` on `let mut` structs, and
  `&mut T` for locals and parameters enough to mutate a field through the
  reference. Overlapping `&` and `&mut` is a compile error. Use of the
  original binding while it is mutably borrowed is a compile error.
  Assignment through an immutable binding is a compile error. **D3 remains
  open;** this borrow checker can change.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **64** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15.
Total **163**, all passed.

| Program | Exit |
|---|---|
| `examples/field_assign.sting` (`p.x = 7`) | **7** |
| `examples/mut_ref_field.sting` (`set_x(&mut p)`) | **7** |
| `tests/fail/assign_immutable_field.sting` | sting **1**, no exe |
| `tests/fail/overlap_borrow.sting` | sting **1**, no exe |
| `examples/return_42.sting` | **42** |

## Not done

NLL, reborrows, field-level loans, `*r = expr`, type inference, where-clauses,
generic methods, multiple methods per trait, trait objects, SMT / dependent
types, std.net, HTTP/2, TLS, enum payloads, D4 automatic parallelism, backend
swap. D3 and D6 are open.
