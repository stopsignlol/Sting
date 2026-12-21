# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M9.** Unchanged; independently verified.
- **M10 vcvars.** Independently remeasured: cold compile of `return_42` fell
  from 3389.157 ms to 298.282 ms. Overhead removal, not a language speedup.
- **M11.** Function contracts: one `requires` and one `ensures` per function.
  Constant calls are checked at compile time. Other calls keep a runtime
  abort (`exit(1)` + stderr). Not a prover.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\contract_abs.sting -o ..\contract_abs.exe
..\contract_abs.exe
cargo run --jobs 1 -- ..\examples\contract_runtime_fail.sting -o ..\contract_runtime_fail.exe
..\contract_runtime_fail.exe
```

Result: **47** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11. Total **106**, all passed.

| Example | Exit |
|---|---|
| `contract_abs.sting` | **7** (`abs(7)` with `requires` / `ensures`) |
| `contract_runtime_fail.sting` | **1** (`abs(load())`, stderr `contract violation: requires`) |
| `generic_id.sting` | **10** |
| `trait_answer.sting` | **11** |
| `comptime_int.sting` | **14** |

`compiler/tests/fail/contract_const.sting` (`abs(0 - 1)`) is a Sting error,
no exe.

## Not done

Type inference, where-clauses, generic methods, multiple methods per trait,
trait objects, SMT / dependent types, std.net, backend swap. D3 and D6 are
open. The contract checker does not prove arbitrary postconditions; it folds
constant calls and otherwise checks at run time.
