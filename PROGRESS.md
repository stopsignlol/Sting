# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M18.** Unchanged; independently verified (m18: 182 tests).
- **This slice.** `http_post_byte(host, port, path, body, index) -> i32`
  performs the same POST as `http_post` and returns one response-body byte.
  Status and body come from the same response. An index past the body
  `exit(1)`, not 0. Tests use `127.0.0.1` only. `http_post` and `http_get`
  still work.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **66** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19. Total **187**, all passed.

| Program | Exit |
|---|---|
| local POST, response body `"OK"`, index 0 | **79** |
| same POST, index 2 (past body) | **1** (`http body index out of range`) |
| local `http_post` status | **201** |
| local `http_get` 200 | **200** |
| `examples/return_42.sting` | **42** |

## Not done

Chunked POST, custom headers, cookies, redirects, multipart, TLS, HTTP/2,
append/mkdir file I/O, nested / literal patterns, tuple types as a language
type, NLL, backend swap. D3 and D6 are open.
