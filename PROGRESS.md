# Progress

Date: 2026-12-21. Host: Windows 10, rustc 1.98.1, MSVC 14.44.35207.

## Passed

- **M0–M7.** Unchanged; independently verified.
- **M8.** JSON diagnostics, `sting fmt`, whole-source incremental reuse.

## Commands

```
cd compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
cargo run --jobs 1 -- --error-format=json tests\fail\use_after_move.sting
cargo run --jobs 1 -- fmt ..\examples\fmt_messy.sting
```

Result (after M8): **35** lib, **6** M2, **6** M3, **10** M4, **7** M5, **6** M6,
**5** M7, **6** M8. Total **81**, all passed.

JSON (stderr, exit 1):

```
{"file":"C:\\Users\\Crusher\\Desktop\\Sting\\compiler\\tests\\fail\\use_after_move.sting","line":9,"column":12,"severity":"error","message":"use of moved value `p`"}
```

`sting fmt examples\fmt_messy.sting` rewrites to:

```
fn main() -> i32 {
    return 2 + 3 * 4;
}
```

A second `fmt` is a no-op. Incremental cache: `<exe>.sting-inc` holds compiler
id + FNV-1a of crate-root and `mod name;` file bytes. Unchanged source reuses
the exe; a byte change rebuilds.

## Not done

`&mut`, lifetime syntax, generics, enum payloads, methods, `std.net` / crypto /
packet / sandbox, string type, runtime index checks, definite-return analysis,
Cranelift backend, function-level incremental compile, comment-preserving fmt.
D3 is open. PLAN.md's M8 (memory model) is still blocked on D3.
