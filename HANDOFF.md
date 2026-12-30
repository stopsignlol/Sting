# Handoff (for Grok 4.7 / Cursor — 2026-12-21)

Read this file first. Everything here reflects the exact live checkout.

## Current baseline (2026-12-23, M80)

- Development baseline is **M80**. Rollback archive: `sting-src-m79.tar.gz` (`119c1e478bc7ac84447144b82a458a41b6b1800805e459dced4a5767dc8c5de6`).
- M80 archive: `sting-src-m80.tar.gz` (`01ed07f873a81b6c3ac955019b0955c81b1f12f6c20fa91db4778acb01628e99`).
- Reproduced paired gate `comparison-03`: **598 → 613** tests, 0 failed; self-host Stage 1 smoke+corpus PASS on both trees; timings within gate thresholds; status `REVIEW` only because compiler size increased (`9,138,312` → `9,147,832`, `+9,520` bytes). The previously accepted `comparison-02` delta was `+10,056` bytes. Size gate remains in force.
- `--experimental-pco` remains default-off. Do not enable it by default without a new differential correctness campaign.
- `unwrap_or` is eager exactly once. `unwrap_or_else` is not implemented.
- Outstanding PCO uncertainties stay in `KNOWN_ISSUES.md`. Do not spend a milestone recovering the ~10 KiB size increase.
- **M81:** Stage 2 now supports `Option`/`Result` methods, including eager `unwrap_or`. Fixed point `stage2.c == stage3.c` at 834,996 bytes. Seed/Stage 2 parity passed for the method cases listed in `PROGRESS.md`.

## Golden rules (do not break)

1. **DO NOT run `cargo build` or `cargo test` locally on the Windows laptop** — it lags the user's machine.
2. **Run all builds, tests, and benchmarks on `trace-node` over SSH** (Ubuntu 24.04 x86_64, 8 cores, 6.5 GiB free RAM, `rustc 1.100.1`, `gcc 13.3.0`, `clang 18.1.3`).
   - One-command remote test runner from repo root on Windows:
     ```powershell
     .\scripts\test-on-trace-node.ps1
     .\scripts\test-on-trace-node.ps1 -Args "--test m48_v2_types -- --quiet"
     ```
   - `cargo` on `trace-node` lives at `$HOME/.cargo/bin` (not on default non-interactive `PATH`). Always prefix remote SSH commands with `export PATH=$HOME/.cargo/bin:$PATH`.
3. **Never edit:** `PLAN.md`, `BENCHMARKS.md`, `docs/audit/**`, `experiments/**`, `harness/**` (see `AGENTS.md`).
4. **Never claim a feature works without running its test on `trace-node` and recording the exact output.**
5. Keep each edit small, single-purpose, and verified on `trace-node` before moving to the next task.
6. No AI slop: no stubbed/fake features, no duplicate helpers, no unnecessary dependencies, no `cranelift-*` version bumps, no LLVM.
7. Do NOT build scanners, fuzzers, stealth browsers, credential attacks, or challenge bypass tools. Security/RE/browser work stays offline, defensive, and loopback-only.

## Latest verified state (2026-12-22, post-M57)

- **Linux full suite (`trace-node`):** **58 suites, 529 passed, 0 failed** (`/tmp/m57_suite.log`); release `sting 0.1.0` = **`8,593,800` bytes (8.20 MiB)**, rebuilt from current source on `trace-node` (`scripts/build-release.sh`, result `sting 0.1.0`).
- **New since Wave 4A:** Core Language v2 already landed (Wave 3); then M49 bitwise/shifts, M50 match-arm non-scalar hoisting, M51 `for i in START..END` / `..=` range loops; Browser B2 CSS layout; v2-rewritten `kv_store`/`bmp` examples; `scripts/verify-selfhost.sh` fixed (`mini_lex.sting` copy + root `mod mini_lex;`); **M52 pure-Sting SHA-256 certificate binding**; **M53 mutable fixed-array element assignment**; **M54 dependency-aware C typedef ordering fix**; **M55 checked 64-bit `i64`**; **M56 slice codegen fixes + slice element assignment**; **M57 checked unsigned 64-bit `u64`**; **selfhost M49/M51/M53/v2/wide/struct/enum/Buf-payload parity**.
- **Current selfhost bootstrap (post-enum/Buf-payload):** `stage2.c == stage3.c` = **701,609 bytes** (25,959 lines, diff 0); stage1 129,784 B; stage2 binary 129,016 B; `verify-selfhost.sh` smoke+corpus pass (re-verified on `trace-node` with the rebuilt release compiler). Combined selfhost compiler source 6,884 lines (`codegen.sting` 6,103). Stage 2 supports `bool`, bitwise/shift, `for`, `[i32; N]` read indexing + element assignment `a[i] = v`/`x.a[i] = v`, `Option<T>`/`Result<T,E>` with payloads that are scalars `{i32,bool,str}`, `Buf`, non-recursive named structs, or named enums (all mixed combinations, qualified/unqualified constructors, match patterns, struct fields, enum payloads, modules, type-directed untyped `None`/`Ok`/`Err`, generalized `?`), dependency-ordered wrapper/struct/enum typedefs with recursive-cycle rejection, and self-qualified module paths; stage2-emitted `v2_showcase.sting`, `kv_store.sting`, and `bmp.sting`+`binary.sting` (via `mod bmp; mod binary;` harness) match seed. 256/256 custom parity/regression checks passed across Stage 1 and Stage 2 compilers. Limits: no nested generics or array/reference Option/Result payloads; `[i32; N]` arrays only (no slices/nested/struct arrays); no i64/u64/u32; no move/borrow-liveness tracking (value-copy model for struct payloads); wrapper table 1,024; no generics/traits/`impl`/`comptime`/contracts/equality on Option/Result; standalone `None` defaults to `Option<i32>` (Stage 2 accepts `match None`, seed rejects); literal-only compile-time OOB check for element assignment. `examples/bmp.sting` requires a root harness declaring `mod bmp;`.
- **M52 prover SHA-256:** pure-Sting FIPS 180-4 SHA-256 over `Buf` + Rust-identical canonical binding rendering; verifies `certificate:` before rule replay and prints `certificate-sha256: verified <hex>` / `mismatch (computed <hex>)`; all 17 fixtures agree with Rust statuses (15 verified, 1 mismatch `tampered_identity.proof`, 1 parse-time not-checked; 3 Rust `disproved` -> `unknown` exit 4); canonicalization/tamper/malformed extras verified; new Rust test `compiler/tests/m52_prover_sha256.rs` 3/3.
- **M53 array element assignment:** `a[i] = v;`, `a[i].field = v;`, nested `a[i][j] = v;`, whole-struct element assignment for `[T; N]`; mutable base required; const OOB compile error; runtime OOB trap; index->RHS->bounds->store single evaluation; slice/reference rejection (slice assignment added M56); Cranelift/freestanding rejection; `compiler/tests/m53_array_assign.rs` 16/16; selfhost `[i32; N]` parity verified.
- **M54 nested typedef ordering fix:** dependency-aware `TypeDefPlan` DFS emitter in `compiler/src/codegen.rs` fixes C compilation for structs/enums with `Option`/`Result`/array/slice/struct fields and nested combinations (including modules and generic mono structs), plus `(void)argc; (void)argv;` in generated `main` for `-Wextra -Werror`; `compiler/tests/m54_type_defs.rs` 15/15. Residual limits: direct enum payloads still `i32`/named struct only; recursive by-value structs rejected (slice field inline literal fixed in M56).
- **M55 checked `i64`:** first-class signed 64-bit type in let/params/returns/struct fields/enum payloads/arrays/Option/Result/trait methods; unsuffixed contextual literals incl. `-9223372036854775808`; portable C11 checked helpers `sting_rt_add64/sub64/mul64/neg64/div64/rem64` with overflow/div-zero traps and compile-time folding; comparisons return `i32`; bitwise `& | ^` M49 precedence; i64 shifts require i64 count in `0..=63` with `sting_rt_shl64/shr64`, arithmetic `>>`, truncating `<<`; `print_i64` prints decimal via `%lld` with no newline; `[i64; N]` read/write; `Option<i64>`/`Result<i64,i32>`; explicit i64 diagnostics; Cranelift rejects i64; `--freestanding` supports i64 helpers but rejects hosted `print_i64`; `comptime` rejects i64 literals; `for` bounds/`extern "C"` remain i32; no suffix syntax; selfhost compiler/lexer does not support i64. `compiler/tests/m55_i64.rs` 14/14. At M55: full suite **56 suites, 495 passed, 0 failed** (`/tmp/m55_suite.log`).
- **M56 slice ops:** struct slice-field init from inline arrays/array variables with conservative slice-provenance checks (dangling returns/inner-scope field assignments rejected; slice-parameter provenance allowed); hoisted single-evaluation slice/array index bases (base -> index -> bounds check); mutable slice element assignment (`let mut s: [T]`, `x.s[i] = v`, nested targets, `s[i].f = v`, slices of structs, whole-struct slice-element assignment) with runtime bounds traps and index->RHS->bounds->store single evaluation; immutable/parameter/reference/borrowed base rejection; slice const OOB is a runtime trap; slice returns still banned; Cranelift explicit slice-type rejection and freestanding rejection; fmt round-trips. `compiler/tests/m56_slice_ops.rs` 20/20.
- **M57 checked `u64`:** first-class unsigned 64-bit type in let/params/returns/struct fields/enum payloads/`[u64; N]`/`Option`/`Result`/trait methods; contextual unsuffixed literals `0..=18446744073709551615` via frontend `tokenize_u64` (legacy m39 tokenize oracle untouched); unary `-` always rejected; checked unsigned C11 helpers `sting_rt_addu64/subu64/mulu64/divu64/remu64` with overflow/underflow/div-zero traps and compile-time folding without `__int128`; unsigned comparisons return `i32`; bitwise `& | ^` M49 precedence; shifts take u64 count `0..=63`, logical `>>`, truncating `<<`, runtime `error: shift count out of range`; NOT via `x ^ 18446744073709551615`; `print_u64` via `%llu` no newline; mixed integer-type/non-i32 index errors; `for`/`extern "C"` remain i32-only; `comptime` rejects u64; Cranelift rejects u64; `--freestanding` supports u64 helpers but rejects hosted `print_u64`; constant contract folding stays i32-only; fmt round-trip; selfhost doesn't support u64. `compiler/tests/m57_u64.rs` 14/14. Full suite **58 suites, 529 passed, 0 failed** (`/tmp/m57_suite.log`); release **8,593,800 bytes (8.20 MiB)**.
- **Benchmark harness corrected and fresh n=21 run recorded** in `bench/suite/RESULTS_2026-12-21.md` + `raw-2026-12-21.json`: true `--release` `-O3` compute **36.37 ms** (checked C 36.61, checked Rust 35.08, selfhost `-O3` 35.43), default `-O2` 50.01 ms, `--debug` 117.92 ms; `sting check` 2.09 ms vs `cargo check` 29.83 ms; `lex_bench -O3` 1.56 ms vs Rust write-toks 1.61 ms; `hello` stripped 14,336 B, warm 0.84 ms. The earlier apparent seed `-O3` regression (~50 ms) was a benchmark flag-shim bug, not a compiler regression. (Numbers are from the pre-M53–M56 benchmark snapshot; M53–M56 do not change those workloads.)
- **In-flight next wave (pending verification):** `seed-u32` (checked unsigned 32-bit `u32` in seed compiler + `compiler/tests/m58_u32.rs`) and `selfhost-array-payloads` (Stage 2/3 `Option`/`Result` fixed-array `[i32; N]` payloads). Do not claim these landed until reviewed and full suite green on `trace-node`.

## Earlier verified state (historical, pre-Wave 4 pause)

### Verified GREEN before Wave 4 paused
- **Linux full suite (pre-Wave 3/4, `trace-node`):** **48 suites, 406 passed, 0 failed** (`sting 0.1.0` release binary: `8,408,192` bytes / `8.02 MiB`).
- **Shareable snapshot:** `v1.zip` at repo root (`397.9 KB`, 191 files, SHA-256 `cd02cf0e35b739cd6a0164ca4529cc0ae71d6fda62bff1c7223487d985409046`, clean-room verified on `trace-node`). **Note:** `v1.zip` was packaged *before* Wave 3 and Wave 4 changes below.
- **Wave 3 — ALL 6 tracks COMPLETED & VERIFIED on `trace-node`:**
  1. **Core Language v2 (`compiler/tests/m48_v2_types.rs`, 10/10; targeted 133/133 passed):**
     - First-class `bool` (`true`/`false`), `Option<T>` (`Some`/`None`), `Result<T, E>` (`Ok`/`Err`), and postfix `?` operator (pure standard C11 statement-level hoisting, no GNU extensions).
     - Explicit Cranelift rejection of `bool`/`Option`/`Result`/`?` (no silent fallback).
     - `TokenKind` tag additions (0..=55 unchanged): **`Bool = 56`, `True = 57`, `False = 58`, `Question = 59`, `Eof = 60`** (`TAG_COUNT = 61`). Lockstep already updated in `compiler/src/lex.rs`, `selfhost/lexer/ops.sting`, `selfhost/lexer/lexer.sting`, and `compiler/tests/m39_selfhost_lexer.rs`.
  2. **Self-hosted compiler v2 (`selfhost/compiler/`):**
     - `cli.sting` (dual mode: `<src.sting> <out.c> [mod.sting ...]` AND `<src.sting> <toks> <out.c>`), `mini_lex.sting` (in-memory lexer), `tok_reader.sting`, `codegen.sting` (4,202 lines).
     - Supports `i32`, `str`, `Buf`, `struct`, `&T`/`&mut T`, `%`, `break`/`continue`, `enum` + exhaustive `match`, `[i32; N]` bounds-checked arrays, native multi-file `mod name;`, and 19 v1 runtime builtins.
     - Verified fixed-point bootstrap (`trace-node`): `sting-stage2` (`-O2`, zero `-Werror` warnings) = **`98,472` bytes (`96.2 KB`)**, compiles all 4 modules (17,998 lines C11) in **`0.025 s`**, **`diff -u stage2.c stage3.c` = `0` bytes**. 21/21 tests passed.
  3. **Binary Analysis & RE toolkit (`tools/bin_inspect/`):**
     - `elf_pe.sting` (**`80 KB`**): offline ELF64/ELF32 & PE32+/PE32/COFF inspector with `W+X`/truncation/high-entropy flags and zero-float integer Shannon entropy. Matched `readelf -h -S -sW` **exactly** on the 8.4 MiB release `sting` binary (all 35 sections, `.dynsym` 121/1/108/12/120, `.symtab` 12,577/10,543/2,022/12/120).
     - `bin_diff.sting` (**`76 KB`**): offline binary diff verified on 84 MB debug vs 8.4 MB release `sting` binaries and PE32+ fixtures.
  4. **Exact Math & Self-Hosted Proof Checker (`tools/math_proof/`):**
     - `exact_math.sting` (**`85 KB`**): checked `i32`, GCD-reduced `Rat`, sparse bivariate polynomials + derivatives + Horner eval, symbolic simplifier, overflow-free `mod_mul`/`mod_pow`/`is_prime`/`extended_gcd`/`mod_inv`. Self-test passed.
     - `sting_prover.sting` (now **2,110 lines / 60,248 B binary**, post-M52): pure-Sting `sting-proof/1` checker replaying all 12 ordered-ring rules. Cross-checked against Rust `sting proof` on all 17 `examples/proofs/*.proof` fixtures (7/7 `proved`, 5/5 `invalid-certificate`, 2/2 `unknown`, 3/3 `disproved` honestly reported as `unknown` since no counterexample search yet). Since M52 it verifies the `certificate:` SHA-256 tamper binding in pure Sting (`certificate-sha256: verified <hex>` / `mismatch (computed <hex>)`), replacing the earlier `not-verified-in-sting` placeholder.
  5. **Independent Browser B1 · Documents (`browser/`):**
     - `dom.sting`, `html_parse.sting`, `selector.sting`, `cli.sting` (`sting-dom`, **`106 KB`**, `ldd`: `libc.so.6` only — zero Chromium), `doc_test.sting` (**12/12 passed** incl. 80-cycle `Buf` leak test and inert `<script>`/`<style>` isolation), `README.md`.
  6. **Honest Interleaved Benchmarks (`bench/suite/RESULTS_2026-12-21.md`, `raw-2026-12-21.json`):**
     - `sting check` **`2.21 ms`** vs `cargo check` `30.08 ms` (**13.6× win**)
     - Stripped `hello` (`-O3`): **`14,336 B`** vs Rust `332,888 B` (**23.2× smaller**)
     - `hello` cold compile: Cranelift **`25.43 ms`** / selfhost **`29.54 ms`** vs Rust `41.70 ms` (**1.64× / 1.41× win**)
     - `lex_bench` (25 KB): `sting-lex -O3` **`1.54 ms`** (`26.8 KB`) vs Rust `1.66 ms` (`370 KB`)
     - `compute` `n=25,000`: `-O0` default lost (`117.57 ms`); `-O3` matched checked C/Rust (`35.43–36.37 ms` vs `35.13 ms` checked Rust / `27.28 ms` unchecked Rust)
     - `source_density`: `kv_store` 216 vs 84 lines, `bmp_decode` 244 vs 123 lines (written before `Option`/`Result`/`?`).

### Wave 4 — VERIFIED GREEN on `trace-node` (2026-12-22)

Both Wave 4 sub-tracks are now **verified green** (not paused anymore):

1. **Wave 4A — Compiler Performance Optimizations (VERIFIED):**
   - Fixed failing `selective_runtime_transitive_deps` unit test in `compiler/src/codegen.rs` (duplicate `http_listen` extern decl, `spawn(worker)` → `spawn worker()`).
   - Full Linux suite on `trace-node`: **49 suites, 417 passed, 0 failed** (`/tmp/sting-full.log`).
   - Release binary: `sting 0.1.0`, **8,480,320 bytes**.
   - Benchmarks rerun; exact before/after table appended to `bench/suite/RESULTS_2026-12-21.md` and fresh raw JSON written to `bench/suite/raw-2026-12-21.json`.
   - Headline deltas: default `hello` stripped 47,248 → **14,336 B**; default cold compile 121.50 → **23.85 ms**; warm reuse 11.73 → **0.85 ms**; Cranelift cold 25.43 → **14.49 ms**; `compute` default 117.57 → **49.92 ms**. The apparent post-Wave-4A `sting_c_o3` compute regression (`49.99 ms` vs `36.37 ms`) was later traced to a benchmark-harness shim bug (shims replaced `-O0`, but the default had become `-O2`); fixed after M51, restoring true `--release` `-O3` compute to **36.37 ms** (checked C 36.61, checked Rust 35.08, selfhost `-O3` 35.43).

2. **Wave 4B — Self-Hosted Compiler Lockstep (`Eof` `56` → `60` + `bool`) (VERIFIED):**
   - `selfhost/compiler/` updated and rebuilt: Stage 2/3 fixed point re-verified on `trace-node` (`stage2.c == stage3.c`, **496,550 bytes**, `diff_lines=0`).
   - Positive `bool` test exits 0; negative `let x: i32 = true;` exits 1 with `error: let initializer type mismatch`.
   - Stage 2 compiles `selfhost_smoke`, `selfhost_corpus`, `enum_payload_struct`, `array_index`, and `modules` (with explicit `util.sting`). (At Wave 4B time `kv_store` also compiled; after the v2 `Option`/`Result`/`?` rewrite it is rejected by Stage 2.)
   - `docs/SELFHOST_COMPILER.md` added; `examples/v2_showcase.sting` compiles and exits 0 on `trace-node` (outputs `v2 showcase ok` / `43 7 14`).

## Current status (after steps 1–4 are ALL green)

Steps 1–4 from the previous handoff are complete and verified on `trace-node`:

1. **Wave 4A verified:** full suite 49 suites / 417 passed / 0 failed.
2. **Benchmarks refreshed:** before/after table appended to `bench/suite/RESULTS_2026-12-21.md`; fresh raw JSON saved.
3. **Wave 4B verified:** Stage 2/3 fixed point 0 diff on `trace-node`; bool positive/negative + corpus checks passed.
4. **Docs & examples updated:** `SPEC.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `README.md`, `docs/RELEASE_V1.md`, `docs/SELFHOST_COMPILER.md`, `selfhost/compiler/README.md`, `examples/v2_showcase.sting` (compiles and exits 0 on `trace-node`).

## Wave 5 landed (all verified on `trace-node`)

- **M49 bitwise & shifts** (`& | ^ << >>` on `i32`): precedence or>and>cmp>|>^>&>shift>add>mul, constant/comptime/runtime shift-range checks, portable `sting_rt_shl`/`sting_rt_shr`, Cranelift explicit rejection, selfhost lexer lockstep (`Pipe=61`, `Caret=62`, `TAG_COUNT=63`), `m49_bitwise` 8/8; full suite **50 suites, 433 passed** at that point.
- **M50 match-arm codegen fix:** non-scalar `match` results (struct/`Result`/`Option`/user enum, including function-call arms like `Err(e) => remap(e, ...)`) hoist through typed if/else temporaries instead of C ternary `(0)`; `m50_match_arms` 4/4; full suite **51 suites, 437 passed, 0 failed** (`/tmp/m50_suite.log`; release `sting` `8,488,584` bytes).
- **Browser Track B2 (CSS box-model layout):** `browser/layout.sting`, `layout_test.sting` (14/14), `layout_demo.html`, `browser/cli.sting` `layout`/`--layout [w h]`, updated `browser/README.md`; verified on `trace-node` (`layout_test_rc=0`, demo layout output, B1 doc_test 12/12).
- **v2 examples:** `examples/kv_store.sting` (178 non-blank/non-comment lib lines, was 216; uses `Option`/`Result` internally; `kv_get` takes `&mut KvStore` now), `examples/bmp.sting` (82 lines, was 140; uses `Result`/`?`; reader subset 186 vs 244 before), `examples/binary.sting` uses bitwise/shift ops; verified with release compiler on `trace-node` (kv_store self-test 37 checks, bmp standalone harness, cargo m36 5/5, m37 3/3, m43 1/1).
  - Honest caveat: `examples/kv_store.sting`/`bmp.sting` now use `Option`/`Result`/`?`, which Stage 2 selfhost compiler does not support yet; the earlier "Stage 2 compiles kv_store" claim no longer holds for the rewritten example. `examples/bmp.sting` uses qualified `bmp::binary::*` paths, so it is compiled through a root harness declaring `mod bmp;` (as `m36`/`m43`/`examples/bmp_service.sting` do); standalone `sting check examples/bmp.sting` fails with `unknown type`. `docs/SELFHOST_COMPILER.md` was updated to remove the stale Stage 2 `kv_store` corpus claim.
- **M51 `for` range loops:** `for i in START..END` / `for i in START..=END` on `i32` (bounds evaluated once, immutable body-scoped loop var, `break`/`continue`/`return`, zero-trip, nesting, int64 inclusive counter), new tokens `DotDot=63`/`In=64` (`TAG_COUNT=65`) with selfhost lexer/mini_lex/tok_reader lockstep and explicit selfhost compiler rejection, Cranelift/`--freestanding` rejection; `m51_for_loops` 9/9. Full suite **52 suites, 447 passed, 0 failed** (`/tmp/m51_suite.log`), release `sting` `8,499,544` bytes. Stage 2/3 fixed point re-verified: `stage2.c == stage3.c` = 497,511 bytes, diff 0; Stage 2 binary 102,568 bytes.
- **`scripts/verify-selfhost.sh` fixed:** copies `mini_lex.sting` and `selfhost/compiler/driver.tmpl.sting` now declares `mod mini_lex;` at the root; both "Stage 1 self-host compiled & ran smoke/corpus (exit 0)" pass on `trace-node`.
- **Benchmark harness fixed (post-M51):** explicit `--debug`/default/`--release` flags in `bench/suite/run_benchmarks.py`; fresh n=21 run appended to `bench/suite/RESULTS_2026-12-21.md` and `raw-2026-12-21.json` updated; true `-O3` compute restored to 36.37 ms. `run_benchmarks.py` narrative updated to reflect v2 `Option`/`Result`/`?` and remaining gaps (wider ints, arrays/iterators/collections).
- **Docs:** `SPEC.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `README.md`, `docs/RELEASE_V1.md`, `docs/SELFHOST_COMPILER.md`, `selfhost/compiler/README.md` updated through M57 (58 suites / 529 tests / 8,593,800-byte release binary / selfhost 701,609-byte fixed point).

## Next high-leverage features (Wave 6 — planned)

- **Remaining wider integer type (`u32`)** to eliminate `U32` limb boilerplate in `tools/bin_inspect/`, `examples/binary.sting`, and pure-Sting math. (`i64` done M55, `u64` done M57, `u32` in flight; pure-Sting SHA-256 binding done M52; `for` loops and bitwise/shift done M51/M49.)
- **Closures / simple `Vec` / arrays-of-structs or iterators**, closing the remaining source-density gap vs Rust. (M53 fixed-array and M56 slice element assignment are done in seed; Stage 2 remains `[i32; N]` only.)
- **Selfhost compiler v2 breadth** (enum/`Buf`/array/reference/nested Option/Result payloads, i64, generics/traits); Stage 2 already supports scalar and named-struct Option/Result payloads, `?`, array element assignment, and compiles the rewritten v2 examples.
- **Resource-proofing the pure-Sting prover:** raise/exact-limit i32 arithmetic or add counterexample search only if planned scope demands it.
- **Optional repackage:** rebuild `v1.zip` (exclude `target/`, `.git/`, `*.exe`, `*.sting-inc`, `*.log`, `docs/audit/`, `docs/experiments/`, `experiments/`, `AGENTS.md`, `scripts/test-on-trace-node.ps1`, and sanitize any absolute local paths).

## Key File Map

| Path | Role |
|---|---|
| `compiler/src/{lex,ast,parse,check,codegen,cranelift,fmt,inc,link,main,lib,proof}.rs` | Seed Rust compiler (`sting 0.1.0`) |
| `compiler/tests/m12..m57_*.rs` | Integration suites through M57 (`m46` v1 core, `m47` v1 tools, `m48` v2 types, `m49` bitwise, `m50` match arms, `m51` for loops, `m52` prover SHA-256, `m53` array assignment, `m54` typedef order, `m55` i64, `m56` slice ops, `m57` u64) |
| `selfhost/lexer/` | Self-hosted lexer (`ops.sting`, `lexer.sting`, `cli.sting`, `driver.tmpl.sting`) |
| `selfhost/compiler/` | Stage 2/3 self-hosted compiler (`cli.sting`, `mini_lex.sting`, `tok_reader.sting`, `codegen.sting`) |
| `selfhost/fmt/fmt.sting`, `selfhost/diag/diag.sting` | Standalone Sting-in-Sting formatter & diagnostic renderer |
| `tools/bin_inspect/` | Pure-Sting ELF64/PE32+ inspector (`elf_pe.sting`) & binary diff (`bin_diff.sting`) |
| `tools/math_proof/` | Pure-Sting exact math (`exact_math.sting`) & proof checker (`sting_prover.sting`) |
| `browser/` | Pure-Sting B1 document client (`dom.sting`, `html_parse.sting`, `selector.sting`, `cli.sting`, `doc_test.sting`) |
| `bench/suite/` | Honest interleaved Sting vs Rust vs C benchmarks (`RESULTS_2026-12-21.md`, `raw-2026-12-21.json`) |
| `scripts/test-on-trace-node.ps1` | Sync repo & run Cargo tests remotely on `trace-node` |
| `scripts/build-release.{ps1,sh}` | Release build scripts (Windows `CARGO_BUILD_JOBS=1` / Linux parallel) |
| `scripts/verify-selfhost.sh` | Stage 1 self-hosted smoke + corpus check |
| `docs/RELEASE_V1.md` | Release scope, feature matrix, trust boundaries, roadmap |
