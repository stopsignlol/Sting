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
type        := "i32" | "str" | "&" "mut"? type | path type_args? | "[" type ";" int "]" | "[" type "]"
type_args   := "<" type ("," type)* ","? ">"
stmt        := let | assign | return | if | while | expr ";"
let         := "let" "mut"? ident ":" type "=" expr ";"
assign      := ident ("." ident)* "=" expr ";"
return      := "return" expr ";"
if          := "if" expr "{" stmt* "}" ("else" (if | "{" stmt* "}"))?
while       := "while" expr "{" stmt* "}"
expr        := cmp
cmp         := add (("==" | "!=" | "<" | "<=" | ">" | ">=") add)*
add         := mul (("+" | "-") mul)*
mul         := unary (("*" | "/") unary)*
unary       := "-" unary | "&" unary | "*" unary | postfix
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
- `if` / `while` conditions are `i32`: `0` is false, nonzero is true.
- Comparisons yield `0` or `1` and require `i32` operands.
- Binary `*` / `/` bind tighter than `+` / `-`. Unary `-`, `&`, and `*` bind
  tighter than binary `*` / `/`.
- Every path through a function body must reach a `return`. A function that
  can finish without `return` is a Sting error with `file:line:col`. The
  compiler does not emit C that falls off the end. `while` is not treated as
  always-taken; a return after the loop (or in both `if`/`else` branches) is
  required.
- Signed `i32` `+`, `-`, `*` and unary `-` are checked. Constant overflow is
  a compile-time Sting error. Runtime overflow prints `error: arithmetic overflow`
  and `exit(1)`. It is not C undefined behavior.
- Division is toward zero. A constant divisor of `0` is a compile-time Sting
  error. Runtime division by zero prints `error: division by zero` and
  `exit(1)`. `INT32_MIN / -1` is overflow, not a quotient. Remainder `%` is
  not in this slice.
- Functions may be called before they are defined. Crate-root `main` takes no
  parameters and returns `i32`.
- `let` bindings are immutable unless `let mut`. Assignment to an immutable
  binding is an error. Nested `if` / `while` bodies are new scopes.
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
  read arbitrary memory.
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
  path is safe until that path runs. Logical `&&` / `||` / `!` are still
  unsupported, so compound contracts are written with comparisons only.

## Ownership (M6 foundation; D3 is open)

This is **not** the final Sting memory model. D3 remains open. The checker can
change when D3 is decided.

- **Copy:** `i32`, `str`, unit enums, enums whose payloads are all Copy
  (`i32`), and `&T`. `&mut T` is not Copy. Enums with a struct payload are
  not Copy.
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
- Other types (`i64`, `bool`, raw pointers)
- Character literals, hex/binary/float literals, string escapes other than
  `\n` `\r` `\t` `\\` `\"`
- `async`, `await` (concurrency besides `thread_val` / `spawn`/`join` is not in this slice)
- Other ABIs (`extern "Rust"`), extern functions with bodies, extern non-`i32` types
- `for` loops (the `for` token is only used in `impl Trait for Type`), `loop`, `break`, `continue`, `const`, `static`, `unsafe`, `use`, `async`
- Logical `!` / `&&` / `||` (including in contracts)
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
- no contracts, extra headers, TLS, HTTP/2, or other `extern "C"`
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
(headers, TLS, methods, nested/non-`i32` struct fields, …) is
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

- cache format `whole-source-v2`
- compiler id: `CARGO_PKG_VERSION` + that format string + FNV-1a of the
  **running compiler binary** (`current_exe` bytes), as `len:hex`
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
