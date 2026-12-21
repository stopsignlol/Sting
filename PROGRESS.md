# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M21.** Unchanged; independently verified (m21: 201 tests).
- **This slice.** HTTP/1.1 `Transfer-Encoding: chunked` response bodies are
  decoded for `http_get_byte` and `http_post_byte`. A malformed chunk size
  or truncated chunk is `error: invalid http chunk` and `exit(1)`, not a
  partial body byte. `Content-Length` bodies still work. Tests use
  `127.0.0.1` only.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21, **6** M22.
Total **207**, all passed.

| Program | Exit |
|---|---|
| local chunked GET, decoded body `"Hi"`, index 0 | **72** |
| truncated chunk (`5` then `"Hi"`) | **1** (`error: invalid http chunk`) |
| local `Content-Length: 3` body `"Hi!"`, index 0 | **72** |
| `examples/return_42.sting` | **42** |

## Not done

Chunked request bodies, trailers as a language API, cookies, redirects,
TLS, HTTP/2, nested / literal patterns, tuple types as a language type,
NLL, backend swap. D3 and D6 are open.
