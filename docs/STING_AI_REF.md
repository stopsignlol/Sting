# Sting 1.0 quick reference

Start with [a complete program](../examples/v1.sting). Use `sting check` after editing. Use `sting fix --dry-run` before applying fixes.

## Write a program

- Declare `fn main() -> i32`. Exit code zero means success. Write `return expr;` or leave the final expression without a semicolon.
- Bind with `let x = 1;` or `let mut x: i32 = 1;`. A declaration such as `type Count = i32;` introduces a local type spelling for subsequent annotations in the module.
- Scalar types include `i32`, `i64`, `u32`, `u64`, `f64`, `bool` and `()`. Comparisons yield `bool`. Use `(x > 0) as i32` for 0 or 1. Integer predicates such as `str_eq(a,b)` still return `i32`. Convert with `!= 0` when combining them with boolean conditions.
- Use `if`, `while`, `loop { ... }`, `break;`, `continue;` and `for i in 0..n`. Use both boolean patterns or a wildcard. String matches need a wildcard. Give each string or boolean literal its own arm.
- Use `(a,b)`, `pair.0`, `pair.1`, and `let (mut x, _) = pair;`. Tuples hold two through eight elements.
- Use `str` for borrowed strings and `String::from("text")` for owned storage. `s.as_str()` borrows. Keep the owner alive. Interpolation produces a `String` and accepts identifiers of type `str`, `String`, `i32`, `i64` or `u64`. Compute expressions before interpolation.
- `str_contains(haystack,needle)` returns a boolean and works in `needs()`. `i32_to_str`, `i64_to_str` and `u64_to_str` return owned strings. `str_parse_i32` and `str_parse_i64` return a result with error 1 for syntax and 2 for overflow.
- An explicit `needs()` declares purity. Other capabilities are `io`, `fs`, `net`, `proc`, `concurrency` and `clock`. Unannotated functions can use ambient capabilities. Annotations are checked at compile time.
- `&T` borrows and `&mut T` permits mutation. A returned borrow needs a unique source parameter. Avoid storing references in containers. Use `copy struct` only with copyable fields.
- Use `Option<T>`, `Result<T,E>`, `?`, `if let`, `while let` and `let ... else` for fallible work. `unwrap()` traps on failure. `unwrap_or` evaluates its default eagerly.
- Use `Vec<T>` for typed collections, `buf_new(limit)` for bytes and `Arena::new(capacity)` for bounded allocations. Check handle errors. Join users of a buffer or channel before freeing it.

## Import a library

Set `STING_STD_PATH` to the absolute path of the [stdlib directory](../stdlib/), or install that directory beside the executable or one directory above its containing folder.

```rust
use std::hex::err_invalid_char;
fn main() -> i32 { err_invalid_char() - 1 }
```

Alternatively write `mod std::hex;` and call `std::hex::err_invalid_char()`. For local files use `mod name;` and place `name.sting` beside the source.

## Useful commands

| Goal | Command |
| --- | --- |
| Diagnose | `sting check file.sting` |
| Preview or apply edits | `sting fix --dry-run file.sting` or `sting fix file.sting` |
| Build | `sting --release file.sting -o app` |
| Run tests | `sting test file.sting` |
| Emit an object | `sting obj file.sting -o app.obj` |
| Start editor services | `sting lsp` |

Use the C backend for the full seed feature set. Consult [known limitations](../KNOWN_ISSUES.md) before relying on formatting, FFI, threads, or the self-hosted subset.
