# Sting Breakthrough Engineering Research Charter

- **Status:** Experimental research track (isolated from production compiler milestones)
- **Date:** 2026-12-22
- **Snapshot Baseline:** M67 (`sting 0.1.0`, compiler binary `8,810,496` B / `8.40 MiB`, SHA-256 `3983c919a89c6af21dc735a8ca13a1f21d81c8f0d05a898f3799a41dcaa72c3a`)
- **Primary Evidence:** [`bench/suite/raw-2026-12-22.json`](../../../bench/suite/raw-2026-12-22.json), [`bench/suite/RESULTS_2026-12-22.md`](../../../bench/suite/RESULTS_2026-12-22.md), [`bench/suite/tokens-2026-12-22.json`](../../../bench/suite/tokens-2026-12-22.json), and live `compiler/src/`

## 1. Charter & Isolation Policy

This charter establishes an independent experimental research track alongside Sting's production compiler roadmap. Its purpose is to test **original, falsifiable engineering hypotheses** that turn Sting's existing structural advantages (1.56 ms frontend checking, 14 KiB binaries, replayable zero-SMT proof kernel, bounded `Buf` memory model, LLVM-free toolchain) into breakthroughs that mainstream languages cannot easily retrofit.

### Non-Negotiable Ground Rules

1. **Zero impact on production stability:** Every experiment begins in an isolated branch, feature flag (default off), or standalone prototype outside the default `sting` compile path. No production semantic change, ABI change, or regression in `bench/suite/` is permitted without passing the experiment's falsifiable gate.
2. **Soundness over speed:** Safety checks may never be disabled heuristically or via "trust me" flags. For Track 1 (PCO) specifically: **never erase a runtime check without a replayable proof certificate accepted by the trusted proof kernel (`compiler/src/proof.rs`).**
3. **Kill criteria are real:** Each track defines an explicit rejection criterion. Ideas that fail their smallest falsifiable prototype are documented and dropped rather than kept alive with complexity or marketing claims.
4. **Honest baselines:** Every comparison cites exact repo paths, line numbers, and measured numbers from `raw-2026-12-22.json` and `tokens-2026-12-22.json` — never proxy estimates.
5. **Toolchain discipline:** Experiments respect `AGENTS.md` (no LLVM downloads, no `cranelift-*` expansion inside default builds without explicit measurement, no fuzzers/scanners/stealth tooling).

---

## 2. Portfolio Summary

| Track | Hypothesis (One-Line) | Primary Baseline | Falsifiable Target | Kill Trigger |
|---|---|---|---|---|
| **1. PCO** | Replayable `sting-proof/1` certificates erase arithmetic/div/bounds traps cleanly | `compute_n25000`: `29.45 ms` vs `27.65 ms` unchecked C (`+6.5%`) | `<= 28.0 ms` on `compute_n25000`; `>= 8%` faster on checked `Vec`/slice loops | Proof checking exceeds `2 ms` or residual gap `> 1.0 ms` |
| **2. Capabilities & Info-Flow** | Zero-cost phantom capabilities turn SSRF, CRLF injection, and secret leaks into compile errors | `http_rt.c`: runtime CRLF checks + ambient `sting_tcp_connect(host, port)` | Compile-time reject 5/5 defect classes with `0 B` / `0 ns` runtime overhead | Ergonomic annotations exceed `15%` token bloat on HTTP client/server tasks |
| **3. Verified Wire Synthesis** | Single declarative wire spec generates parser, serializer, and proof obligations | `bmp_m66.sting`: `125` lines / `1,587` `o200k` tok (`+8.3%` vs Rust) | `<= 450` `o200k` tok (`>= 3.5×` cut) + 100% auto-discharged bounds proofs | Generated code fails parity or exceeds `1.1×` hand-written latency |
| **4. Data-Oriented Layout** | Escape analysis + arena/stack promotion + SoA eliminates `STING_BUF_MAX` manual packing | `browser/*.sting`, `linalg.sting`, `autodiff.sting` hand-pack structs into `Buf` | `>= 1.5×` speedup on `render`/`linalg` kernels & eliminate manual `buf_free` boilerplate | Compile-time slowdown `> 2×` or unsound aliasing across `&mut` |
| **5. LLVM-Free Codegen & Inc** | Decouple codegen strategy using data: `cc` is `92%` of cold compile (`22.03 / 23.97 ms`) | `hello` cold `23.97 ms`, warm `1.01 ms`, compiler `8.40 MiB` | Cold build `< 10 ms` and compiler binary `<= 2.5 MiB` (full feature subset) | Custom backend bug rate or perf `< 0.7×` of `cc -O2` |
| **6. Hardware & Exact Math** | Portable SIMD + compile-time autodiff + interval-backed proof erasure | `autodiff.sting` (`48 B`/node runtime tape), `render.sting` scalar RGB24 loops | `>= 4×` on RGB24 pixel loop; `>= 3×` over tape autodiff with exact equality | Generated SIMD slower than GCC auto-vec or loses exactness |

---

## 3. Research Tracks

### Track 1 — Proof-Carrying Optimization (PCO)

- **Detailed Design:** See [`PCO_DESIGN.md`](PCO_DESIGN.md).

#### Current Measured Baseline
- `bench/suite/raw-2026-12-22.json` (`compute_n25000`, `n=21` interleaved rounds, exit `194`):
  - `sting_o3` (`sting --release`): **`29.45 ms`** (IQR `0.11 ms`)
  - `sting_o2` (`sting` default): **`33.45 ms`** (IQR `0.13 ms`)
  - `rs_chk_o3` (`rustc -C opt-level=3 -C overflow-checks=yes`): `35.10 ms`
  - `c_chk_o3` (`cc -O3 -std=c11` checked): `36.64 ms`
  - `rs_rel_o3` (`rustc -C opt-level=3` unchecked): `28.86 ms`
  - `c_unchk_o3` (`cc -O3 -std=c11` unchecked): **`27.65 ms`** (gap: **`1.80 ms` / `+6.5%`**)
- `bench/suite/raw-2026-12-22.json` (`compute_n3000`, exit `190`): `sting_o3` `1.04 ms` vs `c_unchk_o3` `0.95 ms` (`+9.5%`).
- `compiler/src/codegen.rs`:
  - Every integer binop lowers to checked helpers (`sting_rt_add`, `sub`, `mul`, `div`, `rem`, `shl`, `shr` at lines `5847–5866`; GCC/Clang `__builtin_*_overflow` at lines `1982–2034`).
  - Every array/slice/`Vec` access lowers to `sting_check_index(i, len)` (lines `5070–5087`, `5599–5608`, `6074–6117`).
  - `for` loops (lines `5491–5496`) use an unchecked internal C counter, yet body indexing/arithmetic remains fully trapped.
  - `codegen.rs` lines `5936–5961` currently rely on an ad-hoc syntactic peephole (`a - (a / b) * b -> a % b`, M64) rather than a proof-carrying rule.
- `compiler/src/proof.rs` (`2,385` lines): trusted `sting-proof/1` replay checker over checked `i128` arithmetic with **12 ordered-ring rules** (`given`, `refl`, `eval`, `normalize`, `sym`, `add_mono`, `sub_mono`, `neg_mono`, `mul_mono`, `trans`, `weaken`, `ne_of_lt`), zero SMT solver, zero search inside the rule checker. Also mirrored in pure Sting in `tools/math_proof/sting_prover.sting` (`2,587` lines, `61,112` B binary, 17/17 fixture parity).

#### Fundamental Limitation in Existing Languages
- **Rust:** Disables integer overflow checks silently in `--release` (trading soundness for speed), and relies on opaque LLVM passes for bounds-check elimination (BCE) where minor source edits unpredictably reintroduce panics.
- **C:** Signed overflow and OOB accesses are Undefined Behavior (UB) — the optimizer erases checks *without* proving safety, turning bugs into exploitable miscompilations.
- **Go:** Always keeps bounds checks when escape/range heuristics fail; offers no user-auditable proof certificate or integer overflow safety.
- **Lean / Coq:** Full proof erasure requires dependent types, tactic engineering, and heavy build times unsuitable for systems loops.
- **Python:** No static erasure path.

#### Proposed Original Mechanism in Sting
Split optimization into an **untrusted certificate producer** (simple interval + loop-invariant + branch-condition extractor in the compiler) and the **trusted minimal kernel** (`compiler/src/proof.rs`). For each potentially erasable trap site (`sting_rt_add/sub/mul/div/rem/shl/shr`, `sting_check_index`):
1. The producer emits a tiny `sting-proof/1` obligation whose assumptions are established strictly by dominating control flow (`if`, `while`, `for` guards, `requires` contracts, integer literals) and loop induction invariants.
2. The kernel replays the certificate in deterministic bounded time (no SMT, no heuristics, checked `i128`).
3. **Soundness invariant:** A check is emitted unchecked **if and only if** the kernel returns `Outcome::Proved`. `InvalidCertificate`, `Disproved`, or `Unknown` always preserve the runtime trap verbatim.
4. Optionally emit `--emit-proof-bundle` so third parties can independently re-verify every erased check with `sting_prover.sting`.

#### Smallest Falsifiable Prototype Experiment
- Implement the `PCO_DESIGN.md` prototype behind an opt-in `--experimental-pco` flag on two workloads:
  1. `bench/suite/workloads/compute/compute.sting` (`n = 25,000` and `n = 3,000`), verifying exit codes `194` / `190` and exact proof-replay counts.
  2. A synthetic `Vec<i32>` / `[i32; N]` dot-product / stencil loop benchmark (checked vs PCO-erased vs unchecked C).
- **Pass criterion:** `compute_n25000` drops from `29.45 ms` to **`<= 28.0 ms`** (closing `>= 80%` of the gap to `c_unchk_o3`'s `27.65 ms`), array/slice loop achieves `<= 1.03×` of unchecked C, **zero** unsound erasures on adversarial negative tests (overflowing inputs, `INT32_MIN / -1`, `d = 0`, `i = -1`, `i = len`), and proof replay overhead `< 2 ms` per workload.

#### Risk / Rejection Criterion
- **Kill / pivot if:** (a) erasing provable checks in `compute.sting` yields `< 0.8 ms` improvement (meaning GCC already proves/hoists most of them from `while`/`__builtin_*_overflow`), (b) certificate emission + replay adds `> 5 ms` per typical program, or (c) covering real loops forces `proof.rs` to grow past `~3,000` lines or import an SMT solver.

#### Production Stability Impact
- **Zero.** Gated strictly behind `--experimental-pco`; default codegen emits identical C11 runtime checks.

---

### Track 2 — Information-Flow & Capability-Typed Internet Infrastructure

#### Current Measured Baseline
- `compiler/src/http_rt.c` (`511` lines) & `compiler/src/codegen.rs` HTTP sections (lines `3390–4088`, `5999–6004`):
  - `sting_tcp_connect(char const *host, int32_t port)` (`http_rt.c:31–87`) grants **unrestricted ambient network authority** to any function that calls `http_get`/`http_post`/`http_get_byte`/`http_post_byte`/`http_get_header`/`http_post_header`, accepting arbitrary host strings and ports `1..65535` (including metadata IPs like `169.254.169.254` or internal loopback).
  - Header/path sanitization is strictly **runtime**: `sting_http_reject_crlf` (`http_rt.c:246–254`) and `path[0] != '/' || strchr(path, '\r') || strchr(path, '\n')` (`http_rt.c:285–288`) only trap when executed.
  - Header names/values are plain strings (`char const *`); nothing prevents secret material (API keys, env vars, local files) from flowing into outbound HTTP paths, URLs, logs, or third-party hosts.
  - Existing precedent: `sting_http_buf_get_ctx` (`codegen.rs:5999–6004`) already experiments with caller-supplied request contexts.

#### Fundamental Limitation in Existing Languages
- **C / Go / Rust / Python:** All expose **ambient authority** to stdlib I/O (`std::fs`, `std::net`, `os.environ`, `net/http`, `open`, `requests`). Preventing SSRF, CRLF header injection, secret exfiltration, and confused-deputy bugs relies on runtime middleware, code review, or heavyweight OS sandboxes (seccomp/containers) that cannot express fine-grained dataflow (e.g., "this token may go only to `api.example.com` in the `Authorization` header, never in a URL query or body to another host").

#### Proposed Original Mechanism in Sting
Add **erased compile-time capability tokens and binary taint labels** checked entirely in `check.rs` (zero bytes at runtime, zero C ABI change):
1. **Linear/scoped capability parameters:** `Net<Allowlist>`, `Fs<Root>`, `Env<Key>`, `RawMem` passed explicitly from `main` (which receives root capabilities) — removing ambient I/O from helper functions unless authorized.
2. **Branded validated string types:** `HeaderName`, `HeaderValue`, `HttpPath`, `PublicHost` produced only by `const`/comptime literals (verified at compile time for no `\r`/`\n`/`\0`) or total sanitizers (`validate_header_val(s) -> Result<HeaderValue, Err>`). Raw `str` is rejected by HTTP sinks.
3. **Zero-cost information-flow taint lattice:** `Taint<Secret>` propagates monotonically through concatenation/formatting/copying. Outbound sinks declare allowed taint (`Sink<PublicOnly>` vs `Sink<AuthorizedHost("api.example.com")>`), turning secret exfiltration and confused-deputy forwarding into type errors.

#### Smallest Falsifiable Prototype Experiment
- Prototype a type-checker-only pass (`--experimental-caps`) on a small corpus of **5 real defect classes** modeled after `http_rt.c`:
  1. SSRF to arbitrary/internal host (`host` from untrusted input passed to `http_get`).
  2. CRLF header injection (`hdr_value` containing dynamic unvalidated input).
  3. Path traversal / request-line injection (`path` not starting with `/` or containing `\r\n`).
  4. Secret exfiltration (env/key-labeled value passed to unapproved host or log sink).
  5. Confused-deputy file read (helper without `Fs<Root>` calling `file_byte`).
- **Pass criterion:** **5/5** defective programs fail to compile with pinpoint diagnostics; **5/5** safe equivalents compile cleanly to **byte-identical C / `0 B` overhead** compared to baseline; token overhead on a realistic HTTP client/server fixture is `<= 15%`.

#### Risk / Rejection Criterion
- **Kill / pivot if:** Capability threading makes everyday HTTP/CLI programs exceed `+15%` real `o200k_base` token count, or requires complex higher-kinded / effect-polymorphic traits that bloat `check.rs` beyond maintainability.

#### Production Stability Impact
- **Zero.** Existing ambient builtins remain untouched while `--experimental-caps` is evaluated on isolated fixtures.

---

### Track 3 — Declarative Verified Binary & Protocol Synthesis

#### Current Measured Baseline
- `bench/suite/tokens-2026-12-22.json`:
  - `examples/bmp_m66.sting`: **`125` lines, `104` NBNC, `4,182` B, `1,587` `o200k_base` tokens / `1,577` `cl100k_base` tokens** — currently **`+8.3%` more `o200k` tokens** than idiomatic Rust (`bmp_rs/src/main.rs`: `1,465` `o200k` / `1,462` `cl100k`).
  - `examples/bmp.sting` + `binary.sting` (v2): `392` lines / `3,440` `o200k` tokens.
- `tools/bin_inspect/` (`elf_pe.sting`, `bin_diff.sting`, `x86_dec.sting`, `audit.sting`): every tool hand-writes byte cursors, endianness decoders, 16-bit limb arithmetic, overflow checks, and truncation guards over `Buf`.
- `examples/proofs/bmp_pad_r0.proof` .. `bmp_pad_r3.proof`: **4 separate hand-authored proof files** just to verify 4-byte BMP row padding (`n + pad = 4*q`).

#### Fundamental Limitation in Existing Languages
- **C:** Packed structs invite unaligned UB, endianness bugs, integer overflows, and buffer over-reads.
- **Rust:** Safe hand-written parsers (`Cursor` / `nom` / `byteorder`) still duplicate layout logic across parse, serialize, validation, and bounds proofs; `zerocopy` handles alignment/layout but not dependent length/padding invariants (`pixel_offset >= 54`, `stride * height <= file_len - pixel_offset`).
- **Go / Python:** `encoding/binary` and `struct.unpack` are reflection/runtime-checked, non-zero-copy, and carry no compile-time invariant verification.
- **Lean:** Dependent parsers verify nicely but cannot compile directly to tiny 14 KiB zero-dependency native executables without heavy runtime machinery.

#### Proposed Original Mechanism in Sting
Introduce a **single declarative `wire` layout definition** (e.g., `wire BmpHeader { magic: b"BM", declared: u32le where >= 54, ... }`) that lowers inside the frontend into four synchronized artifacts:
1. **Zero-copy bounds-checked parser** (returns `Result<View, WireErr>` using minimal upfront length checks rather than per-field `read_u8` traps).
2. **Matching inverse serializer** (guaranteed round-trip field layout from the same spec).
3. **Automatic `sting-proof/1` proof obligations** for padding/offset/non-overflow invariants (replacing hand-written `bmp_pad_r0..r3.proof` files), discharged by `proof.rs`.
4. **Compact AI-native representation** eliminating repetitive `read_u8`/`read_u16_le`/`read_u32_le`/`to_i32`/`put_u32_le` cursor boilerplate.

#### Smallest Falsifiable Prototype Experiment
- Write a standalone preprocessor/compiler-pass prototype supporting a minimal `wire` block syntax (`u8`, `u16le`, `u32le`, `magic`, `where`, `skip`, `align4`) and rewrite the BMP header decoder/encoder from `examples/bmp_m66.sting` (preserving exact exit-code / status semantics for all 8 error codes).
- **Pass criterion:**
  - `tiktoken` (`o200k_base`) count drops from `1,587` tokens to **`<= 450` tokens** (`>= 3.5×` reduction).
  - Parser passes 100% of `bmp_m66.sting` assertions plus truncated/overflow fixtures.
  - Emits valid `sting-proof/1` certificates proving zero OOB reads after the single header length check, accepted by `compiler/src/proof.rs` with `Outcome::Proved`.
  - Parse runtime `<= 1.1×` hand-written C.

#### Risk / Rejection Criterion
- **Kill / pivot if:** Extending `wire` to cover variable-length TLV/section tables (like `tools/bin_inspect/elf_pe.sting`) forces an embedded Turing-complete DSL that costs *more* tokens to debug and explain than ordinary Sting functions.

#### Production Stability Impact
- **Zero.** Lowering prototype emits ordinary checked Sting code targeting the existing compiler without changing current parser grammar or runtime.

---

### Track 4 — Data-Oriented Layout & Allocation Elimination

#### Current Measured Baseline
- `compiler/src/codegen.rs`:
  - `STING_BUF_MAX = 64` (line `2400`): fixed global table `sting_bufs[64]`. Every `buf_get`/`buf_set` (lines `2513–2591`) checks `handle < 0`, calls `sting_buf_slot(handle)` (table lookup + generation check, lines `2425–2429`), and checks `index < 0 || index >= b->len` **per byte**.
  - `sting_vec_<T>` (lines `1033–1039`): heap `realloc` growth (`8, 16, 32...`), strictly Array-of-Structs (AoS).
- `browser/README.md` (`dom.sting`, `layout.sting`, `render.sting`): Developers already *manually* build SoA-like flat buffers (`nodes`, `attrs`, `pool`, parallel 48-byte `boxes_out` + `styles_out` records of 12 LE `u27` fields!) to work around `STING_BUF_MAX = 64` and lack of typed arenas.
- `tools/math_proof/README.md`:
  - `linalg.sting`: manually packs 16-byte `Rat` entries into `Buf` with custom LE codecs.
  - `autodiff.sting`: manually packs 48-byte `AdTape` nodes into `Buf` (capped at `4,096`).
  - `sting_prover.sting`: manually packs 24-byte multivariate polynomial terms into `Buf`, requiring manual `buf_free` + 100-cycle leak checks in every test suite.

#### Fundamental Limitation in Existing Languages
- **C:** Gives layout control (arenas, SoA) only with raw pointers, manual lifetimes, and UB/UAF risk.
- **Rust:** Safe `Vec<Struct>` defaults to AoS and individual heap allocations; SoA requires proc-macro crates (`soa_derive`) that split APIs; bump arenas require lifetime gymnastics (`bumpalo`, `typed-arena`) that infect every function signature.
- **Go:** GC manages allocation lifetime but prevents deterministic arena bulk-free, blocks stack promotion on complex escapes, and provides no automatic SoA.
- **Python:** Object-per-element heap indirection; requires dropping out to C/NumPy extensions for contiguous layout.

#### Proposed Original Mechanism in Sting
Leverage Sting's closed whole-program checking (`check.rs`) and simple ownership model to run three semantics-preserving layout passes:
1. **Escape-analysis stack / region promotion:** Non-escaping `Vec<T>` / `Buf` with bounded size promote to fixed stack buffers or function-scoped bump arenas (`defer { arena_reset(); }`), eliminating `malloc`/`realloc`/`free` and freeing developers from the 64-slot `STING_BUF_MAX` ceiling.
2. **Hoisted `Buf` slot resolution (view specialization):** Within a loop or function where a `Buf` handle cannot be freed/reallocated, hoist `sting_buf_slot(handle)` once outside the loop (exposing direct `unsigned char *data` + `int32_t len` to C11 and Track 1 PCO).
3. **Opt-in `SoA<Vec<T>>` / compiler-driven field splitting:** For `Vec<Struct>` loops that touch only a subset of fields (e.g., `layout.sting` box geometry vs style flags), transparently split hot/cold fields into parallel contiguous arrays while preserving struct-field indexing syntax.

#### Smallest Falsifiable Prototype Experiment
- Implement **Hoisted `Buf` slot resolution + bounded stack arena** on two existing real workloads:
  1. `browser/render.sting` (`render_demo.html render 640 360` RGB24 rasterizer)
  2. `tools/math_proof/linalg.sting` (Hilbert `H_6` + 64×64 exact matrix multiply kernel)
- Separately benchmark a toy `Vec<BoxRecord>` AoS vs SoA transform over `N = 100,000` elements touching 2 of 8 `i32` fields.
- **Pass criterion:** `>= 1.5×` median speedup on `render` pixel loops and/or `linalg` matrix multiply with **zero** behavioral/pixel diff; `>= 2.0×` speedup on the cache-bound `Vec<Struct>` partial-field loop; zero `Buf` slot leaks across 100 cycles.

#### Risk / Rejection Criterion
- **Kill / pivot if:** C11 + GCC `-O3` already collapses `sting_buf_slot` via inlining so the speedup is `< 1.15×`, OR if SoA layout breaks C ABI / FFI interop assumptions and complicates `check.rs` aliasing rules past a clean escape lattice.

#### Production Stability Impact
- **Zero.** Transformations preserve observable semantics and run behind an experimental compiler flag.

---

### Track 5 — LLVM-Free Native Codegen & Incremental Compilation Architecture

#### Current Measured Baseline
- `bench/suite/raw-2026-12-22.json`:
  - Compiler release binary (`sting`): **`8,810,496` bytes (`8.40 MiB`)** — inflated by the 5 pinned `cranelift-* =0.138.2` crates in `compiler/Cargo.toml` (lines `20–24`).
  - `hello` cold compile (`-O2`): `sting` **`23.97 ms`** vs `cc -O2` **`22.03 ms`** vs `rustc -O2` **`41.41 ms`**.
    - **Critical insight:** **`92%` (`22.03 / 23.97 ms`) of Sting's cold compile time is invoking external `cc`.** Sting's own lexer + parser + checker + C emission takes **`~1.9 ms`** on `hello` (`check` on `kv_store_m66` is **`1.56 ms`**, **`18.9×` faster** than `rustc --emit=metadata` at `29.47 ms`).
  - `hello` warm compile (cached): **`1.01 ms`** (`compiler/src/inc.rs` uses whole-source fingerprint `whole-source-v3`, lines `6–9`). Any 1-byte edit invalidates the entire program and pays the full `22+ ms` `cc` compile.
  - `hello` output binary: **`15,784 B` unstripped / `14,336 B` stripped** (matches C's `15,776 / 14,336 B`; vs Rust's `4,485,808 / 332,888 B`).
- `compiler/src/cranelift.rs` (`2,818` lines): incomplete optional backend that explicitly rejects `bool`, `Option<T>`, `Result<T, E>`, `Vec<T>`, `String`, slices, `i64`, `u64`, `u32`, `f64`, `for`, `defer`, `Buf`, generics, traits, and contracts (lines `103–639`).

#### Honest Trade-Off Analysis

| Option | Compiler Binary Size | Cold Compile (`hello`) | Runtime Peak (`compute_n25000`) | Engineering Cost | Verdict |
|---|---:|---:|---:|---|---|
| **(a) Hardened C11 + PCO (default)** | **`~1.5–2.2 MiB`** (if `cranelift-*` optional) | `~24 ms` (`cc` dominated) | **`~27.6–28.0 ms`** (with PCO) | Low (already complete) | **Keep as release backend** |
| **(b) Cranelift expansion** | **`8.4 MiB+`** (grows further) | `~8–15 ms` (still calls linker) | `~30–38 ms` (weaker loop opts than GCC `-O3`) | High (2,818+ lines, lags every v2 feature) | **Do NOT make default; keep isolated or feature-gate** |
| **(c) Custom tiny x86-64/AArch64 SSA backend** | **`~2.0 MiB` total** | **`< 8 ms`** (direct ELF/COFF + tiny linker) | `~29–35 ms` (dev), defer peak opt to (a) | Medium-High (~4–6k lines for x86-64 subset) | **Promising ONLY as a fast dev/JIT backend** |

#### Fundamental Limitation in Existing Languages
- **Rust / Swift / C++:** Coupled to LLVM (100s of MiB toolchain, tens of ms to seconds cold builds).
- **C (GCC/Clang):** Fast runtime, slow frontend-plus-backend invocation (`~22 ms` minimum process + driver overhead even for `return 42`).
- **Go:** Fast compile (`~100 ms` small package), larger binaries (multi-MiB runtime), weaker peak throughput due to GC/runtime checks.

#### Proposed Original Mechanism in Sting
**Dual-Speed Backend + Function-Level Incremental Cache:**
1. Feature-gate `cranelift-*` behind `--features cranelift` (measuring compiler binary shrink from `8.40 MiB` down to `~1.5–2.2 MiB`).
2. Upgrade `compiler/src/inc.rs` from `whole-source-v3` (whole-program invalidation) to **function-level content-addressed IR/C-object caching** so editing 1 function in a 100-function program recompiles only that function + relinks (target `< 5 ms` incremental edit cycle).
3. Prototype a **minimal direct x86-64 machine-code emitter** (no register-allocator bloat; simple linear-scan over SSA/three-address IR) purely for `--dev` / fast edit-run loops, while keeping **Hardened C11 + PCO** as `--release` for peak throughput and full ISA portability.

#### Smallest Falsifiable Prototype Experiment
1. **Measurement A (zero codegen rewrite):** Measure `sting` release binary size and `cargo build` time with `cranelift-*` behind an optional Cargo feature.
2. **Measurement B (incremental):** Prototype per-function hash caching in an isolated driver over `tools/math_proof/sting_prover.sting` (2,587 lines): touch 1 function body and measure cold vs incremental rebuild time.
3. **Measurement C (tiny x86-64 stub):** Prototype a standalone `< 800`-line x86-64 ELF emitter for `compute.sting`'s subset (`i32`, loops, calls, traps) and measure cold compile time + runtime vs `cc -O2` and `cranelift`.
- **Pass criterion:** Optional `cranelift` shrinks compiler binary to **`<= 2.5 MiB`**; function-level cache cuts 1-function rebuild by **`>= 3×`**; direct x86-64 emitter compiles `hello`/`compute` in **`< 10 ms` cold**.

#### Risk / Rejection Criterion
- **Kill the custom x86-64 backend if:** Either (a) direct emission + system `ld` still takes `> 10 ms` cold (meaning OS process spawn / linking dominates anyway), or (b) runtime is `< 0.7×` of `cc -O2`, or (c) maintenance cost diverges across Windows PE/COFF + Linux ELF + AArch64. In that case, commit fully to **(a) Hardened C11 + PCO + incremental `.o` cache** (and evaluate `tcc`/bundled tiny linker only if legally/portably clean).

#### Production Stability Impact
- **Zero.** Production continues to default to C11; experiments run in isolated Cargo/CLI targets.

---

### Track 6 — Hardware-Aware & Exact Mathematical Computing

#### Current Measured Baseline
- `tools/math_proof/`:
  - `autodiff.sting` (`1,201` lines, `43,920` B binary): pure-Sting forward (`Dual`, `Jet2`) and reverse-mode (`AdTape`, `48` B/node in `Buf`, capped at `4,096` nodes) over checked `i64` rationals. Every op pays runtime tape allocation, handle lookup, and GCD reduction.
  - `linalg.sting` (`1,276` lines, `38,760` B binary): exact checked `i64` rational matrix ops (Hilbert `H_1..H_6`, `64×64` cap) with runtime overflow/GCD checks on every entry.
  - `exact_math.sting` (`1,479` lines, `35,056` B binary) & `bigint.sting` (`1,090` lines, `34,616` B binary): zero float, pure checked integer arithmetic.
- `browser/render.sting`: scalar byte-by-byte RGB24 pixel fills, clipping, and BMP BGR channel reordering over `640×360` (`230,400` px) and `640×480` (`307,200` px) canvases — zero SIMD intrinsics or vector annotations.

#### Fundamental Limitation in Existing Languages
- **C / Rust:** SIMD requires either brittle auto-vectorization hopes (easily defeated by overflow/bounds checks) or ISA-specific intrinsics (`__m256i`, `std::arch`) that fork codebases across x86-64/AArch64; autodiff requires external frameworks (PyTorch/JAX/Enzyme LLVM plugin).
- **Python (NumPy/JAX):** Fast kernels live in opaque C++/CUDA runtimes with huge deployment footprints and GC/interpreter overhead; no exact-rational proof erasure.
- **Lean:** Exact math has zero vectorization/SIMD lowering path to native kernels.

#### Proposed Original Mechanism in Sting
Three tightly scoped compiler-level primitives grounded in existing Sting workloads:
1. **Portable Fixed-Width Vector Types (`vec4i32`, `vec8u8`, `vec4f64`) + `#simd` Loop Hint:** Lowers cleanly to C11 GCC/Clang `vector_size` / portable scalar fallback (zero LLVM dependency), paired with Track 1 PCO so proven-in-bounds loops vectorize *guaranteed* without UB or trap barriers blocking SIMD emission.
2. **Compile-Time Autodiff Pass (`@diff(f)`):** Source-to-source AST differentiation producing zero-tape static dual/adjoint Sting functions (eliminating `AdTape`'s `48 B/node` runtime `Buf` allocation and `4,096`-node cap while preserving exact `i64`/`Rat` or `f64` semantics).
3. **Static Interval / Exact-Rational Proof Erasure:** Track compile-time `[lo, hi]` intervals for bounded rationals/integers (e.g., `render.sting` RGB channels in `[0, 255]`, `linalg.sting` small-integer pivots) so `proof.rs`-verified bounds erase redundant saturation/overflow/GCD checks inside inner loops.

#### Smallest Falsifiable Prototype Experiment
1. **SIMD:** Rewrite `browser/render.sting`'s rectangle fill + RGB-to-BGR BMP scanline conversion using a prototyped `vec16u8` / `#simd` C11 `vector_size` lowering on a `1024×1024` canvas (100 frames).
2. **Autodiff:** Build a source-to-source `@diff` prototype generating static forward/reverse derivatives for the exact 3-variable rational polynomial and `3×3` Hessian benchmark in `tools/math_proof/autodiff.sting`, comparing against `AdTape` runtime (10,000 evaluations).
- **Pass criterion:**
  - `>= 4.0×` speedup on `1024×1024` RGB24 fill/BGR convert vs scalar `render.sting`, **byte-identical** BMP output.
  - `>= 3.0×` speedup and **0 runtime heap/tape allocations** for `@diff`-generated static gradient/Hessian vs `AdTape`, exact match against Python `fractions.Fraction`.

#### Risk / Rejection Criterion
- **Kill / pivot if:** (a) GCC `-O3` with PCO already auto-vectorizes `render.sting` to within `1.2×` of explicit `vec16u8` (making new vector syntax redundant), OR (b) `@diff` code size explodes exponentially on nested branches/loops beyond what simple tape-free functions handle cleanly.

#### Production Stability Impact
- **Zero.** Purely opt-in syntax/lowering prototypes evaluated against standalone `browser/` and `tools/math_proof/` copies.

---

## 4. Sequencing & Decision Gates

```mermaid
flowchart LR
    T1["Track 1: PCO Prototype<br/>(compute.sting + Vec loop)"] --> G1{"<= 28.0 ms &<br/>proof replay < 2 ms?"}
    T5A["Track 5A/B: Feature-gate<br/>Cranelift + fn-level inc"] --> G5{"<= 2.5 MiB bin &<br/>>= 3x inc speedup?"}
    T2["Track 2: Cap/Taint Prototype<br/>(5 http_rt.c defects)"] --> G2{"5/5 blocked &<br/>0 B overhead?"}
    T3["Track 3: wire Prototype<br/>(bmp_m66.sting)"] --> G3{"<= 450 o200k tok &<br/>auto-proved?"}
    G1 -->|"Pass"| T4["Track 4: Buf slot hoisting<br/>+ arena/SoA"]
    G1 -->|"Pass"| T6["Track 6: SIMD + @diff<br/>+ interval erasure"]
    G5 -->|"Only if cold > 10 ms"| T5C["Track 5C: Tiny x86-64<br/>dev emitter"]
```

### Recommended Order of Execution
1. **Track 1 (PCO) — Highest leverage, lowest risk:** Directly closes the measured `1.80 ms` checked-vs-unchecked gap using `compiler/src/proof.rs`, which already exists and is audited. Also unlocks Tracks 4 and 6.
2. **Track 5A/B (Optional Cranelift + function-level inc) — Immediate DX win:** Shrinks `sting` binary from `8.40 MiB` toward `~2 MiB` and measures true incremental compile latency before deciding whether a custom x86-64 emitter is justified.
3. **Track 2 (Capabilities/Taint) & Track 3 (`wire` synthesis) — Flagship differentiation:** Both attack real, measured pain points in this repository (`http_rt.c` ambient authority / runtime CRLF checks, and `bmp_m66.sting` `+8.3%` token deficit vs Rust).
4. **Track 4 (Data-Oriented Layout) & Track 6 (SIMD / `@diff`):** Execute after Track 1 proves the `proof.rs` integration pattern so bounds/interval erasure is shared rather than duplicated.
