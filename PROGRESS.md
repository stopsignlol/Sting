# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M22.** Unchanged; independently verified (m22: 207 tests).
- **This slice.** `spawn f()` starts a no-argument `-> i32` function on another
  OS thread and yields an `i32` handle. `join(handle)` waits and returns that
  `i32`. A second join of the same handle, or `join` of an invalid handle, is
  `error: invalid thread handle` and `exit(1)`. `thread_val` still works. D4
  automatic parallelism stays open; there is no work-stealing runtime.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21, **6** M22,
**5** M23. Total **212**, all passed.

| Program | Exit |
|---|---|
| `examples/spawn_join.sting` (`join(spawn nine())`) | **9** |
| second `join` of the same handle | **1** (runtime `error: invalid thread handle`) |
| `examples/thread_val.sting` | **9** |
| `examples/return_42.sting` | **42** |

## Not done

Closures, spawn of functions with arguments, a typed `JoinHandle`, work
stealing, D4 automatic parallelism, TLS, HTTP/2, nested / literal patterns,
tuple types as a language type, NLL, backend swap. D3 and D6 are open.
