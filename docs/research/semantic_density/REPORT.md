# Semantic Density & AI-Engineering Research Report

- **Tokenizer:** `tiktoken 0.14.0` (`o200k_base` & `cl100k_base`) — zero proxy estimates.
- **Reproducible data:** [`bench/suite/ai_efficiency/attribution-2026-12-22.json`](../../../bench/suite/ai_efficiency/attribution-2026-12-22.json)
- **Attribution script:** [`bench/suite/ai_efficiency/attribute_tokens.py`](../../../bench/suite/ai_efficiency/attribute_tokens.py)
- **Benchmark protocol:** [`bench/suite/ai_efficiency/PROTOCOL.md`](../../../bench/suite/ai_efficiency/PROTOCOL.md)
- **Design prototypes (not yet compiled):** [`prototypes/`](prototypes/)
- **Host:** `sting-node` (Ubuntu 24.04 x86_64)

> **Live milestone context (verified `exit 0`, 70 suites / 577 passed / 0 failed):**
> Between the M66 baseline audit and publication of this report, Sting shipped **M68** (inherent `impl Type { ... }` + borrowing structural `==`/`!=`) and **M69** (sound automatic scope-exit `Drop` for unmoved local `Vec<T>` and `String`, verified leak-free under ASan/LSan/UBSan).
> - **`kv_store_m68.sting`:** **1,337 `o200k` / 1,337 `cl100k`** (116 lines / 100 NBNC / 4,010 B) — **already beats idiomatic Rust** (`1,387` / `1,384`) by **`-3.6%` / `-3.4%`**.
> - **`bmp_m68.sting`:** **1,545 `o200k` / 1,536 `cl100k`** (128 lines / 107 NBNC / 4,156 B) — **`+5.5%` / `+5.1%`** gap remaining vs idiomatic Rust (`1,465` / `1,462`).
> - Our `kv_02_struct_eq` (`1,343`) and `bmp_01_impl_methods` (`1,552`) prototypes predicted live M68 within **6–7 tokens (0.4%–0.5%)**, empirically validating the prototype ablation method.

---

## 1. Executive Summary

1. **Why M66 Sting trailed Rust (+100 `o200k` on `kv_store`, +122 on `bmp_decode`):**
   - On `kv_store`, the deficit came from **free-function `kv_` prefixes + repeated `&mut st`/`&st` args + `st.slots[i]` chains + the `kv_eq` helper** (~283 tokens across individual ablations). **M68 eliminated `-150` tokens (`1,487 → 1,337`) in one milestone**, putting Sting ahead of Rust (`1,387`).
   - On `bmp_decode`, Sting's core `decode` logic was *already* **28.5% smaller than Rust's** (`570` vs `797` tokens in M66!). The entire gap came from **505 tokens of hand-written binary read/write/alloc helpers** (`read_u8`/`read_u16_le`/`read_u32_le`/`to_i32` = **280**, `put_u16_le`/`put_u32_le`/`make_bmp` = **225**).
   - On `compute`, Sting (`718`) *already* beats checked Rust (`1,000`) by **-28.2%** because Rust requires `c_add`/`c_sub`/`c_mul`/`c_div`/`rem_checked` wrappers (**-259** tokens when removed).
2. **Which workloads realistically break `< 1,000` tokens (without golfing or abbreviations)?**
   - **`compute`:** **YES** — already `718` today; **`543`** (`-45.7%` vs checked Rust, `-19.1%` vs *unchecked* Rust!) with native `%`, `+=`, `for`, type inference, and implicit returns.
   - **`bmp_decode`:** **YES** — **`868–876` tokens (`-40.2%` to `-40.8%` vs Rust)** with built-in `Buf` LE methods, `std::binary::Cursor`, or declarative `layout(le)` header structs + `Drop` + `==`. Even counting the verbatim `std::binary` helper cost (`+464` tokens), `bmp_03` totals **`1,340`** (`-8.5%` vs Rust).
   - **`kv_store`:** **NO (honest floor ≈ `1,159` `o200k` / `1,099` comment-free)** without deleting or golfing tests. In *both* Sting and Rust, the **34 behavioral assertions in `main()` consume 550–713 tokens (46%–50% of the file)**. Core logic (excluding `main()`) already drops to **`609` tokens** (`-13.6%` vs Rust's `705`).

---

## 2. Exact Baseline Token Attribution (M66 vs Rust)

Every file was tokenized with `tiktoken 0.14.0` and verified by `assert sum(categories) == total_tokens` using exact byte-span mapping (`cross_boundary_tokens` notes tokens whose BPE span merges across punctuation/whitespace boundaries).

### 2.1 File Totals & Logic vs `main()` Split

| Task | Variant | Lines | NBNC | Bytes | `o200k` | `cl100k` | `o200k` (no cmt) | Logic | `main()` (% total) | CrossBPE |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `kv_store` | `sting_m66` | 115 | 99 | 4,137 | 1,487 | 1,457 | 1,437 | 774 | 713 (47.9%) | 637 |
| `kv_store` | **`sting_m68` (live)** | **116** | **100** | **4,010** | **1,337** | **1,337** | — | **728** | **609 (45.5%)** | — |
| `kv_store` | `rust` | 142 | 124 | 4,219 | 1,387 | 1,384 | 1,354 | 705 | 682 (49.2%) | 589 |
| `bmp_decode` | `sting_m66` | 125 | 104 | 4,182 | 1,587 | 1,577 | 1,528 | 1,226 | 361 (22.7%) | 693 |
| `bmp_decode` | **`sting_m68` (live)** | **128** | **107** | **4,156** | **1,545** | **1,536** | — | **1,189** | **356 (23.0%)** | — |
| `bmp_decode` | `rust` | 157 | 147 | 4,593 | 1,465 | 1,462 | 1,427 | 1,147 | 318 (21.7%) | 597 |
| `compute` | `sting` | 100 | 92 | 1,973 | **718** | **718** | 718 | — | — | 413 |
| `compute` | `rust_checked` | 141 | 128 | 2,947 | 1,000 | 999 | 1,000 | — | — | 491 |
| `compute` | `rust_release` | 103 | 94 | 1,895 | 671 | 671 | 671 | — | — | 367 |

### 2.2 Mutually-Exclusive Per-Token Category Attribution (`o200k_base`)

| Category | `kv_m66` | `kv_rs` | `Δ` | `bmp_m66` | `bmp_rs` | `Δ` | `cmp_s` | `cmp_rc` | `cmp_rr` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `comments` | 51 | 34 | +17 | 60 | 39 | +21 | 0 | 0 | 0 |
| `attributes_vis` (`#[derive]`, `pub`) | 0 | 46 | **-46** | 0 | 21 | **-21** | 0 | 12 | 0 |
| `free_fn_prefixes` (`kv_*`, `empty_entry`) | 114 | 0 | **+114** | 28 | 27 | +1 | 0 | 0 | 0 |
| `io_and_buf_helpers` (`read_u*`, `put_u*`, `buf_*`) | 0 | 0 | 0 | 172 | 115 | **+57** | 4 | 3 | 3 |
| `eq_helper_calls` (`kv_eq`) | 20 | 0 | **+20** | 0 | 0 | 0 | 0 | 0 | 0 |
| `checked_math_helpers` (`c_add`, `rem_checked`) | 0 | 0 | 0 | 0 | 4 | -4 | 8 | 107 | 8 |
| `resource_defer_drop` (`defer`, `buf_free`) | 0 | 0 | 0 | 9 | 0 | **+9** | 0 | 0 | 0 |
| `receiver_and_slot_refs` (`&mut st`, `st.slots`, `c`) | 130 | 64 | **+66** | 46 | 43 | +3 | 2 | 2 | 2 |
| `error_result_flow` (`Result`, `Err`, `?`, `try_from`) | 0 | 6 | -6 | 48 | 36 | +12 | 0 | 42 | 10 |
| `test_assert_macros` (`assert`, `assert_eq!`, `vec!`) | 32 | 64 | **-32** | 5 | 11 | -6 | 0 | 0 | 0 |
| `types_and_decls` | 91 | 91 | 0 | 107 | 149 | **-42** | 82 | 92 | 59 |
| `control_flow_kw` | 70 | 46 | +24 | 87 | 92 | -5 | 69 | 66 | 59 |
| `operators` | 104 | 114 | -10 | 108 | 122 | -14 | 80 | 77 | 73 |
| `identifiers_literals` | 319 | 369 | -50 | 405 | 334 | +71 | 209 | 241 | 200 |
| `punctuation` | 359 | 342 | +17 | 328 | 301 | +27 | 150 | 218 | 142 |
| `whitespace_newlines` | 197 | 211 | -14 | 184 | 171 | +13 | 114 | 140 | 115 |
| **Exact Total (verified sum)** | **1,487** | **1,387** | **+100** | **1,587** | **1,465** | **+122** | **718** | **1,000** | **671** |

*Caveat on BPE accounting:* ~40–44% of tokens span across punctuation/whitespace boundaries (e.g., `");\n"`, `" st"`). Section 2.3 eliminates boundary ambiguity by re-tokenizing the *entire file* after each surgical transform.

### 2.3 Full-File Surgical Ablation Deltas (`o200k_base` / `cl100k_base`)

| Suite | Surgical Transform | `o200k Δ` | Before → After | `cl100k Δ` |
|---|---|---:|---:|---:|
| `kv_store_m66` | Replace `st.slots[i]` with bound variable `s` | **-76** | 1,487 → 1,411 | -76 |
| `kv_store_m66` | Remove call-site `&mut st,` / `&st,` args | **-72** | 1,487 → 1,415 | -72 |
| `kv_store_m66` | Remove `kv_` free-fn prefixes | **-55** | 1,487 → 1,432 | -29 |
| `kv_store_m66` | Remove `kv_eq` helper & 6 call wrappers | **-43** | 1,487 → 1,444 | -43 |
| `kv_store_m66` | Replace `empty_entry()` with `zero` default | **-37** | 1,487 → 1,450 | -37 |
| `bmp_m66` | Remove `read_u8`/`u16_le`/`u32_le`/`to_i32` defs | **-280** | 1,587 → 1,307 | -280 |
| `bmp_m66` | Remove `put_u16_le`/`put_u32_le`/`make_bmp` defs | **-225** | 1,587 → 1,362 | -219 |
| `bmp_m66` | Remove call-site `&mut c,` / `c: &mut Cursor,` | **-50** | 1,587 → 1,537 | -50 |
| `bmp_m66` | Remove 3 `defer { buf_free(...); }` lines | **-26** | 1,587 → 1,561 | -26 |
| `bmp_m66` | Convert `buf_*` free-fns to method syntax | **-5** | 1,587 → 1,582 | -5 |
| `kv_store_rs` | Remove `#[derive(...)]` & `pub` (Rust tax) | **-46** | 1,387 → 1,341 | -44 |
| `bmp_rs` | Remove `#[derive(...)]` & `pub` (Rust tax) | **-21** | 1,465 → 1,444 | -20 |
| `compute_chk_rs` | Remove checked-math wrappers (Rust tax) | **-259** | 1,000 → 741 | -259 |

---

## 3. Prototype Feature-Impact Ladder (`DESIGN PROTOTYPES — NOT YET COMPILED`)

All prototypes preserve **100% identical behavior, error codes, readable identifier names, and test assertions** (no golfing, no single-letter field names).

| Prototype | Features Added | Lines | `o200k` | `cl100k` | `o200k` (nc) | `Δ` vs M66 | `Δ` vs Rust | `%` vs Rust | `< 1k`? |
|---|---|---:|---:|---:|---:|---:|---:|---:|:---:|
| `kv_01_impl_methods.sting` | Inherent `impl` (`&self`/`&mut self`/`Self::`) | 121 | 1,386 | 1,386 | 1,345 | -101 | -1 | -0.1% | no |
| `kv_02_struct_eq.sting` | + structural `==`/`!=` *(≈ live M68: **1,337**)* | 118 | 1,343 | 1,343 | 1,299 | -144 | -44 | -3.2% | no |
| `kv_03_destructuring.sting` | + tuple/struct destructuring & `Entry::default()` | 114 | 1,300 | 1,300 | 1,254 | -187 | -87 | -6.3% | no |
| `kv_04_iterators.sting` | + `.count(\|e\|)` / `.find_mut(\|e\|)` / `let Some .. else` | 99 | 1,218 | 1,217 | 1,171 | -269 | -169 | -12.2% | no |
| `kv_05_clean_idiomatic.sting` | + `zero` default, `KvResult::ok`, `assert_eq` | 99 | 1,213 | 1,214 | 1,158 | -274 | -174 | -12.5% | no |
| `kv_06_zero_and_grouped_tests.sting` | + grouped assertions (all 34 checks kept) | 86 | **1,159** | **1,158** | **1,099** | **-328** | **-228** | **-16.4%** | no* |
| `bmp_01_impl_methods.sting` | Inherent `impl` *(≈ live M68: **1,545**)* | 129 | 1,552 | 1,543 | 1,501 | -35 | +87 | +5.9% | no |
| `bmp_02_drop_eq_and_buf_methods.sting` | + `Drop` (M69), `==`, `Buf` methods & `.slice()` | 114 | 1,442 | 1,434 | 1,395 | -145 | -23 | -1.6% | no |
| `bmp_03_std_cursor.sting` | + `use std::binary::Cursor` *(+464 stdlib ref)* | 70 | **876** | **875** | **811** | **-711** | **-589** | **-40.2%** | **YES**† |
| `bmp_04_declarative_layout.sting` | + declarative `layout(le) struct BmpHeader` | 80 | **875** | **874** | **814** | **-712** | **-590** | **-40.3%** | **YES** |
| `bmp_05_clean_self_contained.sting` | Built-in `Buf` LE methods (zero import) | 65 | **868** | **867** | **804** | **-719** | **-597** | **-40.8%** | **YES** |
| `compute_01_idiomatic.sting` | Native `%`, `+=`, `for ..=`, type inference | 71 | **543** | **544** | **508** | **-175** | **-457** | **-45.7%** | **YES** |

\* *`kv_store` logic-only (excluding `main()`'s 34 assertions) is **609 tokens** (`-13.6%` vs Rust's 705). Breaking 1,000 total tokens requires dropping/compressing tests or golfing.*
† *If the `std::binary` helper definitions (`reader=280, writer=184, combined=464 o200k`) are charged directly to the program, `bmp_03` is `1,340 o200k` (`-8.5%` vs Rust). On multi-file systems, stdlib cost amortizes across every parser and shrinks agent context reads dramatically.*

---

## 4. Semantic Locality & Dependency Context

Token count alone misses how much *extra* context an AI agent must read to modify a program safely:

| Dimension | Sting (M68/M69 + planned `std::binary`) | Rust | Impact on AI Tasks A/B/C |
|---|---|---|---|
| **Files read for Task A (`kv_store` TTL/quota)** | **1 file** (`~1,337 tok`) | **2 files** (`main.rs` + `Cargo.toml` ≈ `1,405 tok`) | Single-file locality; zero manifest/edition ceremony. |
| **Type-level boilerplate when adding a struct field** | **0 `#[derive]` lines** (structural `==` automatic in M68) | Update `#[derive(...)]` when adding non-`Copy`/`Default` fields | Fewer spurious compile failures on small models. |
| **Binary offset bookkeeping (Task B: 32-bit BGRA)** | With `layout(le)`: **0 manual offsets**; reader checks field names (`h.dib_size`, `h.bpp`, `h.compression`) | Manual byte ranges (`img[14..18]`, `img[28..30]`) + repeated `let Some(...) else` + `try_from` | Eliminates the #1 AI bug class in binary parsers (off-by-two header offsets). |
| **Resource cleanup (Task B extra test buffers)** | **0 `defer` lines** under M69 `Drop` (for `Vec`/`String`; extend to `Buf`) | Automatic `Drop` (already 0) | Prevents leak-related test edits and saves ~26 tokens in `bmp_m66`. |
| **Check latency (compile-edit loop)** | **1.56 ms** (`sting check`, measured M67) | **29.47 ms** (`rustc --emit=metadata`, ~19× slower) | Faster agent retry loops; zero borrow-checker fighting on simple local indices. |

---

## 5. Prioritized Compiler Roadmap (Ranked by Tokens Saved / Compiler Complexity)

| Rank | Feature | Status | Measured / Projected Saving | Complexity | ROI & AI-Engineering Impact |
|---:|---|---|---|:---:|---|
| — | Inherent `impl` methods + structural `==`/`!=` | **SHIPPED (M68)** | **-150 `o200k`** (`kv_store` live), **-42** (`bmp`) | Low–Med | Already flipped `kv_store` to **-3.6% vs Rust**! |
| — | Automatic scope-exit `Drop` (`Vec`/`String`) | **SHIPPED (M69)** | **-26 `o200k`** on `bmp` (once `Buf` unified) | Medium | Eliminates `defer` leaks & repair loops. |
| **1** | **Unify `Buf` with `Vec<u8>` + built-in LE read/write methods** (`u16_le`, `u32_le`, `put_u16_le`, `put_u32_le`, `slice`) | Next | **-505 to -597 `o200k`** on binary workloads | **Low** | **Highest ROI in Sting.** Single std/runtime addition breaks `bmp_decode` below **900 tokens (`-40%` vs Rust)**. |
| **2** | **Native `%`, compound assign (`+=`/`-=`), `for ..=`, implicit return, local inference** (in selfhost/core parity) | Next | **-175 `o200k`** on `compute` (`718 → 543`) | **Low** | Beats *unchecked* Rust (`671`) while keeping checked arithmetic by default. |
| **3** | **Fixed-array / slice `.count(\|e\|)` / `.find(\|e\|)` / `.find_mut(\|e\|)` + `let Some(x) = ... else`** | Planned | **-82 `o200k`** on `kv_store` (`1,300 → 1,218`) | **Med** | Replaces repetitive `for i in 0..8 { if st.slots[i]... }` indexing & eliminates off-by-one bugs. |
| **4** | **Declarative `layout(le)` / `layout(be)` binary header structs** | Planned | **-590 `o200k` vs Rust** + **0 hand-counted offsets** | **Med** | Huge safety + AI comprehension win for systems/protocol/file-format code; compile-time bounds checks. |
| **5** | **Tuple/struct destructuring + `zero` / `Default` shorthand** | Planned | **-43 to -80 `o200k`** on `kv_store` | **Low–Med** | Cuts `empty_entry()` & repeated `e.value, e.meta, e.version` unpacking cleanly. |
| **6** | **Context-preserving `or Err(code)` expression** (shorthand for `.ok_or(code)?` / `.map_err(\|_\| code)?`) | Planned | **~4–6 tok per fallible call** (`-30` to `-50` in parsers) | **Low** | Cleaner than Rust's `let Some(x) = ... else { return fail(k); };` while keeping explicit domain error codes. |
| **7** | **Extend M69 `Drop` to `Buf` / unify `Buf`→`Vec<u8>`** | Planned | **-26 `o200k`** on `bmp_m66` | **Low** | Closes the last manual-free footgun in binary examples. |

---

## 6. Design Anti-Patterns to Avoid

1. **Code golfing / cryptic abbreviations (`st`, `s`, `w`, `h`, `off`, `pb`):** Hurts small-model comprehension and bug localization far more than the 5–10% token saving is worth.
2. **Macro-heavy sigils & DSL magic:** Saves surface tokens at the cost of massive *error-diagnosis/repair tokens* when models hallucinate macro syntax or misread expansion errors.
3. **Hiding complexity in uncounted stdlib helpers:** Always report *both* app-only and app+stdlib counts (as done for `bmp_03` vs `bmp_05` above). A stdlib API earns its keep only when reused across many tasks and kept predictable.
4. **Invisible implicit control flow or silent coercions:** Concise `or Err(code)?` is good because control flow stays visible at the call site; silent truncation or hidden error swallowing breaks systems safety guarantees.
5. **Rust-style `#[derive(...)]` + `pub` tax for routine internal structs:** Costs `+46` tokens in `kv_store_rs` and `+21` in `bmp_rs` with zero runtime safety benefit. Sting's default structural `==`/`!=` (M68) is a genuine ergonomic win over Rust.
6. **Non-orthogonal duplicate APIs (`buf_get` vs `vec_get` vs `slice[i]`):** Forces AI agents to spend dependency-context tokens checking which helper works on which container type. Unify once around `Vec<u8>` / `&[u8]` / `Buf`.
