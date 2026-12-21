# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M17.** Unchanged; independently verified (m17: 177 tests).
- **This slice.** `http_post(host, port, path, body) -> i32` sends HTTP/1.1
  POST with `Content-Length` equal to the body bytes, then the body.
  Returns the status code. Non-HTTP replies and connection failure
  `exit(1)`, not a fake 200. Tests use `127.0.0.1` only. GET still works.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **66** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18. Total **182**, all passed.

| Program | Exit |
|---|---|
| local `http_post(..., "/submit", "ping")` | **201** |
| local `http_get` 200 | **200** |
| `examples/return_42.sting` | **42** |
| POST non-HTTP reply | **1** (`not an HTTP response`) |
| POST connection refused | **1** (`connection refused`) |

Local server observed: method `POST`, path `/submit`, `Content-Length: 4`,
body `ping`.

## Not done

Chunked POST, custom headers, cookies, redirects, multipart, TLS, HTTP/2,
append/mkdir file I/O, nested / literal patterns, tuple types as a language
type, NLL, backend swap. D3 and D6 are open.
