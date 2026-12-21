# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M20.** Unchanged; independently verified (m20: 193 tests). The m20
  CR/LF claim was not reached: `\n` was an unsupported escape, so the
  runtime header check never ran.
- **This slice.** String literals decode `\n`, `\r`, `\t`, `\\`, and `\"`.
  `http_get_header` / `http_post_header` reject a decoded name or value that
  contains CR or LF with `error: invalid http header` and `exit(1)` before
  connect/send. A test compiles `"abc\r\nX-Inject: 1"` as a header value;
  the program is produced; no request is sent. A normal header still works.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21. Total **201**,
all passed.

| Program | Exit |
|---|---|
| local GET `http_get_header` value `"abc\r\nX-Inject: 1"` | **1**, `error: invalid http header`, request **not sent** |
| local GET `http_get_header` `X-Sting: yes` | **200** |
| decoded `"A\nB"` `file_byte` index 1 | **10** |
| `examples/return_42.sting` | **42** |

## Not done

Multiple custom headers, cookies, redirects, chunked, TLS, HTTP/2,
other string escapes (`\x`, `\u`, `\0`), nested / literal patterns, tuple
types as a language type, NLL, backend swap. D3 and D6 are open.
