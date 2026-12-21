# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M26.** Unchanged; independently verified (m26: 230 tests).
- **This slice.** Cranelift now lowers crate-root `struct` with `i32` fields:
  construction, field read, and field assignment on `let mut`, matching C
  for those programs. Checked overflow and `/ 0` remain. C remains the
  default. Enums, I/O, `match`, methods, and `spawn` are still rejected.
  No silent C fallback. The backend is still incomplete.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21, **6** M22,
**5** M23, **7** M24, **6** M25, **5** M26, **4** M27. Total **234**, all passed.

| Program | Backend | Exit |
|---|---|---|
| `examples/return_42.sting` | C (default) | **42** |
| `examples/return_42.sting` | cranelift | **42** |
| `examples/struct_point.sting` | C | **7** |
| `examples/struct_point.sting` | cranelift | **7** |
| `examples/field_assign.sting` | C | **7** |
| `examples/field_assign.sting` | cranelift | **7** |
| `examples/enum_match.sting` | cranelift | **1** (compile error, no exe) |
| `examples/file_byte.sting` | cranelift | **1** (compile error, no exe) |

Cranelift pin: **0.138.2**.

## Not done

Cranelift for enums, modules, traits, `match`, methods, I/O, spawn,
`extern "C"`, nested/non-`i32` struct fields, struct params/returns.
Closures, spawn of functions with arguments, a typed `JoinHandle`, work
stealing, D4 automatic parallelism, TLS, HTTP/2, nested / literal patterns,
tuple types as a language type, NLL, a complete backend swap. D3 and D6
are open.
