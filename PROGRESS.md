# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M11.** Unchanged; independently verified.
- **M10 vcvars.** Independently remeasured: cold compile of `return_42` fell
  from 3389.157 ms to 298.282 ms. Overhead removal, not a language speedup.
- **M11.** Function contracts: one `requires` and one `ensures` per function.
  Constant calls are checked at compile time. Other calls keep a runtime
  abort (`exit(1)` + stderr). Not a prover.
- **M12 slice (bounded).** Local `file_byte`, `tcp_ask(host, port, msg)` with
  the host named by the program (dotted IPv4, no DNS, no hardcoded 127.0.0.1
  in the helper), `thread_val` join-thread. File I/O and TCP **ran**. This is
  not full M12, not `std.net`, not HTTP, not the PLAN.md backend swap. D4
  remains open.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **51** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **11** M12. Total **121**, all passed.

| Example | Exit |
|---|---|
| `examples/file_byte.sting` (CWD `examples/`, `file_byte.txt` first byte `A`) | **65** |
| localhost `tcp_ask("127.0.0.1", port, "hi")` (listener 127.0.0.1, response 77) | **77** |
| `examples/thread_val.sting` | **9** |
| missing file | **1** (`error: cannot open file`) |
| connection refused | **1** (`error: connection refused`) |
| empty / invalid tcp host | **1** |
| `contract_abs.sting` | **7** |
| `contract_runtime_fail.sting` | **1** |

The TCP program names the host. The C helper uses `inet_pton` on that
argument. Tests bind a local listener only.

## Not done

Type inference, where-clauses, generic methods, multiple methods per trait,
trait objects, SMT / dependent types, std.net, HTTP/TLS, DNS, a general
string type, D4 automatic parallelism, backend swap. D3 and D6 are open.
