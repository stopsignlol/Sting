# Current compiler gaps

Date: 2026-12-21

Scope: independent review of the seed compiler in `compiler/`. This file
is an audit. It does not change compiler source, examples, PLAN.md,
experiments/, harness/, or BENCHMARKS.md.

The compiler tree moved while this review ran. Claims below are against
the `compiler/src` files **re-read after that movement** (notably
`codegen.rs` helpers and index emission, `check.rs` indexing and `str`,
`parse.rs` `TypeKind::Str`, `lex.rs` unsupported list). HANDOFF.md still
says 128 tests; the later tree also contains `compiler/tests/m13.rs`.

`cargo test --jobs 1` with `CARGO_BUILD_JOBS=1` was run once from
`compiler/`. Result: **128 passed, 0 failed** (51 lib unit + 77
integration). That run finished in ~1.08s of compile plus the test
binaries; it was against the **earlier** snapshot (no `m13.rs`, no
`sting_check_index` / `getaddrinfo` / user-written `str` tests). A
second run was skipped because `cargo` processes were already running.

---

## Required checks (file evidence)

### 1. Non-constant indexes: runtime bounds-checked

**Yes, in the tree actually re-read.** Language `[T; N]` / `[T]`
indexing is not a raw C `[]` with no length test.

- Checker: constant `ExprKind::Int` on `[T; N]` is a compile error when
  `n < 0` or `n >= len` (`compiler/src/check.rs`, `ExprKind::Index`).
  Non-constant array indexes and **all** slice indexes are accepted by
  the checker with no compile-time length proof.
- Codegen: arrays emit
  `(base).d[sting_check_index(index, len)]` with `len` from the type.
  Slices emit
  `(base).data[sting_check_index(index, (base).len)]`.
  Helper: `i < 0 || i >= len` → `error: index out of bounds` and
  `exit(1)` (`compiler/src/codegen.rs`, `RUNTIME_HELPERS` and
  `ExprKind::Index`).

Builtin `file_byte` / `http_get_byte` indexes are a separate runtime
path (`file index out of range` / `http body index out of range`), not
language indexing.

Caveat: slice lowering interpolates the base C expression twice (value
and `.len`). KNOWN_ISSUES.md already names that. Functions still cannot
return `[T]`, so the usual double-eval-of-a-call case is blocked; it is
an emission quirk, not the old “no checks” bug.

SPEC.md (re-read) matches this: constant array OOB is a Sting error;
non-constant array/slice indexes check at run time.

### 2. Falling off a function without `return`: not rejected

**Confirmed defect.** There is no path-completeness check.

- Parser: function bodies are `stmt*` (`SPEC.md`); empty body parses.
- Checker: `check_stmts` walks each statement and type-checks `return`
  values; it does not require that every path hits `return`
  (`compiler/src/check.rs`).
- Codegen: `emit_fn_body` emits the statement list and closes the C
  function. There is no trailing `return` or abort
  (`compiler/src/codegen.rs`). Generated functions are `int` / `int32_t`.
  Falling off is C undefined behavior.

SPEC.md “Semantics that are still open” and KNOWN_ISSUES.md both state
this. Semicolons / no implicit trailing expression is a parse rule; it
does not diagnose a missing `return`.

### 3. Signed overflow: diagnosed only in comptime

**Confirmed defect for runtime arithmetic.**

- Comptime: `checked_add` / `checked_sub` / `checked_mul` / `checked_div`
  / `checked_neg` (`compiler/src/check.rs`, `eval_const_i32_env`).
- Runtime: binary `+` `-` `*` `/` and unary `-` lower to C `int32_t`
  operators with no overflow test (`compiler/src/codegen.rs`,
  `emit_expr`). Signed overflow is C undefined behavior.

SPEC.md and KNOWN_ISSUES.md agree. Related: runtime `/ 0` is also
unchecked except in comptime (`division by zero in comptime expression`
only).

### 4. `str`: real type, not only a builtin argument

**In the re-read tree, `str` is a first-class checker type** (still not
a string library).

- `str` is **not** on the lexer unsupported list (`compiler/src/lex.rs`).
- Parser maps a single-segment path `str` to `TypeKind::Str`
  (`compiler/src/parse.rs`).
- `Ty::Str` is Copy; `resolve_type` accepts `TypeKind::Str`; a unit test
  type-checks `fn wrap(s: str) -> str` and `let s: str = "hi"`
  (`compiler/src/ast.rs`, `compiler/src/check.rs`).
- Codegen: `char const*` (`compiler/src/codegen.rs`).
- Still missing as a *language*: concatenation, indexing `str`, escapes,
  UTF-8 API. Using `"..."` where `i32` is required is a Sting error.

This contradicts HANDOFF.md’s older “string literals exist only as
`Ty::Str` arguments” wording if that file was not updated. SPEC.md
(re-read) already describes user-written `str`.

### 5. TCP/HTTP hosts: dotted IPv4 **or** hostname (IPv4 DNS)

**Hostnames are accepted** on the same connect path as `tcp_ask` /
`http_get` / `http_get_byte`.

`sting_tcp_connect` (`compiler/src/codegen.rs`):

1. Empty host → `error: missing tcp host`, `exit(1)`.
2. `inet_pton(AF_INET, host, …)` for dotted IPv4.
3. On failure, `getaddrinfo` with `AF_INET` / `SOCK_STREAM`. Failure →
   `error: host not found`, `exit(1)`.
4. `connect`; failure → `error: connection refused`.

There is no host allowlist in the helper. Tests (m12/m13) are written
around localhost / 127.0.0.1. This review did not contact the public
internet.

Older audit notes (`docs/audit/m12-host-verify.md`,
`docs/audit/http-get-verify.md`) that say there is no `getaddrinfo` are
**stale** relative to this `codegen.rs`.

### 6. Builtin hardcoding a result for a specific example filename

**Not found.** `file_byte` is `fopen(path, "rb")` then `fseek`/`fgetc`
on the argument (`compiler/src/codegen.rs`). No example path
(`file_byte.txt`, `examples/…`) is compiled into the helper. Generated C
for TCP is asserted not to embed `127.0.0.1` as a literal in the helper
(the program still passes the host string). HTTP status/body come from
the response buffer, not a canned 200/`H`.

---

## Highest-severity correctness gaps (real, not wishlist)

These compile today and can yield undefined or wrong process behavior.

1. **Falling off a non-`void` function without `return`.** Accepted by
   check; C `int32_t` function with no return. Garbage `main` exit codes
   or UB. Highest because it is silent at compile time and hits every
   function, not only “unsafe” programs.

2. **Runtime signed overflow on `i32`.** Comptime is checked; generated
   `+` `-` `*` and unary `-` are not. C11 signed overflow is undefined.
   A wrapping or trapping model is not implemented.

3. **Runtime division by zero** (same C lowering, `/` with no test).
   Comptime diagnoses it; runtime does not. Same class as (2): the
   backend inherits C UB instead of a Sting diagnostic or `exit(1)`.

Language array/slice OOB is **not** in this top three on the re-read
tree; `sting_check_index` is present. Do not treat HANDOFF.md’s older
“not bounds-checked” sentence as current without re-reading `codegen.rs`.

---

## Confirmed defects

Distinct from “not implemented yet.” These are programs the compiler
accepts (or builtins it emits) whose behavior is wrong, undefined, or
mismatched with a documented safety claim.

| Defect | Evidence | Notes |
|---|---|---|
| No return on some paths | `check_stmts`; `emit_fn_body` | C UB |
| Runtime signed overflow | `emit_expr` uses bare `+` `-` `*` | Comptime only is checked |
| Runtime `/ 0` | same C `/`; comptime-only diagnostic | C UB |
| `i32::MIN` not a decimal literal | `lex.rs` `text.parse::<i32>()` | `-2147483648` is unary `-` of a literal that does not fit |
| Negative `main` → Windows unsigned exit | KNOWN_ISSUES.md; `main` is C `int` | Not a Sting-level wrap |
| Slice index emits the base twice | `codegen.rs` `ExprKind::Index` | Harmless for a local; not for a side-effecting base expression if one is ever allowed |
| HTTP response cap 2048 bytes | `http_get` / `http_get_byte` `char resp[2048]` | Truncated body/headers can yield `not an HTTP response`, a short body, or `http body index out of range` instead of the full message. Not a fake 200, but not a complete GET either |
| Missing-semicolon span | KNOWN_ISSUES.md | Points at the next token (often `}`) |
| `getaddrinfo` has no allowlist | `sting_tcp_connect` | A program that names a public host will resolve and connect. Tests do not; this review did not. Spec still says there is no public-internet *client product* |

---

## Missing features (not defects)

Hard errors, rejected keywords, or documented slice limits. Wishlist
unless they silently compile.

- `&mut T`, field assignment, NLL / reborrow / full borrow stack
- Enum variant payloads, tuples, `match` statement blocks
- `&&` / `||` / `!` (including contracts)
- User `i64` / `bool` / raw pointers; string escapes; hex/binary/float
- `str` concatenation, `str` indexing, UTF-8
- Returning `[T]` or `&T` (rejected on purpose in this checker)
- `spawn` / `async` / `await`; D4 automatic parallelism
- DNS beyond IPv4 `getaddrinfo`; TLS; HTTP/2; chunked; cookies; redirects
- `extern "C"` non-`i32`; struct FFI
- M9: inference, nested bounds, generic methods/traits, multi-method traits
- M11: SMT, quantifiers, `old()`, loop invariants; `ensures` fold only
  for a single const `return`
- Incremental: not function-level
- `sting fmt` drops comments; does not type-check
- Cranelift / PLAN.md backend swap (C stand-in)

---

## Stale documents vs this tree

Do not treat these as measurements of the files re-read here:

- HANDOFF.md test count **128** and older M12 host/`str` wording
- `docs/audit/m12-host-verify.md` / `http-get-verify.md` “no getaddrinfo”

SPEC.md and KNOWN_ISSUES.md were already updated for runtime index
checks, user `str`, and `getaddrinfo` when re-read.

---

## Tests

- Ran: `cd compiler`; `$env:CARGO_BUILD_JOBS=1`; `cargo test --jobs 1`
- Result: **128 passed**, 0 failed, 0 ignored (earlier snapshot)
- Did not re-run after `codegen.rs` / `check.rs` / `m13.rs` landed;
  other `cargo` processes were active
- `#[test]` count on the later tree (not executed here): 140
  (lib 53 + integration 87 including 10 in `m13.rs`)
