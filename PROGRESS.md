# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M11.** Unchanged; independently verified.
- **M10 vcvars.** Independently remeasured: cold compile of `return_42` fell
  from 3389.157 ms to 298.282 ms. Overhead removal, not a language speedup.
- **M11.** Function contracts: one `requires` and one `ensures` per function.
  Constant calls are checked at compile time. Other calls keep a runtime
  abort (`exit(1)` + stderr). Not a prover.
- **M12 slice (bounded).** Local `file_byte`, `tcp_ask`, `http_get` status,
  `http_get_byte` one body byte from the same GET, `thread_val`. File I/O,
  TCP, and HTTP **ran**. Not full M12, not `std.net`, not TLS/HTTP/2, not
  the PLAN.md backend swap. D4 remains open.
- **This slice.** Runtime array/slice index checks, user-written `str`
  (locals/params/returns), and IPv4 hostname resolve via `getaddrinfo` for
  `tcp_ask` / `http_get` / `http_get_byte`. Tests use `localhost` or
  `127.0.0.1` only.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **53** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13. Total **140**, all passed.

| Example | Exit |
|---|---|
| `examples/index_oob.sting` (runtime `a[i]` with `i=2` on `[i32; 2]`) | **1**, stderr `error: index out of bounds` |
| `examples/str_hi.sting` (`let s: str = "hi"` + param/return) | **11** |
| `http_get("localhost", port, "/")` | **200** (peer `127.0.0.1`) |
| localhost `http_get_byte(..., 0)` body `Hi!` | **72** (`H`) |
| `examples/return_42.sting` | **42** |
| localhost `http_get("127.0.0.1", port, "/")` | **200** |
| localhost `tcp_ask` | **77** |
| `examples/file_byte.sting` | **65** |
| `examples/thread_val.sting` | **9** |

Constant `a[2]` on `[i32; 2]` is a compile-time Sting error (no exe).
Unresolved host is `error: host not found` and a non-zero exit, not a fake
success. `http_get` and `http_get_byte` share one GET/parse path.

## Not done

Type inference, where-clauses, generic methods, multiple methods per trait,
trait objects, SMT / dependent types, std.net, HTTP/2, TLS, cookies,
redirects, chunked bodies, a full body API, IPv6, string concatenation /
UTF-8 APIs, D4 automatic parallelism, backend swap. D3 and D6 are open.
