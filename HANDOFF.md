# Handoff

For a fresh agent picking up the seed compiler.

## Status

M0–M7 passed on 2026-12-21. `sting` compiles a Rust-like subset to a native
Windows exe (C + `cl.exe`). Programs can declare `extern "C" fn` and call CRT
functions (`putchar`, `abs`). `examples/std.sting` is a real module, not a
compiler search path. D3 is still open.

See PROGRESS.md for commands and exit codes.

## Commands

```
cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\ffi_putchar.sting -o ..\ffi_putchar.exe
..\ffi_putchar.exe; echo $LASTEXITCODE
```

Expected: tests all pass (71); last command prints `A` and exit **65**.

CLI shape: `sting <input.sting> -o <output.exe>`.

`mod util;` loads `util.sting` next to the file that contains the `mod` item.
Same rule for `mod std;` → `std.sting`.

## Next task

Do **not** start generics (M9), std.net, crypto, a GC, or a backend swap unless
the owner unblocks them. D3 is open; do not treat M6 as the final memory model.

Reasonable next language work, only if the owner asks:

1. `&mut T` with a correct borrow stack, or field assignment (`p.x = …`).
2. Enum variant payloads / tuples.
3. Runtime bounds checks on non-constant indexes; definite-return analysis.
4. M9 generics, when unblocked.
5. M12 backend swap after D11, behind the same AST.

## File map

| Path | Role |
|---|---|
| `compiler/src/check.rs` | Types, moves, `&T`, extern "C" i32 FFI |
| `compiler/tests/m7.rs` | FFI acceptance; invalid extern diagnostics |
| `examples/std.sting` | Real `pub extern "C"` CRT bindings |
| `examples/ffi_putchar.sting` | `std::putchar` / `std::abs`, exit 65 |
| `compiler/tests/m2.rs` … `m6.rs` | Earlier acceptance |

Do not touch: `PLAN.md`, `experiments/**`, `harness/**`, `docs/audit/**`.
