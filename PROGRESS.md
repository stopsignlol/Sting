# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M5.** Unchanged; independently verified.
- **M6.** Ownership and borrowing foundation. Use-after-move, double move, and
  use of a moved field are Sting `error:` + `file:line:col`. They do not reach
  `cl.exe`. Shared `&T` compiles. `&mut T` is rejected. D3 is still open.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result (after M6): **25** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6.
Total **60**, all passed.

| Input | Exit |
|---|---|
| `examples/return_42.sting` | **42** |
| `examples/add.sting` | **14** |
| `examples/struct_point.sting` | **7** |
| `examples/enum_match.sting` | **2** |
| `examples/array_index.sting` | **20** |
| `examples/slice_index.sting` | **6** |
| `examples/modules.sting` | **11** |
| `examples/borrow_point.sting` | **8** |
| `compiler/tests/fail/use_after_move.sting` | **1**, no exe |

Use-after-move diagnostic:

```
error: use of moved value `p`
 --> compiler\tests\fail\use_after_move.sting:9:12
```

## Not done

`&mut`, lifetime syntax, generics, enum payloads, methods, runtime index checks,
definite-return analysis, Cranelift backend. D3 memory model is open; this
checker can change.
