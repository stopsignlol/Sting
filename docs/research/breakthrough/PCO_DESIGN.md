# PCO Design: Smallest Viable Proof-Carrying Check Elimination

- **Status:** Experimental design (Track 1 of [`RESEARCH_CHARTER.md`](RESEARCH_CHARTER.md))
- **Date:** 2026-12-22
- **Target Flag:** `--experimental-pco` (default off; zero impact on production codegen)
- **Trusted Kernel:** [`compiler/src/proof.rs`](../../../compiler/src/proof.rs) (`2,385` lines, `sting-proof/1`, zero SMT)

## 1. Soundness Rule (Invariant)

> **Never erase a runtime trap unless a replayable `sting-proof/1` certificate proving the trap condition is unreachable has been emitted, hash-bound, and returned `Outcome::Proved` by `compiler/src/proof.rs`.**

Any other outcome — `InvalidCertificate`, `Disproved`, `Unknown`, `i128` range limit, step/node budget exhaustion, or unsupported construct — **leaves the original checked helper (`sting_rt_*` or `sting_check_index`) completely untouched**.

This replaces ad-hoc syntactic peepholes (such as `codegen.rs:5936–5961`'s `a - (a / b) * b -> a % b`) with a single auditable verification boundary.

## 2. Exact Baseline & Where Traps Live

From [`bench/suite/raw-2026-12-22.json`](../../../bench/suite/raw-2026-12-22.json) (`compute_n25000`, `n=21`, exit `194`):

- `sting_o3` (checked): **`29.45 ms`** (IQR `0.11 ms`)
- `rs_chk_o3` (checked): `35.10 ms`
- `c_chk_o3` (checked): `36.64 ms`
- `rs_rel_o3` (unchecked): `28.86 ms`
- `c_unchk_o3` (unchecked): **`27.65 ms`** (**gap: `1.80 ms` / `+6.5%`**)

Inspecting [`bench/suite/workloads/compute/compute.sting`](../../../bench/suite/workloads/compute/compute.sting) against [`compiler/src/codegen.rs`](../../../compiler/src/codegen.rs):

| Site in `compute.sting` | Emitted C Trap (`codegen.rs`) | Erasable? | Proof Obligation (Exact Mathematical `int`) |
|---|---|---|---|
| `is_prime` L11: `d * d <= x` | `sting_rt_mul(d, d)` | **No** (unless `d <= 46340` known from `x <= n`) | Requires caller upper bound `x <= 2147395600` (`46340 * 46340`) |
| `is_prime` L12: `rem(x, d)` | `sting_rt_rem(x, d)` (checks `d == 0` and `x == INT32_MIN && d == -1`) | **Yes** | `h_d: 2 <= d` ⇒ `0 < d` (`d != 0`) and `-1 < d` (`d != -1`) via `ne_of_lt` |
| `is_prime` L16: `d = d + 1` | `sting_rt_add(d, 1)` | **Yes** | `2 <= d` and `d * d <= x` and `x <= 2147483647` ⇒ `d + 1 <= 2147483647` (even simpler when `x <= n <= 65535` from `b0 + b1*256`) |
| `count_primes` L27: `count = count + 1` | `sting_rt_add(count, 1)` | **Yes** | Invariant `0 <= count <= x - 2`, guard `x <= n <= 2147483647` ⇒ `count + 1 <= 2147483646` |
| `count_primes` L29: `x = x + 1` | `sting_rt_add(x, 1)` | **Yes** (with `n < INT32_MAX`) | Guard `x <= n`, `n <= 2147483646` ⇒ `-2147483648 <= x + 1 <= 2147483647` |
| `collatz_steps` L38–39: `rem(v, 2)`, `v / 2` | `sting_rt_rem(v, 2)`, `sting_rt_div(v, 2)` | **Yes** | Constant divisor `2 != 0` and `2 != -1` via `eval` |
| `collatz_steps` L41: `3 * v + 1` | `sting_rt_mul(3, v)`, `sting_rt_add(..., 1)` | **No** (Collatz peak unbounded statically) | **Must stay checked** (soundness test!) |
| `gcd` L62: `rem(a, b)` | `sting_rt_rem(a, b)` | **Partial** (`b != 0` proved; `INT32_MIN/-1` stays unless `b >= 0` or `a > INT32_MIN`) | Loop guard `b != 0` proves div-zero unreachable; `0 <= b` (when callers pass non-neg) proves `b != -1` |
| `gcd_sum` L75–78: `i+1`, `j+1`, `rem(..., 1000000007)` | `sting_rt_add`, `sting_rt_rem` | **Yes** | `mod = 1000000007` constant (`eval`); `0 <= total < 1000000007`, `gcd <= g <= 65535/30` ⇒ `total + gcd < INT32_MAX` |
| `for i in 0..len { a[i] }` | `sting_check_index(i, len)` (`codegen.rs:6074–6117`) | **Yes** | `0 <= i` and `i < len` directly from loop header + no mutation of `i`/`len` |

Notice how cleanly **`collatz_steps` L41 (`3 * v + 1`)** serves as an automatic soundness sentinel: a naive optimizer would drop overflow checks, whereas PCO **must keep** `sting_rt_mul`/`sting_rt_add` on `3 * v + 1` unless a proof certificate justifies it.

## 3. Keeping `proof.rs` Tiny (Zero New Dependencies, Zero SMT)

Today `compiler/src/proof.rs` supports **12 ordered-ring rules**:
`given`, `refl`, `eval`, `normalize`, `sym`, `add_mono`, `sub_mono`, `neg_mono`, `mul_mono`, `trans`, `weaken`, `ne_of_lt`.

### Key Insight: Almost Everything Fits `sting-proof/1` *As-Is*

- **Add/Sub overflow check (`INT32_MIN <= a + b <= INT32_MAX`):** Two pure ordered-ring inequalities using `add_mono`/`sub_mono` + `trans` + `eval`! Zero changes to `proof.rs`.
- **Shift-range check (`0 <= b` and `b < 32`):** Two pure ordered-ring inequalities! Zero changes to `proof.rs`.
- **Bounds check (`0 <= i` and `i < len`):** Two pure ordered-ring inequalities! Zero changes to `proof.rs`.
- **Div/Rem safety (`b != 0` and `b != -1`):**
  - If `0 < b`: `ne_of_lt` derives `0 != b` (and `trans` with `eval: -1 < 0` derives `-1 < b`, then `ne_of_lt` derives `-1 != b`). **Zero changes to `proof.rs`!**
  - If `b < 0` and `b != -1`: `eval` / `given` directly supplies `b != 0` and `b != -1`.
- **Single small kernel gap (non-linear / `rem`):** `sting-proof/1` has no division or `%` operator. Rather than adding division to `proof.rs`, the producer tracks a *range assumption* at `let x = rem(a, b)` when `b > 0`:
  - `b > 0` and `a >= 0` ⇒ runtime contract of `%` guarantees `0 <= x` and `x < b`.
  - That requires **zero** edits to `proof.rs`'s rule checker itself — only documenting the C/Sting operator transfer axiom (`ax_rem_bounds`) explicitly in the trusted component list. If later needed, one small `div_bound` / `rem_bound` rule can be added (`< 25` lines) so even that is checked syntactically inside `proof.rs`.

## 4. Minimal Architecture

```mermaid
flowchart LR
    AST["Checked AST / HIR<br/>(check.rs)"] --> PROD["Untrusted PCO Producer<br/>(src/pco.rs, opt-in)"]
    PROD -->|"Per-site facts +<br/>loop-invariant ranges"| CERT["In-memory sting-proof/1<br/>certificate (SHA-256 bound)"]
    CERT --> KERN["Trusted Proof Kernel<br/>(proof.rs, unchanged 12 rules)"]
    KERN -->|"Outcome::Proved ONLY"| MAP["Verified Site Set<br/>(Span/NodeId -> UncheckedOp)"]
    KERN -->|"Invalid / Disproved / Unknown"| KEEP["Keep sting_rt_* /<br/>sting_check_index"]
    MAP --> CG["C11 Codegen<br/>(codegen.rs)"]
    KEEP --> CG
```

### Producer Scope (Smallest Viable V1 — ~250–350 lines in a new module)

1. **Fact Environment (`Env`):** Maps local scalar `i32` variables to proven affine/constant bounds `(lo: Option<i128>, hi: Option<i128>, ne: Vec<i128>)` plus provenance (`FactId`) referencing the exact `assumption` in the certificate.
2. **Fact Sources (sound, intra-procedural first):**
   - Integer literals (`k` ⇒ `lo = k, hi = k`).
   - Dominating `if` / `while` guards (`x < y`, `x <= y`, `x >= c`, `x != c`).
   - `for i in start..end` loop header (where `start`, `end` are not mutated in body): `start <= i < end`.
   - Simple monotonic loop induction variables: `let mut i = c0; while i < lim { ... i = i + k; }` where `i` is assigned only once by `+ k` (`k > 0`) and not aliased (`&mut i` never taken).
   - `file_byte` return contract: `file_byte` (`codegen.rs:2337–2362`) exits `1` on open/seek/`EOF` error, so any normal return lies strictly in `0..=255` (giving `b0 + b1 * 256` ∈ `[0, 65535]` directly in `compute.sting`).
   - `requires` contract clauses on the current function (`f.requires`), since `emit_fn_body` (`codegen.rs:4700–4702`) already enforces them at entry.
3. **Inter-procedural V2 (only if V1 passes gate):** Propagate call-site proven intervals into single-module leaf callees (`is_prime`, `gcd`) without changing ABI — emitting a specialized checked wrapper only when the kernel accepts the call-site + callee certificate.
4. **Codegen Lowering (when site is in `Verified Site Set`):**
   - `sting_rt_add(a, b)` → `(a) + (b)` only when the certificate proves `INT32_MIN <= a + b <= INT32_MAX` (note: wrapping `(int32_t)((uint32_t)(a) + (uint32_t)(b))` provides defense-in-depth against C signed-overflow UB if desired; benchmark both under `-O3` since plain signed `+` sometimes helps GCC induction-variable optimization).
   - `sting_rt_sub(a, b)` / `sting_rt_mul(a, b)` → plain `(a) - (b)` / `(a) * (b)` (justified by `Proved` certificate).
   - `sting_rt_div(a, b)` / `sting_rt_rem(a, b)` → plain `(a) / (b)` / `(a) % (b)`.
   - `sting_check_index(i, len)` → plain `(i)` (unlocking GCC auto-vectorization on `[i32; N]`, `&[i32]`, and `Vec<i32>` loops!).
   - `sting_rt_shl` / `sting_rt_shr` → direct shift when `0 <= b < 32` proved.

## 5. Example Generated Certificate (Concrete)

For `is_prime` line `12` (`rem(x, d)`), given `h_d_lo: 2 <= d`:

```text
proposition: 0 != d
types: d: int
assumption h_d_lo: 2 <= d
certificate: <sha256>
steps:
  s1: 0 < 2 by eval
  s2: 2 <= d by given h_d_lo
  s3: 0 < d by trans s1 s2
  s4: 0 != d by ne_of_lt s3
```

And second obligation `-1 != d`:

```text
proposition: -1 != d
types: d: int
assumption h_d_lo: 2 <= d
certificate: <sha256>
steps:
  s1: -1 < 2 by eval
  s2: 2 <= d by given h_d_lo
  s3: -1 < d by trans s1 s2
  s4: -1 != d by ne_of_lt s3
```

Both are **4 lines**, replay in microseconds in `compiler/src/proof.rs` with **zero modifications to the rule checker**, and can be serialized verbatim under `--emit-proof-bundle` and cross-checked with the self-hosted `tools/math_proof/sting_prover.sting`!

## 6. Verification & Benchmark Plan

### Correctness & Soundness Tests (Must All Pass)
1. **Tamper test:** Corrupt 1 byte of an emitted certificate inside a unit test → verify `proof.rs` returns `InvalidCertificate` and codegen **keeps** the runtime trap.
2. **Budget test:** Set `Limits::max_steps = 1` → verify `proof.rs` returns `Unknown` and codegen **keeps** the runtime trap.
3. **Adversarial trap tests:** Programs with `INT32_MAX + 1`, `INT32_MIN / -1`, `x % 0`, `arr[-1]`, `arr[len]`, and Collatz overflow inputs must **all still trap with identical exit code `1` and stderr message**.
4. **Self-hosted cross-check:** Run `tools/math_proof/sting_prover` on the emitted `--emit-proof-bundle` certificates for `compute.sting` — require `100%` `proved` (exit `0`) parity with Rust `proof.rs`.
5. **Diff audit:** Inspect generated C diff for `compute.sting` to confirm `collatz_steps`'s `3 * v + 1` retains `sting_rt_mul` / `sting_rt_add`.

### Performance Gate (`n=21` interleaved, matching `bench/suite/run_benchmarks.py`)
1. `compute_n25000`: **`<= 28.0 ms`** (baseline `29.45 ms`, unchecked C `27.65 ms`).
2. `compute_n3000`: **`<= 0.98 ms`** (baseline `1.04 ms`, unchecked C `0.95 ms`).
3. New `vec_dot` / `array_stencil` loop microbenchmark (`N = 10,000,000`): **`<= 1.03×`** of unchecked C (checking whether erasing `sting_check_index` unlocks GCC `-O3` auto-vectorization).
4. Certificate generation + `proof.rs` replay time on `compute.sting`: **`< 2.0 ms`** total.

### Explicit Rejection Criteria
- If `compute_n25000` stays `> 28.65 ms` (`< 0.8 ms` gain over `29.45 ms`), pause arithmetic PCO and inspect assembly to identify whether the remaining `1.80 ms` gap is `sting_rt_rem` / `collatz_steps` `3*v+1` / function inlining rather than provable traps.
- Never bypass `proof.rs` to chase benchmark numbers.
