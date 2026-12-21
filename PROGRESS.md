# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M31.** Unchanged; independently verified (m31: 251 tests).
- **This slice.** Cranelift now lowers `http_post` and `http_post_byte` with
  the same status, body, Content-Length, and error behavior as C. Tests use
  127.0.0.1 only. C remains the default. Extra headers, TLS, HTTP/2, traits,
  methods, and `spawn` are still rejected. No silent C fallback of the Sting
  program. The backend is still incomplete.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21, **6** M22,
**5** M23, **7** M24, **6** M25, **5** M26, **4** M27, **4** M28, **3** M29,
**5** M30, **5** M31, **5** M32.
Total **256**, all passed.

| Program | Backend | Exit |
|---|---|---|
| `examples/return_42.sting` | cranelift | **42** |
| local `http_post` 201 | C | **201** |
| local `http_post` 201 | cranelift | **201** |
| local `http_post_byte` body `"K"` | cranelift | **75** |
| `examples/trait_answer.sting` | cranelift | **1** (compile error, no exe) |

Local server observed on both backends: `POST /submit HTTP/1.1`,
`Content-Length: 4`, body `wxyz`.

Cranelift pin: **0.138.2**. HTTP tests bind 127.0.0.1 only.

## Not done

Cranelift for traits, methods, extra headers, TLS, HTTP/2, spawn, other
`extern "C"`, nested/non-`i32` struct fields, struct params/returns, match
result other than `i32`. Closures, spawn of functions with arguments, a typed
`JoinHandle`, work stealing, D4 automatic parallelism, nested / literal
patterns, tuple types as a language type, NLL, a complete backend swap.
D3 and D6 are open.
