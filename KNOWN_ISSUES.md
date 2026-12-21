# Known issues

- `cl.exe` is not on PATH. The driver resolves `cl.exe` plus INCLUDE/LIB from
  the Visual Studio / Windows SDK layout **once per process** and invokes
  `cl.exe` directly. It does not run `vcvars64.bat` on each compile. If layout
  discovery fails, it falls back to capturing `vcvars64.bat` once. Nested
  `cmd.exe /C call "path with spaces"` quoting is still broken under
  CreateProcess; the compile path no longer relies on that.
- The host rustc/cargo link of `sting.exe` itself prints
  `LNK4044: unrecognized option '/fuse-ld=lld'`. That is the Rust toolchain on
  this machine, not the Sting driver.
- Generated C uses `int32_t` arithmetic. Signed `+` `-` `*` and unary `-`
  overflow abort at run time (`error: arithmetic overflow`, `exit(1)`).
  Constant overflow is a compile-time Sting error. Division by a constant
  `0` is a compile-time error; runtime `/ 0` aborts (`error: division by
  zero`). Remainder `%` is not in the language. A function path that can
  finish without `return` is a compile-time Sting error. `while` is not
  assumed to run.
- `i32::MIN` cannot be written as a decimal literal.
- Negative `main` return values become unsigned Windows process exit codes.
- Missing-semicolon diagnostics point at the following token (often `}`).
- Non-constant array/slice indexes abort at run time (`error: index out of
  bounds`, `exit(1)`). Constant indexes on `[T; N]` that are out of range are
  compile-time Sting errors. Slice index of a call that is evaluated twice in
  generated C is a known emission quirk; slice-returning functions remain
  banned.
- Slice `[T]` is a fat pointer. A function may not return `[T]`; that is a
  Sting diagnostic. Moving a slice binding invalidates it; array→slice at a
  call consumes the array as a value.
- `&mut T` is implemented for locals and parameters (field assign through the
  reference). Returning `&T`/`&mut T`, reference fields, and arrays/slices of
  references are rejected because this checker cannot prove they do not dangle.
- The borrow checker is scope-depth and whole-variable. It does not implement
  NLL, two-phase borrows, reborrows (`&mut T` as `&T`), field-level loans, or
  `*r = expr`. Overlapping `&` and `&mut` is a compile error. Use of a binding
  while it is mutably borrowed is a compile error. If it cannot prove a case,
  it rejects. **D3 is open; this checker can change.**
- Enum payloads are `i32` or named structs only, in tuple form `A(i32)` or
  struct form `B { x: i32 }`. Nested / literal / `ref` / `mut` / `@` patterns,
  `..` rest, `if let`, tuple types as a language type, and enum/`str`/array/
  slice/ref/generic payloads are not in this slice. `match` arms are
  expressions, not statement blocks. Enums with a struct payload are not
  Copy; unit and i32-only payload enums are Copy.
- D3 (memory model) is open. M6 is a foundation and can change.
- `extern "C"` is i32-only. No struct FFI, no other ABIs. `putchar(10)` goes
  through the CRT in text mode, so Windows writes CRLF. `str` is a Copy
  pointer to static bytes: locals, params, and returns are allowed. No
  concatenation, indexing, or UTF-8 API.
- There is no `std` search path and no `std.net` / TLS / HTTP/2 / crypto /
  packet / sandbox. `examples/std.sting` is an ordinary module file. M12
  `tcp_ask` / `http_get` / `http_get_byte` / `http_post` / `http_post_byte` take a host from the program:
  dotted IPv4 or the system resolver (`getaddrinfo`, IPv4). Tests use
  `localhost` or `127.0.0.1`. `http_get_byte` is one body byte from that
  same GET. `http_post` is one POST with `Content-Length` and a `str` body;
  `http_post_byte` is one body byte from that same POST. Response bodies
  with `Transfer-Encoding: chunked` are decoded; malformed or truncated
  chunks are `exit(1)`, not a partial byte. `Content-Length` bodies still
  work. `http_get_header` / `http_post_header` add one caller-supplied
  request header. After decoding, CR/LF in the name or value is a runtime
  `invalid http header` and the request is not sent. String literals decode
  `\n` `\r` `\t` `\\` `\"`; other escapes are Sting errors.
  No multipart, cookies, redirects, or TLS. `file_byte` is
  one-byte local fread. `file_write` creates or truncates a local file and
  writes a `str` as bytes; it does not append, mkdir, or list directories.
  Failed open or write is `exit(1)`, not silent success. `thread_val` is one
  join-thread. `spawn f()` / `join(handle)` start a no-arg `i32` function on
  another OS thread; a second join or invalid handle is `exit(1)`. D4 automatic
  parallelism is open. There is no work-stealing runtime.
- `sting fmt` is AST-based: comments and original layout are dropped. It does
  not type-check; a type-incorrect program that still parses will be rewritten.
- Incremental compile is whole-source-v2 (crate root + `mod name;` files + a
  fingerprint of the running compiler binary). It is not function-level. The
  compiler id is not version-only.
- M9 generics are a provisional monomorphizing slice. D6 is open. Turbofish is
  required; there is no inference. Nested generic bounds, where-clauses, generic
  methods, generic traits, and multiple methods per trait are not implemented.
  The one-trait / one-impl / one-method slice and `comptime` integer fold are
  real, not keyword rejections.
- PLAN.md's M8 is the memory model and is still blocked on D3. This slice's M8
  is diagnostics / fmt / incremental only.
- M11 contracts are a constant-folder plus runtime `exit(1)`. They are not a
  prover: no SMT, no dependent types, no quantifiers, no `old()`, no loop
  invariants. `&&` / `||` / `!` are still missing, so compound contracts are
  not expressible. Compile-time `ensures` only folds a function whose body is
  a single `return` of a const-evaluable expression.
- The C backend is the default and the complete language path. Cranelift
  **0.138.2** is an optional `--backend=cranelift` object path: crate-root
  and `mod name;` functions `fn name(i32...) -> i32` (including
  `name::function` calls) with `let` / `let mut` of `i32`, `i32`-field
  structs, or enums (unit and `i32`/struct payloads), assignment (including
  `let mut` field assign), `return`, `if` / `else`, `while`, comparisons,
  struct literals, field reads, variant construction, `match` that binds
  payloads and yields `i32`, `file_byte` / `file_write`, `http_get` /
  `http_get_byte`, and `http_post` / `http_post_byte` (same status, body,
  Content-Length, chunked, and error behavior as C). Runtime overflow and
  `/ 0` abort with the same messages as C. It still rejects traits, methods,
  extra headers, TLS, HTTP/2, `spawn`, nested/non-`i32` struct fields,
  struct params/returns, and the rest. Unsupported syntax is
  a Sting diagnostic and no exe; there is no silent C fallback of the Sting
  program. LLVM is not used. This is not a production backend swap.
