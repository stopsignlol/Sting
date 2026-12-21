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
  `http_get_byte` one body byte from the same GET, `thread_val`. Not full
  M12, not `std.net`, not TLS/HTTP/2, not the PLAN.md backend swap.
- **M13.** Runtime array/slice index checks, user-written `str`, IPv4
  hostname resolve. Independently verified (`docs/audit/m13-verify.md`).
- **This slice.** Three confirmed defects from `docs/audit/current-gaps.md`:
  missing `return` is a compile error; signed `+` `-` `*` and unary `-`
  overflow abort (constant overflow is a compile error); `/ 0` aborts at
  run time and is a compile error when the divisor is a constant 0.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **59** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14. Total **153**,
all passed.

| Program | Exit |
|---|---|
| `tests/fail/missing_return.sting` | sting **1**, no exe, `error: function \`main\` may finish without \`return\`` at `1:4` |
| `examples/overflow_add.sting` (`a + b` with 2000000000) | **1**, stderr `error: arithmetic overflow` |
| `examples/div_zero.sting` (`1 / z` with `z = 0`) | **1**, stderr `error: division by zero` |
| `examples/return_42.sting` | **42** |
| `examples/str_hi.sting` | **11** |

Constant `2000000000 + 2000000000` and `1 / 0` are compile-time Sting
errors (no wrapping). Remainder `%` is not in the language.

## Not done

Type inference, where-clauses, generic methods, multiple methods per trait,
trait objects, SMT / dependent types, std.net, HTTP/2, TLS, cookies,
redirects, chunked bodies, a full body API, IPv6, string concatenation /
UTF-8 APIs, remainder `%`, D4 automatic parallelism, backend swap. D3 and
D6 are open. `i32::MIN` still cannot be written as a decimal literal.
