# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M11.** Unchanged; independently verified.
- **M10 vcvars.** Independently remeasured: cold compile of `return_42` fell
  from 3389.157 ms to 298.282 ms. Overhead removal, not a language speedup.
- **M11.** Function contracts: one `requires` and one `ensures` per function.
  Constant calls are checked at compile time. Other calls keep a runtime
  abort (`exit(1)` + stderr). Not a prover.
- **M12 slice (bounded).** Local `file_byte`, `tcp_ask(host, port, msg)`,
  `http_get(host, port, path)` HTTP/1.1 GET status, `thread_val`. File I/O,
  TCP, and HTTP **ran**. Not full M12, not `std.net`, not TLS/HTTP/2, not
  the PLAN.md backend swap. D4 remains open.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **51** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **15** M12. Total **125**, all passed.

| Example | Exit |
|---|---|
| localhost `http_get("127.0.0.1", port, "/")` | **200** |
| localhost `http_get` 404 | **404** |
| non-HTTP reply / connection refused | **1** (not 200) |
| localhost `tcp_ask("127.0.0.1", port, "hi")` | **77** |
| `examples/file_byte.sting` | **65** |
| `examples/thread_val.sting` | **9** |

HTTP uses the existing TCP connect (`inet_pton` + `connect`). Tests bind
127.0.0.1 only.

## Not done

Type inference, where-clauses, generic methods, multiple methods per trait,
trait objects, SMT / dependent types, std.net, HTTP/2, TLS, cookies,
redirects, response bodies, DNS, a general string type, D4 automatic
parallelism, backend swap. D3 and D6 are open.
