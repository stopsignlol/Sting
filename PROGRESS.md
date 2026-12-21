# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0.** `compiler/` is a Cargo package named `sting`.
- **M1.** Lexer, parser, AST, spans, diagnostics.
- **M2.** Native exe: `return_42` exits 42, `add` exits 14.
- **M3.** Variables, extra functions, `if`/`else`, `while`, multiple returns.
- **M4.** Structs, enums + `match`, arrays, slices, modules. Independently
  verified M0–M3 still hold.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result (2026-12-21, after M4): **16** lib unit tests, **6** M2, **6** M3, **10** M4.
All passed. Total **38**.

From the repo root, using `compiler\target\debug\sting.exe`:

| Input | Output | Process exit code |
|---|---|---|
| `examples/return_42.sting` | `return_42.exe` | **42** |
| `examples/add.sting` | `add.exe` | **14** |
| `examples/vars.sting` | (M3 tests) | **14** |
| `examples/fn_add.sting` | (M3 tests) | **14** |
| `examples/if_else.sting` | (M3 tests) | **5** |
| `examples/while_countdown.sting` | (M3 tests) | **6** |
| `examples/multi_return.sting` | (M3 tests) | **10** |
| `examples/struct_point.sting` | `struct_point.exe` | **7** |
| `examples/enum_match.sting` | `enum_match.exe` | **2** |
| `examples/array_index.sting` | `array_index.exe` | **20** |
| `examples/slice_index.sting` | `slice_index.exe` | **6** |
| `examples/modules.sting` (loads `examples/util.sting`) | `modules.exe` | **11** |

CLI: `sting <input.sting> -o <output.exe>`.

## Not done

Ownership/borrowing, generics, enum payloads, methods, runtime index checks,
Cranelift backend. See KNOWN_ISSUES.md and ROADMAP.md.
