# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M23.** Unchanged; independently verified (m23: 212 tests).
- **This slice.** Optional `--backend=cranelift` (Cranelift 0.138.2) emits a
  COFF object and links it with the same MSVC `link.exe` the C path uses.
  C remains the default. The Cranelift path is incomplete: crate-root
  `fn name() -> i32 { return <expr>; }` with decimal literals, unary `-`, and
  `+` `-` `*` `/` only. Unsupported constructs are a Sting diagnostic and no
  exe; there is no silent C fallback. LLVM is not used. This is not a
  production backend swap.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: **70** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **8** M9, **4** M11, **18** M12, **10** M13, **7** M14, **5** M15,
**7** M16, **5** M17, **5** M18, **5** M19, **6** M20, **4** M21, **6** M22,
**5** M23, **6** M24. Total **218**, all passed.

| Program | Backend | Exit |
|---|---|---|
| `examples/return_42.sting` | C (default) | **42** |
| `examples/return_42.sting` | cranelift | **42** |
| `examples/add.sting` (`return 2+3*4`) | cranelift | **14** |
| `let x: i32 = 1; return x;` | cranelift | **1** (compile error, no exe) |

Cranelift pin: **0.138.2** (built; pin unchanged).

## Not done

Cranelift for `let` / `if` / `while` / calls / structs / I/O / spawn / checked
overflow. Closures, spawn of functions with arguments, a typed `JoinHandle`,
work stealing, D4 automatic parallelism, TLS, HTTP/2, nested / literal
patterns, tuple types as a language type, NLL, a complete backend swap.
D3 and D6 are open.
