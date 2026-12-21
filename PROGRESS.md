# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M8.** Unchanged; independently verified.
- **Cache fix.** Incremental compiler id is `CARGO_PKG_VERSION` +
  `whole-source-v2` + FNV-1a of `current_exe` bytes. Tampering the sidecar
  compiler field forces a rebuild.
- **M9.** Provisional generics (`fn id<T>`, `struct Wrapper<T>`, turbofish,
  monomorphization). One `trait` with one method, one `impl` for one type, call
  through a `T: Trait` bound. `comptime(expr)` folded to an `i32` used as a
  runtime constant. D6 still open; this is not the final generics model.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\generic_id.sting -o ..\generic_id.exe
..\generic_id.exe
cargo run --jobs 1 -- ..\examples\trait_answer.sting -o ..\trait_answer.exe
..\trait_answer.exe
cargo run --jobs 1 -- ..\examples\comptime_int.sting -o ..\comptime_int.exe
..\comptime_int.exe
```

Result: **43** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9. Total **98**, all passed.

| Example | Exit |
|---|---|
| `generic_id.sting` | **10** |
| `trait_answer.sting` | **11** (`through::<Point>(Point { x: 11 }).get`) |
| `comptime_int.sting` | **14** (`comptime(2 + 3 * 4)`) |

A trait method call on a type with no impl is a Sting error (`no method`).
A `comptime` expression that is not a compile-time integer is a Sting error.

## Not done

Type inference, where-clauses, generic methods, multiple methods per trait,
trait objects, contracts, std.net, backend swap. D3 and D6 are open.
