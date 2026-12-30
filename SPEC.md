# Spec (this compiler slice)

This is the language the seed compiler in `compiler/` actually implements. It is
Rust-familiar by user override. It is **not** a freeze of Sting's surface syntax
(D7), generics (D6), traits, or the memory model (D3).

File extension: `.sting`. Entry point: crate-root `fn main() -> i32`. The process
exit code is `main`'s return value.

## Implemented

```
program     := item*
item        := "pub"? (fn | extern_fn | struct | enum | mod | trait | impl)
fn          := "fn" ident fn_type_params? "(" params? ")" "->" type contract* "{" stmt* "}"
contract    := "requires" expr | "ensures" expr
extern_fn   := "extern" "\"C\"" "fn" ident "(" params? ")" "->" type ";"
struct      := "struct" ident type_params? "{" fields "}"
type_params := "<" ident ("," ident)* ","? ">"
fn_type_params := "<" ident (":" ident)? ("," ident (":" ident)?)* ","? ">"
trait       := "trait" ident "{" "fn" ident "(" "self" ")" "->" type ";" "}"
impl        := "impl" ident "for" type "{" fn "}"
enum        := "enum" ident "{" enum_variant ("," enum_variant)* ","? "}"
enum_variant := ident | ident "(" type ("," type)* ","? ")" | ident "{" fields "}"
mod         := "mod" ident "{" item* "}" | "mod" ident ";"
params      := param ("," param)*
param       := ident ":" type | "self"
fields      := ident ":" type ("," ident ":" type)* ","?
type        := "i32" | "str" | "Buf" | "&" "mut"? type | path type_args? | "[" type ";" int "]" | "[" type "]"
type_args   := "<" type ("," type)* ","? ">"
stmt        := let | assign | return | if | while | for | expr ";"
let         := "let" "mut"? ident ":" type "=" expr ";"
assign      := ident ("." ident)* "=" expr ";"
return      := "return" expr ";"
if          := "if" expr "{" stmt* "}" ("else" (if | "{" stmt* "}"))?
while       := "while" expr "{" stmt* "}"
for         := "for" ident "in" expr (".." | "..=") expr "{" stmt* "}"
expr        := or
or          := and ("||" and)*
and         := cmp ("&&" cmp)*
cmp         := add (("==" | "!=" | "<" | "<=" | ">" | ">=") add)*
add         := mul (("+" | "-") mul)*
mul         := unary (("*" | "/") unary)*
unary       := "!" unary | "-" unary | "&" unary | "*" unary | postfix
postfix     := primary ("." ident ("(" args? ")")? | "[" expr "]")*
primary     := int | string | "self" | "comptime" "(" expr ")" | "spawn" path "(" ")" | path call_or_struct_or_var | "(" expr ")" | "[" expr,* "]" | match
call        := path turbofish? "(" args? ")"
struct_lit  := path turbofish? "{" ident ":" expr,* "}"
turbofish   := "::" type_args
match       := "match" expr "{" (pat "=>" expr ","?)+ "}"
pat         := path | path "(" ident ("," ident)* ","? ")" | path "{" pat_field ("," pat_field)* ","? "}" | "_"
pat_field   := ident | ident ":" ident
path        := ident ("::" ident)*
```

- Semicolons are required. There is no implicit return from a trailing expression.
- Comments: `//` to end of line, nested `/* ... */`.
- Integer literals are decimal only and must fit in `i32`.
- String literals decode `\n`, `\r`, `\t`, `\\`, and `\"`. A raw newline or
  CR inside the quotes is still an unterminated string. Any other `\` escape
  is a Sting error.
- Identifiers are ASCII `[A-Za-z_][A-Za-z0-9_]*`.
- `if` / `while` conditions are `i32` or `bool`: for `i32`, `0` is false and nonzero is true; for `bool`, `false` is false and `true` is true.
- Comparisons yield `0` or `1` and require `i32` operands.
- Logical `&&`, `||`, and `!` accept `bool` (and `i32` for backward compatibility). `&&` and `||`
  short-circuit, treat `0` as false and nonzero as true, and yield exactly `0`
  or `1`; `!x` yields `1` for `0` and `0` otherwise. They work in `if`,
  `while`, `comptime`, and contract expressions; `comptime` and compile-time
  contract checking use the same truth rules. Precedence: `!` tightest, then
  `*` / `/`, then `+` / `-`, then comparisons, then `&&`, then `||`.
- Binary `*` / `/` / `%` bind tighter than `+` / `-`, which bind tighter than shifts (`<<`/`>>`), `&`, `^`, `|`, comparisons, `&&`, `||` (Rust/C order). Unary `!`, `-`, `&`, and `*`
  bind tighter than binary `*` / `/`.
- Every path through a function body must reach a `return`. A function that
  can finish without `return` is a Sting error with `file:line:col`. The
  compiler does not emit C that falls off the end. `while` and `for` are not
  treated as always-taken; a return after the loop (or in both `if`/`else`
  branches) is required.
- `for i in START..END { ... }` (half-open) and `for i in START..=END { ... }`
  (inclusive) iterate an immutable `i32` loop variable `i` over an `i32`
  range. START and END are `i32` expressions evaluated once, in source order,
  in the enclosing scope (they may read an outer variable with the same name)
  before the first iteration. START > END runs the body zero times. `i` is
  scoped to the loop body as a new scope (it shadows an outer binding and is
  not visible after the loop; assigning to it is an error). `break;` and
  `continue;` work inside `for` like `while`, nested loops work, and `return`
  may leave the function from the body. `..=` treats an end of `i32::MAX`
  without overflowing. `..` is only valid in the `for` range header; `..=`
  must be adjacent (no spaces). Cranelift and `--freestanding` reject `for`.
- Signed `i32` `+`, `-`, `*` and unary `-` are checked. Constant overflow is
  a compile-time Sting error. Runtime overflow prints `error: arithmetic overflow`
  and `exit(1)`. It is not C undefined behavior.
- Division is toward zero. A constant divisor of `0` is a compile-time Sting
  error. Runtime division by zero prints `error: division by zero` and
  `exit(1)`. `INT32_MIN / -1` is overflow, not a quotient. Remainder `%` is
  implemented since v2 (`sting_rt_rem`), with division-by-zero and `INT32_MIN % -1` checked.
- Functions may be called before they are defined. Crate-root `main` takes no
  parameters and returns `i32`.
- `let` bindings are immutable unless `let mut`. Assignment to an immutable
  binding is an error. Nested `if` / `while` / `for` bodies are new scopes.
- Structs have one or more fields. Construction is `Name { field: expr, ... }`.
  All fields required. Field read is `expr.field`. Auto-deref applies to
  `r.field` when `r` is `&T` or `&mut T`. Field assignment is `p.x = expr;`
  on a `let mut` struct, or `r.x = expr;` when `r` is `&mut T`. Assignment
  through an immutable binding is a Sting error.
- Enums may be unit variants (`Color::Green`) or carry a payload. A variant
  may carry one or more `i32` or named-struct fields in tuple form
  (`A(i32)`, `Dot(Point)`) or struct form (`B { x: i32 }`). Construction is
  `E::A(1)` or `E::B { x: 1 }`. `match` binds the payload
  (`E::A(x)`, `E::B { x }`, `E::B { x: n }`) and may return it. `_` in a
  payload slot discards that field. A non-exhaustive `match` is a compile
  error pointing at the `match` expression. Matching the wrong payload
  shape (unit vs tuple vs struct, wrong arity, missing or unknown field)
  is a compile error with no exe. Unit enums still work. Payload types
  other than `i32` and named structs are rejected.
- `[T; N]` is a fixed array, `N > 0`. `[T]` is a slice (pointer + length). An
  array may be passed where a slice of the same element type is expected.
  Indexing is `a[i]` with an `i32` index. Constant indexes on arrays
  that are out of range are compile-time Sting errors. Non-constant
  array and slice indexes are checked at run time: an out-of-range index
  prints `error: index out of bounds` to stderr and `exit(1)`. It must not
  read arbitrary memory. Fixed-array element assignment (M53) supports
  `a[i] = v;`, `a[i].field = v;`, nested `a[i][j] = v;`, and whole-struct
  element assignment when the base is a mutable `let mut` fixed array:
  index expression(s) are evaluated once left-to-right, then the RHS once,
  then the bounds check, then the store (a trap occurs before any store).
  Constant OOB assignment is a compile-time error; dynamic OOB traps with
  `error: index out of bounds` exit 1. M56 extends element assignment to
  mutable slice bindings and mutable slice fields (`let mut s: [T]`,
  `x.s[i] = v`, nested targets, `s[i].f = v`, slices of structs) with the
  same index->RHS->bounds->store single-evaluation order; slice constant OOB
  is a runtime trap because slice length is not in its type. Slice parameters
  and immutable bases/fields, and indexing/assignment through references, are
  rejected. Slice and non-stable array index bases are hoisted so base and
  index are each evaluated once. Struct slice fields may be initialized from
  inline array literals or array variables (`S { s: [1,2,3] }`) with
  conservative provenance checks rejecting dangling returns/inner-scope field
  assignments; returning a slice field from a slice parameter is allowed.
  Cranelift/`--freestanding` reject arrays and slices.
- `mod name { ... }` is an inline module. `mod name;` loads `name.sting` from the
  directory of the file that contains the `mod` item. Cross-module calls use
  `path::fn`. Items in a submodule are private unless marked `pub`. Crate-root
  items are visible without `pub`.
- `extern "C" fn name(params) -> type;` declares a C function. Only ABI `"C"` is
  accepted. Parameters and the return type must be `i32`. There is no body. The
  C linker name is the unprefixed identifier (`putchar`, not `sting_putchar`).
  `cl.exe` is invoked with `ws2_32.lib` so the localhost TCP helper can link.
- There is no compiler-injected `std` search path. `examples/std.sting` is a
  real Sting file (`pub extern "C" fn putchar` / `abs`) loaded with `mod std;`
  from the same directory.
- **`str`:** `"..."` is a `str` (pointer to static bytes). Escapes are still
  rejected. `str` may be used as a local, parameter, or return type
  (`let s: str = "hi";`). It is Copy. Using `str` where `i32` is required is
  a Sting error. Builtin path/host/payload arguments still take `str`. This
  is not concatenation, indexing, or a UTF-8 API.
- **`Buf` (provisional; M2/M3 foundation):** a bounded byte buffer. It is a
  Copy nominal runtime handle, not a Sting reference: copying a handle does not
  copy bytes, and passing a value to a function never consumes it. It is not an
  `i32`, and `Buf == Buf` is a type error. The C runtime has a fixed table of
  64 live buffers per process, each with a fixed capacity chosen at creation.
  Every byte operation is fallible and returns an `i32` error code rather than
  aborting: `0` success, `-1` invalid argument/handle or I/O open failure,
  `-2` limit exceeded, `-3` index out of range, `-4` no free buffer slot or
  memory, `-5` I/O read/write failure. A failed `Buf` is a negative `i32`
  immediately stored in a `Buf`; passing it to any `buf_*` function returns
  that same code unchanged. Freed handles become stale: `buf_free` clears the
  slot and advances the handle generation, so later use of the old handle
  returns `-1` even after the slot is reused. `Result<T,E>`, `Option<T>`, and
  `?` are now available (see Core Language v2 below), but `Buf` keeps its
  explicit `i32` error codes as the stable low-level API.
  - `buf_new(limit: i32) -> Buf` — allocate an empty buffer of capacity
    `limit` bytes (`limit >= 0`). A negative limit returns a failed `Buf` (`-1`).
  - `buf_from_file(path: str, limit: i32) -> Buf` — read the whole local file
    into a new buffer, binary-safe. A file larger than `limit` returns a
    failed `Buf` (`-2`); a missing/unopenable file returns `-1`.
  - `buf_len(buf: Buf) -> i32` — current byte length, or a propagated error.
  - `buf_get(buf: Buf, index: i32) -> i32` — byte (`0`–`255`) at `index`, or
    `-3` when `index < 0` or `index >= buf_len(buf)`.
  - `buf_push(buf: Buf, byte: i32) -> i32` — append one byte (`0`–`255`);
    `-1` if `byte` is outside that range, `-2` if already at capacity.
  - `buf_write_file(path: str, buf: Buf) -> i32` — create/truncate `path` and
    write exactly the buffer's bytes, binary-safe. A failed `Buf` propagates
    before any file is touched. No output file is created on `-1`.
  - `buf_free(buf: Buf) -> i32` — release the buffer; a second free or any
    later use of a copied stale handle returns `-1`.
- **M12 builtins (crate-root, always in scope):**
  - `file_byte(path, index) -> i32` — open `path` (`str`) as a local file,
    return the byte at `index` (`i32`) as `i32` (0–255). A missing file, a
    failed open, or an out-of-range index prints `error: cannot open file` or
    `error: file index out of range` to stderr and `exit(1)`. The compiler
    does not embed an example filename.
  - `file_write(path, data) -> i32` — create or truncate the local file at
    `path` (`str`) and write the bytes of `data` (`str`). Returns `0` on
    success. An empty path, a failed open, or a failed write prints
    `error: cannot open file` or `error: cannot write file` to stderr and
    `exit(1)` — not silent success. The compiler does not embed an example
    filename. Tests pass a temp path. This is not append, mkdir, or a
    directory API.
  - `tcp_ask(host, port, msg) -> i32` — TCP connect to `host`:`port`, send
    the bytes of `msg`, read one response byte, return it as `i32`. `host` is
    a `str`: dotted IPv4 (`inet_pton`) or a hostname resolved with the
    system resolver (`getaddrinfo`, IPv4 only). The helper does **not**
    hardcode 127.0.0.1. Empty `host` prints `error: missing tcp host` and
    `exit(1)`. A name that does not resolve prints `error: host not found`
    and `exit(1)`. Connection failure prints `error: connection refused`
    and `exit(1)`. Tests use `localhost` or `127.0.0.1` only.
    There is no host allowlist, public-internet client, TLS, proxy, or scanner.
  - `http_get(host, port, path) -> i32` — HTTP/1.1 GET on the same TCP connect
    path as `tcp_ask`. `host` is dotted IPv4 or a resolvable hostname, `path` is an origin-form path
    starting with `/` (empty path means `/`). Sends
    `GET path HTTP/1.1` plus `Host` and `Connection: close`. Returns the
    numeric status code from the status line (`HTTP/1.x NNN`). A response
    that is not HTTP/1.x, a short/garbage reply, or a connect/send failure
    is a runtime error (`error: not an HTTP response` or
    `error: connection refused`) and `exit(1)` — never a fake 200.
  - `http_get_byte(host, port, path, index) -> i32` — same HTTP/1.1 GET as
    `http_get`: one response supplies both the status line and the body.
    After `\r\n\r\n`, the body is the remaining bytes, truncated by
    `Content-Length` when that header is present. If `Transfer-Encoding`
    is `chunked`, the body is the decoded chunk payload instead. A
    malformed chunk size or truncated chunk is `error: invalid http chunk`
    and `exit(1)` — not a partial byte. Returns body[`index`] as `i32`
    (0–255). An index `< 0` or past the body prints
    `error: http body index out of range` and `exit(1)` — not a silent 0.
    The body is not invented. No TLS, HTTP/2, cookies, redirects, or browser.
  - `http_post(host, port, path, body) -> i32` — HTTP/1.1 POST on the same
    TCP connect path as `http_get`. Sends `POST path HTTP/1.1`, `Host`,
    `Connection: close`, and `Content-Length` equal to the byte length of
    `body` (`str`), then the body bytes. Returns the numeric status code.
    A non-HTTP reply or connect/send failure is a runtime error and
    `exit(1)` — never a fake 200. No TLS, HTTP/2, cookies, redirects, or
    chunked encoding. Tests use `127.0.0.1` only.
  - `http_post_byte(host, port, path, body, index) -> i32` — same HTTP/1.1
    POST as `http_post`. One response supplies both the status line and the
    body. Chunked `Transfer-Encoding` is decoded the same way as
    `http_get_byte`. Returns body[`index`] as `i32` (0–255). An index `< 0`
    or past the body prints `error: http body index out of range` and
    `exit(1)` — not a silent 0. No TLS, HTTP/2, cookies, or redirects.
  - `http_get_header(host, port, path, name, value) -> i32` — same GET as
    `http_get`, plus one extra request header `name: value`. Name and value
    come from the program (`str`). After string-escape decoding, a name or
    value that contains CR or LF is a runtime error (`error: invalid http
    header`) and `exit(1)`. The request is not sent. Header injection is
    not allowed. Returns the numeric status code.
    Tests use `127.0.0.1` only. No TLS, HTTP/2, cookies, or redirects.
  - `http_post_header(host, port, path, body, name, value) -> i32` — same
    POST as `http_post`, plus one extra request header `name: value`, with
    the same CR/LF rejection. Returns the numeric status code.
  - `thread_val(n) -> i32` — spawn one OS thread that returns `n`, join it,
    return `n`. This is not D4 automatic parallelism.
  - `spawn f()` — start no-argument function `f` (`-> i32`) on another OS
    thread. The value is an `i32` handle. `join(handle) -> i32` waits and
    returns `f`'s result. A second join of the same handle, or `join` of an
    invalid handle, prints `error: invalid thread handle` and `exit(1)`.
    This is not D4 automatic parallelism: there is no work-stealing runtime.
- **Generics (provisional; D6 is open):** `fn id<T>(x: T) -> T` and
  `struct Wrapper<T> { value: T }` are real. Calls and generic struct literals
  require a turbofish (`id::<i32>(x)`, `Wrapper::<i32> { value: x }`). Missing
  or wrong type arguments are Sting errors with `file:line:col`. Instantiation
  is **monomorphization** in this slice. That is not the final Sting generics
  model (dictionary passing vs monomorphization is not decided). Generic
  `extern "C"` and generic `main` are rejected.
- **Traits (smallest slice; D6 is open):** one `trait` with one method
  `fn name(self) -> T;`, one `impl Trait for Type` with a matching method,
  and a call `x.name()` or through a bound `fn f<T: Trait>(x: T)`. A method
  call on a type with no impl is a Sting error. This is not a traits model.
- **Comptime:** `comptime(expr)` is folded by the checker to an `i32` constant
  (`+`, `-`, `*`, `/`, unary `-`, nested `comptime`, integer literals). If the
  expression cannot be evaluated at compile time, it is a Sting error. The
  folded value is a runtime constant (printed or returned).
- **Contracts (M11; not a prover):** a function may have one `requires expr`
  and one `ensures expr` after the return type and before `{`. Both
  expressions are `i32` conditions (`0` fails, nonzero holds). Placement is
  Rust-like: `fn abs(x: i32) -> i32 requires x >= 0 ensures result >= 0 { ... }`.
  In `ensures`, `result` is the return value. A parameter cannot be named
  `result` if the function has `ensures`. `extern "C"` functions cannot have
  contracts.
  A call whose arguments are compile-time `i32` constants is checked at
  compile time: a failed `requires` (or a failed `ensures` when the body is a
  single `return` that also folds) is a Sting error with `file:line:col` and
  no exe. A call that cannot be decided at compile time still emits a runtime
  check in the callee; a violation prints `error: contract violation:
  requires|ensures` to stderr and `exit(1)`. This is not SMT, dependent types,
  or a proof of functional correctness. It does not prove that a runtime
  path is safe until that path runs. Compound contracts may use `&&`, `||`,
  and `!`; compile-time folding and runtime evaluation both short-circuit.

## Ownership (M6 foundation; D3 is open)

This is **not** the final Sting memory model. D3 remains open. The checker can
change when D3 is decided.

- **Copy:** `i32`, `str`, `Buf`, unit enums, enums whose payloads are all
  Copy (`i32`), and `&T`. `&mut T` is not Copy. Enums with a struct payload
  are not Copy.
- **Move:** structs, arrays, slices, `&mut T`, and enums with a non-Copy
  payload. Using a moved binding, moving it again, or reading a moved field
  is a Sting error with `file:line:col`. It must not reach `cl.exe`.
- **`&T`:** shared references to locals and parameters. Field read through `&T`
  is allowed for Copy fields. `*r` is allowed when `T` is Copy.
- **`&mut T`:** mutable references to locals and parameters, enough to assign a
  field through the reference (`p.x = 7` with `p: &mut Point`). A mutable
  borrow that overlaps a live shared borrow is a Sting error. Use of the
  original binding while it is mutably borrowed is a Sting error. `&mut` of
  an immutable binding is a Sting error. If this checker cannot prove a
  case, it rejects; it does not silently accept aliasing.
- This borrow checker is **scope-depth and whole-variable**. It does not
  implement NLL, reborrows (`&mut T` as `&T`), field-level loans, two-phase
  borrows, or `*r = expr` assignment. Loans last until the holder binding
  ends, not until last use.
- A reference must not outlive its referent in the cases this checker accepts.
  If it cannot prove a case, it rejects: no returning `&T` or `&mut T`, no
  reference fields, no arrays/slices of references, no `let` of a reference
  to a temporary, no storing a shorter-lived borrow in a longer-lived binding.
- Moving a value while it is borrowed is an error.

## Unsupported (hard error, never ignored)

- lifetimes syntax, `ref`
- Generic traits, multiple methods per trait/impl, trait objects, `dyn`
- Nested / literal / `ref` / `mut` / `@` patterns, `..` rest, `if let`
- Tuple types as a language type (`(i32, i32)` outside a variant)
- Enum, `str`, array, slice, reference, or generic (`Wrapper<i32>`) payloads
- `..` struct-update syntax
- Extra method arguments (only `self` is allowed)
- Other integer widths (`u32`) and raw pointers. `bool`, checked `i64`, and checked unsigned `u64` are implemented (see below).
- Character literals, hex/binary/float literals, string escapes other than
  `\n` `\r` `\t` `\\` `\"`
- `async`, `await` (concurrency besides `thread_val` / `spawn`/`join` is not in this slice)
- Other ABIs (`extern "Rust"`), extern functions with bodies, extern non-`i32` types
- `loop`, `const`, `static`, `unsafe`, `use`, `async`; `..` ranges outside a `for` header (no range values, indexing, or struct-update syntax). Note: `break;` and `continue;` are implemented inside `while` since v1 (M46) and inside `for` since M51; `for` range loops are implemented since M51.
- `Buf` in Cranelift (`--backend=cranelift` rejects `Buf`/`buf_*` with a
  diagnostic and writes no exe)
- Implicit returns, omitted types, omitted semicolons
- Returning a slice (would dangle); slice parameters are allowed. A function
  whose return type is `[T]` is a checker error with `file:line:col`. It must
  not reach `cl.exe`.
- Returning a reference. A function whose return type is `&T` is a checker error.

The lexer, parser, and checker reject invalid programs with `error:` plus
`file:line:col`. The compiler does not emit an exe. Type errors and ownership
errors are Sting diagnostics, not MSVC C2440.

`--error-format=json` prints one JSON object per diagnostic on stderr:
`file`, `line`, `column`, `severity`, `message`. Human form remains the default.

## Backends

Default (`sting file.sting` or `--backend=c`): emit C11 and compile with MSVC
`cl.exe`. This is the complete language path.

`--backend=cranelift` is optional and **incomplete**. It uses Cranelift 0.138.2
and links a COFF object with the same MSVC `link.exe` as the C path. LLVM is
not used. It does not fall back to C.

Cranelift accepts only:

- crate-root and file-module (`mod name;`) `fn name(i32...) -> i32`, including
  `name::function` calls
- `struct` with `i32` fields only (no generics)
- `enum` with unit variants and payloads of `i32` or those structs
- `file_byte` and `file_write` (same runtime errors as C)
- `http_get` and `http_get_byte` (same status, body-byte, chunked, and
  error behavior as C)
- `http_post` and `http_post_byte` (same status, body, Content-Length, and
  error behavior as C)
- `http_get_header` and `http_post_header` (same extra-header and CR/LF
  rejection as C; rejected before connect)
- no `Buf` / `buf_*`, logical `!` / `&&` / `||`, contracts, TLS, HTTP/2, or
  other `extern "C"`; unsupported constructs fail with a diagnostic and no exe
- no `trait` or `impl`
- body: `let` / `let mut` of `i32`, those structs, or those enums; assignment
  to an `i32` local or an `i32` field of `let mut`; `return`; `if` / `else`;
  `while`; expression statements
- `<expr>`: decimal `i32` literals, string literals as `file_byte` /
  `file_write` / HTTP GET/POST arguments, local/parameter names, unary `-`,
  binary `+` `-` `*` `/`, comparisons (`==` `!=` `<` `<=` `>` `>=`),
  struct literals, field reads, enum variant construction, `match` that binds
  payloads and yields `i32`, calls to those functions

`if` / `while` conditions are `i32`: `0` is false, nonzero is true (same as C).
Non-exhaustive `match` remains a checker error (no exe). Anything else
(TLS, methods, nested/non-`i32` struct fields, …) is
`error: cranelift backend does not yet support …` with `file:line:col` and no
exe. Runtime `+` `-` `*` and unary `-` overflow print `error: arithmetic overflow`
and `exit(1)`. Runtime `/ 0` prints `error: division by zero` and `exit(1)`.
`INT32_MIN / -1` is overflow. Constant overflow and `/ 0` remain compile-time
Sting errors from the checker.

`sting fmt <file>` rewrites a program that parses to a canonical layout
(4-space indent, spaces around binary operators, braces on the same style as
the examples). Formatting twice is identical. A program that does not parse is
not rewritten; `fmt` exits 1 with a diagnostic. Comments are not in the AST and
are dropped. `mod name;` stays a file module; it is not inlined.

## Incremental compile

A successful compile writes `<output.exe>.sting-inc` next to the exe. The
sidecar records:

- cache format `whole-source-v3`
- compiler id: `CARGO_PKG_VERSION` + that format string + FNV-1a of the
  **running compiler binary** (`current_exe` bytes) as `len:hex` + the runtime
  helper source hash (`rt:<16 hex>`), so a compiler binary that differs only in
  its embedded C runtime invalidates cached executables
- backend: `c` or `cranelift` (old sidecars without the field are treated as `c`)
- crate-root path
- FNV-1a of the **bytes** of the crate root and every file loaded by `mod name;`

A later compile of the same root to the same `-o` path reuses the exe (skips
lex, check, codegen, and `cl.exe` / `link.exe`) when those fields still match.
A source byte change, a missing sidecar/exe, a different root path, a different
backend, or a compiler-id change (including a rebuilt `sting.exe`) compiles from
scratch. A C-built exe is not reused for `--backend=cranelift`. This is **not**
function-level incremental compilation. The compiler id is not version-only.

## Semantics that are still open

None of this is the Sting ABI. The C backend is temporary. **D3 (memory model)
is open.** This ownership checker is a foundation and can change.

## Core Language v2 (implemented in `compiler/` and `compiler/tests/m48_v2_types.rs`)

> Note (M50): non-scalar `match` expressions (struct/`Result`/`Option`/user-enum arms, including function-call arms) are lowered with typed if/else temporaries; scalar `i32` match expressions keep the ternary lowering.

- **`bool`** is a first-class primitive type with literals `true`/`false`. It can be used as local, parameter, and return type, in struct/enum fields, in `if`/`while` conditions, and with `!`, `&&`, `||`, `==`, `!=`. Comparisons between `i32` still produce `i32` `0`/`1` for backward compatibility; use an `if` branch or a helper returning `bool` to convert.
- **`Option<T>`** has constructors `Option::Some(v)` and `Option::None`; **`Result<T, E>`** has `Result::Ok(v)` and `Result::Err(e)`. Both are matched exhaustively or carried in a variable.
- **`?`** postfix operator: on a value of type `Option<T>` inside a function returning `Option<U>`, `None` returns `None`; on `Result<T, E>` inside a function returning `Result<U, E>`, `Err(e)` returns `Err(e)`. The inner value is produced on success. It lowers to plain C11 statement-level hoisting (no GNU extensions).
- **Bitwise and shift operators** (M49, Wave 5): `&` (bitand), `|` (bitor), `^` (bitxor), `<<` (shl) and `>>` (arithmetic shr) on `i32`, returning `i32`. Precedence from loosest: `||`, `&&`, comparisons, `|`, `^`, `&`, `<<`/`>>`, `+`/`-`, `*`/`/`/`%`, unary. `&` after an operand is bitand while leading `&` is still borrow; `<<`/`>>` are recognized as adjacent `<`/`>` tokens so nested generics like `Option<Option<i32>>` are unaffected. Shift counts must be in `0..=31`: constant/comptime out-of-range is a compile error (`shift count out of range`), runtime out-of-range prints `error: shift count out of range` and exits 1. `<<` truncates to 32 bits (`1 << 31 == -2147483648`); `>>` is arithmetic (sign-propagating). Bitwise ops never overflow; `!` remains logical NOT (`x ^ -1` for bitwise NOT). Cranelift explicitly rejects these operators. New tokens `Pipe = 61` and `Caret = 62`; `Eof` remains 60.
- **`for` range loops** (M51): `for i in START..END` and `for i in START..=END` on `i32`, immutable loop variable scoped to the body, bounds evaluated once, `break`/`continue`/`return` supported. New tokens `DotDot = 63` and `In = 64` appended after `Caret = 62` (`Eof` remains 60); `for` loops are explicitly rejected by Cranelift and `--freestanding`.
- **`i64`** (M55): first-class signed 64-bit integer usable in let bindings, parameters/returns, struct fields, enum payloads, arrays, `Option`/`Result`, and trait methods. Literals are unsuffixed: `i32` is the default when a literal fits and no `i64` is expected; contextual typing promotes literals (including `-9223372036854775808`) in i64 contexts and arithmetic literal trees. Checked arithmetic `+ - * / %` and unary `-` use portable C11 runtime helpers (`sting_rt_add64/sub64/mul64/div64/rem64/neg64`) with `error: arithmetic overflow` / `error: division by zero` traps and compile-time overflow/div-zero diagnostics. Comparisons `== != < <= > >=` return `i32` and work in conditions/contracts; bare `i64` conditions and `!`/`&&`/`||` on `i64` are rejected. Bitwise `& | ^` follow M49 precedence; shifts `<< >>` require an `i64` shift count in `0..=63` (compile-time or runtime `error: shift count out of range`), `>>` is arithmetic, `<<` truncates to 64 bits. `print_i64(x)` prints decimal via `%lld` with no newline (matching `print_i32`). `[i64; N]` arrays support read/write element assignment; `Option<i64>`/`Result<i64,i32>` work. Mixed integer-type operations/assignments/arguments/returns/fields/array elements and non-i32 array indexes are compile errors. `for` bounds remain `i32`; `extern "C"` remains i32-only; `comptime` rejects `i64` literals; Cranelift explicitly rejects `i64`; `--freestanding` supports i64 runtime helpers but rejects hosted `print_i64`. No integer suffix syntax.
- **`u64`** (M57): first-class unsigned 64-bit integer in the same positions as `i64` (let/params/returns/struct fields/enum payloads/`[u64; N]`/`Option`/`Result`/trait methods). Unsuffixed contextual literals `0..=18446744073709551615`; unary `-` is rejected (`unsigned u64 has no negation`). Checked unsigned arithmetic helpers (`sting_rt_addu64/subu64/mulu64/divu64/remu64`) trap on overflow/underflow/div-zero and fold constants (`arithmetic overflowed u64`, division by zero); portable C11 without `__int128`. Unsigned comparisons return `i32`; bare u64 conditions and `!`/`&&`/`||` on u64 are rejected. Bitwise `& | ^` follow M49 precedence; shifts require a `u64` count in `0..=63`, `>>` is logical unsigned, `<<` truncates, bitwise NOT is `x ^ 18446744073709551615` (`x ^ -1` rejected). `print_u64(x)` prints via `%llu` with no newline. Mixed integer types and non-i32 indexes are rejected; `for`/`extern "C"` remain i32-only; `comptime` rejects u64 literals; Cranelift rejects u64; `--freestanding` supports u64 helpers but rejects hosted `print_u64`; constant contract folding stays i32-only (u64 contracts check at runtime). No suffix syntax; selfhost does not support u64 yet.
- **Array element assignment** (M53): see the array section above; indexed assignment requires a mutable fixed-array base and uses single-evaluation index->RHS->bounds-check->store order. Cranelift/`--freestanding` reject arrays.
- **Nested C type ordering** (M54): the C backend emits structs/enums/Option/Result/array/slice typedefs in dependency order, so composite fields such as `struct Holder { opt: Option<i32>, res: Result<i32,i32> }`, `Option<Struct>`/`Result<Struct, i32>` fields, array/slice fields, enum named-struct payloads with composite fields, module types, and generic monomorphized structs compile cleanly. Recursive by-value structs are rejected by the checker; direct enum variant payloads remain `i32` or named structs only.
- **Slice codegen and assignment** (M56): struct slice-field initialization from inline array literals/array variables, single-evaluation slice/array index bases, mutable slice element assignment, and conservative slice-provenance checks; see the array section above and `KNOWN_ISSUES.md` for limits (slice parameters immutable, no references, conservative provenance).
- **`%`** checked remainder; **`break;` / `continue;`** in `while` and `for`; **`println`, `print_str`, `print_i32`, `print_i64`, `print_u64`, `eprint_str`, `buf_set`, `buf_clear`, `arg_count`, `arg_get`** builtins.
- **Self-hosted compiler Stage 2/3:** see `docs/SELFHOST_COMPILER.md`; supports the subset including `bool`, bitwise/shift, `for`, `[i32; N]` read+element assignment, `Option`/`Result` for scalar `{i32,bool,str}`, `Buf`, non-recursive named-struct, and enum payloads with dependency-ordered wrapper typedefs, type-directed untyped constructors, and `?`, modules, and v1 builtins, with a byte-identical fixed point verified on `trace-node`.
- **Cranelift backend:** explicitly rejects `bool`, `Option`, `Result`, and `?` with a diagnostic and no executable (no silent fallback).

See `examples/v2_showcase.sting` for a runnable demonstration (verified on `trace-node`, exit 0).

## Modern Language Additions (M58–M79, implemented in `compiler/`)

The sections above reflect the original v1/v2 grammar baseline. The live seed compiler in `compiler/` additionally implements:

- **`u32` (M58):** unsigned 32-bit integer type with unsuffixed contextual literals `0..=4294967295`, no unary `-`, checked unsigned helpers (`sting_rt_addu32`/`subu32`/`mulu32`/`divu32`/`remu32`/`shlu32`/`shru32`), unsigned comparisons returning `i32`, bitwise `& | ^`, shifts by `u32` in `0..=31` (logical `>>`, truncating `<<`), `print_u32`, and freestanding support (`print_u32` hosted-only). Cranelift explicitly rejects `u32`.
- **Density & ergonomics (M59):**
  - Local `let` / `let mut` type inference (`let x = expr;`); rejects bare untyped `None`.
  - Compound assignment (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`) on mutable locals, fields, and array/slice/`Vec` elements, with single evaluation of target base/index and RHS, plus constant div-zero/shift-range checks.
  - Radix and separator integer literals (`0x`/`0X` hex, `0b`/`0B` binary, `0o`/`0O` octal, `_` visual separators) in the frontend lexer (`allow_radix_and_sep`; legacy `tokenize()` for `m39_selfhost_lexer` lockstep remains decimal-only).
  - Implicit tail expression returns in function bodies and tail `if`/`else`/`match` blocks.
- **UB-free `as` casts and unit `()` (M60):**
  - Explicit `as` casts across `i32`/`i64`/`u32`/`u64`/`f64`/`bool` (matching Rust widening/truncating/two's-complement semantics; `int as bool` rejected).
  - First-class unit type `()` (`sting_unit` in C11), optional omitted function return types (`fn foo() { ... }`), bare `return;`, and `Option<()>`/`Result<(), E>`.
- **IEEE-754 `f64` (M61):** decimal/scientific/`_` float literals, `+ - * / %`, unary `-`, compound assign, comparisons returning `i32`, `as` casts with integers/`bool`, `print_f64`, and `<math.h>` builtins `f64_sqrt`, `f64_abs`, `f64_floor`, `f64_ceil`, `f64_sin`, `f64_cos`, `f64_exp`, `f64_log`, `f64_pow`, `f64_min`, `f64_max` (links `-lm` only when `<math.h>` is emitted).
- **UB-free wrapping/bit intrinsics & checked overflow fast-path (M62):** `u32_wrapping_{add,sub,mul}`, `u32_{rotl,rotr,clz,ctz,popcnt}`, `u64_wrapping_{add,sub,mul}`, `u64_{rotl,rotr,popcnt}`, `i32_wrapping_{add,sub}`. Checked `i32`/`i64`/`u32`/`u64` runtime arithmetic uses `__builtin_{add,sub,mul}_overflow` with `__builtin_expect(..., 0)` under GCC/Clang (portable C11 fallback preserved).
- **Growable `Vec<T>` & borrowing polish (M63):**
  - First-class bounds-checked growable `Vec<T>` (`Vec::new()`, `Vec::new::<T>()`, `push`, `pop -> Option<T>`, `len`, `is_empty -> bool`, `clear`, `free`, `v[i]` read/write/compound assign, checked capacity doubling, OOM trap). No references as element type (`Vec<&T>` rejected).
  - `&mut T -> &T` auto-reborrow in `assignable()`.
  - Read indexing through `&[T; N]`, `&[T]`, and `&Vec<T>`.
  - Dead-branch move narrowing (`stmts_always_diverge`).
- **Algebraic remainder peephole (M64):** lowers pure-name `a - (a / b) * b` and `a - b * (a / b)` to `sting_rt_rem` (and width variants) across `i32`/`i64`/`u32`/`u64`, preserving exact div-zero and `INT_MIN / -1` traps.
- **`if` expressions (M65):** `if cond { a } else { b }` (including `else if`, nesting, `let` inference, struct/`Option`/`Result` branches, and short-circuiting untaken branch).
- **Shorthand, repeat, `defer`, and `assert` (M66):**
  - Field init shorthand (`Pt { x, y }`); struct-literal lookahead is disabled directly in `if`/`while`/`for`/`match` headers (`allow_struct_lit`, matching Rust).
  - Fixed-array repeat initializer `[expr; N]`.
  - Deterministic scope-exit `defer { ... }` executing in LIFO order on normal block exit, `return`, `?`, `break`, and `continue`.
  - Built-in `assert(cond)` accepting `bool` or `i32` (prints `error: assertion failed` and exits 1 on false/0).
- **Owned `String` & RFC 3629 UTF-8 builtins (M67):**
  - First-class growable owned `String` (`sting_string` struct, always NUL-terminated for `as_str()`): `String::new()`, `String::from(s)`, and methods `push_str`, `push_byte` (traps outside `0..=255`), `as_str -> str`, `len -> i32`, `is_empty -> bool`, `clear`, `free`, `is_utf8 -> bool`, `char_count -> i32`. Enforces mutability (`&String` cannot call mutating methods) and borrow rules.
  - Exact RFC 3629 validation and string builtins: `str_is_utf8(s) -> bool`, `str_char_count(s) -> i32` (returns `-1` on NULL or invalid UTF-8; rejects overlong encodings, UTF-16 surrogates `U+D800..=U+DFFF`, code points `> U+10FFFF`, truncated sequences, and lone continuations), `str_find(haystack, needle) -> i32`, and `str_cmp(a, b) -> i32`.
  - Cranelift explicitly rejects `String`.
- **Inherent `impl` & structural `==`/`!=` (M68):**
  - Inherent `impl Type { fn ...; fn ...; }` blocks supporting multiple methods, `self`, `&self`, `&mut self` (with auto-borrow and mutability/borrow checks), extra typed arguments, `Self` (in parameter/return types, struct literals, and `Self::assoc(...)` calls), and associated functions (`Type::fn(...)`).
  - Borrowing structural `==` and `!=` (returns `i32`, evaluates each operand once, does **not** move non-`Copy` operands) on structs whose fields are scalars (`i32`/`i64`/`u32`/`u64`/`f64`/`bool`), `str`, fixed arrays `[T; N]`, nested comparable structs, or unit enums — and on unit enums directly. On-demand `static inline sting_eq_<tag>` helpers emitted only for compared types (zero unused C code). Rejects `Vec`/`String`/`Ref`/`Slice`/`Option`/`Result` fields cleanly.
  - `fmt` round-trips inherent `impl`; Cranelift rejects inherent `impl`.
- **Automatic scope-exit `Drop` (M69):**
  - Unmoved local `let` bindings of `Vec<T>` and `String` are automatically freed via `DEFER_FRAMES` in LIFO order on normal block exit, `return`, `?`, `break`, and `continue` (idempotent with manual `.free()` / `defer { x.free(); }`).
  - Conservative `collect_non_droppable_names` analysis skips shadowed, whole-reassigned, returned, by-value-passed, composite-stored, or aliased bindings (preventing double-free and use-after-free). Verified on Linux with `-fsanitize=address,undefined` and `ASAN_OPTIONS=detect_leaks=1` (0 leaks, 0 UAF, 0 UB).
- **Checked little-endian `Buf` builtins, `Buf` methods, and `Buf` auto-`Drop` (M70, integrating `Sting-AgentBench` `native/buf.patch`):**
  - Builtins `buf_u16_le(b, i) -> i64`, `buf_u32_le(b, i) -> i64` (full unsigned range + negative error codes), `buf_put_u16_le(b, i, v: u32) -> i32`, and `buf_put_u32_le(b, i, v: u32) -> i32` with overflow-safe bounds checks (`index < 0 || index > b->len - width`) before mutation. Verified with **10,000** GCC/UBSan differential fuzz cases (`bench/agentbench/native/verify.py`).
  - Method forwarding on `Buf` directly to the single `buf_*` C runtime (`len`, `get`, `set`, `push`, `clear`, `free`, `u16_le`, `u32_le`, `put_u16_le`, `put_u32_le`) — zero duplicate runtime code.
  - Unmoved local `Buf` bindings are included in M69 scope-exit auto-`Drop` (verified 200-iteration loop does not exhaust `STING_BUF_MAX = 64`).
- **`match` block/`return` arms, `assert` source locations, and call-arg struct literals (M71, driven by AgentBench v2 failures):**
  - `match` arms accept diverging `return expr` (and bare `return`) and `{ stmt*; tail? }` block expressions using pure ISO C11 lowering (`MATCH_ENV_STACK`, works with pattern bindings, `defer`, and auto-`Drop`; diverging arms do not constrain sibling arm types).
  - `assert(cond)` emits `sting_assert_at(cond, "file:line:col")` printing `error: assertion failed at file:line:col`.
  - Restored `allow_struct_lit = true` inside call argument lists `( ... )` so `match Some(Rat { num: 3, den: 4 }) { ... }` parses identically to Rust.
  - Cranelift explicitly rejects block/`return` expressions.
- **Opt-in `copy struct` value semantics (M72):**
  - Contextual `copy struct Name { ... }` (2 tokens vs Rust's 9-token `#[derive(Copy, Clone)]`). Plain structs remain move-by-default.
  - Checker rejects non-`Copy` fields (`Vec`, `String`, `Map`, non-`Copy` structs, `&mut T`, slices) inside a `copy struct`; allows copy-out of `&self`/index/repeated calls and nested `copy struct`s; `fmt` round-trips cleanly.
- **Zero-bounds-check collection iteration `for x in iter` (M73):**
  - Supports `[T; N]`, `&[T; N]`, `[T]`, `&[T]`, `Vec<T>`, and `&Vec<T>` with bounds-free `0..len` C11 loops (borrowing the local owner with a shared `Loan` for the loop duration so mutation/free inside the loop is rejected).
  - Yields `T` by value when `T` is `Copy`, `&T` when iterating a borrowed collection of non-`Copy` elements, and rejects non-`Copy` by-value iteration clearly. `fmt` round-trips idempotently; Cranelift/freestanding reject `for`.
  - Also fixed call-argument implicit `&mut T -> &T` reborrow in `check.rs` and Unix `-lm` link-order placement after `.c`/extra objects in `link.rs`.
- **Built-in open-addressing `Map<K, V>` (M74):**
  - Supports `i32`, `i64`, `u32`, `u64`, and `str` keys (FNV-1a/splitmix/finalizer hashing; `str` keys are heap-duplicated on insert and freed on `remove`/`clear`/`free` to prevent dangling keys), tombstone deletion, checked power-of-2 growth at 70% load, `Map::new()`, `Map::new::<K, V>()`, `insert`, `get -> Option<V>` (`Copy` `V`), `contains -> bool`, `remove -> bool`, `len`, `is_empty`, `clear`, `free`, and M69 scope-exit auto-`Drop` (verified under ASan/UBSan + LSan). Cranelift rejects `Map<K, V>`.
- **Opt-in Proof-Carrying Check Elimination `--experimental-pco` (M75, PCO V2 soundness & inter-procedural upgrade):**
  - [pco.rs](compiler/src/pco.rs) (default OFF; zero impact on default codegen) emits hash-bound `sting-proof/1` certificates and replays them via `compiler/src/proof.rs` unchanged; **never** erases a runtime trap unless `proof::check_proof_source` returns `Outcome::Proved`.
  - V2 fixes nested-`if` loop assignment counting, skips generic `mono_fns` span aliasing, marks callees from `mod`/`impl`/`mono_fns` external, handles M64 peephole `a - (a / b) * b`, and propagates conservative fixed-point caller-interval summaries for private helpers. Verified on `compute_n25000` (`n=21` interleaved): `29.541 ms` → **`28.043 ms`** (**1.25×** faster than checked Rust `35.171 ms`, **1.31×** faster than checked C `36.719 ms`, `+0.315 ms` vs unchecked C `27.728 ms`; `collatz_steps` `3 * v + 1` stays checked).
- **`Map` iteration & collection helpers (M76):** zero-alloc in-place `for k in m` (`Map<K, V>` and `&Map<K, V>`, borrow-safe shared `Loan` blocking mutation/removal/free in loop), `m.get_or(k, default) -> V` (`Copy` `V`), and `v.contains(x) -> bool` (scalar/`str` `Vec<T>`).
- **Recursive struct `Drop` (M77):** on-demand `static inline void sting_drop_<tag>(*x)` emitted only for actually-dropped non-`Copy` structs owning `String`, `Vec<T>`, `Map<K, V>`, or nested owning structs (reverse declaration order; `Buf` fields intentionally skipped as Copy handles so caller-owned buffers inside structs like `LayoutCtx` are never double-freed). Verified leak-free under ASan/UBSan + LSan (150-iter nested owner test).
- **Integer `match` patterns & `Vec` numeric stats (M78):** `match` on `i32`/`i64`/`u32`/`u64` integer literals (incl. negative literals, duplicate/range checks, `_ => ...` exhaustiveness, `fmt` round-trip; Cranelift rejects `Pat::Int`), plus `Vec::sum()`, `Vec::min() -> Option<T>`, and `Vec::max() -> Option<T>` for numeric types.
- **`Option`/`Result` ergonomic methods (M79):** single-evaluation hoisted `.unwrap_or(default)`, `.is_some()`, `.is_none()`, `.is_ok()`, and `.is_err()`.
- **M80 PCO soundness and eager `unwrap_or`:** `--experimental-pco` remains default-off. Deferred bodies no longer refine registration-time intervals or contribute call-site summaries; `match` arms and block expressions invalidate mutated intervals. `Option`/`Result` `.unwrap_or(default)` evaluates `default` eagerly, exactly once, even when the receiver is `Some`/`Ok`. Lazy default evaluation is reserved for a future `unwrap_or_else` once callable support exists.
- **Real-world showcase:** `examples/http_log_analyzer_m77.sting` (`116` lines / `97` NBNC / `14,472` B stripped binary — **24.5× smaller** than equivalent Rust `354,856` B; zero manual `.free()` calls).
- **Pure-Sting standard library & extended tools (verified on `sting-node`):**
  - `stdlib/`: zero-dep `base64.sting` (`61/61`), `http_util.sting` (`106/106`), `json.sting` strict RFC 8259 validator (`88/88`) — **`255/255` tests passing**.
  - `tools/bin_inspect/elf_syms.sting`: ELF64 Shdr/strtab/symtab/dynamic + `f64` Shannon entropy analyzer (**`27/27` self-tests pass**, verified on release `sting` binary).
  - `tools/math_proof/sym.sting`: sound fixed-point algebraic simplifier + exact symbolic differentiation (`PASS`: `ck64`, identities, linear flattening, soundness, 20-expr diff, partials/Hessian, errors, 100-cycle leak test).
  - `browser/`: verified all existing suites (`doc_test` 12/12, `layout_test` 14/14, `render_test` 11/11, `b4_test` 11/11, `cli.sting` `check=OK`) after B5 layout/render/cli updates.
- **Self-hosted compiler Stage 2/3 (updated M59/M60/M65/M66):** see `selfhost/compiler/README.md`. In addition to the v2 subset, Stage 2 now supports `mini_lex.sting` radix/`_` literals (capped at `i32::MAX`), local `let` type inference (including inferred `[i32; N]` typedefs), all 10 compound assignments with single-eval and constant shift checks, implicit tail returns, `()` unit subset (omitted fn return, `-> ()`, bare `return;`), `if` expressions, field init shorthand (`Pt { x, y }`) with `allow_struct_lit` header gating, `[expr; N]` array repeat, `assert(cond)`, and deterministic LIFO `defer { ... }` (lexical `var_head` capture, including `buf_free`). Verified byte-identical `stage2.c == stage3.c` (`diff 0`, 30,352 lines / 821,729 bytes) and **90/90** parity tests (plus 6/6 ASan/UBSan clean) on `sting-node`.
- **Pure-Sting tools and independent browser:**
  - `tools/bin_inspect/`: `x86_dec.sting` (x86-64 decoder; 19,773/19,773 instructions matched `objdump -d -M intel` with 0 mismatches) and `audit.sting` (FIPS 180-4 SHA-256 + ELF64 hardening inspector).
  - `tools/math_proof/`: `bigint.sting`, `linalg.sting` (exact rational matrices), `autodiff.sting` (dual/Jet2/reverse-mode tape), and upgraded `sting_prover.sting` (checked `i64` arithmetic + bounded deterministic counterexample search returning `disproved`/exit 3; 17/17 fixtures match Rust `sting proof`).
  - `browser/`: pure-Sting independent HTML/CSS/layout/RGB24 rasterizer (`libc.so.6` only, zero Chromium) supporting selectors, inheritance, colors, BMP/PPM output, `font-size`/`line-height`/`text-align`, `display: flex`/`inline-block`, and clip-aware hit-testing (`hit`).



