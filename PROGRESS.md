# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M16.** Unchanged; independently verified (m16: 172 tests).
- **This slice.** `file_write(path, data)` creates or truncates a local file
  and writes the bytes of a `str`. Read-back uses `file_byte`. A failed open
  or write prints an error and `exit(1)`. Tests use a temp path. The compiler
  does not embed an example filename.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **66** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17. Total **177**, all passed.

| Program | Exit |
|---|---|
| write `"X"` then `file_byte(..., 0)` (temp path) | **88** |
| `file_write` to a missing directory | **1** (`cannot open file`) |
| `file_write("", ...)` | **1** (`cannot open file`) |
| `examples/enum_payload.sting` | **11** |
| `examples/return_42.sting` | **42** |

## Not done

Append, mkdir, directory listing, seek/write-at-index, binary `i32` byte
writes (string escapes are still rejected), nested / literal / `ref` patterns,
`..` rest, tuple types as a language type, enum/`str`/array/slice/ref/generic
payloads, `if let`, NLL, reborrows, field-level loans, `*r = expr`, type
inference, where-clauses, generic methods, multiple methods per trait, trait
objects, SMT / dependent types, std.net, HTTP/2, TLS, D4 automatic
parallelism, backend swap. D3 and D6 are open.
