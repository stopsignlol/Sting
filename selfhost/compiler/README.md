# Self-hosted Sting compiler (Stage 2)

A multi-file recursive-descent Sting compiler written in the implemented Sting
subset, emitting portable C11 using explicit three-address temporaries. Verified
through a byte-for-byte fixed-point self-hosting bootstrap (`stage2.c == stage3.c`,
0 bytes diff) with native `mod` resolution and zero external preprocessing.

## Pipeline

Two CLI modes are supported:

1. **Direct multi-file mode (in-memory lexing via `mini_lex.sting`)**:
   ```
   source.sting [mod1.sting ...]
     -> selfhost/compiler (cli.sting + mini_lex.sting + tok_reader.sting + codegen.sting)
     -> output.c  (portable C11 with minimal v1 checked runtime)
     -> cc / cl.exe
   ```
2. **Legacy pre-lexed token mode (backward compatible with `driver.tmpl.sting` and `scripts/verify-selfhost.sh`)**:
   ```
   source.sting + tokens.txt
     -> selfhost/compiler (tok_reader.sting + codegen.sting)
     -> output.c
   ```

## Files

- `cli.sting` (37 lines) — standalone CLI entry point supporting both
  `<src.sting> <out.c> [mod.sting ...]` and legacy `<src.sting> <toks> <out.c>`.
- `tok_reader.sting` (335 lines) — parses canonical token streams into packed
  24-byte little-endian records `[tag, start, end, val, line, col]`; exports
  `push_record` for direct reuse by `mini_lex.sting`.
- `mini_lex.sting` (459 lines) — compact in-memory lexer tokenizing raw source
  slices directly into the same 24-byte packed record format (tags `0..=64` including `bool`/`true`/`false`/`?`/`Eof`/`Pipe`/`Caret`/`DotDot`/`In`,
  matching `selfhost/lexer/lexer.sting` and `compiler/src/lex.rs`), plus M59
  `0x`/`0X` hex, `0b`/`0B` binary, `0o`/`0O` octal integer literals and `_`
  separators (up to `i32::MAX`; `selfhost/lexer/lexer.sting` remains untouched
  for `m39_selfhost_lexer` lockstep).
- `codegen.sting` (7,273 lines) — multi-module, multi-pass recursive-descent
  parser, type/mutability/exhaustiveness checker, and C11 emitter (including
  Core Language v2 `Option<T>` / `Result<T, E>` for payloads `i32`, `bool`,
  `str`, `Buf`, named structs, named enums, and `[i32; N]` arrays,
  dependency-ordered wrapper typedefs over the unified wrapper/struct/enum
  fixpoint, type-directed `None`/`Ok`/`Err` construction, `?`, M53 fixed array
  element assignment `a[i] = v`, M59 local `let` type inference, all 10
  compound assignments with single evaluation and checked helpers, implicit
  tail return, lazy typedef emission for inferred array literals, M60 `()` unit
  type / omitted fn return / bare `return;`, M65 `if` expressions, and M66
  field init shorthand / `allow_struct_lit`, `[expr; N]` array repeat,
  built-in `assert(cond)`, and deterministic LIFO `defer { ... }`).
- `driver.tmpl.sting` — template entry point with `__SRC__`, `__TOKS__`, and
  `__OUT_C__` placeholders (kept 100% compatible with `scripts/verify-selfhost.sh`).

## CLI usage

Build the standalone compiler with the seed compiler:

```
sting selfhost/compiler/cli.sting -o sting-selfhost
```

Run it:

```
# Single-file (in-memory lexing)
sting-selfhost <src.sting> <out.c>

# Multi-file (resolves `mod name;` against passed <name>.sting files)
sting-selfhost <src.sting> <out.c> <mod1.sting> <mod2.sting> ...

# Legacy pre-lexed root token stream
sting-selfhost <src.sting> <toks> <out.c>
```

## Supported subset (Stage 2)

- Types: `i32`, `bool`, `str`, `Buf`, `()` (unit, emitted as `sting_unit` with
  `STING_UNIT`), payload-carrying `Option<T>` and
  `Result<T, E>` where each payload is a scalar in `{i32, bool, str}`, `Buf`,
  a by-value named user `struct`, or a named user `enum` (including
  `Option<Point>`, `Option<Color>`, `Result<Point, i32>`, `Result<i32, Point>`,
  `Result<Point, Point>`, `Result<Color, Color>`, `Result<i32, Color>`,
  `Result<Color, i32>`, `Result<Buf, i32>`, `Result<i32, Buf>`,
  `Result<Buf, Buf>`, `Option<Buf>`, and all mixed combinations). Struct and
  enum payloads may be referenced through module-qualified paths
  (`Option<mod::Point>`, `Result<mod::Color, i32>`). `[i32; N]`, user `struct`
  types, user `enum` types, `&T`, and `&mut T` (with `&mut T` -> `&T` coercion)
  are also supported. `Option<T>`/`Result<T, E>` are tagged C11 union structs:
  scalar/Buf wrapper names are `sting_Option_<i32|bool|str|Buf>`,
  `sting_Result_<ok>_<err>` (payloads typed `int32_t` for `i32`/`bool`/`Buf`
  and `char const *` for `str`); struct payloads use the stable collision-free
  struct-index tag `s<idx>` (e.g. `sting_Option_s0`, `sting_Result_s0_i32`,
  `sting_Result_i32_s0`, `sting_Result_s0_s1`) and enum payloads the tag
  `e<idx>` (e.g. `sting_Option_e0`, `sting_Result_e0_i32`, `sting_Result_e0_e1`),
  with union members typed as the complete C typedef, so copies are by value.
  Wrapper typedefs, structs, and enums are emitted by one dependency-ordered
  fixpoint (wrappers first per round, then structs, then enums) so a wrapper
  follows every by-value struct/enum payload, a struct follows every by-value
  struct/enum field and wrapper-typed field, and an enum follows every
  by-value struct/enum variant payload and wrapper-typed payload, across
  chains such as `enum E { A(S) }` / `struct S { e: E }`; wrappers first used
  by function signatures are emitted before prototypes and wrappers first used
  only inside a function body are emitted at file scope before that function
  definition. They are usable in `let` (including `mut` reassignment), function
  parameters/returns, struct fields (including structs whose fields contain
  scalar, struct, enum, or `Buf` `Option`/`Result` values), enum payloads
  (`Option<Enum>`/`Result<Enum, E>` as variant payloads, and
  `Option<Struct>`/`Result<Struct, E>` as variant payloads), `match`
  expressions, and `?`. Nested generic payloads (`Option<Option<T>>`,
  `Result<Result<...>, ...>`), array/reference payloads, and recursive
  by-value struct/enum/wrapper cycles (`struct Node { next: Option<Node> }`,
  `struct S { e: E }` + `enum E { V(Option<S>) }`, enum cycles) are rejected
  cleanly (`unsupported Option type` / `unsupported Result type` / `cyclic
  by-value struct definition` / `cyclic by-value enum definition`). Matching
  the seed, enum variant payloads (outside `Option`/`Result`) may only be
  `i32`, `bool`, or a named struct (or an enum only when nested in a wrapper);
  `str`/`Buf`/`enum`/reference/array/generic tuple-variant payloads are
  rejected with `enum variant payload must be i32, i64, or a named struct`
  (Stage 2 only accepts unit, single-payload tuple, or single-field struct
  variants).
- Top-level items:
  - `mod name;` (module-scoped namespaces with `m<id>_` C prefixes, diamond
    import deduplication, cross-module `mod::fn`, `mod::Struct`, `mod::Enum::Var`,
    and `mod::Type` paths). A module may also refer to its own nested modules
    with fully qualified `selfmod::submod::fn` / `selfmod::submod::Type` paths
    (used by `examples/bmp.sting`).
  - `[pub] struct Name { f1: T1, f2: T2, ... }` (forward typedefs, dependency-
    ordered C11 emission, cyclic by-value struct detection, optional trailing
    comma).
  - `[pub] enum Name { A, B(T), C { x: T }, ... }` (unit, tuple, and named
    struct variants; forward typedefs, dependency-ordered emission, cyclic
    by-value enum detection; omits union when all variants are unit).
  - `[pub] fn name(p1: T1, ...) -> R { ... }` (forward calls supported via
    emitted prototypes; root `main` must take no arguments and return `i32`).
  - `[pub] extern "C" fn name(p1: T1, ...) -> R;` (only ABI `"C"`, unprefixed
    C linker symbol name).
- Builtins (20 v1/M66 core builtins emitted as minimal portable C11 helpers
  matching `compiler/src/codegen.rs`):
  - CLI: `arg_count`, `arg_get`
  - I/O & filesystem: `print_str`, `println`, `print_i32`, `eprint_str`,
    `file_exists`
  - Strings: `str_len`, `str_byte`, `str_eq`
  - Bounded byte buffers: `buf_new`, `buf_from_file`, `buf_len`, `buf_get`,
    `buf_push`, `buf_set`, `buf_clear`, `buf_write_file`, `buf_free`
  - Assertions (M66): `assert(cond)` accepting `bool` or `i32`, returning `()`
    (`sting_unit`), printing `error: assertion failed\n` to `stderr` and
    exiting `1` on false/`0`.
- Statements:
  - `let [mut] x[: T] = expr;` (M59 local type inference from RHS when `: T` is
    omitted; rejects ambiguous bare `None`/`Option::None`/`(None)` in untyped
    `let` bindings; shadow-safe: RHS evaluated into a temporary before binding
    the new variable; inferred array literals `[e0, ...]` flush their
    `a_i32_N` typedef lazily at file scope before the enclosing function).
  - `x = expr;` and `x.f = expr;` / `x.f.g = expr;` (checks mutability and
    forbids writes through `&T`).
  - M59 compound assignment `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`,
    `<<=`, `>>=` on mutable `i32` locals, struct fields, and `[i32; N]`
    elements (`<<=`/`>>=` match adjacent `Lt, Le` / `Gt, Ge` tokens; spaced
    forms are rejected). Index (if any) and RHS are each evaluated once into
    temporaries, bounds checks run after RHS and before store, pointer capture
    prevents double evaluation, and arithmetic/shift ops use `sting_rt_*`
    checked helpers (plus compile-time constant shift-count rejection).
  - M53 fixed-array element assignment `a[i] = expr;` (and `x.a[i] = expr;`
    when a place of type `[i32; N]` is reached through a mutable local or
    `&mut` struct field chain). The base binding must be `let mut` (immutable
    bases are rejected with `cannot assign to array element of immutable
    binding` plus the binding name and a `let mut` hint); the index and RHS
    must both be `i32`. A direct non-negative integer literal index out of
    range (`a[3]` for `[i32; 3]`) is rejected at compile time with an
    `index ... is out of bounds for array of length ...` diagnostic naming the
    literal and array length. Dynamic and negative-literal indexes are checked at
    runtime with `sting_check_index` (`error: index out of bounds`, exit `1`).
    Evaluation order matches the seed: index expression, then RHS, then bounds
    check, then store; index and RHS are each evaluated once into explicit
    temporaries, so a trapping store never writes out of bounds and both
    side-effecting index and RHS run exactly once. Assigning through `&T` /
    `&mut T` arrays or slices is rejected cleanly (`indexing through references
    is not supported` / `cannot assign to array element through a shared
    reference`). Arrays of structs, nested arrays, and slices are rejected
    because Stage 2 only supports `[i32; N]` arrays. All `let` locals and match
    pattern bindings emit a `(void)var;` after initialization/extraction so
    unused and mutate-only-and-trap tests compile cleanly under
    `-Werror=unused-variable` / `-Werror=unused-but-set-variable`.
  - `if expr { ... } [else if expr { ... }] [else { ... }]`
  - `while expr { ... }`, `break;`, and `continue;` (`break`/`continue` are
    rejected outside loops).
  - `for i in START..END { ... }` and inclusive `for i in START..=END { ... }`
    (bounds are `i32` expressions evaluated once, in source order, in the
    enclosing scope; loop variable is an immutable body-scoped binding after
    duplicate-variable checking; zero-trip when start > end; inclusive loops
    use an internal `int64_t` counter so `END == i32::MAX` terminates without
    overflow; `break`/`continue`/`return` and nesting work; `for mut i` is
    rejected).
  - `return expr;`, bare `return;` (unit functions only), and M59 implicit tail
    expression return in function bodies (including tail `if`/`else` and tail
    `match`; `while` and `for` do not allow tail expressions, and tail `if`
    requires an `else` branch). Functions omitting `-> T` default to `()`
    (`sting_unit`) and implicitly return `STING_UNIT` on fallthrough.
  - M66 deterministic scope-exit `defer { ... }` (contextual keyword; requires
    no lexer changes): records body token range `[start, end)` and lexical
    `var_head` at registration time and replays registered cleanups in LIFO
    order on normal block exit, explicit `return`/`return;`, implicit tail
    return, `?` early return (`Option` and `Result`), `break`, and `continue`
    (respecting nested loop floors and nested `defer` blocks; works with
    `buf_free`). Rejects `return`/`break`/`continue` inside `defer` bodies
    and unclosed `{` blocks.
  - `expr;`
- Expressions (full precedence, left-to-right evaluation; precedence low to
  high is `||`, `&&`, comparisons, `|`, `^`, `&`, `<<`/`>>`, `+`/`-`,
  `*`/`/`/`%`, unary):
  - `||` and `&&` (short-circuiting, yield exact `0` or `1`)
  - `==`, `!=`, `<`, `<=`, `>`, `>=` (on `i32`, yield `0` or `1`)
  - `|`, `^`, and binary `&` (on `i32`; binary `&` is distinct from unary
    borrow `&`/`&mut`)
  - `<<` and `>>` (on `i32`, left-associative; `<<` truncates to a 32-bit
    logical shift and `>>` is arithmetic via `sting_rt_shl`/`sting_rt_shr`;
    out-of-range constant RHS counts are rejected at compile time and runtime
    counts outside `0..=31` trap with `error: shift count out of range`)
  - `+`, `-`, `*`, `/`, `%` (checked `i32` arithmetic via `sting_rt_*`)
  - Unary `-` (checked via `sting_rt_neg`), `!` (`i32` -> `0`/`1`), `&x(.f)*`,
    and `&mut x(.f)*`
  - Postfix `.field` with auto-deref (`->` for references, `.` for values)
  - Postfix `[index]` on `[i32; N]` and `&[i32; N]` / `&mut [i32; N]` with
    runtime bounds checking via `sting_check_index`
  - Postfix `?` on any supported `Option<T>` in an `Option`-returning function
    (early returns `None` in the function's option type, yields payload `T`)
    and on any supported `Result<T, E>` in a `Result`-returning function whose
    error type is `E` (early returns `Err(e)` preserving the payload `E`,
    yields payload `T`). Payloads `i32`, `bool`, `str`, and named structs are
    extracted/returned with their correct C types (struct, enum, and `Buf`
    payloads copied by value). Matching the seed, `?` on `Result` requires the
    function's error payload type to equal the operand's error type (including
    struct/enum/`Buf` error types, and rejects mismatches), while the success
    payload type of the
    function and the payload type of an `Option` return are not required to
    match the operand (only `Option`-returning / `Result`-returning is
    required). The operand is evaluated once; `?` works in `let`, `return`,
    nested call arguments/constructors, and other expression positions (hoisted
    in evaluation order), and is rejected cleanly on non-Option/Result values
    or mismatched return shapes/error types.
  - Struct literals `Name { f: expr, ... }`, `mod::Name { f: expr, ... }`, and
    M66 field init shorthand `Name { x, y }` (including mixed `Name { x: 1, y }`
    and trailing commas). Struct literals are disallowed directly in `if`,
    `while`, `for`, and `match` headers (`allow_struct_lit = 0`) so
    `if a > b { a } else { b }` parses cleanly; parenthesizing `(Pt { x, y })`
    restores `allow_struct_lit = 1`.
  - Array literals `[e0, e1, ...]` and M66 array repeat initializers
    `[expr; N]` for `[i32; N]` (evaluates `expr` per iteration into a loop,
    matching the seed; rejects non-positive/non-integer lengths and non-`i32`
    elements; registers `a_i32_N` via `register_array_needed` and works for
    `N > 256`).
  - Enum variant construction `Name::A`, `Name::B(expr)`, `Name::C { x: expr }`
    (and `mod::Name::...`)
  - Built-in v2 constructors `Some(expr)`, `None`, `Ok(expr)`, `Err(expr)`,
    plus qualified `Option::Some(expr)`, `Option::None`, `Result::Ok(expr)`,
    and `Result::Err(expr)` (payloads must be `i32`, `bool`, `str`, `Buf`, or a
    named struct or enum; malformed arity/shape and unsupported instantiations
    are rejected with diagnostics). Construction is type-directed where an
    expected type is available: `None`/`Option::None` take the expected
    `Option<T>` (scalar, `Buf`, struct, or enum; otherwise default to
    `Option<i32>`), and `Ok`/`Err` take the unknown side of the expected
    `Result<T, E>` (otherwise default to `i32` for that side, so untyped
    `Ok(Point { ... })` defaults to `Result<Point, i32>` and untyped
    `Err(Point { ... })` defaults to `Result<i32, Point>`). Expected types
    are supplied in `let` initializers, `return` values, function arguments,
    struct literal fields, enum variant payloads, match arm bodies (including
    an enclosing `let`/`return` expected type), parenthesized expressions, and
    assignment RHS positions.
  - Exhaustive `match expr { pat => expr, ... }` supporting unit, tuple,
    struct (`{ x }` and `{ x: y }`), and `_` wildcard patterns, nested matches,
    and `&Enum` / `&mut Enum` scrutinees; rejects non-exhaustive matches,
    duplicate arms, arms after `_`, wrong enum type, and mismatched arm types.
    For `Option<T>`/`Result<T, E>` scrutinees (scalar, `Buf`, struct, or enum
    payloads), patterns may be written qualified (`Option::Some(v)`,
    `Option::None`, `Result::Ok(v)`, `Result::Err(e)`) or unqualified (`Some(v)`,
    `None`, `Ok(v)`, `Err(e)`), with `_` payload bindings and full two-variant
    exhaustiveness checking. Payload bindings receive the scrutinee's actual
    payload type (`i32`, `bool`, `str`, `Buf`, a named struct C type, or a named
    enum C type); struct/enum/Buf bindings are extracted by value and can be
    used in arm expressions, returned, matched again, or field-accessed
    (`.field`). Builtin wrapper patterns accept only an identifier or `_` as
    payload; nested subpatterns such as `Some(Enum::Var)` or `Ok(Enum::Var)` are
    rejected with `expected ')' in tuple pattern` (Stage 2 only, since the item
    grammar has no nested subpatterns), and unit variants must be matched by
    binding then matching the inner enum (e.g. `Some(x) => match x { ... }`).
    Enum payload types are validated against single-payload variant rules when
    parsed.
  - `if cond { a } else { b }` (M65 `if` expressions, including `else if`
    chains and nesting, in `let`, `return`, tail, call argument, arithmetic,
    and logical positions; short-circuits untaken branch, requires `else`,
    and propagates expected types for `None`/`Ok`/`Err`).
  - Decoded string literals (`\n`, `\r`, `\t`, `\\`, `\"`), `i32` integer
    literals (decimal plus M59 `0x`/`0X`, `0b`/`0B`, `0o`/`0O` with `_`
    separators in `mini_lex.sting`), `()` unit value, parenthesized
    expressions, variables, and calls (up to 64 parameters/arguments).

## Exit codes

- `0` — C11 file written successfully.
- `1` — lexical/token-stream error, syntax error, or semantic error (type
  mismatch, undefined symbol, duplicate variable in a scope, missing module
  arg, immutable assignment, write through `&T`, `break`/`continue` outside
  loop, wrong arity, missing `main`,
  missing `return`, cyclic by-value struct/enum, non-exhaustive/invalid match,
  unsupported syntax). Diagnostic is printed to stdout.
- `2` — invalid command-line argument count (usage printed to stdout).
- `3` — input or output file open/read/write failure.
- `4` — internal buffer capacity or parameter/argument/table limit exceeded.

## Runtime error semantics

The emitted C11 uses portable `#ifdef _WIN32` / `#else` headers (`<stdint.h>`,
`<stdio.h>`, `<stdlib.h>`, `<string.h>`) with `STING_UNUSED` so GCC/Clang
compile cleanly under `-std=c11 -Wall -Wextra -Werror`.

- Overflow in `+`, `-`, `*`, unary `-`, `INT32_MIN / -1`, or `INT32_MIN % -1`
  prints `error: arithmetic overflow\n` to `stderr` and calls `exit(1)`.
- Division or remainder by zero prints `error: division by zero\n` to `stderr`
  and calls `exit(1)`.
- A shift count outside `0..=31` prints `error: shift count out of range\n`
  to `stderr` and calls `exit(1)` (unless the count is a folded compile-time
  constant, in which case compilation fails with a diagnostic).
- Out-of-bounds array index (`i < 0 || i >= len`) on reads and on `a[i] = v`
  stores prints `error: index out of bounds\n` to `stderr` and calls `exit(1)`.
  For stores the index expression and RHS have already run (once each, index
  first), the bounds check runs after the RHS and before the store, and no
  element is written when it traps.

- Failed `assert(cond)` prints `error: assertion failed\n` to `stderr` and
  calls `exit(1)`.

## Verified bootstrap & metrics (`sting-node`, Linux GCC `-std=c11 -O2 -Wall -Wextra -Werror`, post-M66 parity)

| Artifact / Step | Size / Count | Time |
| --- | --- | --- |
| Stage 1 (`sting src/cli.sting -o sting-stage1`) | `139,160` bytes | `1.803 s` |
| Stage 2 emit (`./sting-stage1 src/cli.sting stage2.c ...`) | `30,352` lines (`821,729` bytes) | `0.078 s` |
| Stage 2 C compile (`cc -O2 -std=c11 -Wall -Wextra -Werror`) | `146,304` bytes | `2.160 s` |
| Stage 3 emit (`./sting-stage2 src/cli.sting stage3.c ...`) | `30,352` lines (`821,729` bytes) | `0.081 s` |
| Fixed-point diff (`diff -u stage2.c stage3.c` / `cmp -s`) | **`0` bytes** (`CMP_OK`) | — |

Combined compiler source: `cli.sting` (37) + `tok_reader.sting` (335) +
`mini_lex.sting` (459) + `codegen.sting` (7,273) = `8,104` lines.

M59/M60/M65/M66 parity suite on `sting-node` (`/tmp/sting-selfhost-m66/tests/run_parity.py`,
seed vs Stage 1/Stage 2 C built with `cc -O2 -std=c11 -Wall -Wextra -Werror`):
**`90/90` passed (`failed=0`)**, plus **`6/6` ASan/UBSan** clean on M66 positives:

- `verify-selfhost.sh` equivalents: `legacy_smoke` (exit `0`, byte-identical
  `18,694` B across Stage 1 template, Stage 2 legacy 3-arg `.toks`, and Stage 2
  in-memory `mini_lex.sting`) and `legacy_corpus` (exit `0`, byte-identical
  `26,780` B).
- M59 integer literals: `m59_literals` (`0x`/`0X`, `0b`/`0B`, `0o`/`0O`, `_`,
  `0x7fff_ffff`, `0x1..=0x5` range) + 9 negative checks (empty/invalid/decimal-`x`
  and Stage-2-only `0x8000_0000` `i32` overflow).
- M59 `let` type inference: `m59_let_infer` (`i32`, `mut`, `bool`, `str`, `Buf`,
  struct, `&T`, enum, inferred `[i32; 3]` array literal, `Option`/`Result`) +
  4 negative checks (`let x = None;`, `let x = Option::None;`, `let x = (None);`,
  immutable assignment).
- M59 compound assignment (all 10 ops `+= -= *= /= %= &= |= ^= <<= >>=`):
  locals, struct/`&mut` fields, `[i32; N]` and `s.a[i]` elements, single
  evaluation order (`I\nR\n10\n25\n30\n12`), 6 runtime traps (OOB after RHS,
  overflow, div0, rem0, `<<=`/`>>=` shift range), and 10 negative checks
  (spaced `+ =` / `< <=`, immutable local/array, non-`i32`, compile-time OOB
  `a[3] += 1;`, const shift OOB, `&S` shared ref).
- M59 implicit tail return: `m59_tail_return` (expr, `if`/`else if`/`else`,
  mixed `return` + tail, `match`, `Option<str>` tail `None`) + 5 negative
  checks (tail not last, tail `if` without `else`, trailing `;`, wrong type,
  tail in `while`/`for`).
- M60 unit subset: `m60_unit` (omitted return, explicit `-> ()`, `()` value,
  bare `return;`, empty fn, tail call) + 5 negative checks (`fn main() {}`,
  `return;` in `i32` fn, `i32` tail/`return` in unit fn).
- M65 `if` expressions: `m65_if_expr` (`let` typed/inferred, `else if`, nested,
  arithmetic, call arg, `&&`/`||` short-circuit, side-effect single branch,
  `str`, struct, `Option<i32>`, `Option<str>` with `None`, `()`) + 3 negative
  checks (missing `else`, branch mismatch, non-bool/i32 condition).
- M66 field init shorthand & `allow_struct_lit`: `m66_shorthand` (`Pt { x, y }`,
  mixed, trailing comma, `if a > b { a } else { b }`, parenthesized
  `if (Pt { x, y }).x == 3`, `while`/`for`/`match` headers), `m66_shorthand_mod`
  (module-qualified `m66t::Pair { x, y }`) + 3 negative checks (undefined var,
  type mismatch, unparenthesized struct literal in `if` header).
- M66 array repeat `[expr; N]`: `m66_array_repeat` (inferred `[7; 5]`, typed
  `[3 + 4; 4]` with mutation, side-effecting `[next_val(&mut c); 3]` matching
  seed per-element evaluation, `[if flag { 5 } else { 9 }; 3]`, `[0; 300]`) +
  5 negative checks (`0`, `-1`, non-`i32` Stage-2-only, non-literal len, len
  mismatch).
- M66 `assert(cond)`: `m66_assert_ok` (`bool` and `i32`),
  `m66_assert_unit_val_s2` (`let u: () = assert(5 > 3);`, Stage-2-only since
  seed emits `void sting_assert`), `m66_assert_fail_bool` and
  `m66_assert_fail_i32` (exact stderr `error: assertion failed\n`, exit `1`) +
  3 negative checks (0 args, 2 args, `str` arg).
- M66 deterministic `defer { ... }`: `m66_defer_all` (LIFO on tail return,
  `return` value snapshot before mutation, bare `return;` in unit fn, `?` on
  both `Result` and `Option` running only pre-`?` defers, `while`/`for ..`/
  `for ..=` with `break`/`continue` and nested `if`, nested loops, nested
  `defer`, `buf_free`), `m66_defer_shadow_and_buf` (Stage-2-only lexical
  `var_head` capture prints outer `1` instead of inner shadowed `2`) + 5
  negative checks (`return`/`break`/`continue` inside `defer`, unclosed `{`,
  type error inside `defer`).
- Existing regressions: `v2_showcase`, `kv_store`, `array_index`, `index_oob`,
  `enum_match`, `enum_payload`, `enum_payload_struct`, `borrow_point`,
  `mut_ref_field`, `selfhost_smoke`, `selfhost_corpus`, `modules`+`util`, and
  `bmp`+`binary` harness (`13/13`).

### Prior verified bootstrap & metrics (`sting-node`, post-M65 parity)

| Artifact / Step | Size / Count |
| --- | --- |
| Stage 1 (`sting src/cli.sting -o sting-stage1`) | `130,440` bytes |
| Stage 2 emit (`./sting-stage1 src/cli.sting stage2.c ...`) | `28,620` lines (`773,309` bytes) |
| Stage 2 C compile (`cc -O2 -std=c11 -Wall -Wextra -Werror`) | `141,784` bytes |
| Stage 3 emit (`./sting-stage2 src/cli.sting stage3.c ...`) | `28,620` lines (`773,309` bytes) |
| Fixed-point diff (`diff -u stage2.c stage3.c` / `cmp -s`) | **`0` bytes** (`CMP_OK`) |

M59/M60/M65 parity suite: `65/65` passed (`failed=0`).

### Prior verified bootstrap & metrics (`trace-node`, post-M56/M57)

| Artifact / Step | Size / Count | Time |
| --- | --- | --- |
| Stage 1 (`sting src/cli.sting -o sting-selfhost`) | `129,696` bytes | `1.83 s` |
| Stage 2 emit (`./sting-selfhost src/cli.sting stage2.c ...`) | `26,219` lines (`709,095` bytes) | `0.06 s` |
| Stage 2 C compile (`cc -O2 -std=c11 -Wall -Wextra -Werror`) | `129,072` bytes | `1.92 s` |
| Stage 3 emit (`./sting-stage2 src/cli.sting stage3.c ...`) | `26,219` lines (`709,095` bytes) | `0.06 s` |
| Fixed-point diff (`diff -u stage2.c stage3.c`) | **`0` bytes** | — |

Verified test suite (all compiled with `cc -std=c11 -Wall -Wextra -Werror`):

- `examples/selfhost_smoke.sting`, `examples/selfhost_corpus.sting` (exit `0`)
- `examples/enum_match.sting` (exit `2`), `examples/enum_payload.sting` (exit
  `11`), `examples/enum_payload_struct.sting` (exit `6`)
- `examples/array_index.sting` (exit `20`), `examples/index_oob.sting` (exit `1`,
  `error: index out of bounds`)
- `examples/modules.sting` + `examples/util.sting` (exit `11`)
- `examples/mut_ref_field.sting` (exit `7`), `examples/borrow_point.sting`
  (exit `8`)
- `v1_full.sting` (unit/tuple/struct enums, `&Expr` match, wildcard, nested
  match, renamed struct binding, `[i32; 3]` literal/index/`&[i32; 3]`,
  `print_str`, `println`, `print_i32`, `eprint_str`, `buf_set`, `buf_clear`,
  `file_exists`) — exact stdout `v1=42!`, stderr `eprint-ok`, exit `0`
- `mod_app.sting` + `types.sting` (cross-module struct + enum + match + fn) —
  exit `0`
- Negative tests: non-exhaustive match, duplicate match arm, arm after wildcard,
  wrong enum in match pattern, missing module arg (all exit `1` with expected
  diagnostic), runtime negative array index (`-1`, exit `1`,
  `error: index out of bounds`)
- Legacy 3-arg `.toks` mode using `selfhost/lexer` output on
  `examples/selfhost_smoke.sting` — produces byte-identical C11 to in-memory
  `mini_lex.sting`.
- M49/M51 parity tests on `trace-node` comparing stage2-emitted C (GCC
  `-std=c11 -Wall -Wextra -Werror`) with seed-compiled binaries:
  bitwise/shift precedence and values (logical vs arithmetic shifts,
  negative operands, constant and runtime shift counts), `for` loops
  (ascending, zero-trip, inclusive `..=` up to `i32::MAX`, nested loops,
  shadowing, bounds evaluated once in source order, `break`/`continue`/
  `return`, body-scoped immutable loop variable), plus matching compile-time
  and runtime diagnostics for invalid shifts and malformed `for` loops.
- M53 fixed-array element assignment parity tests on `trace-node` using the
  M53 seed compiler vs stage2-emitted C built with GCC `-std=c11 -O2 -Wall
  -Wextra -Werror`, comparing exit code, stdout, and stderr:
  - Const/dynamic writes and reads, overwrite, loop/inclusive-`for`
    initialization and mutation with `continue`/`break`, struct-field array
    bases `b.arr[i] = v` (including through `&mut Box`), and Stage-2-only
    read-indexing regressions through `&[i32; N]` / `&mut [i32; N]` (the seed
    rejects indexing through `&[i32; N]`).
  - Runtime bounds traps (high dynamic index, negative dynamic index,
    out-of-range loop, negative literal `a[-1]`), plus RHS-before-bounds-check
    ordering/single evaluation (`a[next_index(&mut c)] = rhs();` prints `IR`
    then traps with exit `1`, RHS evaluated once before the trap) and dynamic
    index/RHS single evaluation.
  - Compile-time constant OOB rejection (`index ... is out of bounds for
    array of length ...`, e.g. index 3 of length 3), immutable-base diagnostics (for `a` and `b.arr`),
    RHS and index type mismatches, and rejection of `&[i32; N]` /
    `&mut [i32; N]` assignment bases (all rejected, matching seed diagnostics,
    no C emitted).
  - Clean Stage 2 rejections for nested arrays and arrays of structs (`only
    [i32; N] arrays are supported`), and parity on `examples/v2_showcase.sting`
    (stdout `v2 showcase ok\n43 7 14\n`), `examples/kv_store.sting` (exit `0`,
    empty stdout/stderr), `examples/array_index.sting` (exit `20`), and
    `examples/index_oob.sting` (exit `1`, `error: index out of bounds`).
- Core Language v2 scalar `Option`/`Result` parity tests on `trace-node`
  using the post-M54 seed (`/tmp/seed-m54-sting`, `8,543,320` bytes) vs
  stage2-emitted C built with GCC `-std=c11 -O2 -Wall -Wextra -Werror`,
  comparing exit code, stdout, and stderr. The 80-check suite passes `80/80`
  with both the Stage 1 compiler and the Stage 2 fixed-point compiler:
  - `examples/v2_showcase.sting` — stdout `v2 showcase ok\n43 7 14\n`, exit `0`
  - `examples/kv_store.sting` — exit `0`, empty stdout/stderr (matches seed
    binary and `sting test examples/kv_store.sting`)
  - `examples/array_index.sting` — exit `20`; `examples/index_oob.sting` —
    exit `1`, stderr `error: index out of bounds\n`
  - `examples/bmp.sting` + `examples/binary.sting` via root harness
    (`mod bmp; mod binary;`) over 8 BMP fixtures (valid, bad signature,
    truncated, bad header size, bad bpp, bad offset, declared size too big /
    too small) plus a missing-file path: identical status/width/height/stride/
    pixel_bytes/pixel_offset metadata to seed, harness exit `0`
  - Full scalar payload matrix: `Option<i32>`, `Option<bool>`, `Option<str>`,
    and all 9 `Result<T, E>` combinations of `{i32, bool, str}` as success and
    error payloads. Qualified and unqualified `Some`/`None`/`Ok`/`Err`
    construction and match patterns both ways; payload bindings used as `i32`,
    `bool` (`if`/`!`/helper), and `str` (`str_len`/`println`/`str_eq`);
    constructors/direct values/functions/arguments (`t_matrix` stdout
    `89\n71\n89\nR i32_i32: 182\n...matrix-ok\n`, exit `0`).
  - Struct fields of `Option<str>`, `Option<bool>`, `Option<i32>`, and five
    `Result` combinations: struct literal construction (including type-directed
    untyped `None`/`Option::None` fields), field reads, matches, mutable field
    reassignment, and a second literal (`t_struct` stdout `65\n25\n36\n`,
    exit `0`).
  - `?` hoisting: Option-in-Option for `i32`/`bool`/`str` (in `let`, return
    expression, and constructor argument positions) on happy and early-`None`
    paths; Result-in-Result with error types `i32`, `str`, and `bool` (in
    `let`, return expression, and constructor-argument positions) on happy and
    early-`Err` paths, including multi-`?` chains preserving each error payload
    and a success-payload-mismatched `?` accepted by both compilers when the
    error type matches (`t_try` stdout `opt: 419\nri: 3222\nrs: 29\nrb: 406\n`,
    exit `0`).
  - Type-directed untyped `None`/`Option::None` in `let`, `return`, function
    argument, struct literal field, enum payload / match arms with an enclosing
    expected type, parenthesized expression, and assignment; untyped `Ok`/`Err`
    expected-side resolution in `let`/`return`/argument positions; default
    `Option<i32>` when no expected type exists (`t_none` stdout `6 19\n`,
    exit `0`).
  - Negative diagnostics (both compilers, exit `1`, expected diagnostic
    substring, no C emitted): wrong Option/Result constructor payload types
    (6 cases), mismatched `?` Result error type, `?` on Option in a Result
    function, `?` on Result in an Option function, `?` on `i32`, `?` on Option
    in an `i32` function, non-exhaustive Option/Result matches, duplicate arm,
    Option/Result pattern mismatch, malformed constructors (`Option::Some`
    without parens, `Some()`, `Some(1, 2)`, `Option::None(1)`), and missing
    Option/Result type arguments (31 checks; 21 also verified rejected by the
    seed). The two prior `Option<Struct>` / `Result<Struct, i32>` rejection
    cases are now supported and verified as positive struct-payload parity
    cases below; the remaining 29 checks still pass (21 also rejected by the
    seed; 8 Stage-2-only unsupported payload rejections such as `Option<Buf>`,
    `Option<Option<i32>>`, `Result<i32, Enum>`, nested `Result`, and non-scalar
    `Some`/`Err` payload expressions) — all exit `1`, clear `unsupported Option
    type` / `unsupported Result type` / payload diagnostics, no C emitted.
  - M53 regression parity with the post-M54 seed: const/dynamic writes, reads,
    loops, struct-field arrays, trap ordering (`I\nR\n` then `error: index out
    of bounds`, exit `1`), plus Stage-2-only `&[i32; N]` / `&mut [i32; N]`
    read-indexing check (`16\n`), and 8 M53 negative diagnostics (6 also
    rejected by seed; nested/struct arrays rejected cleanly by Stage 2 only).
- Core Language v2 named-struct payload `Option`/`Result` parity tests on
  `trace-node` using the post-M55 seed (`/tmp/seed-m55-sting`, `8,561,424`
  bytes) vs both the Stage 1 compiler and the Stage 2 fixed-point compiler
  emitting C built with GCC `-std=c11 -O2 -Wall -Wextra -Werror` (zero
  warnings), comparing exit code, stdout, and stderr. A 102-check reconstructed
  parity suite passes **`102/102`**, including 48 negative checks also verified
  rejected by the seed:
  - Constructors `Some`/`None`/`Ok`/`Err` and qualified `Option::Some`/
    `Option::None`/`Result::Ok`/`Result::Err` for `Option<Point>`,
    `Result<Point, i32>`, `Result<i32, Point>`, and `Result<Point, Point>`;
    `match` extraction with field access, `_` bindings, qualified/unqualified
    patterns, nested matches, and arm expressions returning/printing/creating
    structs, `Option<Point>`, and `Result<Point, i32>` values
    (`struct_core.sting`).
  - Struct fields holding `Option<Point>`/`Option<Leaf>` and
    `Result<Point, i32>`/`Result<i32, Point>`/`Result<Point, Point>` (plus
    `Option<i32>`), function parameters/returns with these types, mutation of
    struct fields and local `let mut` `Option`/`Result` values, and value copy
    through construction/field extraction (`struct_core.sting`,
    `mutable.sting`).
  - Type-directed untyped construction in `let`, `return`, call arguments,
    struct literal fields, assignment RHS, parenthesized expressions, and
    match-arm bodies with an enclosing expected type (`inference.sting`,
    including `None`/`Ok`/`Err` qualified forms and all three struct payload
    shapes). Stage-2-only default inference without an expected type
    (`Ok(Point)` -> `Result<Point, i32>`, `Err(Point)` -> `Result<i32, Point>`,
    `None` -> `Option<i32>`) is also checked (`defaults_stage2.sting`, s1/s2
    identical).
  - Dependency-ordered wrapper typedef emission across structs defined in
    reverse order (`Outer` -> `Inner` -> `Leaf`, plus mutual module-free
    structs with wrapper fields) and cross-module qualified struct payloads
    (`Option<mod_types::Point>`, `Result<mod_types::Point, i32>`, etc.) with
    both stage1/stage2 multi-file compilation and seed auto-resolution
    (`order.sting`, `mod_main.sting` + `mod_types.sting`).
  - `?` for struct payloads: `Option<Point>` happy/early-`None` chains,
    `Result<Point, i32>` happy/early-`Err` chains and nested `?` calls,
    `Result<i32, Point>` early-`Err(Point)` payload preservation,
    `Result<Point, Point>` chains, and `?` in `let`, return-expression, and
    constructor-argument positions (`try_struct.sting`).
  - Negative diagnostics (Stage 1 and Stage 2, exit `1`, diagnostic emitted, no
    C file written; 21 shared cases also rejected by seed): non-exhaustive
    `Option`/`Result` matches, duplicate arm, wrong `Some`/`Ok`/`Err` payload
    types (struct/int mismatch and field/assignment mismatch), Option/Result
    pattern mismatch, mismatched struct error types through `?`, `?` on
    `Option` in a Result function, `?` on `Result` in an Option function, `?`
    on `i32`, recursive `Option<Self>` and mutual by-value wrapper cycles,
    malformed constructors, and missing struct literal field; Stage-2-only
    clean rejections for nested generics (`Option<Option<P>>`,
    `Result<Option<P>, i32>`, `Option<Result<P, i32>>`) and
    `enum`/`Buf`/array/reference payloads (`neg/`, 34 cases).
  - Regressions: `examples/v2_showcase.sting`, `examples/kv_store.sting`,
    `examples/array_index.sting`, `examples/index_oob.sting`; BMP harness
    (`mod bmp; mod binary;`) over 8 fixtures plus missing path (9 checks);
    M53 valid/trap/ref-index/negative cases (13 checks); prior scalar
    `t_matrix`/`t_struct`/`t_try`/`t_none` plus 29 prior scalar negatives (and
    the 2 converted unsupported-struct cases) all pass. `scripts/verify-selfhost.sh`
    smoke and corpus both pass with the new compiler (Stage 1 compiled and run,
    exit `0`).
  - Stage-2-only additional check (seed rejects enum variant payload of
    `Option<Point>`): enum variants holding `Option<Point>`/`Result<Point, i32>`
    compile cleanly under GCC `-Werror` and run as expected (`1711\n`).
- Core Language v2 enum/`Buf` payload `Option`/`Result` parity tests on
  `trace-node` using the post-M56 seed (`/tmp/seed-m56-sting`, `8,575,584`
  bytes) vs both the Stage 1 compiler and the Stage 2 fixed-point compiler
  emitting C built with GCC `-std=c11 -O2 -Wall -Wextra -Werror` (zero
  warnings), comparing exit code, stdout, and stderr. The reconstructed suite
  (`suite2.py`, 128 checks per compiler) passes **`256/256`** (s1+s2), with
  the `ASAN=1` subset also clean (4 address/UB-sanitized Stage 2 checks):
  - Enum payload matrix: `Option<Color>`, `Result<Color, i32>`,
    `Result<i32, Color>`, `Result<Color, Color>`, plus mixed scalar/struct/enum
    payloads (`Result<Color, Tag>`, `Result<Leaf, Color>`,
    `Result<Color, LeafBox>`, `Result<Color, LE>`); unit/tuple/struct variants,
    qualified and unqualified `Some`/`None`/`Ok`/`Err` and
    `Option::Some`/`Option::None`/`Result::Ok`/`Result::Err`; constructors in
    `let`, `return`, call arguments, struct fields, enum variant payloads,
    match-arm bodies, parenthesized expressions, and assignment; `match`
    extraction with `_`, nested matches, and `?` chains preserving enum
    payloads (`enum_core`, `enum_match`, `enum_struct`, `enum_construct`,
    `enum_infer`, `enum_try`, `enum_struct_ret`, `copy`).
  - `Buf` payload matrix: `Option<Buf>`, `Result<Buf, i32>`, `Result<i32, Buf>`,
    `Result<Buf, Buf>`, mixed with structs and enums (`Result<Buf, Kind>`,
    `Result<Kind, Buf>`), in locals, parameters/returns, struct fields, enum
    variant payloads, `match`, and `?`, with mutable buffer operations through
    extracted bindings (`buf_core`, `buf_mut`, `buf_infer`, `buf_try`,
    `buf_nested_struct`, `mix_enum_buf`).
  - Dependency-ordered typedefs: reverse-order structs/enums with
    `Option`/`Result` wrapper fields and enum variant payloads
    (`Outer`/`Inner`/`Leaf`, `Tail`/`Late`/`Late2`/`LateK`, `WithW`/`WrapE`)
    compile identically with Stage 1 and Stage 2 (`order`).
  - Module-qualified enum/struct payloads (`Option<types::Token>`,
    `Result<types::E2, i32>`, `Result<types::Token, types::Token>`,
    `Option<types::Point>`) with multi-file `mod` resolution (`mod_enum`).
  - Negative diagnostics (Stage 1 and Stage 2, exit `1`, no C emitted):
    array/reference/nested-generic `Option`/`Result` payloads
    (`unsupported Option type` / `unsupported Result type`), unknown
    generic/type, `Buf`/enum/int payload mismatches, `?` error-type mismatch
    and `?` misuse, Option/Result pattern mismatch, nested subpattern
    rejection (`expected ')' in tuple pattern`), non-exhaustive/duplicate
    match arms, recursive by-value cycles (`cyclic by-value struct definition`
    for `Option<Self>`/`Result` self and mutual struct cycles; enum-payload
    cycles are rejected at parse by the seed-compatible
    `enum variant payload must be i32, i64, or a named struct` rule), enum
    payload type rejections (`str`/`Buf`/`Option`/`enum`/reference/array), and
    malformed constructors; 34 of the 46 negative checks are also verified
    rejected by the seed (the seed accepts nested `Option<Option<i32>>` and
    pattern/cycle forms Stage 2 rejects earlier with its own diagnostics).
  - Regressions: `examples/v2_showcase.sting`, `kv_store`, `array_index`,
    `index_oob`, `enum_match`, `enum_payload`, `enum_payload_struct`,
    `borrow_point`, `mut_ref_field`, `struct_point`, `field_assign`,
    `selfhost_smoke`, `selfhost_corpus`, `modules`+`util`, BMP harness
    (`mod bmp; mod binary;`) over 8 fixtures plus missing path, M53
    valid/trap/ref-index/negative cases (14 checks), and prior M55
    `t_matrix`/`t_struct`/`t_try`/`t_none` scalar cases.
  - `scripts/verify-selfhost.sh` smoke and corpus both pass with the new
    compiler (Stage 1 compiled and run, exit `0`), and `diff -q stage2.c
    stage3.c` is identical (fixed point `0` bytes).

## Current limitations

- **Remaining seed gaps (M55–M66):** `i64`/`u64`/`u32`/`f64`, `as` casts
  (M60), wrapping/rotate intrinsics (M62), `Vec<T>` and `&mut T -> &T`
  auto-reborrow / dead-branch move narrowing (M63), and peephole optimizations
  (M64) are not yet ported to Stage 2. Hex/binary/octal integer literals in
  `mini_lex.sting` are capped at `i32::MAX` (`2147483647`), and legacy `.toks`
  mode (`selfhost/lexer/lexer.sting`) intentionally remains decimal-only for
  `m39_selfhost_lexer` lockstep.
- **M66 notes / limits:**
  - `[expr; N]` array repeat supports only `[i32; N]` (non-`i32` element types
    such as `[bool; 3]` or `[Pt; 4]` are rejected cleanly with `array elements
    must have type \`i32\``).
  - `defer { ... }` replays saved token ranges on exit: dead `defer` statements
    placed after an unconditional `return` are not parsed/type-checked, and `?`
    inside a `defer` body is not guarded against re-entering outer defers.
    Unlike the seed (which resolves shadowed names at the exit site), Stage 2
    captures `var_head` at the `defer` registration site so deferred bodies see
    their lexical scope.
  - Pre-existing note (outside M66): the Stage-2-only `for x in arr` for-each
    branch in `parse_for` computes `p.last_ty - 2052` instead of
    `ty_array_len(p.last_ty)` and fails C compilation on inferred array locals.
  - `assert(cond)` returns `sting_unit` (`()`) in Stage 2 so
    `let u: () = assert(...);` compiles cleanly (the seed emits `void
    sting_assert(...)`, which fails C compilation when assigned to `()`).
- `mod name;` resolves against module source files passed on the command line
  rather than dynamically opening `<dir>/<name>.sting` (since Sting has no
  `buf_to_str` path-building builtin yet).
- Arrays support only `[i32; N]`: read indexing (including through
  `&[i32; N]` / `&mut [i32; N]`) and element assignment `a[i] = v` /
  `x.a[i] = v`. Slices (`[i32]`), nested arrays (`[[i32; N]; M]`), arrays of
  structs or bools, and whole-array assignment/reassignment are not supported
  and are rejected cleanly (array type forms report `only [i32; N] arrays are
  supported`). Stage 2 does not implement the seed's borrow-liveness checks:
  assigning through an actual reference (`r[i] = v`) is rejected, but mutating
  an array local while a shared reference to it is still live is not
  diagnosed (the seed rejects it with `because it is borrowed`). Compile-time
  OOB rejection for element assignment applies only to direct non-negative
  integer literal indexes; other constant expressions and negative literals
  use the runtime bounds check.
- Tuple/struct enum variants hold a single payload field (multi-field payloads
  not yet supported).
- `Option`/`Result` payloads support scalars in `{i32, bool, str}`, `Buf`,
  non-recursive by-value named structs, and named enums (including
  module-qualified struct/enum paths, struct fields holding scalar/struct/enum/
  `Buf` wrappers, enum payloads holding wrappers, and `Buf`/enum payloads in
  `let`/params/returns/struct fields/enum payloads/match/`?`). Nested generics
  (`Option<Option<T>>`, `Result<Result<...>, ...>`), array/reference payloads,
  and recursive by-value struct/enum/wrapper cycles (self or mutual) are
  rejected cleanly (`unsupported Option type` / `unsupported Result type` /
  `cyclic by-value struct definition` / `cyclic by-value enum definition`),
  whereas the seed accepts some broader value payloads (e.g. nested
  `Option<Option<i32>>`); enum variant payloads themselves follow the seed's
  single-payload rule (`i32`/`bool`/named struct only, except wrapper types
  inside `Option`/`Result`). Stage 2 does not support nested subpatterns in
  `Option`/`Result` patterns (`Some(Enum::Var)`, `Ok(Enum::Var)`) or
  pattern-matching a unit enum variant through a wrapper pattern; bind and
  match the inner value instead. There is no equality or ordering on
  `Option`/`Result` values. Wrapper typedef names use the deterministic global
  struct index tag `s<idx>` and enum index tag `e<idx>`; capacity is bounded by
  the 4 KB wrapper tables (1,024 wrapper types).
- Stage 2 does not implement the seed's move/borrow liveness checking for
  user structs or `Option`/`Result` values containing non-Copy struct
  payloads: the seed rejects use-after-move (`use of moved value`), while
  Stage 2 emits C11 by-value copies and accepts such reuse (matching Stage 2's
  existing value-struct semantics). All parity programs above follow the
  seed's single-use/mutable-field-reassignment rules; programs that reuse a
  moved struct payload differ in acceptance (Stage 2 accepts, seed rejects).
- Type-directed construction of untyped `None`/`Option::None`/`Ok`/`Err` is
  applied in `let`, `return`, call arguments, struct literal fields, enum
  variant payloads, match arms (including an enclosing `let`/`return` expected
  type), parenthesized expressions, and assignment RHS positions. With no
  expected type, `None` defaults to `Option<i32>`, `Ok`'s unknown error type
  defaults to `i32`, and `Err`'s unknown success type defaults to `i32` — so a
  standalone `match None { ... }` is accepted as `Option<i32>` by Stage 2, and
  untyped `Ok(Point { ... })` / `Err(Point { ... })` default to
  `Result<Point, i32>` / `Result<i32, Point>`, whereas the seed rejects
  uninferable `None`/`Ok`/`Err` constructor contexts. `?` checks only the
  `Result` error payload against the function return error type (and only that
  an `Option` operand is used in an `Option`-returning function), matching the
  seed; surrounding context still type-checks the extracted payload.
- No user generics, traits, `impl`, `comptime`, `spawn`, or contracts yet
  (`bool`, scalar/`Buf`/struct/enum `Option`/`Result`, and `?` are supported).
- Compile-time shift-count rejection folds constant i32 RHS forms made of
  literals, parentheses, unary `-`/`!`, `+`/`-`, bitwise ops, and nested
  shifts; other RHS forms (e.g. identifiers, `*`/`/`/`%`) rely on the emitted
  runtime range check.
- Max 64 parameters/arguments per function/call, 1,024 structs, 1,024 enums,
  256 elements per array literal.
- Fixed table/buffer capacities: 1 MB combined source, 4 MB legacy token text,
  2 MB packed tokens, 2 MB C11 output, 64 KB fn/param/field/variant tables,
  32 KB struct table, 16 KB enum/paths/defer-entry tables, 4 KB
  array/mod/import/defer-frame/defer-loop tables, 128 KB variable table
  (19 persistent `Buf` handles out of 64).
- Compiler diagnostics are printed via `extern "C" fn putchar` to stdout
  rather than stderr.



