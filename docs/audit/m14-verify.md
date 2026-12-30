# M14 independent verification (missing return, overflow, division by zero)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `67c01ca` (`67c01ca14be447c80ed6b2f48cc73c13d2bc64a7`) `Diagnose missing return, i32 overflow, and division by zero.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** Tests: **153** passed. Missing return is a Sting compile error (exit **1**, no exe). Runtime add overflow and `/ 0` abort with exit **1**. Constant overflow and constant `/ 0` are compile errors (exit **1**, no exe). `return_42` exits **42**. `str_hi` exits **11**. Guards did not break normal runtime add or divide: unique programs exited **42** and **11**.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 153 passed | **153 passed, 0 failed, 0 ignored** |
| `tests/fail/missing_return.sting`: sting exit 1, no exe, message about finishing without return | **exit 1**; no exe; `function \`main\` may finish without \`return\`` |
| `examples/overflow_add.sting` exits 1 with arithmetic overflow | **exit 1**; stderr `error: arithmetic overflow` |
| `examples/div_zero.sting` exits 1 with division by zero | **exit 1**; stderr `error: division by zero` |
| `return_42` exits 42 | **42** |
| `str_hi` exits 11 | **11** |
| constant overflow and constant `/ 0` are compile errors | **Confirmed** on unique temp programs: compile exit 1, no exe |
| git `67c01ca` | `git log -1 --oneline` is exactly that commit |

Verified because the passing programs ran **and** the failure modes (missing return, runtime overflow, runtime `/ 0`, constant overflow, constant `/ 0`) reproduced independently. Cargo was not locked; `cargo test --jobs 1` finished. Unique non-overflowing add and non-zero divide also ran, so the helpers are not a blanket abort.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `examples/overflow_add.sting`, `examples/div_zero.sting`, `examples/return_42.sting`, `examples/str_hi.sting`, `compiler/tests/fail/missing_return.sting`, `compiler/tests/fail/const_overflow.sting`, `compiler/tests/fail/const_div_zero.sting`, `compiler/tests/m14.rs`, `compiler/src/check.rs` (`check_fn` return-path, `fold_binary`, binary/unary overflow and `/ 0`), `compiler/src/codegen.rs` (`sting_rt_add` / `sting_rt_sub` / `sting_rt_mul` / `sting_rt_neg` / `sting_rt_div`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Missing return: after checking the body, `check_fn` requires `stmts_always_return`. Otherwise:

```
function `{name}` may finish without `return`
```

at the function name span. That is a checker rejection; it does not reach `cl.exe`.

Constant overflow / `/ 0`: `fold_arith` / `fold_binary` fold integer literals (not locals or calls). `checked_add` / `checked_sub` / `checked_mul` / `checked_div` / `checked_neg` map overflow to a compile error (`arithmetic overflowed \`i32\``). A folded divisor of `0` is `division by zero`. Locals are `Fold::NotConst`, which is why `overflow_add.sting` and `div_zero.sting` compile and abort at run time.

Runtime: every `+` `-` `*` `/` and unary `-` is emitted through a helper. Overflow prints `error: arithmetic overflow` and `exit(1)`. `/ 0` prints `error: division by zero` and `exit(1)`. `INT32_MIN / -1` is treated as overflow in `sting_rt_div`. Remainder `%` is not in the language.

Independent programs were written under `%TEMP%\sting-m14-verify\`, not under `examples/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.07s. Wall clock for the run was ~37 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **59** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m11.rs` | **4** | 0 | 0 |
| integration `tests/m12.rs` | **18** | 0 | 0 |
| integration `tests/m13.rs` | **10** | 0 | 0 |
| integration `tests/m14.rs` | **7** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 153 passed, 0 failed.** Matches 59 + 4 + 18 + 10 + 7 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M14 tests (7): `constant_overflow_is_sting_error`, `constant_div_zero_is_sting_error`, `missing_return_is_sting_error`, `return_42_still_exits_42`, `str_hi_still_exits_11`, `runtime_add_overflow_aborts`, `runtime_div_zero_aborts`. Finished in 1.72s.

Lib tests named for this slice: `check::tests::missing_return_is_compile_error`, `if_without_else_missing_return_is_error`, `if_else_both_return_is_ok`, `constant_division_by_zero_is_compile_error`, `variable_divided_by_constant_zero_is_compile_error`, `constant_add_overflow_is_compile_error`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–7 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Compile `compiler/tests/fail/missing_return.sting`

Source is `fn main() -> i32 { let x: i32 = 1; }` (no `return`).

```
sting compiler\tests\fail\missing_return.sting -o %TEMP%\sting-m14-verify\missing_return.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: function `main` may finish without `return`
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\missing_return.sting:1:4
  1 | fn main() -> i32 {
     |    ^
```

Sting `error:` + `file:line:col`. Checker rejection; it does not reach `cl.exe`.

---

## 4. Compile and run `examples/overflow_add.sting`

`let a: i32 = 2000000000; let b: i32 = 2000000000; return a + b;`. Locals are not folded, so this must compile and abort at run time (2_000_000_000 + 2_000_000_000 is outside i32).

```
sting examples\overflow_add.sting -o %TEMP%\sting-m14-verify\overflow_add.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact):

```
error: arithmetic overflow
```

Matches the claimed runtime abort.

---

## 5. Compile and run `examples/div_zero.sting`

`let z: i32 = 0; return 1 / z;`. The divisor is a local, so this must compile and abort at run time.

```
sting examples\div_zero.sting -o %TEMP%\sting-m14-verify\div_zero.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact):

```
error: division by zero
```

Matches the claimed runtime abort.

---

## 6. Compile and run `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m14-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 7. Compile and run `examples/str_hi.sting`

```
sting examples\str_hi.sting -o %TEMP%\sting-m14-verify\str_hi.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **11**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 8. Unique constant overflow is a compile error

Temp source `%TEMP%\sting-m14-verify\const_overflow_unique.sting` (not the crate fixture `2000000000 + 2000000000`):

```
fn main() -> i32 {
    return 2147483647 + 1;
}
```

```
sting const_overflow_unique.sting -o %TEMP%\sting-m14-verify\const_overflow_unique.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: arithmetic overflowed `i32`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m14-verify\const_overflow_unique.sting:2:12
  2 |     return 2147483647 + 1;
     |            ^
```

Checker rejection. Contrast with `overflow_add.sting`, where operands are locals and compile succeeded.

---

## 9. Unique constant `/ 0` is a compile error

Temp source `%TEMP%\sting-m14-verify\const_div_unique.sting` (not the crate fixture `1 / 0`):

```
fn main() -> i32 {
    return 5 / 0;
}
```

```
sting const_div_unique.sting -o %TEMP%\sting-m14-verify\const_div_unique.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: division by zero
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m14-verify\const_div_unique.sting:2:12
  2 |     return 5 / 0;
     |            ^
```

Checker rejection. Contrast with `div_zero.sting`, where the divisor is a local and compile succeeded.

---

## 10. Runtime add that does not overflow

Temp source `%TEMP%\sting-m14-verify\runtime_add_ok.sting`. Values go through `load` so they are not constant-folded:

```
fn load(n: i32) -> i32 {
    return n;
}

fn main() -> i32 {
    let a: i32 = load(20);
    let b: i32 = load(22);
    return a + b;
}
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Process exit: **42**
- Run stdout/stderr: empty

20 + 22 is 42. The overflow helper did not abort a representable add.

---

## 11. Runtime divide by a non-zero value

Temp source `%TEMP%\sting-m14-verify\runtime_div_ok.sting`:

```
fn load(n: i32) -> i32 {
    return n;
}

fn main() -> i32 {
    let n: i32 = load(99);
    let d: i32 = load(9);
    return n / d;
}
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Process exit: **11**
- Run stdout/stderr: empty

99 / 9 is 11. The division helper did not abort a non-zero divisor.

---

## 12. Git

```
$ git log -1 --oneline
67c01ca Diagnose missing return, i32 overflow, and division by zero.
```

Full hash `67c01ca14be447c80ed6b2f48cc73c13d2bc64a7`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 153 passed | **153 passed** as claimed |
| missing return: sting exit 1, no exe | **Reproduced** (`may finish without \`return\``) |
| `overflow_add` exits 1 with arithmetic overflow | **Reproduced** |
| `div_zero` exits 1 with division by zero | **Reproduced** |
| `return_42` exits 42 | **Reproduced** |
| `str_hi` exits 11 | **Reproduced** |
| constant overflow compile error | **Reproduced** (unique `2147483647 + 1`; exit 1, no exe) |
| constant `/ 0` compile error | **Reproduced** (unique `5 / 0`; exit 1, no exe) |
| runtime add/div still work when they should | **Reproduced** (exit 42 and 11) |
| git `67c01ca` | **Match** |

Passing programs ran. Failure modes reproduced. Guards did not break representable add or non-zero divide. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary.
3. This pass independently ran runtime **add** overflow and runtime `/ 0`. Runtime `-` `*` unary `-` and `INT32_MIN / -1` are implemented in the emitted helpers and covered by unit tests, but were not re-run as unique programs here.
4. Constant `/ 0` is a compile error even when the numerator is a local (`x / 0` in the lib tests). Runtime `/ 0` requires a non-constant divisor.
5. Backend is still emit-C + `cl.exe`. Overflow and `/ 0` aborts live in generated C helpers (`fprintf` / `exit(1)`), not in Sting source.
6. Remainder `%` is not in the language.

---

## Commands run (complete)

```
cd C:\Users\Crusher\Desktop\Sting
git log -1 --oneline
git rev-parse HEAD
git status --short

cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m14-verify\:
# compile tests\fail\missing_return.sting (sting exit 1, no exe)
# compile+run examples\overflow_add.sting (exit 1, arithmetic overflow)
# compile+run examples\div_zero.sting (exit 1, division by zero)
# compile+run examples\return_42.sting (exit 42)
# compile+run examples\str_hi.sting (exit 11)
# compile unique 2147483647 + 1 (compile exit 1, no exe)
# compile unique 5 / 0 (compile exit 1, no exe)
# compile+run unique load(20)+load(22) (exit 42)
# compile+run unique load(99)/load(9) (exit 11)
```

No commit.
