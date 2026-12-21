# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M19.** Unchanged; independently verified (m19: 187 tests).
- **This slice.** One extra request header on GET and POST:
  `http_get_header(host, port, path, name, value)` and
  `http_post_header(host, port, path, body, name, value)`. Name and value
  come from the program. CR or LF in either is a Sting or runtime error
  (no header injection). Tests use `127.0.0.1` only. `http_get` and
  `http_post` without the extra header still work.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **66** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20. Total **193**, all passed.

| Program | Exit |
|---|---|
| local GET `http_get_header` `X-Sting: yes` | **200** |
| server capture | `X-Sting: yes` |
| header value `"yes\nno"` | compile **1** (`string escapes are not in this compiler slice`) |
| local `http_post` | **201** |
| local `http_get` | **200** |
| `examples/return_42.sting` | **42** |

Observed request:

```
GET / HTTP/1.1
Host: 127.0.0.1:<ephemeral>
Connection: close
X-Sting: yes
```

## Not done

Multiple custom headers, cookies, redirects, chunked, TLS, HTTP/2,
append/mkdir file I/O, nested / literal patterns, tuple types as a language
type, NLL, backend swap. D3 and D6 are open.
