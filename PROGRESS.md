# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0.** `compiler/` is a Cargo package named `sting`. `cargo test --jobs 1` in
  that directory builds `sting.exe`.
- **M1.** Hand-written lexer and recursive-descent parser with byte spans.
  Diagnostics print `error:` and ` --> file:line:col`.
- **M2.** Full pipeline to a native exe via emitted C and `cl.exe`.
- **M3.** Variables, extra functions, `if`/`else`, `while`, multiple returns.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Result: 13 lib unit tests, 6 M2 tests, 6 M3 tests, all passed.

From the repo root, using `compiler\target\debug\sting.exe`:

| Input | Output | Process exit code |
|---|---|---|
| `examples/return_42.sting` | `return_42.exe` | **42** |
| `examples/add.sting` | `add.exe` | **14** |
| `examples/vars.sting` | `vars.exe` | **14** |
| `examples/fn_add.sting` | `fn_add.exe` | **14** |
| `examples/if_else.sting` | `if_else.exe` | **5** |
| `examples/while_countdown.sting` | `while_countdown.exe` | **6** |
| `examples/multi_return.sting` | `multi_return.exe` | **10** |
| `compiler/tests/fail/missing_semi.sting` | (none) | **1**, diagnostic at `3:1`, no exe |

Example CLI:

```
sting examples/return_42.sting -o return_42.exe
```

## Not done

M4–M12. No compiler benchmarks. Cranelift is not in this crate (D11 lives under
`experiments/d11/`, owned by another agent).
