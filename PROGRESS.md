# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M6.** Unchanged; independently verified.
- **M7.** `extern "C"` declarations call the Windows CRT. `putchar` / `abs` are
  real Sting bindings in `examples/std.sting`, loaded with `mod std;`. Invalid
  externs are Sting `error:` + `file:line:col`.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\ffi_putchar.sting -o ..\ffi_putchar.exe
..\ffi_putchar.exe
```

Result (after M7): **31** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6,
**5** M7. Total **71**, all passed.

| Input | Exit | stdout |
|---|---|---|
| `examples/return_42.sting` | **42** | |
| `examples/borrow_point.sting` | **8** | |
| `examples/ffi_putchar.sting` | **65** | `A\r\n` (CRT text mode) |

FFI command: `sting examples\ffi_putchar.sting -o ffi_putchar.exe` then
`ffi_putchar.exe`. Exit 65. Bytes `41 0D 0A` (`A` then CRLF from `putchar(10)`).

## Not done

`&mut`, lifetime syntax, generics, enum payloads, methods, `std.net` / crypto /
packet / sandbox, string type, runtime index checks, definite-return analysis,
Cranelift backend. D3 is open.
