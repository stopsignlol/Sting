# Pure-Sting Exact Math & Self-Hosted Proof Verification (`tools/math_proof/`)

Self-contained exact mathematical computation engine and replayable `sting-proof/1`
proof checker written **100% in the currently compiled Sting subset** (`i32` with
bitwise/shift operators `& | ^ << >>`, `str`, `Buf`, `struct`, `&T`/`&mut T`, `%`,
`break`/`continue`, `arg_count`/`arg_get`, `buf_*`, `str_*`,
`extern "C" fn putchar`) — zero edits to `compiler/`, zero external dependencies,
zero SMT solvers.

## Files & Trusted Computing Base (TCB)

| File | Lines | Native Binary (`sting-node`) | Role |
|---|---:|---:|---|
| `exact_math.sting` | 1,479 | 35,056 B (34 KB) | Checked `i32` / rational / polynomial / symbolic simplifier / number-theory library + self-test runner |
| `sting_prover.sting` | 2,587 | 61,112 B (60 KB) | Standalone self-hosted `sting-proof/1` proof checker (checked `i64`, bounded counterexample search, pure-Sting SHA-256 binding; `sting_prover <file.proof>`) |
| `bigint.sting` | 1,090 | 34,616 B (34 KB) | Signed arbitrary-precision base-10000 `BigInt` library (`100!`, `M127`, `divmod`, `gcd`, `mod_pow`) + self-test runner |
| `linalg.sting` | 1,276 | 38,760 B (38 KB) | Exact checked-`i64` rational matrix library (Gaussian elimination, Gauss-Jordan invert/solve, rank, Hilbert `H_1..H_6`) + self-test runner |
| `autodiff.sting` | 1,201 | 43,920 B (43 KB) | Exact checked-`i64` forward-mode (`Dual`, `Jet2` Hessians) & reverse-mode tape (`AdTape`) autodiff + self-test runner |

`sting_prover.sting` depends only on the Sting compiler/runtime and its own
2,587 lines of readable, allocation-bounded Sting code (10 persistent `Buf` handles
plus freed per-call polynomial/SHA/counterexample scratch buffers, peak live
handles well under `STING_BUF_MAX = 64`).

## `exact_math.sting` API Summary

1. **Checked `i32` arithmetic** (status structs `I32Res { status, val }`; never wraps or traps on `i32::MIN` / `i32::MAX`):
   - `ck_add`, `ck_sub`, `ck_mul`, `ck_div`, `ck_neg`, `ck_abs`, `ck_gcd`
   - Lossless little-endian `i32` codec over byte `Buf`: `buf_push_i32`, `buf_set_i32`, `buf_get_i32`
2. **Exact normalized rationals** (`Rat { num: i32, den: i32 }`, positive denominator, GCD-reduced):
   - `rat_new`, `rat_from_i32`, `rat_neg`, `rat_abs`, `rat_add`, `rat_sub`, `rat_mul`, `rat_div`
   - `rat_eq`, `rat_cmp`, `rat_lt` (cross-reduced before multiply; continued-fraction fallback on large magnitudes)
3. **Exact sparse univariate/bivariate polynomials** (12 bytes/term `(ex, ey, coeff)` in bounded `Buf`):
   - `poly_new`, `poly_term_count`, `poly_push_term`, `poly_normalize`, `poly_eq`
   - `poly_add`, `poly_sub`, `poly_neg`, `poly_mul`
   - `poly_deriv_x`, `poly_deriv_y`, `poly_eval_horner` (univariate Horner), `poly_eval_xy`
4. **Exact symbolic simplifier** (16 bytes/node AST pool in bounded `Buf`):
   - `expr_new_pool`, `expr_const`, `expr_var`, `expr_neg`, `expr_add`, `expr_sub`, `expr_mul`, `expr_eq`
   - `expr_simplify`: constant folding (checked `i32`), `--x -> x`, `x + 0 -> x`, `0 + x -> x`, `x - 0 -> x`, `0 - x -> -x`, `x - x -> 0`, `x * 0 -> 0`, `0 * x -> 0`, `x * 1 -> x`, `1 * x -> x`, `x * -1 -> -x`, `-1 * x -> -x`
   - `expr_to_poly`: canonical like-term collection via polynomial normalization
5. **Exact modular arithmetic & number theory**:
   - `mod_norm`, overflow-free `mod_mul` (binary doubling for all `1 <= m <= i32::MAX`), `mod_pow`
   - `is_prime` (`6k +/- 1` trial division using `i <= n / i`)
   - `extended_gcd` (`ExtGcd { status, g, x, y }` satisfying `a*x + b*y == g`)
   - `mod_inv` (verified with `mod_mul(a, inv, m) == 1`)

Status codes: `0` ok, `-1` overflow/invalid range, `-2` div-by-zero/non-invertible, `-3` capacity/`Buf` error, `-4` structural mismatch.

## `sting_prover.sting`

Parses `sting-proof/1` certificates (`proposition:`, `types:`, `assumption`,
`certificate:`, `steps:`) and replays **all 12 ordered-ring rules**:
`given`, `refl`, `eval`, `normalize`, `sym`, `add_mono`, `sub_mono`, `neg_mono`,
`mul_mono`, `trans`, `weaken`, `ne_of_lt`.

Multivariate polynomials store each term as 24 bytes (`coeff: i64` LE + 16 unsigned
exponent bytes), supporting up to **16 variables**, **degree 255**, **128 terms**,
and **256 steps**. AST nodes are 20 bytes (`tag: i32`, `a: i32`, `b: i32`,
`val: i64`), allocated for up to 6,553 nodes (128 KiB buffer). Checked `i64`
arithmetic (`ck64_neg`, `ck64_add`, `ck64_sub`, `ck64_mul`) guards every
polynomial coefficient operation, ground `eval`, and counterexample evaluation,
using native Sting `i64`, `as` casts, and `0x` hex literals.

### Bounded counterexample search (`disproved`, exit `3`)

When the SHA-256 binding is verified and every step replays cleanly, yet the
final step does not state the proposition, `sting_prover.sting` runs a bounded
deterministic counterexample search matching Rust `sting proof`:

- Active variables appearing in the proposition or any assumption are collected
  and sorted lexicographically (unused declared variables are skipped).
- If the proposition or any assumption contains a literal outside `i64`
  (`node_big`), search returns `unknown` (exit `4`) rather than guessing.
- Widening integer stages are searched odometer-style (last sorted variable
  varies fastest, max `4096` trials):
  - Stage 0: `0, 1, -1, 2, -2, 3`
  - Stage 1: adds `-3, 4, -4, 5, -5`
  - Stage 2: adds `8, -8, 10, -10, 16, -16, 100, -100`
- A `disproved` verdict (exit `3`) is emitted **only** when every assumption
  evaluates cleanly (zero `i64` overflow) to `true` and the proposition
  evaluates cleanly to `false`. Overflowing trials are skipped and never
  reported as counterexamples.
- The witness is printed as `counterexample: <name> = <val>, ...` (or
  `counterexample: (no variables)` for ground false propositions).

### SHA-256 `certificate:` binding (verified in pure Sting)

`sting_prover.sting` now computes the SHA-256 tamper binding itself in pure Sting
and matches Rust `sting proof` byte-for-byte:

- **Canonical binding text** is rendered from the parsed AST exactly like
  `canonical_binding` / `canon_fact` / `canon_expr` in `compiler/src/proof.rs`:
  `sting-proof/1`, `proposition <fact>`, every `types:` declaration in file order
  (name and declared type text, e.g. `int`), every assumption in file order, and
  every step (`step <id> <fact> by <rule> [premises...]`), each line terminated by
  `\n`. Facts use the normalized relation (`>=`/`>` swap sides to `<=`/`<`),
  unary negation, parenthesized AST structure, and decimal literal formatting
  including `(int ...)` vs `(big ...)` classification matching Rust (leading zeros
  trimmed; comparison against `i128::MAX` by digit text).
- **SHA-256 (FIPS 180-4)** is implemented over `Buf` using i32 bit patterns and
  M49 bitwise/shift operators: 32-bit modular addition is performed as 16-bit
  halves (`(hi << 16) | lo`) so checked i32 `+` never overflows, and logical right
  shifts mask the sign bits propagated by arithmetic `>>`.
- **Comparison** is case-insensitive on the 64-hex-digit `certificate:` field
  (uppercase hex accepted, lowercased before compare), matching Rust.
- **Ordering** matches Rust: parse syntax → compute/compare SHA-256 → validate
  types/ids/rules and replay steps. A tampered proposition, type text, assumption,
  step fact/rule/id, or certificate byte is rejected before replay with
  `invalid-certificate` (exit `2`), a reason beginning `certificate mismatch: ...`,
  and `certificate-sha256: mismatch (computed <lowercase-hex>)`.
- **Output**: on success every report prints
  `certificate-sha256: verified <lowercase-hex>` (including `unknown` outcomes whose
  certificate binding is valid). Reports for files rejected during syntax parsing
  before hashing print `certificate-sha256: not-checked`.

### Exit codes

- `0` — `proved`: certificate SHA-256 binding verified, every step checks, and the final step equals the proposition
- `1` — usage / I/O error
- `2` — `invalid-certificate`: malformed syntax/step, bad `certificate:` format (must be 64 hex chars), certificate mismatch, non-`int` type, undeclared variable/assumption/premise, unknown rule, bad arity, or invalid rule application
- `3` — `disproved`: certificate SHA-256 binding verified and every step checks, final step does not state the proposition, and a concrete checked-`i64` counterexample satisfies every assumption and falsifies the proposition
- `4` — `unknown`: valid certificate binding whose valid steps do not derive the proposition and bounded counterexample search finds no witness, or `i64`/degree/term/variable/step/buffer limit exceeded

### Remaining limitations of `sting_prover.sting`

1. **Exact integer range is checked `i64`** (not Rust's `i128`). Literals or
   intermediates outside `i64` (`-2^63..=2^63 - 1`) produce `unknown` (exit `4`)
   and never wrap. Canonical SHA-256 binding still classifies literals against
   `i128::MAX` so certificate hashes remain byte-for-byte identical to Rust.
2. **Bounded counterexample search** covers small integers (up to `+/-100`,
   `4096` trials max); false propositions whose smallest witness exceeds those
   bounds report `unknown` (exit `4`).
3. **Resource caps**: input proof files are capped at 65,536 bytes, the canonical
   binding buffer at 1 MiB, and internal proof tables are bounded; exceeding a
   bound reports `unknown` (exit `4`), never `proved`. Syntax/type errors detected
   while parsing (e.g. a missing ` by <rule>` or an unsupported type identifier)
   are rejected before hashing, so those reports show `certificate-sha256: not-checked`.

## Build & Test Commands (`trace-node`)

```sh
STING=/home/trace/sting/compiler/target/release/sting

$STING check tools/math_proof/exact_math.sting
$STING check tools/math_proof/sting_prover.sting
$STING tools/math_proof/exact_math.sting -o /tmp/sting-s4/exact_math
$STING tools/math_proof/sting_prover.sting -o /tmp/sting-s4/sting_prover

/tmp/sting-s4/exact_math
/tmp/sting-s4/sting_prover examples/proofs/bmp_pad_r1.proof
```

## Verification Matrix (`trace-node`, 2026-12-22)

`exact_math`:

```text
exact_math: PASS (checked_i32, rationals, polynomials, simplifier, number_theory)  (exit 0)
```

`sting_prover` vs Rust `sting proof` across all 17 fixtures in `examples/proofs/`
(`sting-node`, 2026-12-22 — **17/17 exact status, exit code, and witness match**):

| Fixture | `sting_prover` | Exit | Rust `sting proof` | Exit | Counterexample |
|---|---|---:|---|---:|---|
| `bmp_pad_r0.proof` | `proved` | 0 | `proved` | 0 | — |
| `bmp_pad_r1.proof` | `proved` | 0 | `proved` | 0 | — |
| `bmp_pad_r2.proof` | `proved` | 0 | `proved` | 0 | — |
| `bmp_pad_r3.proof` | `proved` | 0 | `proved` | 0 | — |
| `identity_add_zero.proof` | `proved` | 0 | `proved` | 0 | — |
| `identity_sub_cancel.proof` | `proved` | 0 | `proved` | 0 | — |
| `inequality_mono.proof` | `proved` | 0 | `proved` | 0 | — |
| `false_add_one.proof` | `disproved` | 3 | `disproved` | 3 | `x = 0` |
| `invalid_malformed_step.proof` | `invalid-certificate` | 2 | `invalid-certificate` | 2 | — |
| `invalid_unknown_rule.proof` | `invalid-certificate` | 2 | `invalid-certificate` | 2 | — |
| `invalid_undeclared_assumption.proof` | `invalid-certificate` | 2 | `invalid-certificate` | 2 | — |
| `wrong_assumption.proof` | `disproved` | 3 | `disproved` | 3 | `x = 0, y = -1` |
| `bmp_pad_r1_bad_padding.proof` | `disproved` | 3 | `disproved` | 3 | `n = 1, pad = 1, q = 0, r = 1` |
| `invalid_type.proof` | `invalid-certificate` | 2 | `invalid-certificate` | 2 | — |
| `tampered_identity.proof` | `invalid-certificate` | 2 | `invalid-certificate` | 2 | — |
| `unknown_huge_literal.proof` | `unknown` | 4 | `unknown` | 4 | — |
| `unknown_poly_blowup.proof` | `unknown` | 4 | `unknown` | 4 | — |

Note on `tampered_identity.proof`: `sting_prover` rejects it via **SHA-256
certificate mismatch** (exit `2`, `certificate-sha256: mismatch (computed
f9759fa96ebf2f2d8325767544b766d3872d2cb53b00a99251e01ec624d9ac9a)`) before rule
replay, matching Rust `sting proof`.

Certificate SHA-256 binding results across the 17 fixtures: **15 verified**
(every fixture with a matching 64-hex certificate, including `unknown` and
`invalid_type`/`invalid_undeclared_assumption`/`invalid_unknown_rule` outcomes),
**1 mismatch** (`tampered_identity.proof`), **1 not-checked** (parse-time
malformed step `invalid_malformed_step.proof`). All 15 verified hashes equal the
`certificate:` field (case-insensitively) and Rust `sting proof --certify` values.

Rust integration coverage note: `compiler/tests/m52_prover_sha256.rs` was written
before counterexample search was added and currently maps `Outcome::Disproved`
to expected exit `4` / `status: unknown` (lines 101 and 131-136); it should be
updated separately to expect exit `3` / `status: disproved`.

Additional v2 `i64` + counterexample + SHA-256 verification on `sting-node`
(`/tmp/sting-prover-v2/`, **35/35 passing**, 61,112 B binary):

| Test | Result |
|---|---|
| `i64` arithmetic: `i32::MAX + 1`, `i64::MAX`, `i64::MIN`, `(1000000*x)^2 = 10^12*x^2`, `10^12 + x != x`, `mul_mono` with `10^12`, leading-zero `node_big` `refl` | All certified by Rust, SHA-256 verified and `proved` (exit 0) |
| `i64` overflow & range safety: `i64::MAX + 1` (`eval`), `i64::MAX * 2 * x` (`normalize`), `i64::MIN * -1` (`eval`), `i64::MAX + 1` literal (`9223372036854775808`, fits `i128`) | All SHA-256 verified and `unknown` (exit 4), never wrap |
| Counterexample edge cases: ground false (`(no variables)`), stage-2 witness (`x = 100`), unused declared variables (`a = 0`), `> i32::MAX` literals (`x = 0`), `i64::MAX` boundary witness (`x = 0`), unsatisfiable assumptions (`unknown` 4), always-overflowing proposition/assumption (`unknown` 4), `node_big` in proposition/assumption (`unknown` 4) | All verified with exact witness and exit code |
| SHA-256 tamper & format suite: uppercase hex + comments + whitespace, 6 semantic tamper edits, 5 malformed/missing `certificate:` cases, variable-name padding sweep `1..120` | All passing (120/120 sweep verified exit 0) |

Additional SHA-256 binding tests on `trace-node` (Rust-certified fixtures):

| Test | Result |
|---|---|
| Canonicalization edge cases: leading zeros (`0007`), i32-overflow literal (`2147483648` → `(int ...)`), i128-overflow literal (2^127 → `(big ...)`), `>=` relation swap, unary negation/multiplication, type declaration order/spacing, assumption/step order and multi-premise `trans` | All 7 certified by Rust `sting proof --certify`, hash verified and `proved` (exit 0) by `sting_prover` |
| SHA-256 padding/length sweep: variable-name lengths `1..120` (covers all 64-byte block boundaries and multi-block messages) | All 120 Rust-certified hashes verified and `proved` (exit 0) by `sting_prover` |
| Tamper without recomputing certificate: proposition byte, step fact, step rule, assumption, declared type text, step id, one certificate hex digit | All 7: `sting_prover` exit 2 `invalid-certificate`, reason begins `certificate mismatch`, hash line `mismatch (computed ...)`; Rust `sting proof` also exit 2 |
| Whitespace-only edits + uppercase hex certificate | Both `proved` (exit 0) |
| Malformed certificates: 63 hex chars, 65 hex chars, non-hex char, empty value, missing `certificate:` line | All 5 rejected exit 2 by both tools |

## Track M Libraries (`bigint.sting`, `linalg.sting`, `autodiff.sting`)

All three libraries are standalone pure-Sting files with **zero external
dependencies**, **zero floating point**, and bounded `Buf` handles verified
against `STING_BUF_MAX = 64` via 100-cycle leak checks.

### `bigint.sting` (1,090 lines, 34,616 B binary)

Signed arbitrary-precision integer stored as base-`10000` limbs (2 LE bytes per
limb inside `Buf`, with `sign: i32` in `{-1, 0, 1}` and logical `len: i32`).
Every intermediate fits in `i32` (`9999*9999 + 9999 + 9999 = 99,999,999`).
Read-only operations borrow `&BigInt`; callers free owned values with `bi_free`
(inside loops, Sting's move checker requires `buf_free(x.limbs)`).

- **Verified API**: `bi_zero`, `bi_free`, `bi_is_zero`, `bi_is_neg`, `bi_clone`,
  `bi_from_i32`, `bi_from_i64`, `bi_from_str`, `bi_to_str` (appends decimal ASCII
  into caller `Buf`), `bi_eq_str`, `bi_neg`, `bi_abs`, `bi_abs_cmp`, `bi_cmp`,
  `bi_eq`, `bi_add`, `bi_sub`, `bi_mul`, `bi_divmod` (truncated toward zero:
  `a == b*q + r`, `|r| < |b|`), `bi_mod_pos`, `bi_gcd`, `bi_pow_u32`,
  `bi_mod_pow`.
- **Self-test (`sting-node`, exit `0`)**:
  `bigint: PASS (constructors, str_roundtrip, 100!, M127, u128_max, divmod, gcd, mod_pow, leak_100)`
  — cross-checked against Python 3.12 `int`/`math` for `100!` (158 digits),
  `2^128 - 1`, `M61`/`M89`/`M127`, `i128::MAX * i128::MAX` (77 digits),
  `gcd(F_200, F_199) == 1` & `gcd(a*k, b*k) == k`,
  `123456789012345678901234567890^98765432109876543210 mod M127`,
  Fermat's Little Theorem `3^(M127 - 1) mod M127 == 1`, all 4 sign combinations
  of `divmod`, `i32::MIN/MAX` & `i64::MIN/MAX`, invalid string rejection,
  `mod <= 0` / `exp < 0` / `div-by-0` errors, and 100-cycle `Buf` leak check.
- **Limitations**: `bi_to_str` writes into a caller-supplied `Buf` (no heap
  `String` type in Sting). Schoolbook multiplication and binary-search base-10000
  long division target cryptographic/exact-math sizes (hundreds of digits), not
  FFT-scale operands.

### `linalg.sting` (1,276 lines, 38,760 B binary)

Exact rational matrix library over checked `i64` rationals
(`Rat { num: i64, den: i64 }`, positive `den`, GCD-reduced, cross-reduced before
multiply, continued-fraction overflow-free `rat_cmp`). Matrices store entries in
row-major order, 16 bytes per `Rat` (lossless 8-byte LE sign-magnitude codec
covering `i64::MIN` through `i64::MAX`). Elimination routines allocate at most
one scratch augmented matrix and free it before returning.

- **Verified API**: `i64_min`, `i64_max`, `i32_to_i64`, `ck64_neg`, `ck64_abs`,
  `ck64_add`, `ck64_sub`, `ck64_mul`, `ck64_div`, `ck64_gcd`, `rat_new`,
  `rat_from_i64`, `rat_from_i32`, `rat_is_zero`, `rat_eq`, `rat_neg`, `rat_abs`,
  `rat_add`, `rat_sub`, `rat_mul`, `rat_div`, `rat_cmp`, `mat_new`,
  `mat_identity`, `mat_clone`, `mat_get`, `mat_set`, `mat_eq`, `mat_add`,
  `mat_sub`, `mat_mul`, `mat_transpose`, `mat_det` (Gaussian elimination with
  partial pivoting), `mat_inv` (Gauss-Jordan), `mat_solve` (`A*X = B`,
  single or multi-RHS), `mat_rank`, `mat_free`.
- **Self-test (`sting-node`, exit `0`)**:
  `linalg: PASS (rat64_codec, hilbert_1_to_6, singular, nonsquare, algebra, solve, leak_100)`
  — exact `H_n * H_n^-1 == I` and `H_n^-1 * H_n == I` for Hilbert matrices
  `n = 1..6`, determinants verified against Python `fractions.Fraction`
  (`det(H_6) = 1/186313420339200000`), `H_4^-1` and `H_5^-1` entries verified
  against Python, singular (`det == 0`, `inv`/`solve` status `-2`, `rank == 2`),
  non-square / shape mismatch (status `-4`), associativity, distributivity,
  `(A*B)^T == B^T * A^T`, exact `Ax = b`, checked `i64` codec & overflow guards,
  and 100-cycle `Buf` leak check.
- **Limitations**: Matrix dimensions are capped at `64 x 64`. Rationals use
  checked `i64` (not `BigInt`); matrices whose elimination intermediates exceed
  `i64` return status `-1` rather than wrapping.

### `autodiff.sting` (1,201 lines, 43,920 B binary)

Exact automatic differentiation over checked `i64` rationals with three engines:

1. **Forward-mode 1st-order Dual numbers** (`Dual { val: Rat, deriv: Rat }`):
   `dual_const`, `dual_var`, `dual_var_seed`, `dual_neg`, `dual_add`,
   `dual_sub`, `dual_mul`, `dual_div`, `dual_pow_int`.
2. **Forward-mode 2nd-order Jets** (`Jet2 { val: Rat, d1: Rat, d2: Rat }`):
   `jet2_const`, `jet2_var`, `jet2_add`, `jet2_sub`, `jet2_mul`, `jet2_div`,
   `jet2_pow_int` — exact `f`, `f'`, `f''`, and off-diagonal Hessians via
   directional polarization `(D_{e_i+e_j}^2 f - D_{e_i}^2 f - D_{e_j}^2 f) / 2`.
3. **Reverse-mode computational-graph tape** (`AdTape`, 48 bytes/node in `Buf`):
   `ad_tape_new`, `ad_tape_free`, `ad_const`, `ad_var`, `ad_neg`, `ad_add`,
   `ad_sub`, `ad_mul`, `ad_div`, `ad_pow_int`, `ad_val`, `ad_grad`,
   `ad_backward`.

- **Self-test (`sting-node`, exit `0`)**:
  `autodiff: PASS (dual, jet2, tape_reverse, poly, quot, chain, multi_grad, hessian_3x3, errors, leak_100)`
  — cross-checked against Python `fractions.Fraction` for a degree-4 polynomial
  (`f`, `f'`, `f''`), quotient rule, chain rule with negative integer exponent
  (forward `Dual` == `Jet2` == reverse `AdTape` == exact symbolic), 3-variable
  rational gradient (`h`, `hx`, `hy`, `hz` identical across forward, reverse,
  and symbolic), exact 3x3 Hessian `[[-6, 9, 7], [9, 10, -4], [7, -4, 4]]`,
  division-by-zero / `0^neg` (status `-2`), tape capacity exhaustion (`-3`),
  invalid node index (`-1`), `i64` overflow (`-1`), and 100-cycle `Buf` leak
  check.
- **Limitations**: Tape capacity is capped at `4,096` nodes per `AdTape`;
  rationals use checked `i64` (returns `-1` on overflow). Transcendental
  functions (`sin`, `exp`, `log`) are intentionally omitted to keep all outputs
  strictly exact over `Q`.

### Build & Test Commands (`sting-node`)

```sh
STING=/home/trace/sting/compiler/target/release/sting

$STING /tmp/sting-math/bigint.sting -o /tmp/sting-math/bigint && /tmp/sting-math/bigint
$STING /tmp/sting-math/linalg.sting -o /tmp/sting-math/linalg && /tmp/sting-math/linalg
$STING /tmp/sting-math/autodiff.sting -o /tmp/sting-math/autodiff && /tmp/sting-math/autodiff
```
