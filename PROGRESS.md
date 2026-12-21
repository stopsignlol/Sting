# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M24.** Unchanged; independently verified (m24: 218 tests).
- **This slice.** Cranelift now lowers `let` / `let mut` of `i32`, assignment
  to an `i32` local, and `return` of a local. Runtime `+` `-` `*` and unary
  `-` overflow abort with `error: arithmetic overflow` / `exit(1)`. Runtime
  `/ 0` aborts with `error: division by zero` / `exit(1)`. C remains the
  default. Unsupported syntax is still a Sting diagnostic with no silent C
  fallback. The backend is still incomplete.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21, **6** M22,
**5** M23, **7** M24, **6** M25. Total **225**, all passed.

| Program | Backend | Exit |
|---|---|---|
| `examples/return_42.sting` | C (default) | **42** |
| `examples/return_42.sting` | cranelift | **42** |
| `let x: i32 = 7 * 7; return x;` | cranelift | **49** |
| `examples/vars.sting` | cranelift | **14** |
| `examples/overflow_add.sting` | cranelift | **1** (`error: arithmetic overflow`) |
| `examples/div_zero.sting` | cranelift | **1** (`error: division by zero`) |
| `if` with `--backend=cranelift` | cranelift | **1** (compile error, no exe) |

Cranelift pin: **0.138.2**.

## Not done

Cranelift for `if` / `while` / calls / structs / I/O / spawn / parameters.
Closures, spawn of functions with arguments, a typed `JoinHandle`, work
stealing, D4 automatic parallelism, TLS, HTTP/2, nested / literal patterns,
tuple types as a language type, NLL, a complete backend swap. D3 and D6 are
open.
