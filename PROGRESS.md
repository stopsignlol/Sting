# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M28.** Unchanged; independently verified (m28: 238 tests).
- **This slice.** Cranelift now loads `mod name;` and lowers `name::function`
  calls, matching C for `examples/modules.sting`. Checked overflow and `/ 0`
  remain. C remains the default. I/O, methods, and `spawn` are still
  rejected. No silent C fallback. The backend is still incomplete.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21, **6** M22,
**5** M23, **7** M24, **6** M25, **5** M26, **4** M27, **4** M28, **3** M29.
Total **241**, all passed.

| Program | Backend | Exit |
|---|---|---|
| `examples/return_42.sting` | C (default) | **42** |
| `examples/return_42.sting` | cranelift | **42** |
| `examples/modules.sting` | C | **11** |
| `examples/modules.sting` | cranelift | **11** |
| `examples/file_byte.sting` | cranelift | **1** (compile error, no exe) |

Cranelift pin: **0.138.2**.

## Not done

Cranelift for traits, methods, I/O, spawn, `extern "C"`, nested/non-`i32`
struct fields, struct params/returns, match result other than `i32`.
Closures, spawn of functions with arguments, a typed `JoinHandle`, work
stealing, D4 automatic parallelism, TLS, HTTP/2, nested / literal patterns,
tuple types as a language type, NLL, a complete backend swap. D3 and D6
are open.
