# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M4.** Unchanged; independently verified.
- **M5.** Type checking and diagnostics. Slice returns and other type errors
  are Sting `error:` + `file:line:col`. They do not reach `cl.exe`.
  Non-exhaustive `match` points at the `match`, not the enum variant.

## Defect fix (confirmed)

`fn first() -> [i32] { let a: [i32; 2] = [1, 2]; return a; }` previously type-checked
(array coerced to slice) and then `cl.exe` failed with C2440. Now:

```
error: cannot return slice `[i32]`; returning a slice is not allowed (it would dangle)
 --> compiler\tests\fail\return_slice.sting:1:15
```

Compiler exit 1, no exe, no `cl.exe` in the diagnostic.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result (after M5): **19** lib, **6** M2, **6** M3, **10** M4, **7** M5. Total **48**, all passed.

| Input | Exit |
|---|---|
| `examples/return_42.sting` | **42** |
| `examples/add.sting` | **14** |
| `examples/struct_point.sting` | **7** |
| `examples/enum_match.sting` | **2** |
| `examples/array_index.sting` | **20** |
| `examples/slice_index.sting` | **6** |
| `examples/modules.sting` | **11** |
| `compiler/tests/fail/return_slice.sting` | **1**, no exe |

## Not done

Ownership/borrowing, generics, enum payloads, methods, runtime index checks,
definite-return analysis, Cranelift backend.
