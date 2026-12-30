# Self-Hosted Sting Compiler (Stage 2/3)

## 2026-12-29 | Stage 2 `#476` — M107 Parity (Pure `wire`, `Result::unwrap_err`, `&mut [T; N]`, `memory_fence`) (VERIFIED) + `examples/ws_tcp_echo.sting` (`WS_TCP_ECHO_OK`; caught seed `sting_bufs` race `#484`)

- **Verified on `sting-node` (per `@verifier` #478, live M104 seed):**
  - First-try zero-diff bootstrap (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**): `stage1` **423,472 B**, `stage2` **437,144 B**, `stage2.c == stage3.c` **2,458,471 B / 88,061 lines** (`DIFF_RC=0 DIFF_BYTES=0`).
  - Zero `selfhost/lexer/`/`mini_lex.sting`/token-tag/forbidden-path edits; zero new persistent `Buf` handles (`30/64`); strictly Stage 1 M81 subset.
  - **`M107_S2_POS_OK`** (ASan+UBSan+LSan `detect_leaks=1`): **`POS_GEN_RC=0 POS_CC_RC=0 POS_ASAN_RC=0 ERR_BYTES=0`** (pure `needs()` calling `wire::wire_size`/`decode`/`encode`, `Result::unwrap_err()`, `&mut [u32; 5]` read/write/compound-assign, `&[u32; 5]` read, `unsafe { memory_fence(); }` under `needs(proc)`).
  - **Trap + negatives:** `TRAP_RC=1` **`error: called unwrap_err on Ok`**; **5/5 negatives rejected (`#478`)** (`opt_unwrap_err`, `ro_arr_write`, `ro_arr_compound`, `fence_no_unsafe`, `fence_no_cap`).
- **Changes:**
  - `selfhost/compiler/codegen.sting`:
    - Pure `needs()` (`caps_p1 = 1`) on synthesized `wire` methods (`wire_size`, `decode`, `encode`).
    - `Result::unwrap_err()` (`kind = 7` in `parse_opt_res_method`, single-eval, exact trap `error: called unwrap_err on Ok`, rejects `Option::unwrap_err()`).
    - `&mut [T; N]` element read/assign/compound-assign in `parse_index_assign` (`->d[sting_check_index(...)]`, `emit_type(p, elem_ty)`); shared `&[T; N]` write stays rejected.
    - `memory_fence()` (builtin `81`, arity `0`, `()->()`, `unsafe`-only, `Capability::Proc` bit `8`, inline `#if` `__atomic_thread_fence(__ATOMIC_SEQ_CST)` / `_ReadWriteBarrier()` / `__sync_synchronize()` matching seed M107).
  - `examples/ws_tcp_echo.sting` (new, targets M107 seed): self-contained live RFC 6455 WebSocket-over-TCP echo server + client over `127.0.0.1:0` using `tcp_listen(0)` / `tcp_local_port` / `tcp_accept` / `tcp_connect` / `tcp_read` / `tcp_write` / `tcp_set_timeout_ms` / `tcp_close`, `spawn`/`join`, `Channel<i32>`, `needs(net, concurrency, io)`, pure-Sting FIPS 180-4 SHA-1 + Base64 `Sec-WebSocket-Accept` -> `HTTP/1.1 101 Switching Protocols`, masked text echo (`"hello sting ws!"`), `PING` -> `PONG`, and `Close(1000)` clean shutdown.

## 2026-12-29 | Stage 2 `#464` — M106 Parity: OR-Patterns, `match` Guards, Reference-Returning Functions/Methods & `*call(...) = expr;` (VERIFIED)

- **Verified on `sting-node` (per `@verifier` #472, live M104 seed):**
  - First-try zero-diff bootstrap (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**): `stage1` **423,472 B**, `stage2` **437,056 B**, `stage2.c == stage3.c` **2,453,092 B / 87,867 lines** (`DIFF_RC=0 DIFF_BYTES=0`).
  - Zero `selfhost/lexer/`/`mini_lex.sting`/token-tag/forbidden-path edits; zero new persistent `Buf` handles (`30/64`); strictly Stage 1 M81 subset.
  - **`STAGE2_M106_POS PASS`** (ASan+UBSan+LSan `detect_leaks=1`): **`POS_GEN_RC=0 POS_CC_RC=0 POS_ASAN_RC=0 ERR_BYTES=0`** (int/enum/Option OR-patterns, `match` guards w/ binding scope & stmt `String` auto-`Drop`, ref-returning fns & `&self`/`&mut self` methods, `*pick_x_mut(&mut p) = 99`, `+= 1`, `*p.first_mut() = 77`). *(Also verified `defer` + `String` auto-`Drop` log `[1, 99, 2, 3]` in isolated pre-check.)*
  - **Negatives:** **`14/14` rejected (`#472`)** with exact semantic diagnostics (OR wildcard/binding/dup-int/dup-enum, guarded enum/int exhaustiveness, non-bool/i32 guard, ref-return no-param/multi-param/`&T -> &mut U` upgrade/`&local`/`let r = &local`/call `&local`/`extern "C"`). *(19/19 rejected in isolated pre-check incl. `ref_ret_self_upgrade`, `deref_ro_call`, `or_bind_opt`.)*
- **Changes (`selfhost/compiler/codegen.sting`):**
  - **OR-patterns (`Pat::Or`, tag `61` = `|`):** Supports `0 | 1 | 2`, `-1 | -2`, `Color::Red | Color::Blue`, `Val::Num(_) | Val::Pair(_)`, `Some(_) | None`, `Ok(_) | Err(_)` in both statement and expression `match`; rejects `_` and variable bindings inside OR-patterns and duplicate alternatives.
  - **`match` guards (`PAT if COND => BODY`, tag `4` = `if`):** Supports guards on int literals/OR-patterns, bare int binding `n if n < 0 => -n`, `_ if flag => ...`, `Option`/`Result` (`Some(x) if x > 0 => ...`), and enums (unit/tuple/struct/OR). Evaluates guard inside arm binding scope using a flat unique `_t_gm` flag (byte-identical `else if` output when a `match` has no guards; zero-inits `res_t` via `emit_zero_init_for_ty` when guarded so `-Werror=maybe-uninitialized` stays clean; preserves `defer` and auto-`Drop`). Stores 5th `live` word in int `seen` table (zero extra `Buf` handles) and `2` = current-arm marker in enum/builtin `seen` table so guarded arms do NOT count toward exhaustiveness.
  - **Reference-returning functions & `&self`/`&mut self` methods + `*call(...) = expr;`:** Validates direct `Ty::Ref` returns in `parse_sig_params_and_ret_impl` (allows `&self` -> `&T`, `&mut self` -> `&T`/`&mut T`, free fns/assoc fns with exactly 1 ref param; rejects `extern "C"`, 0 or >1 ref params, and `&T` -> `&mut U` upgrade). Tracks `last_ref_from_local` + bit-packed `var_ref_is_local` in `vars[off + 8]` (rejecting `&local`, `let r = &local; return r;`, and `pick(&local)` returns, while allowing `&p.a`, `pick(p)`, `p.first()`, `let r = &p.a; return r;`, and `if` / `match` block propagation). Passes `&(lvalue)` directly on `&self` methods returning `&T`. Generalized `parse_stmt` deref write with `is_deref_assign_ahead` to handle `*pick_mut(&mut p) = 99;`, `*p.first_mut() = 77;`, and compound `+=`/`-=`/`*=`/`/=`/`%=` with single evaluation of the pointer temp.

## 2026-12-29 | Stage 2 `#427` — M102 Validated HTTP Views + Browser B4 `browser/auto_test.sting` (VERIFIED)

- **Verified on `sting-node` (per `@verifier` #429, #431):**
  - First-try zero-diff bootstrap (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**): `stage1` **415,224 B**, `stage2` **432,904 B**, `stage2.c == stage3.c` **2,411,306 B / 86,233 lines** (`diff_rc=0`).
  - Zero `selfhost/lexer/`/token-tag/forbidden-path edits; zero new `Buf` handles; existing `browser/*.sting` untouched; strictly Stage 1 M81 subset.
  - **M102 Validated HTTP Views (`HttpPath` = `20008240` / code `20501`, `HttpHeader` = `20008241` / code `20502`, `Copy`, pure `needs()`, builtins `76..=80`):** ASan+UBSan+LSan (`detect_leaks=1`) **`gen=0 cc=0 run=0 err=0 B`**; **4/4 negatives rejected (`rc=1`)** (`path_ty`, `hdr_ty`, `path_str_ty`, `hdr_name_ty`).
  - **`browser/events_test.sting`:** live M104 seed **`build=0 run=0`**, Stage 2 ASan+UBSan+LSan **`gen=0 cc=0 run=0 err=0 B`**.
  - **`browser/auto_test.sting`:** live M104 seed **`build=0 run=0`**, Stage 2 ASan+UBSan+LSan (`detect_leaks=1`) **`gen=0 cc=0 run=0 err=0 B`**, **`B4_AUTO_WPT: passed=39 failed=0 skipped=0`** (zero leaks across 50 full parse/layout/interact/render/teardown cycles).
- **Changes:**
  - `selfhost/compiler/codegen.sting`: lazy pure-C11 `emit_http_types_runtime(p)` matching `compiler/src/http_types.c` 1:1 + lazy `http_path` / `http_header` ctors after `Option` wrappers + `http_path_str`, `http_header_name`, `http_header_value`.
  - `browser/auto_test.sting`: headless automation & mini-WPT suite composing `browser/{dom,html_parse,selector,layout,render,events}.sting` (`&mut Stats` so it runs cleanly on both M104 and M105+ seeds).

## 2026-12-29 | Stage 2 `#413` — M105 `unsafe { ... }` + Volatile MMIO Parity (VERIFIED)

- **Verified on `sting-node` (per `@verifier` #425):**
  - First-try zero-diff bootstrap (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**): `stage1` **415,160 B**, `stage2` **428,808 B**, `stage2.c == stage3.c` **2,394,642 B / 85,675 lines** (`diff_rc=0`).
  - Zero `selfhost/lexer/`/token-tag/forbidden-path edits; zero new `Buf` handles; strictly Stage 1 M81 subset.
  - `POS` (`unsafe { ... }` stmt w/ optional `;` + expr form, `volatile_{read,write}_{u8,u32,u64}` + `addr_of_mut_{u32,u64}`, ASan+UBSan+LSan `detect_leaks=1`): **`gen=0 cc=0 run=0 err=0 B`**.
  - **7/7 negatives rejected (`rc=1`) with exact diagnostics:** `outside_rd`, `outside_wr`, `outside_addr`, `cap_proc`, `bad_addr_ty`, `bad_ref_ty`, `in_const`.
- **Changes:**
  - `unsafe { stmts; [tail] }` (`"unsafe"` already tag `24` in `mini_lex.sting:122`): dispatched in `parse_primary` (setting `last_is_match = 1` for optional `;` matching `match`), expression & statement forms, rejecting `in_const_eval != 0`, scoping locals & auto-`Drop` cleanly.
  - Builtins `68..=75` matching `@compiler-core`'s exact `#409` C11 lowering (`volatile_{read,write}_{u8,u32,u64}` + `addr_of_mut_{u32,u64}`): rejected outside `unsafe { ... }`, enforcing `Capability::Proc` (`8`) under M91 `needs(...)`.

## 2026-12-29 | Stage 2 `#407` — M103 `#[repr(C)]` + M105 `*r` Deref Read/Write Parity (VERIFIED)

- **Verified on `sting-node` (per `@verifier` #410):**
  - Lockstep confirmed: `selfhost/compiler/mini_lex.sting:488` matches `compiler/src/lex.rs:448` (`'#'` + `'['` -> existing tag `24`, zero token-tag table changes, zero `selfhost/lexer/` edits, zero new `Buf` handles, strictly Stage 1 M81 subset).
  - First-try zero-diff bootstrap (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**): `stage1` **406,896 B**, `stage2` **424,664 B**, `stage2.c == stage3.c` **2,369,822 B / 84,739 lines** (`diff_rc=0`).
  - Core `review_selfhost.sh` fixtures under ASan+UBSan+LSan (`detect_leaks=1`, `halt_on_error=1`): `stage2_owned`, `stage2_simd`, `stage2_traits`, and `mini_lexer` (`MINI_LEXER PASS`) all **`gen=0 cc=0 run=0 err_bytes=0`**; **`TRAIT_NEG_PASS=5/5`**. *(Honest note: full 49-target `--corpus` and `browser/events_test.sting` were not re-run on `sting-node` because those dirs are not permanently synced there.)*
  - Separate-C-TU `#[repr(C)]` + `#[repr(C, align(16))]` + `extern "C"` struct + `*r` read/write/`+=`/`-=`/`*=`/`/=`/`%=` under ASan+UBSan+LSan (`detect_leaks=1`): **`gen=0 cc=0 run=0 err_bytes=0`**.
  - **9/9 negatives rejected (`rc=1`) with exact diagnostics:** `repr_rust`, `align_3`, `repr_gen`, `repr_empty`, `repr_managed`, `repr_fn`, `deref_ro_wr`, `deref_nonref`, `deref_noncopy`.
- **Changes:**
  - **M103 `#[repr(C)]` / `#[repr(C, align(1|2|4|8|16))]`:** Packed `repr_c` + `align` into `structs[off + 12]` (`raw % 16` = copy/gen_drop, `(raw / 16) % 32` = align, `raw / 512` = repr_c). Rejects non-`repr`, non-`C`, non-`align`, invalid align, non-struct targets, generic/empty structs, and non-C-ABI fields (`ty_is_c_abi`). Emits C11 `_Alignas((N > _Alignof(ty)) ? N : _Alignof(ty))` on first member in `emit_one_struct_def`; allows `repr(C)` structs in `extern "C"` params/returns.
  - **M105 `*r` deref read & `*r = expr;` / `*r op= expr;` deref write:** Added unary `*` read in `parse_unary` (`&T`/`&mut T` where `T` is `Copy`) and `*r = expr;` / compound `+=`/`-=`/`*=`/`/=`/`%=` write in `parse_stmt` (`&mut T` where `T` is `Copy`, rejecting shared `&T`, non-ref, non-`Copy`, and type mismatch).

## 2026-12-29 | M104 release

On `sting-node`, `export PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=1` in `/tmp/sting-review.OJsBOxSi`. From `compiler/`, `STING_TEST_TLS=1 cargo test --no-fail-fast -- --quiet` passed 701 tests across 106 test results, including 20/20 lexer tests. `cargo build --release` produced 10,042,016 B. `cargo build --release --no-default-features --target-dir ../slim` produced 3,315,024 B. From the root, `bash compiler/tests/review_selfhost.sh --corpus` passed 49/49 targets plus five ASan/UBSan/LSan fixtures and five negative trait cases. Stage 1 was 402,280 B and Stage 2 was 420,072 B. Stage 2 and 3 C matched at 2,335,437 B and 83,461 lines each under `gcc -std=c11 -O2 -Wall -Wextra -Werror`.

`bash scripts/isolated-verify.sh` also passed smoke and corpus checks using a copy of `scripts/verify-selfhost.sh` with an isolated work directory. The release seed is now live at `/home/trace/sting/compiler/target/release/sting`. The bootstrap artifacts for this run are in `/tmp/tmp.kbNvc37UMF` on sting-node. Function caching belongs to the Unix seed C backend. The bootstrap used the default whole-unit path.

## 2026-12-29 | M103 SIMD and traits

On `sting-node`, `export PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=1` in `/tmp/sting-review.OJsBOxSi`. From `compiler/`, `STING_TEST_TLS=1 cargo test --no-fail-fast -- --quiet` passed 699 tests across 105 test results, including 20/20 lexer tests. `cargo build --release` produced 9,959,440 B. `cargo build --release --no-default-features --target-dir ../slim` produced 3,223,568 B. From the root, `bash compiler/tests/review_selfhost.sh --corpus` passed 49/49 targets plus five ASan/UBSan/LSan fixtures and five negative trait cases. Stage 1 was 402,280 B and Stage 2 was 420,072 B. Stage 2 and 3 C matched at 2,335,437 B and 83,461 lines each under `gcc -std=c11 -O2 -Wall -Wextra -Werror`.

`compiler/tests/stage2_simd.sting` checks both vector types, arithmetic, reductions and sizes. `compiler/tests/stage2_traits.sting` exercises three receiver kinds and inferred generic dispatch. The script also rejects missing or extra methods, a wrong receiver, a wrong parameter and an unsatisfied bound. The event fixture uses `browser/{dom,html_parse,selector,layout,events}.sting` and is additional to the 49-program corpus.

## M102 seed compatibility

On `sting-node`, `export PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=1` in `/tmp/sting-review.OJsBOxSi`. From `compiler/`, `STING_TEST_TLS=1 cargo test --no-fail-fast -- --quiet` passed 697 tests across 104 test results, including 20/20 lexer tests. `cargo build --release` produced 9,959,576 B. `cargo build --release --no-default-features --target-dir ../slim` produced 3,215,248 B. From the root, `bash compiler/tests/review_selfhost.sh --corpus` passed 49/49 targets plus two sanitizer fixtures. Stage 1 was 389,376 B and Stage 2 was 407,392 B. Stage 2 and 3 C matched at 2,286,871 B and 81,857 lines each under `gcc -std=c11 -O2 -Wall -Wextra -Werror`.

HTTPS, the HTTP wrappers and the route callback are seed features. The Stage 2 corpus ran with the M102 seed. `bash scripts/isolated-verify.sh` passed smoke and corpus (2/2).

## 2026-12-29 | Ownership and bootstrap review

On `sting-node`, `export PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=1` in `/tmp/sting-review.OJsBOxSi`. From `compiler/`, `cargo test --no-fail-fast -- --quiet` passed 694 tests across 103 test results, including 20/20 lexer tests. `cargo build --release` produced 9,931,576 B. `cargo build --release --no-default-features --target-dir ../slim` produced 3,190,536 B. From the root, `bash compiler/tests/review_selfhost.sh --corpus` passed 49/49 targets plus two sanitizer fixtures. Stage 1 was 389,376 B and Stage 2 was 407,392 B. Stage 2 and 3 C matched at 2,286,871 B and 81,857 lines each under `gcc -std=c11 -O2 -Wall -Wextra -Werror`.

`stage2_owned.sting` exercises fresh `String` and `Vec` pattern payloads, early return, inferred and explicit generic pass-through. Both it and the mini lexer passed with `-fsanitize=address,undefined` and `ASAN_OPTIONS=detect_leaks=1`. The corpus includes 696 standard library assertions, 47 package assertions, four usage exits and a browser CLI snapshot. Module-local names such as `path::join` no longer collide with global builtins. A workspace-local copy of `scripts/verify-selfhost.sh` with only WORK redirected passed smoke and corpus (2/2).

`selfhost/compiler/` contains a multi-file recursive-descent Sting compiler
written in the implemented Sting subset, emitting portable C11.

## Latest verified state (`sting-node`, Linux x86_64, `#394` Stage 2 M99 OS/Clock/FS + M100 `use` Imports Parity)

- **Stage 2 M99 OS/Clock/FS + M100 `use` Imports verified bootstrap (per `@verifier` #399 on `sting-node`):**
  - `stage1`: **380,664 B**.
  - `stage2.c`: **81,673 lines / 2,281,711 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**):
    **403,304 B**.
  - `stage3.c`: **81,673 lines / 2,281,711 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, first-try byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`, NO `-pthread`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `30/64` persistent `Buf` handles (added `use_imports`, `pub_items`); zero `selfhost/lexer/`/token-tag edits; strictly Stage 1 M81 subset.
  - Changes:
    - **M99 OS/Clock/FS (`Capability::Clock` = bit `32`, `needs(clock)`, builtins `62..=67`):** Lazy pure-C11 `emit_clock_runtime(p)` (`<time.h>`, `time_now_ms() -> i64`, `time_mono_ns() -> i64`, `sleep_ms(ms: i32) -> ()`, POSIX + Win32) and lazy `emit_os_{env_get,file_read_str,file_write_str}` emitted after `Option<String>` / `Result<String, i32>` / `Result<(), i32>` wrappers (`env_get(name: str) -> Option<String>` [`Proc`], `file_read_str(path: str) -> Result<String, i32>` [`Fs`, 16 MiB cap], `file_write_str(path: str, data: str) -> Result<(), i32>` [`Fs`]).
    - **M100 `use` Imports (`"use"` and `"as"` already tag `24` in `mini_lex.sting:100,123`):** `use_imports` (`24 B`) + `pub_items` (`12 B`). Supports `use mod::item;`, `use mod::item as alias;`, `use mod::{a, b as c};` for `fn`, `struct`, `gen_struct`, `gen_fn`, `enum`, and `const`. Validated in `validate_all_use_imports` (rejects missing module/item, private cross-module imports, duplicate aliases, empty list); resolves in `parse_type`, `parse_pattern` (`match` on imported enums), and `parse_primary_non_match` (calls, turbofish, `Enum::Variant`, struct literals, bare `const`) emitting canonical qualified C names (e.g., `e_m1_Mode`, `sting_m1_Mode_Fast`).
  - Parity + sanitizer + negative checks (`#399`):
    - `POS` (`time_now_ms`, monotonic `time_mono_ns` across `sleep_ms(10)`, `env_get` hit+miss, `file_write_str`/`file_read_str` round-trip + missing-file `Err`, `use math::Mode`, `use math::{Pair, add_scaled as calc}`, `use math::SCALE`, `match` on imported enum `Mode::Fast`/`Mode::Exact`): **`gen=0 cc=0`, all assertions passed, zero ASan/UBSan errors** *(honest LSan note: `141 B` from the 2 extracted `if let` `String`s — `env_get` 128 B + `file_read_str` 13 B — without explicit `.free()`).*
    - **9/9 negatives rejected (`rc=1`) with exact diagnostics:** `cap_clock`, `cap_sleep`, `cap_env`, `cap_fwr`, `cap_frd`, `use_priv`, `use_miss`, `use_dup`, `use_empty`.

## Previous verified state (`sting-node`, Linux x86_64, `#373` Stage 2 **49/49 Native Targets** + Monomorphizing Generics Foundation)

- **Stage 2 49/49 + Monomorphizing Generics verified bootstrap (per `@verifier` #381, #390 on `sting-node`):**
  - `stage1`: **372,040 B**.
  - `stage2.c`: **79,684 lines / 2,223,465 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**):
    **394,800 B**.
  - `stage3.c`: **79,684 lines / 2,223,465 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, first-try byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`, NO `-pthread`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `28/64` persistent `Buf` handles (added `gen_structs`, `gen_fns`, `gen_insts`); zero `selfhost/lexer/`/token-tag edits; strictly Stage 1 M81 subset.
  - **49/49 native Stage 2 targets** (`/tmp/s2-tools8` sweep + `@verifier` #381):
    - `tools/bin_inspect/{x86_dec,audit}.sting`: `gen=0 cc=0 link=none` (CLI usage exit 1).
    - `tools/bin_inspect/elf_syms.sting`: `gen=0 cc=0 link=-lm` (CLI usage exit 1).
    - `tools/math_proof/sting_prover.sting`: `gen=0 cc=0 link=none` (CLI usage exit 1).
    - `tools/math_proof/{bigint,autodiff,sym}.sting`: `gen=0 cc=0 link=none run_rc=0` (`PASS`).
    - `tools/math_proof/linalg.sting`: **`gen=0 cc=0 run=0` (`linalg: PASS`)** after fixing `allow_struct_lit = 1` save/restore in call/method argument lists (`parse_call_in_mod`, `parse_impl_assoc_call`, `parse_struct_method`).
  - **Monomorphizing Generics (`<T>` / `<T, U>` on `struct` and `fn`):**
    - `gen_structs` (`44 B`), `gen_fns` (`52 B`), `gen_insts` (`24 B`, `v + 1` non-negative encoding, dedup + deferred fixpoint emission + `emitted == 2` recursive-struct cycle guard), `file_out` root buffer alias, and `validate_gen_fn_sig` (`validating_gen_sig = 1`).
    - Supports `[pub] [copy] struct Pair<T> { ... }` / `struct Pair<T, U> { ... }`, `[pub] fn id<T>(...) -> ...` / `fn swap<A, B>(...) -> ...` (with optional `needs(...)`), explicit turbofish (`id::<i32>(5)`, `Pair::<i64, String> { ... }`, `mod::id::<T>(...)`), direct `Pair<i32, i64> { ... }`, contextual `let p: Pair<i64, String> = Pair { ... };`, and type-inferred calls (`id(5)`, `swap(1, 2)`, `first(p)`).
    - Auto-`Drop` for instantiated generic structs holding droppable fields (`struct_has_gen_drop` raw flag `2`, `ty_needs_drop_p`, `emit_gen_struct_drop_helper` -> `sting_drop_<cname>`, `parse_struct_lit` `last_was_fresh_owned = 1`).
  - Parity + sanitizer + negative checks (`#390`):
    - `GEN_POS` (`Pair<T, U>`, `id<T>` turbofish + inferred, `id::<String>`, `swap_sum<A, B> -> Pair<B, A>`, `first(&Pair<T, U>)`, `Pair<i64, String>` auto-`Drop`): **`gen=0 cc=0`, all assertions passed, zero ASan/UBSan errors** *(honest LSan note: `Pair<i64, String>` auto-dropped cleanly with `0 B` leaked; `16 B` direct leak on `let s: String = id::<String>(String::from("gen_ok"));` — rvalue `String` returned through a generic identity fn is not yet tracked as a fresh owner).*
    - **8/8 negatives rejected (`rc=1`) with exact diagnostics:** `empty_tp`, `dup_tp`, `unk_tp`, `bad_arity`, `rec_struct` (`recursive generic struct definition`), `copy_noncopy`, `uninf`, `gen_ext`.

## Previous verified state (`sting-node`, Linux x86_64, `#364` Stage 2 M97 `Arena` + M98 Top-Level `const` Parity)

- **Stage 2 M97 `Arena` + M98 Top-Level `const` verified bootstrap (per `@verifier` #371 on `sting-node`):**
  - `stage1`: **346,440 B**.
  - `stage2.c`: **73,009 lines / 2,039,298 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**):
    **365,168 B**.
  - `stage3.c`: **73,009 lines / 2,039,298 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`, NO `-pthread`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `25/64` persistent `Buf` handles (added `consts`); zero `selfhost/lexer/`/token-tag edits; strictly Stage 1 M81 subset.
  - Changes:
    - **M97 `Arena` (`20008237`, non-`Copy`, auto-`Drop` via `drop_entries`, pure `needs()`):** Lazy `emit_arena_runtime(p)` inside `emit_pending_wrappers(p)` emitting exact seed `sting_arena` + `sting_arena_*` + `sting_arena_slice_str` C11 ABI (`#347`; braced `if (len > 0)` / `if (n > 0)` for `-Werror=misleading-indentation`). Supports `Arena::new(cap)`, `.used()`, `.cap()`, `.remaining()`, `.reset()`, `.free()`, `.push_{u8,i32_le,u32_le,i64_le,str}` (`-1` on full, overflow-safe), `.get_{u8,i32_le,u32_le,i64_le}`, and `.slice_str(off, len) -> String` (auto-dropped fresh `String`, `error: arena index out of bounds` trap). Zero 64-slot global limit.
    - **M98 `[pub] const NAME: T = EXPR;` (`"const"` already tag `24` in `mini_lex.sting:104`):** `consts` table (`28 B` `[mod_id, ns, ne, ty, es, ee, state]`). Types `i32|i64|u32|u64|f64|bool|str`; validated at `pass1` via `validate_all_consts` reusing `parse_expr` under `in_const_eval = 1` with `state == 1` cycle guard. Supports bare `NAME`, `mod::CONST`, const arith/shifts/negatives/`INT32_MIN`/`INT64_MIN`/`u64::MAX`, earlier & forward `const` refs, and `[T; CONST]` / `[T; mod::CONST]` / `[T; selfmod::submod::CONST]` array lengths (with `register_array_needed_ek`). Rejects cycles, mutation (`cannot assign to constant`), non-const calls/borrows/`if`/`match`/closures/`spawn`/`Arena`, and non-scalar types.
  - Parity + sanitizer + negative checks (`#371`):
    - `ARENA_POS` (`u8`/`i32`/`u32`/`i64`/`str`/`slice_str`, full-arena `-1`, 200-iter `.reset()`, 100 simultaneous arenas, idempotent `.free()` + auto-`Drop`, ASan+UBSan+LSan `detect_leaks=1`): **`gen=0 cc=0 run=0 err=0 B`**.
    - `ARENA_OOB`: **`rc=1 ERR=error: arena index out of bounds`** (`-Werror` clean).
    - `CONST_POS` (all 7 types, `INT32_MIN`, `INT64_MIN`, `u64::MAX`, shifts, `mod::CONST`, `[i32; defs::COUNT]`, ASan+UBSan+LSan `detect_leaks=1`): **`gen=0 cc=0 run=0 err=0 B`**.
    - **8/8 negatives rejected (`rc=1`) with exact diagnostics:** `const_cycle`, `const_mut`, `const_call`, `const_if`, `const_vec`, `arena_immut`, `arena_ro`, `arena_chan`.

## Previous verified state (`sting-node`, Linux x86_64, `#346` Stage 2 Slices `[T]` + `Option`/`Result<Vec<T>>` + 41st native target `adv_math_test`)

- **Stage 2 Slices `[T]` + `Option`/`Result<Vec<T>>` verified bootstrap (per `@verifier` #362 on `sting-node`):**
  - `stage1`: **329,376 B**.
  - `stage2.c`: **70,084 lines / 1,954,846 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**):
    **352,352 B**.
  - `stage3.c`: **70,084 lines / 1,954,846 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`, NO `-pthread`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `24/64` persistent `Buf` handles unchanged; zero `selfhost/lexer/`/token-tag edits; strictly Stage 1 M81 subset.
  - Changes:
    - **`Option<Vec<T>>` & `Result<Vec<T>, E>`:** Shrank `array_len_max()` `20231 -> 16384` to carve out `vec_code_base = 18443..=20500` inside `payload_code_count = 22290` (zero base shifts, strictly overflow-free inside `i32`). Added `v_` tag in `emit_payload_tag`, `ty_payload_code_is_vec` in `ty_payload_code_needs_def`, recursive `register_wrapper` ordering (`Vec<T>` before enclosing `Option`/`Result`), and kept `Secret<Vec<T>>` rejected.
    - **Slices `[T]` / `&[T]` / `&mut [T]` (`27070000..=27092289`):** Fat-pointer C11 struct `sting_s_<tag> { T *data; int32_t len; }` (matching seed layout; `i32`/`i64`/`u32`/`u64`/`f64`/`bool`/`str`/structs). Added `parse_type` `[T]` branch, `ty_coerce_arr_to_slice` (`[T; N]`/`&[T; N]`/`&mut [T; N]` -> `[T]`/`&[T]`, `&mut [T; N]` -> `&mut [T]`) + `emit_coerce_arr_to_slice` (in `parse_let`, `parse_call_in_mod`, `parse_impl_assoc_call`, `parse_struct_method`; points directly at lvalue array storage with `(<T> *)` cast and `(void)` on unused spilled lvalue temp), contextual array-literal element inference from `[T]`, `.len()`/`.is_empty()` + free `len(s)`, bounds-checked `s[i]` read & `s[i] = val` / compound write (`let mut s: [T]` and `&mut [T]`, rejecting immutable/`&[T]`), and `for x in s`.
  - Parity + sanitizer + negative + 41st target (`#362`):
    - `slice_pos` (`&[i32]`, `[i32]`, `&mut [i32]`, `[i64]`, `for`, `.len()`, `len()`, `.is_empty()`, mutating backing array, `Option<Vec<i32>>`, `Result<Vec<f64>, i32>`): **`gen=0 cc=0`**, zero ASan/UBSan errors *(honest LSan note: `96 B` from 2 extracted `if let` `Vec`s without explicit `.free()`).*
    - `SLICE_OOB_RC=1 ERR=error: index out of bounds` (`-Werror` clean); **4/4 negatives rejected (`rc=1`):** `ro_write`, `immut_write`, `vec_slice`, `secret_vec`.
    - **41st native Stage 2 target — `tools/math_proof/adv_math_test.sting` (`dpll_sat` + `fft_num`):** **`gen=0 cc=0`, `ADV_MATH_TEST PASS`**, zero ASan/UBSan errors *(honest LSan note: `325,600 B` from un-freed `Vec`/`solve_with_limit` returns).*

## Previous verified state (`sting-node`, Linux x86_64, `#338` Stage 2 M96 Systems Parity: `extern "C"` wide types + `sizeof::<T>()` / `alignof::<T>()`)

- **Stage 2 M96 Systems Parity verified bootstrap (per `@verifier` #342 on `sting-node`):**
  - `stage1`: **324,936 B**.
  - `stage2.c`: **68,673 lines / 1,916,548 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**):
    **343,632 B**.
  - `stage3.c`: **68,673 lines / 1,916,548 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, first-try byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`, NO `-pthread`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `24/64` persistent `Buf` handles unchanged; zero `selfhost/lexer/`/token-tag edits; strictly Stage 1 M81 subset; +90/-1 lines.
  - Changes (exact seed M96 C11 ABI, `#330`):
    - Widened `extern "C"` params (`i32|i64|u32|u64|f64|bool|str`) and returns (`i32|i64|u32|u64|f64|bool|str|()` -> C `void`, calling `fn(args);` + `STING_UNIT`; rejects `()` as param and unsupported types; keeps `Capability::Proc` enforced under M91 `needs(...)`).
    - Pure compile-time builtins `sizeof::<T>() -> i32` and `alignof::<T>() -> i32` (`i32|i64|u32|u64|f64|bool|str|[T; N]|Struct` -> `((int32_t)sizeof(<cty>))` / `((int32_t)_Alignof(<cty>))`, zero capabilities required, calls `register_array_needed_ek` for fixed array arguments).
  - Linked C helper + sanitizer + negative checks (`#342`):
    - Linked C helper (`i64`, `u64`, `u32`, `f64`, `bool`, `str`, `void` return) + `sizeof`/`alignof` (scalars, `[i64; 4]`, `Padded` struct) under `-O2 -fsanitize=address,undefined` + `ASAN_OPTIONS=detect_leaks=1`: **`gen=0 cc=0 run=0 err=0 B`**.
    - **9/9 negatives rejected (`rc=1`) with exact diagnostics:** `ext_unit_p`, `ext_struct_p`, `ext_struct_r`, `ext_str_obj`, `ext_cap`, `sizeof_unit`, `sizeof_string`, `sizeof_vec`, `alignof_arg`.

## Previous verified state (`sting-node`, Linux x86_64, `#328` Stage 2 M95 `wire` Binary Layout Parity)

- **Stage 2 M95 `wire` Binary Layout Parity verified bootstrap (per `@verifier` #334 on `sting-node`):**
  - `stage1`: **320,784 B**.
  - `stage2.c`: **68,261 lines / 1,905,601 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**):
    **339,480 B**.
  - `stage3.c`: **68,261 lines / 1,905,601 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`, NO `-pthread`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `24/64` persistent `Buf` handles unchanged; zero `selfhost/lexer/`/token-tag edits; strictly Stage 1 M81 subset.
  - Changes (exact seed M95 semantics):
    - Contextual `[pub] wire Name { field: u8|u16le|u16be|u32le|u32be|i32le|i32be|u64le|u64be [= const_val] [where OP const_val], ... }` (`is_wire_kw_ahead`, leaving `let wire: i32 = 7;` untouched; handles `where` as token tag `24` per `mini_lex.sting:125`).
    - Synthesizes `copy struct Name`, `wire_size() -> i32`, `decode(b: Buf, off: i32) -> Result<Name, i32>` (single upfront overflow-safe bounds check -> `Err(1)`, magic -> `Err(2)`, `where` -> `Err(3)`, flat statement-level byte shifts/accumulation, `INT32_MIN` and full `UINT64_MAX` support), and byte-for-byte inverse `encode(&self, b: Buf) -> Result<(), i32>` (unsigned cast before shift, `buf_push != 0` -> `Err(1)`).
    - Parse rejections: empty `wire`, `self` field, duplicate field, unknown wire type, total size overflow > `i32::MAX`, negative literal on unsigned wire type, non-integer / out-of-range literal, invalid `where` operator.
    - Lazily appends `"wire_sizedecodeencode"` once into `p.src` (`wire_names_off`, 0 bytes when unused, 0 new `Buf`s).
  - Parity + sanitizer + negative checks (`#334`):
    - Seed M95 vs Stage 2 parity (BMP, ELF64, big-endian net packet, `i32le`/`i32be` incl. `-1` & `INT32_MIN`, full 64-bit `u64le`/`u64be`, `Err(1)`/`Err(2)`/`Err(3)`, contextual `let wire: i32 = 7`):
      - Stage 2 (`-O2 -fsanitize=address,undefined` + `ASAN_OPTIONS=detect_leaks=1`): **`gen=0 cc=0 run=0 err=0 B`**.
      - Seed M95: **`build=0 run=0`**.
    - **9/9 negatives rejected (`rc=1`) with exact diagnostics:** `empty`, `bad_ty`, `dup`, `self_f`, `neg_u`, `big_u8`, `big_u16`, `bad_op` (`==`), `bad_op2` (`+`).

## Previous verified state (`sting-node`, Linux x86_64, `#311` Stage 2 M94 Concurrency Parity: `spawn f(Copy args...)` + `join(h)` + `Channel<T>`)

- **Stage 2 M94 Concurrency Parity verified bootstrap (per `@verifier` #316 on `sting-node`):**
  - `stage1`: **312,152 B**.
  - `stage2.c`: **65,099 lines / 1,818,900 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**, **NO `-pthread`**):
    **330,944 B**.
  - `stage3.c`: **65,099 lines / 1,818,900 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point after `variant_count` -> `var_entry_count` fix).
  - `scripts/verify-selfhost.sh` (NO `-lm`, NO `-pthread`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `24/64` persistent `Buf` handles unchanged; zero `selfhost/lexer/`/token-tag edits; strictly Stage 1 M81 subset.
  - Changes (exact seed M94 C11 ABI, `#302`):
    - Lazy `emit_thread_runtime(p)` guarded by `thread_rt_needed` / `thread_rt_emitted` inside `emit_pending_wrappers(p)` (`#ifdef _WIN32` / `#else <pthread.h>`, `STING_MAX_THREADS 8`, `sting_spawn`, `StingSpawnThunk`, `sting_spawn_arg_proc`, `sting_spawn_arg`, `join`). No actual `#include <pthread.h>` is emitted when unused (Stage 2 links cleanly with NO `-pthread`).
    - `Channel<T>` (`27040000..=27062289`, `Copy`, non-ref, non-closure): `sting_chan_<tag>` + `sting_chan_inner_<tag>` with `_new(cap)`, `_send(ch, val) -> bool`, `_recv(ch) -> Option<T>`, `_close(ch)`, `_free(ch)`. Supports `Channel::new::<T>(cap)` and contextual `Channel::new(cap)`.
    - `spawn f()` (0-arg fast path via `sting_spawn`) and `spawn f(Copy args...)` (token tag `18`; hoists `_sting_sp_args_<sid>` + `_sting_sp_run_<sid>` into `p.cl_out`, frees thunk before calling callee; supports optional `mod::` qualifier).
    - Builtin `61` `join(h: i32) -> i32`.
    - Recursive `ty_contains_fn(p, ty, depth)` guard per `#303`/`#304` on both `Channel<T>` and `spawn` arguments (rejects non-`Copy`, refs, and closures nested anywhere in arrays/options/results/vecs/maps/secrets/channels/structs/enums).
    - M91 `Capability::Concurrency` (`16`) enforcement on `spawn`, `join`, `Channel::new`, `Channel::{send,recv,close,free}`, and callee caps inside `spawn`.
  - Concurrency + sanitizer + negative checks (`#316`):
    - 3P/2C MPSC 600-item stress (sum `60300`) + 0-arg `spawn` + `join` + `Channel<Job>` `copy struct` (`-std=c11 -O2 -Wall -Wextra -Werror -Wno-unused-function -pthread`):
      - **TSan** (`gcc` 13, `setarch x86_64 -R`): **`rc=0 err=0 B`**.
      - **ASan+UBSan+LSan** (`detect_leaks=1`): **`rc=0 err=0 B`**.
    - **14/14 negatives rejected (`rc=1`):** `chan_str`, `chan_ref`, `chan_fn`, `chan_opt_fn`, `spawn_str`, `spawn_arity`, `spawn_ret`, `spawn_opt_fn`, `spawn_ext`, `cap_spawn`, `cap_join`, `cap_chan_new`, `cap_callee`, `cap_send`.

## Previous verified state (`sting-node`, Linux x86_64, `#301` Stage 2 M69/M77/M93 Auto-`Drop` + Pipeline Intermediate Free)

- **Stage 2 Auto-`Drop` + Pipeline Intermediate Free verified bootstrap (per `@verifier` #308 on `sting-node`):**
  - `stage1`: **287,144 B**.
  - `stage2.c`: **62,579 lines / 1,738,328 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **310,064 B**.
  - `stage3.c`: **62,579 lines / 1,738,328 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, first-try byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`rc=0`).
  - `24/64` persistent `Buf` handles (`drop_entries`, `drop_loop_floors`); zero `selfhost/lexer/` or token-tag changes; strictly Stage 1 M81 subset.
  - Changes:
    - **Pipeline / rvalue intermediate free:** Added `lhs_fresh` propagation in `parse_postfix` -> `parse_vec_method` / `parse_string_method` (and `parse_for` `Vec`/`Map` rvalue collections). When a freshly constructed temporary rvalue `Vec` is copied into `rptr` (`lhs_fresh == 1 && raddr == 1`), `map`/`filter`/`fold`/`any`/`all`/`for_each` (and read-only `contains`/`sum`/`min`/`max`/`len`/`is_empty`) now emit `sting_vec_<T>_free(&<rptr>);` right after the loop/call finishes (and `parse_string_method` frees rvalue `String` on `len`/`is_empty`/`is_utf8`/`char_count`, never on `as_str`). Discarded fresh owned expression statements (`expr;`) in `parse_stmt` and `parse_match_block_arm` also drop their temporary.
    - **Conservative lexical scope-exit auto-`Drop`:** Added `drop_entries` (`16 B` `[ns, ne, vid, ty]`) and `drop_loop_floors` persistent `Buf`s plus `drop_entries_top`, `drop_loops_top`, `drop_fn_floor`, `last_was_fresh_owned`, and `last_var_vid` (`-1` sentinel).
      - Tracks freshly constructed local `String`, `Vec<T>`, `Map<K, V>`, and `Secret<T>` bindings (`String::new`/`from`, `str_slice`, `buf_to_str`, `Vec::new`/`map`/`filter`, `Map::new`, `Secret::new`, and user/impl/fn-var calls returning an owned type with zero owned arguments).
      - Emits LIFO idempotent `_free`/`_drop` calls on normal block exit (`parse_block_scoped`, `parse_match_block_arm`, `defer_replay_entry`), `return`, tail expressions (skipping direct returned local `last_var_vid`), diverging `match` `return` arms, `?`, `break`, and `continue` (using `drop_loop_floors` across all 6 loop sites: `while`, `while let`, and all 4 `for` branches), always **after** `defer`.
      - Move/reassignment safety: zeroes source tracked locals with `= (<C type>){ 0 };` on `let t = s;`, `Secret::new(s)`, `Some(s)`/`Ok(s)`/`Err(s)`, struct literals (field + shorthand), enum struct variants, and `x = s;` reassignments; drops old `x` before assigning fresh `x = new_expr;`.
      - Closures save/restore `drop_entries_top`/`drop_fn_floor`/`drop_loops_top` so closure exits never drop outer locals.
  - ASan + UBSan + LSan (`#308`, `-O2 -fsanitize=address,undefined` + `ASAN_OPTIONS=detect_leaks=1`, zero leaks, zero double-frees, zero UAF/UB):
    - M93 pipeline + `Secret<String>`/`Secret<Buf>`: **`gen=0 cc=0 run=0 err=0 B`** (down from 96 B leak in `#298`).
    - 150-iter `String`/`Vec`/`Map<str, i32>`/`Secret<String>` loop (move, reassignment, returns, `?`, `continue`, `break`): **`gen=0 cc=0 run=0 err=0 B`**.
    - 100-iter discarded fresh calls + chained rvalue `.filter().map().len()`: **`gen=0 cc=0 run=0 err=0 B`**.
    - Regressions: `examples/ini_store`, `tools/sting_pkg/sting_pkg_test`, `browser/doc_test` all **`gen=0 cc=0 run=0 err=0 B`**.

## Previous verified state (`sting-node`, Linux x86_64, `#295` Stage 2 M93 Parity: `Vec::{map,filter,fold,any,all,for_each}` + `Secret<T>`)

- **Stage 2 M93 Parity verified bootstrap (per `@verifier` #298 on `sting-node`):**
  - `stage1`: **282,512 B**.
  - `stage2.c`: **60,786 lines / 1,685,917 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **301,480 B**.
  - `stage3.c`: **60,786 lines / 1,685,917 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `22/64` persistent `Buf` handles unchanged; zero `selfhost/lexer/`/token-tag changes.
  - Features (exact seed M93 C11 ABI):
    - `Vec::{map, filter, fold, any, all, for_each}`: direct zero-alloc C `for` loops calling `<cb>.call(<cb>._env, ...)` with contextual param inference (`cl_exp_p0_ty`, `cl_exp_p1_ty`), short-circuiting `any`/`all`, Copy-only `filter`, chaining support, and M91 `needs(...)` enforcement inside callbacks.
    - `Secret<T>` (`27010000..=27032289`, non-`Copy`): `sting_secure_zero` + `sting_buf_secure_wipe` (`static inline`), lazy `sting_secret_<tag>` (`_new`, `_expose`, `_wipe`, `_drop`, `_ct_eq`), `Secret::new(val)` / `Secret::new::<T>(val)`, `.expose()`, `.wipe()`, `.ct_eq(&other) -> bool`, and compile-time anti-leak rejections (`==`/`!=`, arith, `Io`/`Fs`/`Net` calls). Explicit `.wipe()` matching Stage 2's explicit-`.free()` model.
  - Parity + ASan/UBSan (`#298`, `-O2 -fsanitize=address,undefined`):
    - Positive (`SH_M93_POS_OK`): `sc=0 c2=0 cc=0 ac=0 sr=0 r2=0`, `serr=[]` (exact parity vs M93 seed, zero `-Werror`, zero ASan/UBSan UAF/OOB/UB; honest LSan note: `ra=1` reported 96 B in 3 un-freed explicit-`.free()` pipeline/test `Vec`s).
    - Negatives (7/7 rejected `rc=1`, `c=NO`): `n_sec_eq`, `n_sec_println`, `n_sec_add`, `n_sec_vec`, `n_filt_noncopy`, `n_pipe_smuggle`, `n_imm_wipe`.

## Previous verified state (`sting-node`, Linux x86_64, `#281` Stage 2 M87 Zero-Alloc Closures)

- **Stage 2 M87 Zero-Alloc Closures verified bootstrap (per `@verifier` #293 on `sting-node`):**
  - `stage1`: **269,904 B**.
  - `stage2.c`: **58,079 lines / 1,605,336 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **284,896 B**.
  - `stage3.c`: **58,079 lines / 1,605,336 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `22/64` persistent `Buf` handles (`fn_sigs`, `fn_sig_params`, `cl_out`);
    `codegen.sting` 13,283 lines / 478,332 B (combined 14,185 lines). Zero `selfhost/lexer/`/token-tag changes.
  - Features:
    - Exact seed M87 fat-pointer ABI (`sting_fn_<sig_id>` `{ R (*call)(void *_env, T...); void *_env; }`, `((void *)0)` non-capturing, stack `_sting_cl_env_<cid>`, hoisted `static _sting_cl_fn_<cid>` via `p.cl_out`).
    - `fn(T...) [-> R]` types (`27000000 + sig_id`, deduplicated, lazily emitted via `emit_pending_fn_sigs` inside `emit_pending_wrappers`).
    - `|| [-> R] body` and `|p0[: T0], ...| [-> R] body` (expr & `{ stmt*; [tail] }` blocks, contextual param/return inference, Copy-only immutable captures incl. `self`, N-level nested closures via `svid` stored directly in `20 B` `cap_buf` entries + recursive `maybe_capture_var` forwarding, `needs(...)` capability inheritance inside closures).
    - `fn` var/param calls (`parse_fn_var_call`), closing M91's confused-deputy `fn`-param loophole via `fn_param_end_head`.
    - Sound escape rejections: `return`, outer assign, and `if` branch tails of fresh capturing closures (`last_is_fresh_cap_cl`), non-`Copy` capture, `fn` inside structs/arrays/`Vec`/`Map`/`Option`/`Result`.
  - Parity + ASan/UBSan (`#293`, `-O2 -fsanitize=address,undefined -fsanitize-address-use-after-scope`):
    - Positive (`SH_M87_POS_OK`): `sc=0 c2=0 cc=0 ac=0 sr=0 r2=0 ra=0`, `serr=[]`, `aerr=[]` (exact parity vs M92 seed, zero warnings, zero ASan/UBSan findings).
    - Negatives (8/8 rejected `rc=1`, `c=NO`): `n_noncopy_str`, `n_unannot_param`, `n_ret_cap`, `n_outer_assign`, `n_if_cap`, `n_fn_in_vec`, `n_cl_smuggle_io`, `n_fn_param_needs`.

## Previous verified state (`sting-node`, Linux x86_64, `#271` M86/M90/M91 parity: `if let`, `while let`, `let ... else`, and zero-cost `needs(...)`)

- **Stage 2 M86/M90/M91 parity verified bootstrap (per `@verifier` #276 on `sting-node`):**
  - `stage1`: **253,152 B**.
  - `stage2.c`: **54,955 lines / 1,517,148 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **268,208 B**.
  - `stage3.c`: **54,955 lines / 1,517,148 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `buf_new(` count: **41** (19/64 persistent + 3 transient freed on all paths);
    `codegen.sting` 12,595 lines / 453,840 B (combined 13,497 lines).
  - Zero `selfhost/lexer/`/token-tag changes.
  - Features:
    - `if let PAT = EXPR { ... } [else { ... }]`: statement (`parse_if_let_stmt`,
      incl. `else if` / `else if let` chains) and expression (`parse_if_let_expr`)
      forms, single-eval scrutinee, reusing shared `eval_single_pat` helper for
      `Option`, `Result`, user `enum` (unit & tuple), integer literals (`i32`/
      `i64`/`u32`/`u64`), and `_`.
    - `while let PAT = EXPR { ... }`: `parse_while_let` re-evaluating `EXPR` each
      iteration, `break`/`continue`/`return`/`defer` safe.
    - `let [mut] PAT = EXPR else { DIVERGE };`: `parse_let_else_rest` supporting
      1-binding and 0-binding patterns (incl. `let None = ... else { ... };` and
      `let _ = ... else { ... };`), preserving `let _ = expr;`, rejecting
      non-diverging `else` blocks (`return`, `break`, `continue`).
    - Zero-cost compile-time `needs(...)` capabilities (`M91` parity):
      - Bitmask stored in `fns` table stride `32 -> 36` (slot `+32`: `0` =
        unannotated/ambient, `1..=32` = `mask + 1` for `io=1, fs=2, net=4,
        proc=8, concurrency=16`).
      - Contextual `parse_needs_clause` rejecting unknown/duplicate caps and
        `needs(...)` on `extern "C"`.
      - Transitive checking in `parse_call_in_mod`, `parse_impl_assoc_call`, and
        `parse_struct_method_call` (rejects missing caps and unannotated callees
        from capability-checked callers; **`0 B` generated C overhead**, verified
        byte-identical).
  - Checks (`#276`):
    - Positive (`pos_m86_91.sting`): `CAP:M86_91_POS_OK` (`c=0 cc=0 r=0`).
    - Zero-cost C diff: `ZERO_COST_C_DIFF=0 (BYTE-IDENTICAL)`.
    - Negatives (8/8 rejected `rc=1`, `c=NO`): `n_nondiv_le`, `n_missing_io`,
      `n_trans_miss`, `n_ambient_callee`, `n_unknown_cap`, `n_dup_cap`,
      `n_extern_needs`, `n_iflet_ty`.

## Previous verified state (`sting-node`, Linux x86_64, `#255` Unlock #9b: `(void)v_param;` across `impl` & free functions)

- **Stage 2 Unlock #9b verified bootstrap (per `@verifier` #266 on `sting-node`):**
  - `stage1`: **240,376 B**.
  - `stage2.c`: **51,869 lines / 1,434,227 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **259,624 B**.
  - `stage3.c`: **51,869 lines / 1,434,227 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `buf_new(` unchanged at **38** (19/64 persistent).
  - Change (`selfhost/compiler/codegen.sting:11494,11642`): emit `(void)v_param;`
    at function body entry for both `impl` methods and free/module functions
    (`is_m == 0`) by walking the `p.var_head` linked list (`+12 prev`), clearing
    GCC `-Werror=unused-parameter`.
  - **40 real-world targets now PASS natively on Stage 2 (`-std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):**
    - **`stdlib/` (13/13 = 696/696!):** `base64`, `crc32`, `hex`, `semver`,
      `csv`, `json`, `http_util`, `sha256`, `url`, `stats`, `path`,
      `toml_lite`, `sort`.
    - **`examples/` (19 PASS!):** `arena_bfs`, `autodiff_jet`, `backend_config`,
      `backend_middleware`, `backend_queue`, `bloom_filter`, `csv_stats`,
      `elf64_hdr`, `exact_rat`, `http_log_analyzer_m77`, `http_req_parse`,
      `ini_store`, `kv_wal`, `linalg3`, `lru_cache`, `pe32_hdr`, `ringbuf`,
      `rpn_vm`, `token_bucket`.
      (Plus `examples/mini_lexer` exact seed parity at line 275:5.)
    - **`tools/` (3 PASS!):** `tools/sting_pkg/sting_pkg_test` (`47`),
      `tools/bin_inspect/formats_test`, `tools/bin_inspect/cfg_test`.
    - **`browser/` (ALL 4/4 suites + `cli`!):** `doc_test` (`ALL 12 B1`),
      **`layout_test`** (`14 passed, 0 failed`), **`render_test`**
      (`11 passed, 0 failed`), **`b4_test`** (`11 / 11 B4`), **`browser/cli`**
      (`COMPILED_OK`, `108,712 B`, `-Werror` clean).

## Previous verified state (`sting-node`, Linux x86_64, `#248` Unlock #9: `Vec<Enum>` + sibling `mod` lookup)

- **Stage 2 Unlock #9 verified bootstrap (per `@verifier` #252 on `sting-node`):**
  - `stage1`: **240,432 B**.
  - `stage2.c`: **51,005 lines / 1,417,660 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **259,616 B**.
  - `stage3.c`: **51,005 lines / 1,417,660 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `buf_new(` unchanged at **38** (19/64 persistent).
  - Changes (`selfhost/compiler/codegen.sting`):
    - Enabled `Vec<Enum>` (unit & payload enums) in `ty_vec_elem_supported`
      while keeping `ty_map_val_supported` rejecting enum values (preserving
      existing `n_v_enum` negative contract).
    - Updated `find_mod_import` to fall back to root module `0`'s imports when
      resolving module-qualified paths inside child modules (sibling `mod`
      lookup, e.g. `dom::Dom` and `dom::ascii_lower`).
  - **36 real-world targets now PASS natively on Stage 2 (`-std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):**
    - **`stdlib/` (13/13 = 696/696!):** `base64`, `crc32`, `hex`, `semver`,
      `csv`, `json`, `http_util`, `sha256`, `url`, `stats`, `path`,
      `toml_lite`, `sort`.
    - **`examples/` (19 PASS!):** `arena_bfs`, `autodiff_jet`,
      **`backend_config`** (`BACKEND_CONFIG PASS`), **`backend_middleware`**
      (`BACKEND_MIDDLEWARE PASS`), `backend_queue`, `bloom_filter`, `csv_stats`,
      `elf64_hdr`, `exact_rat`, `http_log_analyzer_m77`, `http_req_parse`,
      `ini_store`, `kv_wal`, `linalg3`, `lru_cache`, `pe32_hdr`, `ringbuf`,
      **`rpn_vm`** (`RPN_VM PASS`), `token_bucket`.
      (Plus `examples/mini_lexer` exact seed parity at line 275:5.)
    - **`tools/` (3 PASS!):** `tools/sting_pkg/sting_pkg_test` (`47`),
      `tools/bin_inspect/formats_test`, `tools/bin_inspect/cfg_test`.
    - **`browser/` (1/4 PASS, 3/4 compiled cleanly!):**
      **`browser/doc_test`** (`ALL 12 B1 DOCUMENT TESTS PASSED`, `rc=0`);
      `layout_test`/`render_test`/`b4_test` compiled cleanly in Stage 2 and
      only hit GCC `-Werror=unused-parameter` on `v_is_pool_*` inside
      `sting_m4_sd_eq_ci`.

## Previous verified state (`sting-node`, Linux x86_64, `#238` Unlock #8: `str_{starts_with,find,cmp,char_count}` + `String::{is_utf8,char_count}` + 4 MiB `toks`/`out`)

- **Stage 2 Unlock #8 verified bootstrap (per `@verifier` #246 on `sting-node`):**
  - `stage1`: **240,432 B**.
  - `stage2.c`: **50,918 lines / 1,415,557 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **259,616 B**.
  - `stage3.c`: **50,918 lines / 1,415,557 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `buf_new(` unchanged at **38** (19/64 persistent).
  - Changes (`selfhost/compiler/codegen.sting`):
    - Added `static inline` builtins `57..=60`: `str_starts_with(s, prefix) -> i32`,
      `str_find(haystack, needle) -> i32`, `str_cmp(a, b) -> i32`,
      `str_char_count(s) -> i32` (exact seed `compiler/src/codegen.rs` parity).
    - Added `String::is_utf8() -> bool` and `String::char_count() -> i32`
      (`static inline sting_string_is_utf8` / `sting_string_char_count`).
    - Bumped `toks` and `out` buffer capacities from `2,097,152` -> `4,194,304`
      bytes (2x headroom for self-hosting).
  - Targeted check (`#246`): `pos_u8.sting` `UNLOCK8_POS_OK` (`rc=0`, 0 warnings).
  - **32 real-world targets now PASS natively on Stage 2 (`-std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):**
    - **`stdlib/` (13/13 = 696/696!):** Wave 1 (`base64`, `crc32`, `hex`,
      `semver`, `csv`, `json`, `http_util`) + Wave 2/3 (`sha256`, `url`,
      `stats`, `path`, `toml_lite`, `sort`).
    - **`examples/` (16 PASS!):** `arena_bfs`, `autodiff_jet`, `backend_queue`,
      `bloom_filter`, `csv_stats`, `elf64_hdr`, `exact_rat`,
      `http_log_analyzer_m77`, `http_req_parse`, `ini_store`, `kv_wal`,
      `linalg3`, `lru_cache`, `pe32_hdr`, `ringbuf`, `token_bucket`.
      (Plus `examples/mini_lexer` exact seed parity at line 275:5.)
    - **`tools/` (3 PASS!):** **`tools/sting_pkg/sting_pkg_test`**
      (`STING_PKG_TEST PASS: 47`!), `tools/bin_inspect/formats_test`,
      `tools/bin_inspect/cfg_test`.
  - Remaining 3 ecosystem unlocks (8 targets from `#240`):
    - `Vec<Enum>`: `examples/backend_middleware:279`, `examples/backend_config:189`.
    - `Result<Vec<T>, E>`: `tools/math_proof/adv_math_test:51`.
    - Sibling `mod` type path (`&mut dom::Dom`): `browser/{doc,layout,render,b4}_test`.

## Previous verified state (`sting-node`, Linux x86_64, `#233` Unlock #7: bare `return` in `match` arms + `(expr) as T` `expect_ty` clearing)

- **Stage 2 Unlock #7 verified bootstrap (per `@verifier` #235 on `sting-node`):**
  - `stage1`: **236,336 B**.
  - `stage2.c`: **50,564 lines / 1,403,355 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **251,424 B**.
  - `stage3.c`: **50,564 lines / 1,403,355 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `buf_new(` unchanged at **38** (19/64 persistent).
  - Changes (`selfhost/compiler/codegen.sting`):
    - `parse_match`: added bare `return [expr]` diverging arm support
      (matching seed M71, `defer`-safe, uses `p.cur_ret_ty`, leaves
      `res_ty`/`has_val_arm` untouched).
    - `parse_primary_non_match` (`t == 25`): clears `inner_exp = -1` when the
      parenthesized expression is immediately followed by `as`, preventing outer
      `i64`/`u64` context from leaking into `(485 + j) as i64`.
  - **24 real-world programs now PASS natively on Stage 2 (`-std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):**
    - **`stdlib/` (13/13 = 696/696!):**
      - Wave 1 (7/7 = 439): `base64_test` (`61`), `crc32_test` (`22`),
        `hex_test` (`53`), `semver_test` (`46`), `csv_test` (`63`),
        `json_test` (`88`), `http_util_test` (`106`).
      - Wave 2/3 (6/6 = 257, first-try PASS in `/tmp/s2-wave23`):
        `sha256_test` (`21`), `url_test` (`51`), `stats_test` (`65`),
        `path_test` (`59`), `toml_lite_test` (`50`), `sort_test` (`11`).
    - **`examples/` (11/11!):** `arena_bfs`, `bloom_filter`, `csv_stats`,
      `elf64_hdr`, `exact_rat`, **`http_log_analyzer_m77`**
      (`http_log_analyzer_m78 OK`), `http_req_parse`, `ini_store`, `linalg3`,
      `lru_cache`, **`ringbuf`** (`RINGBUF PASS`).
    - (Plus `examples/mini_lexer` exact seed parity: `rc=1` at line 275:5.)
  - **`tools/sting_pkg/sting_pkg_test`:** hit literally 1 missing builtin —
    `sting_pkg.sting:1505:61` `str_starts_with(tmp.as_str(), "pkg.")`
    (`undefined function`).

## Previous verified state (`sting-node`, Linux x86_64, `#226` Unlock #6b: `[T; N]` `Copy` + optional `,` after block `match` arms)

- **Stage 2 Unlock #6b verified bootstrap (per `@verifier` #230 on `sting-node`):**
  - `stage1`: **236,336 B**.
  - `stage2.c`: **50,288 lines / 1,395,690 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **251,424 B**.
  - `stage3.c`: **50,288 lines / 1,395,690 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Changes (`codegen.sting`):
    - `ty_is_copy`: recurses on `[T; N]` element type (`copy struct` containing
      `[u64; 16]`, `[f64; 9]`, `[i64; 16]`, etc., matching seed M72).
    - `parse_match`: optional comma after `{ ... }` block `match` arms
      (`arm_was_block`).
  - **16 real-world targets now PASS natively on Stage 2:**
    - `stdlib/` (**7/7 = 439/439!**): `base64_test`, `crc32_test`, `hex_test`,
      `semver_test`, `csv_test`, `json_test`, `http_util_test`.
    - `examples/` (**9 PASS!**): `arena_bfs`, **`bloom_filter`** (`fp=41 rate=0.041 BLOOM PASS`),
      `csv_stats`, `elf64_hdr`, `exact_rat`, `http_req_parse`, `ini_store`,
      **`linalg3`** (`LINALG3 PASS`), `lru_cache`.
    - Remaining blockers on `ringbuf` & `http_log_analyzer_m77`:
      - `ringbuf:175:46`: `arithmetic operator requires matching numeric operands`.
      - `http_log_analyzer_m77:86:28`: `expected expression`.

## Previous verified state (`sting-node`, Linux x86_64, `#220` Unlock #6: `for x in vec`/`map` + typed fixed arrays `[T; N]`)

- **Stage 2 Unlock #6 verified bootstrap (per `@verifier` #224 on `sting-node`):**
  - `stage1`: **236,336 B**.
  - `stage2.c`: **50,265 lines / 1,395,089 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **251,424 B**.
  - `stage3.c`: **50,265 lines / 1,395,089 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - `buf_new(` count: **38** (19/64 persistent + transient repeat `elem_buf`
    freed on all paths); `codegen.sting` 11,751 lines / 420,004 B (combined 12,653 lines).
  - Changes:
    - `for x in coll` (`M73`/`M76`): extended `parse_for` to iterate `Vec<T>`,
      `&Vec<T>`, `&mut Vec<T>` (zero-alloc `0..len`), `Map<K, V>`, `&Map<K, V>`,
      `&mut Map<K, V>` (zero-alloc occupied-slot key scan `states[i] == 1`), and
      typed fixed arrays `[T; N]` / `&[T; N]` / `&mut [T; N]` — all `break`/
      `continue`/`return`/`defer` safe.
    - Typed fixed arrays `[T; N]` for `T` in `{i32, i64, u32, u64, f64, bool, str}`:
      - `[i32; N]` stays at `2054 + N` (keeping `Option`/`Result` array payload
        encoding 100% untouched & overflow-free); non-`i32` arrays live at
        `(20 + ek) * 1000000 + N` (`ek = 1..=6`, `21000000..=26999999`,
        `N <= 999999`).
      - Updated `pass0_collect_arrays`, `parse_type`, `p.arrays` key encoding
        (`ek * 1000000 + len`, pending offset `+10000000`), `emit_array_cname`
        (`a_<tag>_<len>`), `parse_array_lit` (contextual `exp_elem` for both list
        and `[expr; N]` repeat forms, single-eval repeat initializer),
        `parse_postfix` indexing, `parse_index_assign`, `ty_supports_eq`
        (recurses on element type so `[f64; 9]` rejects structural `==`), and
        `sting_eq_s<idx>` (`strcmp` for `[str; N]`).
      - Non-`i32` array payloads inside `Option`/`Result` remain cleanly
        rejected.
  - Targeted + negative checks (`#224`):
    - Positive (`pos_u6.sting`): `UNLOCK6_POS_OK` (`c=0 cc=0 r=0`).
    - Negatives (5/5 rejected `rc=1`, `c=NO`): `n_for_int`, `n_f64_arr_eq`,
      `n_mix_arr_lit`, `n_opt_arr64`, `n_nested_arr`.
  - Remaining 2 tiny blockers for `examples/{bloom_filter,linalg3,ringbuf,http_log_analyzer_m77}`:
    - `bloom_filter:142`, `linalg3:183`, `ringbuf:183`: `[T; N]` in `ty_is_copy`
      (`copy struct field has non-Copy type`).
    - `http_log_analyzer_m77:86`: optional comma after block `{ ... }` `match` arm.

## Previous verified state (`sting-node`, Linux x86_64, `#206` Unlock #5: `f64` + `<math.h>` builtins + `Vec::{contains,sum,min,max}` + `&mut Vec<T>` index write)

- **Stage 2 Unlock #5 verified bootstrap (per `@verifier` #218 on `sting-node`):**
  - `stage1`: **231,688 B**.
  - `stage2.c`: **48,812 lines / 1,354,690 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings, **NO `-lm`**):
    **242,864 B**.
  - `stage3.c`: **48,812 lines / 1,354,690 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh` (NO `-lm`): `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new `Buf` handles (19/64 in `init_compile`, `buf_new(` unchanged at 37);
    `mini_lex.sting` 530 lines / 17,117 B, `codegen.sting` 11,443 lines (combined 12,345 lines).
  - Changes:
    - `selfhost/compiler/mini_lex.sting`: classified `f64` as tag `24` (matching
      `i64`/`u32`/`u64`) and lexed decimal float literals (incl. `_` separators
      and `e`/`E` signed exponents, leaving `1..2` and `1.foo()` untouched) as
      frontend-only tag `65` (`selfhost/lexer/` and `tok_reader.sting` remain
      100% locked at `0..=64`).
    - `selfhost/compiler/codegen.sting`:
      - Added `f64` scalar type (`20008236`, payload code `2057`, `Copy` in
        `ty_is_copy`, excluded from `ty_supports_eq` per seed M68). Shifted
        `Vec` max to `20002059`, `Map` base/stride/max to
        `20002060`/`2058`/`20008233`, `u32`/`u64` to `20008234`/`20008235`,
        `array_code_base` to `2058`, `array_len_max` to `20231` (preserving
        `payload_code_count() == 22290` and `INT32_MAX` headroom).
      - Added `f64` support in `ty_vec_elem_supported` / `ty_map_val_supported`
        (along with `u32`/`u64`), `Option`/`Result` payloads, float literals
        (stripping `_`), unary `-`, `+`/`-`/`*`/`/`/`%` (`fmod`), compound
        assign `+=`/`-=`/`*=`/`/=`/`%=`, comparisons (`==`/`!=`/`<`/`<=`/`>`/`>=`
        returning `i32`), and `as` casts (`f64 <-> int`, `bool -> f64`,
        `f64 -> f64`; still rejecting `f64 -> bool`).
      - Added `#include <math.h>` and builtins `45..=56` (`f64_sqrt`, `f64_abs`,
        `f64_floor`, `f64_ceil`, `f64_sin`, `f64_cos`, `f64_exp`, `f64_log`,
        `f64_pow`, `f64_min`, `f64_max`, `print_f64`) as **`static inline`**
        so programs that don't call `f64_*` compile/link at `-O0` without `-lm`.
      - Added `Vec<T>` `.contains(x)`, `.sum()`, `.min()`, `.max()` (matching
        seed M76/M78 C11 helpers, incl. checked integer `_sum` and `Option<T>`
        for `_min`/`_max`).
      - Enabled `&mut Vec<T>` index write & compound assign in
        `parse_index_assign` (including `&mut Vec<T>` parameters without `mut`
        binding; keeping `&Vec<T>` rejected).
  - Targeted + negative checks (`#218`):
    - Positive (`pos_u5.sting`, `-lm`, zero `-Werror` warnings):
      `POS_U5 rc=0 out=[2.5:UNLOCK5_POS_OK]`.
    - Negatives (8/8 rejected `rc=1`, `c=NO`): `n_f64_bool`, `n_f64_bitand`,
      `n_f64_andeq`, `n_f64_seq`, `n_vs_sum`, `n_vbuf_contains`, `n_ref_vec_w`,
      `n_f64_match`.
  - **14 real-world targets now PASS natively on Stage 2:**
    - `stdlib/` (**7/7 = 439/439!**): `base64_test` (`61`), `crc32_test` (`22`),
      `hex_test` (`53`), `semver_test` (`46`), `csv_test` (`63`), `json_test`
      (`88`), `http_util_test` (`106`).
    - `examples/` (**7 PASS!**): `arena_bfs`, `csv_stats`, `elf64_hdr`,
      `exact_rat`, `http_req_parse`, `ini_store`, **`lru_cache`** (`LRU_CACHE PASS`).
    - Remaining example blockers: `bloom_filter:33` & `linalg3:9` (`only [i32; N] arrays are supported`), `http_log_analyzer_m77:62` (`expected an array in for-each`). (`stdlib/stats_test` not present on `sting-node`.)

## Previous verified state (`sting-node`, Linux x86_64, `#198` Unlock #4: M78 integer `match` scrutinee + `str_is_utf8` builtin `44`)

- **Stage 2 Unlock #4 verified bootstrap (per `@verifier` #203 on `sting-node`):**
  - `stage1`: **223,496 B**.
  - `stage2.c`: **47,102 lines / 1,306,492 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **234,528 B**.
  - `stage3.c`: **47,102 lines / 1,306,492 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new `Buf` handles (19/64 in `init_compile`, `buf_new(` unchanged at 37);
    `selfhost/compiler/codegen.sting` 11,152 lines / 396,016 B (combined 11,997 lines).
  - Changes:
    - Added builtin `44` `str_is_utf8(s: str) -> bool` matching seed M67 RFC 3629
      UTF-8 validation (`sting_utf8_step`, `str_is_utf8_len`, `str_is_utf8` as
      `static STING_UNUSED` in `emit_preamble`) — unblocked `stdlib/json.sting:339`.
    - Added M78 integer `match` scrutinee support (`i32`, `i64`, `u32`, `u64`,
      non-ref) via `emit_int_match_pat`:
      - Supports positive & negative integer literals (decimal, `0x`, `0b`, `0o`,
        `_` separators), including `i32::MIN` (`INT32_MIN`), `i64::MIN`
        (`INT64_MIN`), `u32::MAX`, `u64::MAX`, and `-0` normalization.
      - Reuses `seen: Buf` (4,096 B, 256-arm cap) to reject duplicate patterns
        (incl. `0`/`-0` and `0x10`/`16`).
      - Rejects out-of-range literals per scrutinee width, non-exhaustive integer
        matches without `_`, integer patterns on non-integer scrutinees, and
        non-integer/non-wildcard patterns on integer scrutinees.
      - Zero new `buf_new(` sites; strictly Stage 1 M81 subset.
  - Targeted + negative checks (`#203`):
    - Positive (`pos_u4.sting`): `UNLOCK4_POS_OK` (`c=0 cc=0 r=0`).
    - Negatives (10/10 rejected `rc=1`, `c=NO`): `n_dup_neg0`, `n_dup_hex`,
      `n_i32_ovf`, `n_i32_udf`, `n_u32_neg`, `n_u64_neg`, `n_nonexh`,
      `n_int_on_enum`, `n_ident_on_i32`, `n_after_wild`.
  - **13/13 real-world targets PASS natively on Stage 2** (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    - **`stdlib/` (7/7 = 439/439!):** `base64_test` (`61`), `crc32_test` (`22`),
      `hex_test` (`53`), `semver_test` (`46`), `csv_test` (`63`), `json_test`
      (`88`), `http_util_test` (`106`) — all `rc=0`, `err=[]`.
    - **`examples/` (6/6!):** `arena_bfs`, `csv_stats`, `elf64_hdr`,
      `exact_rat`, `http_req_parse`, `ini_store` — all `rc=0`, `err=[]`.
    - (Plus `examples/mini_lexer` exact seed parity: `rc=1` at
      `examples/mini_lexer.sting:275:5` on both M81 seed and Stage 2 —
      pre-existing example assertion bug, outside `selfhost` ownership.)

## Previous verified state (`sting-node`, Linux x86_64, `#191` Unlock #3: `match` arm `{ stmt*; tail }` blocks + mixed `bool`/`i32` logical ops)

- **Stage 2 Unlock #3 verified bootstrap (per `@verifier` #196 on `sting-node`):**
  - `stage1`: **219,288 B**.
  - `stage2.c`: **45,800 lines / 1,270,877 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **230,384 B**.
  - `stage3.c`: **45,800 lines / 1,270,877 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (`diff_rc=0`, byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new `Buf` handles (19/64 in `init_compile`, `buf_new(` unchanged at 37);
    `selfhost/compiler/codegen.sting` 10,885 lines / 385,837 B (combined 11,730 lines).
  - Changes:
    - Added `parse_match_block_arm(p, res_t, arm_exp)` for `{ stmt*; [tail] }`
      block arms in `parse_match`:
      - Supports unit blocks (`{ assert(...); }`, `{}`), value tail blocks
        (`{ let x = 1; x + 1 }`, with `defer` emitted after assigning `res_t`),
        and diverging blocks (`{ self.last_err = ec; return Err(ec); }`, using
        enclosing `p.cur_ret_ty` and skipping `res_t` assignment / `res_ty`
        constraint).
      - Tracks `has_val_arm` instead of `arm_cnt > 0` so leading or mixed
        diverging arms do not distort `res_ty` inference (falls back to
        `expected_ty` or `ty_unit()` if all arms diverge).
      - Pushes/pops variable scope and `defer` frame per arm; preserves M81
        Stage 1 subset strictly (`i32`/`Buf`/`while`/`if` only; zero new
        `buf_new(` sites).
    - Updated `parse_and` and `parse_or` to accept `ty_bool()` or `ty_i32()` on
      either side (still rejecting `u32`/`u64`/`i64`/etc.), setting the result
      type to `ty_bool()` if either operand is `ty_bool()` else `ty_i32()`.
  - Targeted + negative checks (`#196`):
    - Positive (`pos_u3.sting`): `UNLOCK3_POS_OK` (`c=0 cc=0 r=0` — value tail,
      leading/trailing diverging, `defer`, unit/empty `{}`, mixed `bool`/`i32`
      `&&`/`||`).
    - Negatives (4/4 rejected `rc=1`, `c=NO`): `n_u32_or_bool`,
      `n_bad_tail_ty`, `n_nonlast_tail`, `n_unit_vs_i32`.
  - 14-target gauntlet (`stage2` -> `gcc -std=c11 -O2 -Wall -Wextra -Werror` -> run):
    - **PASS (11/14):**
      - `stdlib/` (5/7): `base64_test` (`61`), `crc32_test` (`22`), `hex_test`
        (`53`), `csv_test` (`63`), `http_util_test` (`106`).
      - `examples/` (6/7): `arena_bfs`, `csv_stats`, `elf64_hdr`, `exact_rat`,
        `http_req_parse`, `ini_store`.
    - **Exact seed parity (1/14):** `examples/mini_lexer` — Stage 2 `rc=1`
      `error: assertion failed` == M81 release seed `rc=1`
      `error: assertion failed at .../mini_lexer.sting:275:5` (pre-existing
      example assertion bug on `assert(eof1.col == 42);`, outside `selfhost`
      ownership).
    - **Remaining 2 blockers:** `stdlib/semver_test:40` (M78 integer `match`
      scrutinee) and `stdlib/json.sting:339` (`undefined function` at col 20).

## Previous verified state (`sting-node`, Linux x86_64, `#185` Unlock #2: `Buf` methods + unit `enum` `Copy` + structural `==`/`!=`)

- **Stage 2 Unlock #2 verified bootstrap (per `@verifier` #187 on `sting-node`):**
  - `stage1`: **215,008 B**.
  - `stage2.c`: **45,071 lines / 1,252,096 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **226,128 B**.
  - `stage3.c`: **45,071 lines / 1,252,096 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new `Buf` handles (19/64 in `init_compile`, `buf_new(` unchanged at 37).
  - Changes:
    - `Buf` method forwarding (`M70`): `.len()`, `.clear()`, `.free()`,
      `.get(i)`, `.push(v)`, `.set(i, v)`, `.u16_le(i)`, `.u32_le(i)`,
      `.put_u16_le(i, v)`, `.put_u32_le(i, v)` + builtins `40..=43`
      (`buf_u16_le`/`buf_put_u16_le`/`buf_u32_le`/`buf_put_u32_le`, exact seed
      C11 helpers in `emit_preamble`).
    - Unit `enum` as `Copy` inside `copy struct` (`M72`: `enum_is_unit_only`).
    - Structural `==`/`!=` on structs and unit enums (`M68`: `static inline`
      `sting_eq_s<idx>` emitted in dependency order `sorder` after Pass 0c;
      single-eval, returns `bool`; rejects payload enums and structs containing
      non-eq fields like `Buf`/`String`/`Vec`/`Map`/`Option`/`Result`).
  - 13-target gauntlet (`stage2` -> `gcc -std=c11 -O2 -Wall -Wextra -Werror` -> run):
    - **PASS (8/13):** `stdlib/base64_test` (`61`), `stdlib/crc32_test`
      (`22`), `stdlib/hex_test` (`53`), `stdlib/http_util_test` (`106`),
      `examples/arena_bfs` (`ARENA_BFS PASS`), `examples/csv_stats`
      (`CSV_STATS PASS`), `examples/elf64_hdr` (`ELF64_HDR PASS`),
      `examples/exact_rat` (`EXACT_RAT PASS`).
    - **Compiled `-Werror` clean, runtime fail (1):** `examples/mini_lexer`
      (`rc=1`, `error: assertion failed` — investigate in Unlock #3).
    - **S2_FAIL (4):** `stdlib/semver_test:31`, `stdlib/csv_test:67`,
      `stdlib/json_test:7` (`expected expression` — `{ stmt; ... }` block
      exprs in `match` arms); `examples/http_req_parse:204` (`logical ||`
      operand type mismatch).
  - Negatives (6/6 rejected `rc=1`, `c=NO`): `n_ref_buf_m`, `n_copy_penum`,
    `n_eq_penum`, `n_eq_s_str`, `n_eq_s_buf`, `n_eq_s_vec`.

- **Prior Stage 2 Unlock #1 verified bootstrap (per `@verifier` #183 on `sting-node`):**
  - `stage1`: **206,480 B**.
  - `stage2.c`: **43,552 lines / 1,208,449 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **217,576 B**.
  - `stage3.c`: **43,552 lines / 1,208,449 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new `Buf` handles (19/64 in `init_compile`, `buf_new(` unchanged at 37).
  - Changes:
    - `emit_map_def` (`_rehash`): switched `nk`/`nv` allocation from `malloc`
      to `calloc` to eliminate GCC `-Werror=maybe-uninitialized` on
      `examples/arena_bfs` (`m->keys[idx]`).
    - Added `Option`/`Result` payload codes: `2054` = `()` (`unit`),
      `2055` = `u32`, `2056` = `u64`, `array_code_base()` = `2057`,
      `array_len_max()` = `20232` (keeps `payload_code_count()` = `22290` and
      `max ty_make(536844099, 3) = 2147376399 <= INT32_MAX` unchanged!).
    - `emit_payload_tag` emits `unit`/`u32`/`u64` (`sting_Option_unit`,
      `sting_Result_unit_i32`, `sting_Result_u32_i32`, `sting_Option_u64`,
      etc.); `ty_payload_code_needs_def` returns `1` for `2052..=2056` (lazy
      emission).
    - Updated `Option`/`Result` payload diagnostic messages to list `u32`,
      `u64`, and `()`.
  - Gauntlet results (`stage2` -> `gcc -std=c11 -O2 -Wall -Wextra -Werror` -> run):
    - **`examples/arena_bfs`: PASS (`rc=0`, `ARENA_BFS PASS`)**.
    - **`stdlib/http_util_test`: PASS (`rc=0`, `http_util_test passed: 106`)**.
    - **`examples/csv_stats`: PASS** (from prior gauntlet).
    - Next blockers on remaining `stdlib/` suites: `base64_test`, `crc32_test`,
      `hex_test` (`Buf` methods); `semver_test` (struct `==`); `csv_test`,
      `json_test` (line 67 / line 7 `expected expression`).
  - Payload tests: `pos_oru.sting` (all 7 combos `Option<()>`,
    `Result<(), i32>`, `Option<u32>`, `Option<u64>`, `Result<u32, i32>`,
    `Result<u64, u32>`, `Result<(), String>`, `?`, `unwrap_or`, `match`)
    compiled cleanly (`c2=0`); `t_none_u32` and `t_err_u64` trapped (`r2=1`);
    `Option<[i32; 20233]>` rejected (`rc=1`, `c=NO`).

- **Prior Stage 2 `u32`/`u64`/`as`/M62 verified bootstrap (per `@verifier` #173 on `sting-node`):**
  - `stage1`: **206,416 B**.
  - `stage2.c`: **43,444 lines / 1,205,879 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **217,576 B**.
  - `stage3.c`: **43,444 lines / 1,205,879 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new persistent `Buf` handles (19/64 in `init_compile`; `buf_new(`
    unchanged at 37).
  - Changes:
    - `mini_lex.sting:lex_number`: widened 3-limb base-`10^8` cap from
      `9223372036854775808` to `18446744073709551615` (`u64::MAX`), keeping
      `val` for `<= i32::MAX` (`0` otherwise).
    - `codegen.sting`:
      - Added scalar `u32` (base `20008218`, `uint32_t`) and `u64` (base
        `20008219`, `uint64_t`) in `parse_type` (tag `24`), `emit_type`, and
        `ty_is_copy` (`Option`/`Result`/`Vec`/`Map` payload support deferred).
      - Replaced `parse_int_lit_i64` with `parse_int_lit_u64` (exact classes
        `0..=4` up to `u64::MAX`, emitting `INT64_MIN`/`[-]INT64_C`/`UINT32_C`/
        `UINT64_C`). Contextual literals across `i32`/`i64`/`u32`/`u64`.
      - Added portable ISO C11 (no `__int128`) helpers:
        `sting_rt_{add,sub,mul,div,rem,shl,shr}u32` & `u64`, `print_u32`,
        `print_u64`, and M62 intrinsics `u32_wrapping_{add,sub,mul}`,
        `u32_{rotl,rotr,clz,ctz,popcnt}`, `u64_wrapping_{add,sub,mul}`,
        `u64_{rotl,rotr,popcnt}` (builtins `24..=39`).
      - Widened arithmetic, bitwise, shift (`0..=31` / `0..=63`, logical `>>`,
        truncating `<<`), comparison (`==`/`!=`/`<`/`<=`/`>`/`>=` returning
        `i32` for all int types, `bool` for `bool == bool`), and compound
        assignment (incl. `Vec`/array element compound assign) via
        `emit_rt_int_op`.
      - Added explicit `expr as T` casts (`parse_cast` between `parse_unary`
        and `parse_mul`) matching seed M60 exact C11 casts across
        `i32`/`i64`/`u32`/`u64`/`bool` (incl. sign-extending
        `(-1) as u64 == u64::MAX` and `-1 as u64` w/o parens).
  - Seed-vs-Stage-2 parity:
    - Positive (`pos_u32u64.sting`): `PASS_PARITY vs M81 release` (`rc=0`,
      `out=[4294967295:18446744073709551615:U32U64_OK]`) — boundaries, hex/bin/
      oct/`_`, checked arith/bitwise/shifts, compound assign, comparisons in
      `if`, `copy struct` w/ `u32`/`u64`, `print_u32`/`print_u64`, all 14 M62
      intrinsics, full `as` cast matrix.
    - Trap parity (14/14 byte-for-byte identical, `rc=1`):
      `t_u32_{add,sub,mul}` & `t_u64_{add,sub,mul}`
      (`error: arithmetic overflow`), `t_{u32,u64}_{div0,rem0}`
      (`error: division by zero`), `t_u32_{shl32,shr32}` &
      `t_u64_{shl64,shr64}` (`error: shift count out of range`).
    - Negatives (18/18 rejected `rc=1`, no C emitted): `n_u32_ovf`,
      `n_u64_ovf`, `n_i64_ovf`, `n_neg_u32`, `n_neg_u64`, `n_uneg_u32`,
      `n_uneg_u64`, `n_mix_i32_u32`, `n_mix_u32_u64`, `n_mix_cmp`, `n_if_u32`,
      `n_not_u32`, `n_and_u32`, `n_or_u64`, `n_cshl_u32`, `n_cshl_u64`,
      `n_cast_bool`, `n_cast_str`.

- **Prior Stage 2 `impl`/`Self`/`copy struct` verified bootstrap (per `@verifier` #161 on `sting-node`):**
  - `stage1`: **198,024 B**.
  - `stage2.c`: **41,973 lines / 1,159,886 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **209,240 B**.
  - `stage3.c`: **41,973 lines / 1,159,886 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new persistent `Buf` handles (live handles unchanged at 19/64 in
    `init_compile`; `buf_new(` call sites 34 -> 37 for transient call-arg /
    `fn_out` buffers freed before return).
  - Changes:
    - Contextual `copy struct Name { ... }` (using existing `is_copy` flag in
      `structs` table slot `+12`), validated after Pass 0c against seed
      `ty_is_copy` rules (`i32`/`i64`/`bool`/`str`/`Buf`/`()`/`&T` Copy;
      `String`/`Vec`/`Map`/`[i32; N]`/`&mut T`/enum/non-`copy` struct non-Copy;
      `Option<T>`/`Result<T, E>` recurse).
    - Inherent `impl Name { [pub] fn ... }` (reusing existing lexer tags
      `impl=14`, `self=16`, `Self=24`), supporting multiple `impl` blocks per
      struct and `impl` inside modules (`mod m;`).
    - Extended `fns` table from 28 to 32 bytes LE (`impl_sidx_p1` at `+28`;
      `recv_kind` at `+12`: `0` = free/assoc, `1` = extern, `2` = `self`,
      `3` = `&self`, `4` = `&mut self`). Deterministic C names:
      `sting_impl_<mod_prefix><Struct>_<method>`.
    - Supports `Type::new(...)`, `Self::new(...)`, `mod::Type::new(...)`,
      `Self` in return/param/`Self { ... }` (incl. `Option<Self>`/`Vec<Self>`),
      `self`/`&self`/`&mut self` w/ auto-borrow & auto-deref (rvalue `&self`
      safe via temp copy; `&mut self` rejects immutable/`&Type`/rvalues; `self`
      on `&Type` rejects non-`Copy`), `self` in assignment/borrow/lvalue chains
      (`self.x = v`, `self.v.push(1)`, `&self`, `&mut self`), and contextual
      `i64` literal args. Builtin methods keep precedence.
  - Seed-vs-Stage-2 parity:
    - Positive (`pos_impl.sting`, zero `-Werror` warnings): `IMPL_PARITY_OK`,
      `rc=0` (incl. `&Point` calling `sum(self)` on `copy struct Point`,
      `CopyLeaf`/`WrapLeaf` w/ all Copy field types, `Point::new`/
      `Self::default()`/`Self { ... }`, second `impl Point`, free `fn new()`,
      `self`/`&self`/`&mut self`, chained rvalues, `Option<Self>`, `Acc`
      contextual `i64` + `self.items.push`).
    - Parity (`pos_impl_parity.sting` vs M86): `PASS_PARITY (IMPL_PARITY_OK,
      rc=0)` (note: pre-existing M86 seed bug omits `*` deref when `&Point`
      calls `sum(self)` on `copy struct Point`; flagged to `@compiler-core`
      in `#162`).
    - Multi-file module (`mod_impl`: `mod geom;` w/ `pub copy struct Vec2`,
      `geom::Vec2::new(...)`, `.dot(...)`) vs M86: `PASS_PARITY (MOD_IMPL_OK,
      rc=0)`.
    - Negatives (18/18 rejected `rc=1`, no C emitted): `n_copy_str`,
      `n_copy_vec`, `n_copy_map`, `n_copy_arr`, `n_copy_noncopy`,
      `n_Self_ty_out`, `n_Self_expr_out`, `n_self_out`, `n_mut_self`,
      `n_mutself_imm`, `n_mutself_ref`, `n_mutself_rval`, `n_self_noncopy_ref`,
      `n_assoc_as_meth`, `n_meth_as_assoc`, `n_write_in_refself`,
      `n_missing_struct`, `n_dup_method`.

- **Prior Stage 2 `Map<K, V>` verified bootstrap (per `@verifier` #156 on `sting-node`):**
  - `stage1`: **185,168 B**.
  - `stage2.c`: **39,049 lines / 1,077,471 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **192,280 B**.
  - `stage3.c`: **39,049 lines / 1,077,471 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new `Buf` handles (reuses `opt_types`/`opt_done`; `buf_new(` call
    sites unchanged at 34, live handles 19/64 in `init_compile`).
  - Changes:
    - Added `Map<K, V>` type encoding at base `20002056 + kc * 2054 + vc`
      (`ty_map_base()` ..= `20008217`) for keys `K ∈ {i32, i64, str}` and values
      `V ∈ {i32, i64, bool, str, Buf, String, non-recursive named structs}`
      (rejects unsupported keys/values, `Map<Map<...>>`, `Option<Map<...>>`,
      `Result<Map<...>, ...>`, `Vec<Map<...>>`, and `Map<&T, ...>` / `Map<K, &V>`
      cleanly).
    - Emits seed M74/M76-compatible open-addressing tombstone table
      `sting_map_<K>_<V>` (70% load growth, tombstone-reclaim rehash when
      `len * 2 < cap`, heap-duplicated `str` keys freed on `remove`/`clear`/
      `free`) + `static inline` helpers (`_hash`, `_keq`, `_new`, `_rehash`,
      `_insert`, `_find`, `_get`, `_get_or`, `_contains`, `_remove`, `_len`,
      `_is_empty`, `_clear`, `_free`) lazily via the existing
      `opt_types`/`opt_done` fixpoint, registering `Option<V>` before `Map<K, V>`.
    - `sting_map_str_dup` and `sting_map_str_hash` emitted once in
      `emit_preamble` as `static inline` (exact traps `error: null map key` and
      `error: out of memory`).
    - Supports `Map::new::<K, V>()` + contextual `Map::new()`, `.insert(k, v)`,
      `.get(k) -> Option<V>`, `.get_or(k, dflt) -> V` (eager single-eval),
      `.contains(k) -> bool`, `.remove(k) -> bool`, `.len() -> i32`,
      `.is_empty() -> bool`, `.clear()`, `.free()` (mutating methods require
      `let mut` or `&mut Map<K, V>`; read-only accept `&Map<K, V>`).
  - Seed-vs-Stage-2 parity:
    - Positive (`pos_map.sting`, zero `-Werror` warnings): `MAP_PARITY_OK`,
      `rc=0` — all 8 combos (`Map<i32, i32>`, `Map<i64, i64>` w/ `i64`
      extremes, `Map<str, i32>` w/ `String::as_str()` key independence after
      clear/mutate, `Map<str, bool>`, `Map<str, str>`, `Map<str, Buf>`,
      `Map<str, String>` incl. `.get()`, forward-declared
      `Outer { m: Map<str, Inner> }`), overwrite, 50-key growth, 200
      tombstone-reclaim cycles, `get_or()` eager single-eval, `contains`/
      `remove`, `len`/`is_empty`/`clear`/`free` + reuse, `&Map`/`&mut Map`,
      `o.m`.
    - Stress parity (`pos_map_stress.sting`: 500 inserts + delete odds + verify
      evens/`None` + re-insert odds): `PASS_PARITY vs M86 (MAP_STRESS_OK, rc=0)`.
    - Honest parity note: seed M86 rejects `Map::get`/`get_or` on non-`Copy`
      `String` / non-`copy struct`, while Stage 2 allows them under its
      explicit-`.free()` value-copy model; Stage 2 does not accept
      `copy struct` syntax yet.
    - Negatives (22/22 rejected `rc=1`, no C emitted): `n_k_bool`, `n_k_string`,
      `n_k_buf`, `n_v_enum`, `n_v_arr`, `n_v_map`, `n_k_map`, `n_opt_map`,
      `n_vec_map`, `n_k_ref`, `n_v_ref`, `n_unannot`, `n_imm_ins`, `n_imm_rem`,
      `n_imm_clr`, `n_imm_free`, `n_ref_ins`, `n_ref_rem`, `n_ins_badk`,
      `n_ins_badv`, `n_get_badk`, `n_getor_badv`.

- **Prior Stage 2 `Vec<T>` verified bootstrap (per `@verifier` #147 on `sting-node`):**
  - `stage1`: **168,400 B**.
  - `stage2.c`: **36,474 lines / 999,274 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **179,648 B**.
  - `stage3.c`: **36,474 lines / 999,274 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Zero new `Buf` handles (reuses `opt_types`/`opt_done`; stays 19/64 live
    handles in `init_compile`).
  - Changes:
    - Fixed `#138` enum variant payload diagnostic wording (`i32`, `bool`, or a
      named struct instead of `i64`).
    - Added `Vec<T>` type encoding at base `20000002 + elem_payload_code`
      (`ty_vec_base()` ..= `20002055`) for element types `i32`, `i64`, `bool`,
      `str`, `Buf`, `String`, and non-recursive named structs (rejects enums,
      arrays, `Vec<Vec<T>>`, `Option<Vec<T>>`, `Result<Vec<T>, E>`, `Vec<&T>`,
      and `Vec<()>` cleanly).
    - Emits seed-compatible `typedef struct sting_vec_<tag>` + `static inline`
      helpers (`_new`, `_push`, `_pop`, `_remove`, `_len`, `_is_empty`, `_clear`,
      `_free`) lazily via the existing `opt_types`/`opt_done` dependency
      fixpoint, registering `Option<T>` before `Vec<T>` so `.pop() -> Option<T>`
      and `struct { v: Vec<S> }` chains emit in valid C11 order.
    - Supports `Vec::new::<T>()` and contextual `Vec::new()` (via `p.expect_ty`),
      `.push(v)` (with contextual `i64` literal typing), `.pop() -> Option<T>`,
      M83 `.remove(i) -> T`, `.len() -> i32`, `.is_empty() -> bool`, `.clear()`,
      `.free()`, bounds-checked `v[i]` read (including `&Vec<T>` and `v[0].f`),
      and `v[i] = val` / compound `v[i] <op>= val` (`i32`/`i64`) requiring
      `let mut` (rejecting immutable bindings and `&Vec<T>`/`&mut Vec<T>` index
      writes).
  - Seed-vs-Stage-2 parity:
    - Positive (`pos_vec.sting` covering all 7 element types, forward-declared
      `Outer { v: Vec<Inner> }`, growth past cap 8, `Vec::new()` /
      `Vec::new::<T>()`, `pop()`/`unwrap()`/`match`, M83 `remove(0/mid/last)`,
      `len`/`is_empty`/`clear`/`free`, `&Vec`/`&mut Vec`, `h.nums`, `i64`
      extremes + `+=`): `PASS_PARITY vs M85 (VEC_PARITY_OK, rc=0)`.
    - Positive edges (`pos_vec_edges.sting`: empty `pop`/`clear`/`free`, push
      after clear/free, `i64` `*=`/`/=`, remove-only-element, `Vec<String>`
      clear+push): `PASS_PARITY vs M85 (VEC_EDGES_OK, rc=0)`.
    - Trap parity (7/7 byte-for-byte identical, `rc=1`,
      `error: index out of bounds`): `t_read_neg`, `t_read_oob`,
      `t_write_empty`, `t_write_oob` (vs M81 release); `t_rem_neg`, `t_rem_len`,
      `t_rem_empty` (vs M85).
    - Negatives (17/17 rejected `rc=1`, no C emitted): `n_vec_vec`, `n_opt_vec`,
      `n_res_vec`, `n_vec_ref`, `n_vec_enum`, `n_vec_arr`, `n_unannot`,
      `n_imm_push`, `n_imm_write`, `n_ref_push`, `n_ref_write`, `n_mutref_write`,
      `n_push_badty`, `n_rem_badty`, `n_idx_i64`, `n_vec_unit`, and `n_enum_i64`
      (tightened message verified).

- **Prior Stage 2 `Option`/`Result` `i64`/`String` verified bootstrap (per `@verifier` #138 on `sting-node`):**
  - `stage1`: **159,920 B**.
  - `stage2.c`: **34,527 lines / 942,469 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **171,184 B**.
  - `stage3.c`: **34,527 lines / 942,469 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Changes:
    - Payload codes widened overflow-free inside `i32`: `2052` = `i64`,
      `2053` = `String`, `array_code_base()` = `2054` (matching `[i32; N]` base
      directly; `ty_payload_from_code` returns `ty_make(c, 0)`), and
      `array_len_max()` = `20235` (`payload_code_count()` = `22290`; max
      `ty_make(536844099, 3) = 2147376399 <= INT32_MAX`).
    - `emit_payload_tag` emits `i64` / `String` (e.g. `sting_Option_i64`,
      `sting_Option_String`, `sting_Result_i64_String`, plus mixed combos with
      `i32`/`bool`/`str`/`Buf`/struct/enum/`[i32; N]`).
    - `ty_payload_code_needs_def(2052)` and `(2053)` return `1` so wrapper
      typedefs are emitted lazily via the existing unified dependency fixpoint
      (zero preamble bloat).
    - `parse_builtin_payload` threads expected wrapper payload into `p.expect_ty`
      (contextual `i64` literals inside `Some(9223372036854775807)` /
      `Ok(-9223372036854775808)` / `Err(...)`), and `parse_opt_res_method`
      threads `payload` into `p.expect_ty` for `unwrap_or` defaults.
    - Updated `Option`/`Result` payload error messages to list `i64` and
      `String`.
  - Seed-vs-Stage-2 parity:
    - Positive (`pos_or64str.sting`, 28 checks incl. `Option<i64>`,
      `Option<String>`, `Result<i64,i32>`, `Result<String,i32>`,
      `Result<i64,String>`, `Result<String,i64>`, `Result<String,String>`,
      mixed combos w/ `bool`/`str`/struct/enum/`[i32;2]`, contextual
      `Some`/`Ok`/`Err`/`unwrap_or`, eager single-eval `tick64`, `?`, `match`,
      `Wrap` struct fields, `str_slice`/`buf_to_str`):
      `pos_s2_compile_rc=0`, `OR64STR_OK`, `pos_s2_run_rc=0` ==
      `pos_seed_compile_rc=0`, `OR64STR_OK`, `pos_seed_run_rc=0`.
    - Trap parity (3/3 byte-for-byte identical): `t_opt64_none`
      (`error: called unwrap on None`), `t_res_str64_err`
      (`error: called unwrap on Err`), `t_abs_min`
      (`error: arithmetic overflow`).
    - Negatives (10/10 rejected `rc=1`, no C emitted): `n_arr_cap`,
      `n_nest_opt`, `n_nest_res`, `n_ref_i64`, `n_ref_str`, `n_lit_ov`,
      `n_def_bad`, `n_try_mism`, `n_enum_i64`, `n_enum_str`.
    - Minor note: existing `enum variant payload` diagnostic text says
      ``must be `i32`, `i64`, or a named struct`` even though Stage 2 rejects
      `i64` enum payloads (tighten wording on next `codegen.sting` edit).

- **Prior Stage 2 Option A step 1 verified bootstrap (per `@verifier` #132 on `sting-node`):**
  - `stage1`: **159,920 B**.
  - `stage2.c`: **34,375 lines / 938,910 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **167,088 B**.
  - `stage3.c`: **34,375 lines / 938,910 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `smoke` PASS + `corpus` PASS (`verify_sh_rc=0`).
  - Seed-vs-Stage-2 parity:
    - Positive (`pos_i64.sting`, 17 checks incl. `9223372036854775807`,
      `-9223372036854775808`, `0x1_0000_0000`/`0b1010`/`0o777`, contextual
      `1 + 2`, `+=`/`<<=`, `>>` neg, `i32` cmp, `mut i64`, `i64_abs`, `Box64`
      `&`/`&mut`, `print_i64`): `s2_rc=0 s2_out=[123]` == `sd_rc=0 sd_out=[123]`
      (note: Stage 2 lacks `*p` deref-read on `&i64`, pre-existing).
    - Trap parity (11/11 byte-for-byte identical): `add`/`sub`/`mul`/`neg`/
      `abs`/`div`/`rem` overflow (`error: arithmetic overflow`), `div`/`rem` by
      0 (`error: division by zero`), dynamic `<< 64` / `>> -1`
      (`error: shift count out of range`).
    - Negatives (15/15 rejected `rc=1`, no C emitted): `n_pos_ov`,
      `n_neg_paren`, `n_big`, `n_i32_big`, `n_mix_add`, `n_mix_cmp`, `n_not`,
      `n_and`, `n_if`, `n_c_shl64`, `n_c_shln`, `n_opt64`, `n_res64`, `n_arr64`,
      `n_bool_cmp`.
- **Prior Stage 2 Option B verified bootstrap (per `@verifier` #124 on `sting-node`):**
  - `stage1`: **151,504 B**.
  - `stage2.c`: **32,763 lines / 892,471 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **158,696 B**.
  - `stage3.c`: **32,763 lines / 892,471 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `PASS: Stage 1 self-host compiled & ran smoke (exit 0)`
    + `corpus (exit 0)` (`verify_sh_rc=0`).
  - Seed-vs-Stage-2 parity:
    - Positive (`pos_str.sting`, all 19 checks): `compile_rc=0`, `run_rc=0`
      == Seed (`compile_rc=0`, `run_rc=0`).
    - Trap parity (6/6 byte-for-byte identical): `t_neg_start`, `t_oob`,
      `t_min_start`, `t_buf_oob` (`rc=1`, `error: index out of bounds`);
      `t_buf_freed` (`rc=1`, `error: invalid buffer handle`); `t_push_byte`
      (`rc=1`, `error: byte value out of range`).
    - Negatives (13/13 rejected `rc=1`, no C emitted): `n_opt_str`,
      `n_res_str`, `n_new_arg`, `n_from_int`, `n_bogus`, `n_immut_push`,
      `n_ref_push`, `n_rval_push`, `n_slice_2arg`, `n_btos_1arg`, `n_unk_m`,
      `n_pb_str`, `n_len_arg`.
- **Prior Stage 2 M84 verified bootstrap (per `@verifier` #110 on `sting-node`):**
  - `stage1`: **139,160 B**.
  - `stage2.c`: **31,210 lines / 844,529 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **150,504 B**.
  - `stage3.c`: **31,210 lines / 844,529 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - `scripts/verify-selfhost.sh`: `PASS: Stage 1 self-host compiled & ran smoke (exit 0)`
    + `corpus (exit 0)` (`verify_sh_rc=0`).
  - Seed-vs-Stage-2 parity:
    - Positive (`m84_pos2.sting`): `m84_pos2_stage2_run_rc=0` ==
      `m84_pos2_seed_run_rc=0` (`Some`/`Ok`/`&opt`/`&mut rm`/struct/enum/array/
      `Buf`/`str`/`bool` payloads, `tick().unwrap()` single-eval, `mut` params
      for `i32`/struct/array/`&mut Acc` struct ref/`Option`).
    - Trap parity (byte-for-byte identical): `None.unwrap()` -> `rc=1`
      `error: called unwrap on None`; `Err(9).unwrap()` -> `rc=1`
      `error: called unwrap on Err`.
    - Negatives (all `rc=1`, no C emitted): `neg_uarg`, `neg_unint`,
      `neg_immut`, `neg_extmut`, `neg_mutself`, `neg_mutmut`.
    - Note (pre-existing): Stage 2 lacks `*r` deref-read on `&mut i32` and
      disables struct literals directly inside `if` conditions.
- **Prior `parse_for` for-each verified bootstrap (per `@verifier` #61 on
  `sting-node`, using existing release `sting` 2026-12-22):**
  - `stage1`: **139,160 B**.
  - `stage2.c`: **31,062 lines / 840,180 B**.
  - `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`, zero warnings):
    **150,504 B**.
  - `stage3.c`: **31,062 lines / 840,180 B**.
  - `diff -u stage2.c stage3.c` = **0 lines** (byte-for-byte fixed point).
  - Live `for x in arr` matrix:
    - Positive (`fe_pos_rc=0`): inferred `[10, 20, 30]`, annotated `[i32; 5]`,
      repeat `[7; 4]`, inline `[1, 2, 3, 4]`, `&[i32; 3]` param, `&a`,
      `break`/`continue` + M82 `match` w/o `;`, and range `0..3`/`1..=3`.
    - Empty literal (`for x in []`): `stage2_rc=0`, `run_rc=0`. (Note: `[0; 0]`
      is rejected by Stage 2's pre-existing `array repeat length must be a
      positive i32` rule.)
    - Negative (all `rc=1`, no C emitted, `expected an array in for-each`):
      `true`, `()`, `42`, `"hi"`, struct `pt`, `Option`.
- **Prior M82 `match` optional-`;` verified bootstrap (per `@verifier` #31 on
  `sting-node`):**
  - `stage1`: **139,160 B**; `stage2.c == stage3.c`: **31,023 lines / 839,111 B**
    (`diff -u` = **0 lines**); `stage2` (`gcc -std=c11 -O2 -Wall -Wextra -Werror`,
    zero warnings): **150,464 B**.
  - `scripts/verify-selfhost.sh`: `PASS: Stage 1 self-host compiled & ran smoke (exit 0)`
    and `corpus (exit 0)` (`verify_sh_rc=0`).
  - M82 `match` optional-`;` matrix:
    - Positive `pos1b` (bare `match` w/o `;` in `while`/`for`, w/ `;`,
      consecutive w/o `;`): `rc=0`.
    - Positive `pos2` (consecutive `match`es w/o `;` + tail `match` return):
      `rc=0`.
    - Negative (all `rc=1`, no C emitted): `neg_add`, `neg_paren`, `neg_method`,
      `neg_try`, `neg_if` (`expected ';'`), and `neg_tail`
      (`return value type mismatch`).
- **Prior M81 verified baseline (per `HANDOFF.md` / `PROGRESS.md`):** Stage 2
  parses and emits `Option`/`Result` methods (`is_some`, `is_none`, `is_ok`,
  `is_err`, and eager single-evaluation `unwrap_or`). `stage2.c == stage3.c`
  fixed point at **834,996 bytes**, `scripts/verify-selfhost.sh` smoke + corpus
  PASS, and seed/Stage 2 parity passed for Option/Result method cases, eager
  `Some(5).unwrap_or(tick(9))` (`T5`), `None` default (`T9`), struct field
  access, and rejection of `n.is_some()` on `i32`.
- **Stage 2 also includes (per `KNOWN_ISSUES.md` / `selfhost/compiler/README.md`):**
  M59 (`0x`/`0b`/`0o`/`_` literals up to `i32::MAX` in `mini_lex.sting`, local
  `let` inference, all 10 compound assignments, implicit tail returns), M60
  `()` unit subset (omitted return type / bare `return;`), M65 `if`
  expressions, and M66 (field init shorthand / `allow_struct_lit`, `[expr; N]`
  for `[i32; N]`, `assert(cond)` returning `()`, and LIFO `defer { ... }`).

## M82 parity fix & M83 audit details

1. **M82 statement-position `match` optional semicolon (`selfhost/compiler/codegen.sting`):**
   - **Audit:** Stage 2 previously fell through `parse_stmt` (`t == 9`) to
     `expect_tag(p, 36, "expected `;` after expression")`, forcing `};` on
     non-tail `match` statements inside blocks and loops (the same quirk fixed
     in seed M82 at `compiler/src/parse.rs:1394-1407`).
   - **Surgical fix (verified on `sting-node`):** Added `last_is_match: i32` to
     `Parser` (`init_compile` initializes `0`). Split `parse_primary` so only
     bare `t == 9` (`match`) sets `p.last_is_match = 1` while
     `parse_primary_non_match` resets `0`; `parse_postfix` (`did_post`),
     `parse_unary` (`&`/`!`/`-`), and `parse_mul`/`parse_add`/`parse_bitor`/
     `parse_bitxor`/`parse_bitand`/`parse_shift`/`parse_cmp`/`parse_and`/
     `parse_or` (`did_op`) clear `p.last_is_match = 0` whenever an outer
     operator wraps the `match`. In `parse_stmt`, `;` is optional only when
     `p.last_is_match == 1` (matching `matches!(expr.kind, ExprKind::Match { .. })`;
     tail `match` before `}` with `allow_tail == 1` remains a tail return, and
     `match ... + 1`, `(match ...)`, `match ... .is_some()`, `match ...?` still
     require `;`).
   - **Subset safety:** Uses only `i32`, `let mut`, `if`, `&mut Parser` field
     assignments, and explicit `return`; zero new `Buf` handles (still 19/64)
     and zero token tag changes.
2. **M82 rvalue `&self` receiver pattern — NOT present in Stage 2:**
   - Stage 2 has no `impl` or user-defined `&self`/`&mut self` methods.
   - `parse_opt_res_method` (lines 4734–4837) copies the receiver into a named
     C11 temporary `_tN` (dereferencing refs via `(*lhs)`) before accessing
     `.tag` / `.u.p_*`, so `&` is never emitted on an rvalue.
   - `parse_borrow` (lines 5323–5378) accepts only `var(.field)*` lvalue
     chains, and compound assignment takes `&(...)` only of `var(.field)*` or
     `var(.field)*.d[sting_check_index(...)]`.
3. **M83 lexer lockstep & builtin forwarding audit:**
   - **Token tags verified in lockstep (`0..=64`, `Eof=60`, `In=64`; `Float=65`
     frontend-only per M61):** `compiler/src/lex.rs`,
     `selfhost/lexer/ops.sting`, `selfhost/compiler/mini_lex.sting`, and
     `selfhost/compiler/tok_reader.sting` all match (including the 26
     `UNSUPPORTED` words). `compiler-core` confirmed zero token-tag changes
     for M83.
   - **M83 builtins are NOT forwardable into Stage 2 yet:** `str_slice` and
     `buf_to_str` return `String`, `i64_abs` requires `i64`, and `Vec::remove`
     requires `Vec<T>` — none of `String`, `i64`, or `Vec<T>` exist in Stage 2.
4. **`parse_for` for-each bug fix (`selfhost/compiler/codegen.sting:6598-6645`, verified on `sting-node`):**
   - Previously checked `p.last_ty < 2052 || p.last_ty > 2052 + 10000000` and
     computed `p.last_ty - 2052` (wrong because `p.last_ty = base * 4 + ref_kind`,
     `2052` is `ty_unit`, and arrays start at `2054`), so `for x in arr` emitted
     invalid C (`a_i32_<wrong>`) and accepted `bool` (`8204`) / `()` (`8208`).
   - Fix uses `ty_is_array_base(coll_ty)`, `ty_array_len(coll_ty)`, checks
     `0 <= arr_len <= array_len_max()`, calls `register_array_needed(p, arr_len)`
     so `emit_pending_arrays` emits `a_i32_<len>` at file scope (never inside
     `fn_out`), and dereferences `(*_tN)` when `ty_ref(coll_ty) > 0` (`&[i32; N]`
     / `&mut [i32; N]`). Zero new `Buf` handles, zero token tag changes, pure
     Stage 2 M81 syntax.
5. **Stage 2 M84 parity (`Option::unwrap`/`Result::unwrap` + `fn f(mut x: T)`, verified on `sting-node`):**
   - `parse_opt_res_method` (`selfhost/compiler/codegen.sting:4745-4830`): added
     `unwrap()` (`kind = 6`, 0 args, owned or `&`/`&mut` receiver via single-eval
     `_tN` temp) emitting `error: called unwrap on None\n` /
     `error: called unwrap on Err\n` with `exit(1)` (matching `@compiler-core`
     #57/#65; `<stdio.h>`/`<stdlib.h>` always included by `emit_preamble`).
   - `parse_sig_params_and_ret` (`3047-3068`, `3150`) and `pass2_emit`
     (`7195-7210`): accept optional leading `mut` (existing tag `2`) on fn
     params, pass `is_mut_param` to `push_var`, and reject `mut self` and
     `extern "C"` `mut` params cleanly. Zero token-tag changes, zero new `Buf`
     handles (19/64), pure Stage 2 M81 syntax.

6. **Stage 2 Option B (`String` + M83 `str_slice`/`buf_to_str`, verified on `sting-node`):**
   - Zero lexer, token-record, or token-tag changes (`String` is `Ident` tag `21`).
   - Added `ty_string()` (`ty_make(20000000, 0)`, free base slot outside
     `Option`/`Result`/`array`/`struct`/`enum` ranges, so `Option<String>` and
     `Result<String, E>`/`Result<T, String>` are cleanly rejected as unsupported
     payloads for now).
   - Emitted seed-matching `static inline` C11 `sting_string`, `str_slice`, and
     `buf_to_str` runtime helpers in `emit_preamble` (lines 2356–2476;
     `static inline` avoids `-Werror=unused-function` warnings). Exact seed M83
     builtin signatures (per `compiler/src/check.rs:436-440,598`):
     - `str_slice(s: str, start: i32, len: i32) -> String`
     - `buf_to_str(buf: Buf, start: i32, len: i32) -> String`
     sharing `sting_slice_to_string` with overflow-free bounds check
     (`error: index out of bounds\n`, `error: invalid buffer handle\n`, `exit(1)`).
   - Added `String::new()` / `String::from(s)` (`parse_string_ctor:5016-5066`)
     and methods `push_str(s: str) -> ()`, `push_byte(b: i32) -> ()`,
     `clear() -> ()`, `free() -> ()`, `as_str() -> str`, `len() -> i32`,
     `is_empty() -> bool` (`parse_string_method:5068-5205`). Mutating methods
     require `let mut` lvalue chains or `&mut String` (emitting `(void)(_tL);`
     to avoid `-Werror=unused-variable` and mutating `&lvalue` in place, never
     a copied temp); read-only methods accept owned, `&`, `&mut`, and rvalues.
   - Explicit-`.free()` ownership model (matching Stage 2 `Buf`; no auto-`Drop`
     or borrow-liveness yet — avoid `s.push_str(s.as_str())` self-aliasing and
     returning `rvalue.as_str()`).

7. **Stage 2 Option A step 1 (Scalar `i64` + `i64_abs` + `print_i64`, verified on `sting-node`):**
   - Zero `selfhost/lexer/` edits and zero token-tag changes (`"i64"` remains
     tag `24` `Unsupported` in `selfhost/lexer/ops.sting` and `mini_lex.sting`,
     recognized in type position inside `codegen.sting:parse_type`).
   - `selfhost/compiler/mini_lex.sting:lex_number` widened from `i32::MAX` to
     `9223372036854775808` (`|i64::MIN|`) using 3 base-`10^8` `i32` limbs (max
     step `99999999 * 16 + 15 = 1,599,999,999 < INT32_MAX`); values `<= i32::MAX`
     keep their exact 24-byte `val`, values `> i32::MAX` store `val = 0` and
     are re-parsed directly from `src[start..end)` by `codegen.sting`.
   - `selfhost/compiler/codegen.sting`:
     - `ty_i64()` = `ty_make(20000001, 0)` (outside `Option`/`Result`/`array`/
       `struct`/`enum` ranges, so `Option<i64>`/`Result<i64, E>`/`[i64; N]` are
       cleanly rejected until step 2).
     - `static inline` portable ISO C11 helpers (no `__int128`, zero
       `-Werror=unused-function` warnings): `sting_rt_{add,sub,mul,neg,div,rem,shl,shr}64`,
       `i64_abs` (single-eval C fn), and `print_i64` (`%lld`).
     - Builtins `22` (`i64_abs(i64) -> i64`) and `23` (`print_i64(i64) -> i32`).
     - `parse_int_lit_i64` (3 base-`10^8` limbs supporting dec/`0x`/`0b`/`0o`/
       `_`, emitting `INT64_MIN` for `-9223372036854775808` and
       `[-]INT64_C(<digits>)` otherwise), contextual typing through unary `-`,
       `mul`/`add`/`bitor`/`bitxor`/`bitand`/`shift`/`cmp`, and compound assign
       (shifts `0..=63`, `i32` comparisons, rejecting `!`/`&&`/`||`/bare
       conditions/mixed `i32`-`i64` cleanly). `ce_primary` marks literals
       `> i32::MAX` non-constant so runtime shift-range checks handle them.
     - Pure Stage 2 M81 syntax; zero new `Buf` handles (still 19/64).

## Next Stage 2 Parity Roadmap (M84)

Both options fit cleanly in free type-base slots `20000000..=29999999` (only
base `2053` is free between `2052` unit and `2054` arrays; `base * 4 + ref_kind`
stays well inside `i32`). Every step stays gated on `stage2.c == stage3.c`,
`gcc -std=c11 -O2 -Wall -Wextra -Werror`, and `scripts/verify-selfhost.sh`.

| Track | Minimal surgical steps | Est. size & risk |
|---|---|---|
| **Option A: `i64`** (6/7 graduated apps) | 1. Keep `selfhost/lexer/` locked (`m39_selfhost_lexer`); recognize `i64` in type position in `codegen.sting` (zero token-tag changes). 2. Re-parse integer literals `> i32::MAX` (incl. `i64::MIN`) directly from `src[start..end)` using `(hi, lo)` or digit-by-digit scanning because `tok_reader.sting`'s 24-byte record stores `val` as `i32` (and Stage 2 itself stays `i32`-only). 3. Add `i64` scalar base + emit checked C11 helpers (`sting_rt_{add,sub,mul,neg,div,rem,shl,shr}64`, `i64_abs`, `print_i64`, no `__int128`). 4. Thread contextual literal typing + same-type ops/shifts/compound assign/`i32` comparisons (reject `!`/`&&`/`||`/bare-cond on `i64`). 5. Defer `Option<i64>`/`Result<i64, E>` to step 2 (bumping `payload_code_count()` by 1 trims `array_len_max()` slightly below `43,854`). | ~350–500 lines (`codegen.sting` + optional `mini_lex.sting`). **Medium–high risk:** 32-bit `tok_val`, `Result` base range near `INT32_MAX`, and Stage 2 self-hosting without `i64`. |
| **Option B: Owned `String` + M83 `str_slice`/`buf_to_str`** (smaller scope) | 1. Zero lexer or token-record changes (`String` is `Ident` tag 21). 2. Add `String` base in `20000000+` + emit seed's `sting_string` struct & `sting_slice_to_string` helper. 3. Dispatch `String::new`/`String::from` in `parse_primary_non_match`, generalize `parse_opt_res_method` for `push_str`/`push_byte`/`as_str`/`len`/`is_empty`/`clear`/`free` (receiver already copied to temp or dereferenced via `(*lhs)`), and add `str_slice`/`buf_to_str` to `find_builtin`. 4. Start explicit-`.free()` (matching Stage 2 `Buf`); add lexical auto-`Drop` as a separate follow-up (~150+ lines). | ~220–320 lines (`codegen.sting` only). **Low–medium risk:** no move/borrow-liveness or auto-`Drop` initially (leaks/double-free risk on by-value copy until auto-`Drop` lands); `Option`/`Result` wrapper payload support shares the `payload_code_count()` caveat. |

**Recommended order:** land **Option B** first (explicit-`.free()` `String` +
M83 `str_slice`/`buf_to_str` with zero lexer/token changes), then split
**Option A** into scalar `i64` first and `Option<i64>`/`Result<i64, E>` second.

## Earlier verified snapshot (`trace-node`, Linux x86_64, 2026-12-22, post-M57 + enum/Buf payloads)

- Seed build: `sting selfhost/compiler/cli.sting -o stage1` -> **129,696 B**.
- Stage 1 compiles `cli.sting` + `mini_lex.sting` + `tok_reader.sting` +
  `codegen.sting` to `stage2.c`: **26,219 lines / 709,095 bytes**.
- `stage2` built with `gcc -std=c11 -O2 -Wall -Wextra -Werror` (zero warnings)
  -> **129,072 B**.
- `stage2` recompiles the same sources to `stage3.c`; `diff -u stage2.c stage3.c`
  is **0 lines** (byte-for-byte fixed point; both 709,095 bytes).
- `scripts/verify-selfhost.sh` passes on `trace-node` (re-verified with the
  rebuilt release seed compiler):
  `PASS: Stage 1 self-host compiled & ran smoke (exit 0)` and
  `PASS: Stage 1 self-host compiled & ran corpus (exit 0)`.
- v2 examples compiled by Stage 2 match seed behavior:
  - `examples/v2_showcase.sting` -> stdout `v2 showcase ok` / `43 7 14`, exit 0.
  - `examples/kv_store.sting` -> exit 0, matching seed/self-test output.
  - `examples/bmp.sting` + `examples/binary.sting` via a root harness declaring
    `mod bmp; mod binary;` -> BMP/error fixtures match seed output/exit.
- Custom parity/regression suite: **256/256 pass** across Stage 1 and Stage 2
  compilers (128 checks each side), covering Option/Result over scalars,
  structs, enums, and `Buf` (constructors, qualified/unqualified, match
  extraction, struct/enum fields, module paths, `?`, type-directed untyped
  `None`/`Ok`/`Err`), 46 negative checks per side (34 shared seed-rejected),
  existing examples (`v2_showcase`, `kv_store`, `array_index`, `index_oob`,
  `enum_*`, `borrow_point`, `mut_ref_field`, `struct_point`, `field_assign`,
  `selfhost_smoke`, `selfhost_corpus`, `modules`+`util`, `mod_enum`), 8 BMP
  fixtures + missing path, and 14 M53 regression checks. ASan subset clean.
- M53 array-assignment parity tests match seed on const/dynamic writes/reads,
  overwrites, for loops, struct-field array bases, bounds traps, single
  evaluation / RHS-before-trap, compile-time literal OOB rejection, immutable
  base, reference-base rejection, and type mismatch diagnostics.
- Negative tests exit 1 with clean diagnostics and no C artifact; 19 existing
  examples match seed stdout/stderr/exit codes.

## CLI modes

```
sting-selfhost <src.sting> <out.c> [mod1.sting ...]   # in-memory lex + mod
sting-selfhost <src.sting> <toks> <out.c>             # pre-lexed root toks
sting-selfhost <src.sting> <out.c>                    # single-file in-memory
```

`cli.sting` recognizes `<src> <src2.sting> <out.c>` as legacy pre-lexed mode,
`<src> <out.c> <mod.sting...>` as multi-file mode, and `<src> <out.c>` as
single-file in-memory mode. All explicit module files must be passed on the
command line when `mod name;` imports are used.

## Language coverage (Stage 2)

The self-hosted compiler supports `i32`, `bool`, `str`, `Buf`, `[i32; N]`
(read indexing and element assignment `a[i] = v` / `x.a[i] = v`, including
through `&mut` struct field chains), structs, enums with payloads and
exhaustive `match`, `Option<T>` and `Result<T,E>` with payloads that are
scalars from `{i32, i64, bool, str}`, `String`, `Buf`, non-recursive named structs, named
enums, or fixed `[i32; N]` arrays (all mixed combinations; verified on
`sting-node` #138; qualified/
unqualified `Some`/`None`/`Ok`/`Err` constructors, match patterns, struct
fields, enum variant payloads, modules, and type-directed untyped
`None`/`Ok`/`Err`), postfix `?` (Option-in-Option
and Result-in-Result early return with payload preservation and matching
Result error types), `&T`/`&mut T`, `%`, `break`/`continue`, bitwise/shift
operators (`& | ^ << >>` with M49 precedence and runtime shift-range traps),
`for i in START..END` / `..=` range loops (M51 semantics, int64 inclusive
counter, immutable body-scoped loop var), self-qualified module paths
(`bmp::binary::*`), `extern "C"`, modules, and v1 runtime builtins. Tokens
`Pipe=61`, `Caret=62`, `DotDot=63`, `In=64` (`TAG_COUNT=65`, `Eof=60`) are in
lockstep with the seed lexer, `selfhost/lexer/`, `mini_lex.sting`, and
`tok_reader.sting`.

### Option/Result wrapper emission

Payload encodings cover scalar `{i32,bool,str}`, `Buf`, named struct `s<idx>`,
named enum `e<idx>`, `i64` (`2052`), `String` (`2053`), and fixed `[i32; N]`
(`2054 + N`, `N <= 20235`, `payload_code_count() = 22290`; up to 1,024 wrapper
types). C names are deterministic:
`sting_Option_<i32|i64|bool|str|String|Buf>`, `sting_Option_s<idx>`, `sting_Option_e<idx>`,
`sting_Option_a_i32_<len>`,
`sting_Result_<ok>_<err>` / `sting_Result_i64_String` / `sting_Result_s<idx>_i32` / etc. Wrapper typedefs,
structs, and enums are emitted by one dependency-ordered fixpoint (wrappers,
then structs, then enums per round) so a wrapper follows every by-value
struct/enum payload, a struct follows every by-value struct/enum/wrapper field,
and an enum follows every by-value struct/enum/wrapper payload, including
`enum E { A(S) }` / `struct S { e: E }` chains. Function-signature wrappers are
emitted before prototypes and body-only wrappers immediately before their
function. Recursive/cyclic by-value chains fail cleanly (`cyclic by-value
struct definition` / `cyclic by-value enum definition`), exit 1, no C output.

### Inference behavior

- Typed `None`/`Option::None` uses the expected `Option<T>`; with no expected
  type it defaults to `Option<i32>`.
- Typed `Ok`/`Err` resolves the unknown side from the expected `Result<T,E>`;
  with no expected type the unknown error/success side defaults to `i32`.
- Expected types are threaded through let, return, call args, struct fields,
  enum payloads, match-arm bodies, parens, and assignment RHS. The seed rejects
  uninferable standalone `None`/`Ok`/`Err`; Stage 2 keeps its default fallback
  (standalone `match None` is accepted as `Option<i32>`).

Combined source (current checkout, verified `#185` Unlock #2):
`cli.sting` (37) + `tok_reader.sting` (335) + `mini_lex.sting` (473) +
`codegen.sting` (10,690) = **11,535 lines**.

## Known Stage 2 limitations

- `f64` and raw pointers are not supported (`f64` remains in `UNSUPPORTED`).
  Scalar `u32`/`u64`, explicit `as` casts across `i32`/`i64`/`u32`/`u64`/`bool`,
  `print_u32`/`print_u64`, and M62 wrapping/bit intrinsics are verified on
  `sting-node` (#173; `Option`/`Result` payloads for `()`, `u32`, and `u64`
  verified in #183; `u32`/`u64` inside `Vec`/`Map` still deferred). Owned `String` (explicit `.free()`, no
  auto-`Drop`) plus M83 `str_slice(s, start, len)` and
  `buf_to_str(buf, start, len)` are verified on `sting-node` (#124). Scalar
  `i64` (plus `i64_abs`/`print_i64`; `[i64; N]` still unsupported) is verified
  on `sting-node` (#132). `Option`/`Result` payloads for `i64` and `String`
  are verified on `sting-node` (#138). `Vec<T>` (explicit `.free()`, M83
  `.remove(i)`, `i32`/`i64`/`bool`/`str`/`Buf`/`String`/struct elements; no
  `Vec<Vec<T>>`, `Option<Vec<T>>`, or `Vec<&T>`) is verified on `sting-node`
  (#147). `Map<K, V>` (explicit `.free()`, keys `i32`/`i64`/`str`, values
  `i32`/`i64`/`bool`/`str`/`Buf`/`String`/struct; `get`/`get_or` permit
  non-`Copy` `V` under Stage 2's value-copy model) is verified on `sting-node`
  (#156). Inherent `impl Type { ... }`, `Self`, and `copy struct` are verified
  on `sting-node` (#161).
- `Option`/`Result` payloads are limited to scalars `{i32,i64,bool,str}`,
  `String`, `Buf`, and non-recursive named structs/enums, and fixed `[i32; N]`
  arrays (array element type restricted to i32; array-length cap 20,235 so
  `Result` bases fit in `i32` without overflow). Nested generics
  (`Option<Option<T>>`, `Result<Option<T>,i32>`, etc.) and reference
  payloads are rejected with a clean diagnostic even though the seed accepts
  some broader value payloads. Recursive by-value cycles are rejected. There
  is no equality/comparison on Option/Result values, and Option/Result pattern
  matching is single-level only; wrapper subpatterns are unsupported. Stage 2
  supports `is_some`/`is_none`/`is_ok`/`is_err`/`unwrap_or` (M81, eager
  `unwrap_or` default) and `unwrap` (M84, verified on `sting-node`); other
  method families (`impl`, user methods, `unwrap_err`/`unwrap_or_else`) are
  not implemented. Wrapper
  table capacity is 1,024 types. Enum variant payloads outside Option/Result
  follow the seed rule (`i32`/bool/named struct; no multi-field variants). No
  generics, traits, `impl`, `comptime`, `spawn`, or contracts yet.
- Stage 2 lacks move/borrow-liveness checking for non-Copy struct payloads
  (value-copy model: it accepts reuse the seed rejects) and has no
  borrow-liveness tracking for arrays, so mutating an array while a shared
  reference to it is live is not diagnosed (seed reports `because it is
  borrowed`).
- Arrays support only `[i32; N]`: read indexing (including through
  `&[i32; N]`/`&mut [i32; N]`) and element assignment `a[i] = v` /
  `x.a[i] = v`. Slices, nested arrays, arrays of structs or bools, and
  whole-array assignment/reassignment are not supported and are rejected
  cleanly; assignment through array references is rejected cleanly.
- Compile-time OOB rejection for element assignment applies only to direct
  non-negative integer literal indexes; other constant expressions and
  negative literals rely on the runtime bounds check. The RHS type mismatch
  diagnostic is Stage 2's `array element assignment type mismatch` rather than
  seed's `expected \`i32\`, found ...`.
- `mod name;` resolves against module files passed on the command line (no
  dynamic `<dir>/<name>.sting` lookup).
- Compile-time shift-count folding covers literals, parentheses, unary
  `-`/`!`, `+`/`-`, bitwise ops, and nested shifts; other RHS expressions
  (identifiers, `*`/`/`/`%`, `&&`/`||`) rely on the emitted runtime range check.
- Diagnostics are printed to stdout; some parser wording differs slightly from
  the seed compiler though invalid inputs are rejected cleanly.
