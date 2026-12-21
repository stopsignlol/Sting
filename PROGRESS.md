# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M8.** Unchanged; independently verified.
- **Cache fix.** Incremental compiler id is `CARGO_PKG_VERSION` + format +
  FNV-1a of `current_exe` bytes. Tampering the sidecar compiler field forces a
  rebuild (`incremental_misses_when_compiler_identity_changes`).
- **M9 (partial).** `fn id<T>` and `struct Wrapper<T>` monomorphize. Turbofish
  required. `trait` / `comptime` rejected. D6 still open.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- ..\examples\generic_id.sting -o ..\generic_id.exe
..\generic_id.exe
```

Result: **38** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6, **5** M7,
**7** M8, **6** M9. Total **91**, all passed.

`examples/generic_id.sting` exit **10** (`id::<i32>(7)` + `id::<Point>` +
`Wrapper::<i32>`).

## Not done

Traits, `impl`, `comptime`, type inference, where-clauses, generic methods,
contracts, std.net, backend swap. D3 and D6 are open.
