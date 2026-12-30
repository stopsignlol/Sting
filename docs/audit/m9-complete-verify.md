# M9 independent verification (complete slice)

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `52c3726` (`52c372669ca49c4eb2e1da4e579598aaffdf0571`) `Implement M9 trait+impl calls and comptime integer fold.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** Trait and comptime actually ran on this machine, not only as rejected keywords. `examples/trait_answer.sting` exits **11**. `examples/comptime_int.sting` exits **14**. `examples/generic_id.sting` exits **10**. Independent programs with different names and different arithmetic also compiled and ran (exit **9** and **7**). A method call on a type with no impl, and `comptime` of a non-constant, are Sting errors (exit 1, no exe). A milestone is marked verified only when this pass reproduced the claimed language. Trait and comptime were reproduced.

D6 remains open. This is the claimed provisional slice, not a final generics or traits model.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `DECISIONS.md`, `SPEC.md`, `ROADMAP.md`, `compiler/tests/m9.rs`, `compiler/tests/fail/wrong_trait_type.sting`, `compiler/tests/fail/comptime_not_const.sting`, `examples/trait_answer.sting`, `examples/comptime_int.sting`, `examples/generic_id.sting`, `compiler/src/inc.rs`, `compiler/src/lex.rs`, `compiler/src/parse.rs`, `compiler/src/check.rs`, `compiler/src/ast.rs`. `PLAN.md` was not edited.

Pipeline is still source → lex → parse → check → C11 emit → `cl.exe`. A parse or check error returns and never reaches `cl.exe`.

`trait`, `impl`, and `comptime` are real tokens (`TokenKind::Trait` / `Impl` / `Comptime`), not in the lexer `UNSUPPORTED` list. The parser has `parse_trait`, `impl Trait for Type`, and `comptime(expr)`. The checker fills trait tables, matches one impl, folds comptime integer arithmetic, and rejects a method on a type with no impl and a non-constant comptime expression.

No compiler-source branch keys off `trait_answer`, `comptime_int`, or `generic_id` as a filename. Those stems appear only in `compiler/tests/m9.rs` (the integration tests that compile the examples). Independent programs for unique trait, unique comptime, wrong-type method, and non-constant comptime were written under `%TEMP%\sting-m9-complete-verify\`, not under `examples/`.

`inc.rs` cache format is `whole-source-v2`. `compiler_id()` is `CARGO_PKG_VERSION` + that format + `file_fingerprint(current_exe)`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.07s (crate already built). Wall clock for the run was ~108s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **43** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 98 passed, 0 failed.** Matches the implementer claim of 43 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 7 M8 + 8 M9.

Lib tests named for this slice include: `accepts_generic_id_i32`, `trait_method_via_bound_checks`, `comptime_folds_to_int`, `comptime_emits_folded_int`, `rejects_method_on_wrong_type`, `rejects_non_const_comptime`, `compiler_id_includes_running_binary`.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 4.53s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 11.07s.

M4 tests: `struct_field_exit_7`, `enum_match_green_exit_2`, `array_index_exit_20`, `slice_index_exit_6`, `two_module_exit_11`, `unknown_field_is_rejected`, `nonexhaustive_match_is_rejected`, `private_module_fn_is_rejected`, `generics_are_rejected`, `reference_is_rejected`. Finished in 11.19s.

M4 `generics_are_rejected` still passes: `Vec<i32>` is an unknown type. It is not a claim that all generic syntax is rejected.

M5 tests: `slice_return_is_sting_error_not_c2440`, `nonexhaustive_match_points_at_match`, `type_mismatch_is_rejected`, `wrong_arity_is_rejected`, `unknown_name_is_rejected`, `bad_return_type_is_rejected`, `existing_examples_still_run`. Finished in 24.54s.

M6 tests: `borrow_point_exits_8`, `use_after_move_is_sting_error_not_cl`, `double_move_is_rejected`, `moved_field_is_rejected`, `mut_ref_is_rejected`, `existing_examples_still_run`. Finished in 26.33s.

M7 tests: `ffi_putchar_prints_a_and_exits_65`, `bad_abi_is_sting_error`, `extern_non_i32_is_sting_error`, `extern_with_body_is_sting_error`, `existing_examples_still_run`. Finished in 8.08s.

M8 tests: `json_error_has_line_and_column`, `fmt_messy_canonical_and_idempotent`, `fmt_invalid_is_not_rewritten`, `incremental_reuses_unchanged_source`, `incremental_misses_when_compiler_identity_changes`, `incremental_rebuilds_when_source_changes`, `existing_examples_still_run`. Finished in 12.37s.

M9 tests: `generic_id_exits_10`, `missing_type_arg_is_sting_error`, `wrong_type_arg_is_sting_error`, `trait_answer_exits_11`, `comptime_int_exits_14`, `wrong_trait_type_is_sting_error`, `comptime_non_const_is_sting_error`, `existing_examples_still_run`. Finished in 7.81s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

The M9 suite already covers the examples and the two negative cases. Sections 3–5 re-ran those behaviors with `compiler\target\debug\sting.exe` against the examples and temp files, not by trusting the integration-test assertions.

---

## 3. Compile and run the three examples

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`; not a separate `cargo build`). Outputs under `%TEMP%\sting-m9-complete-verify\` so this pass did not add workspace artifacts besides this report.

### `examples/trait_answer.sting`

```
sting examples\trait_answer.sting -o %TEMP%\sting-m9-complete-verify\trait_answer.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **11**

That is `through::<Point>(Point { x: 11 })` calling `get` via the `Answer` bound. Matches the claimed exit. The program compiled and ran; `trait` is not an unsupported-keyword diagnostic.

### `examples/comptime_int.sting`

```
sting examples\comptime_int.sting -o %TEMP%\sting-m9-complete-verify\comptime_int.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **14**

That is `comptime(2 + 3 * 4)`. Matches the claimed exit. The program compiled and ran; `comptime` is not an unsupported-keyword diagnostic.

### `examples/generic_id.sting`

```
sting examples\generic_id.sting -o %TEMP%\sting-m9-complete-verify\generic_id.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **10**

That is `id::<i32>(7)` + `id::<Point>(Point { x: 3 })` + `Wrapper::<i32> { value: a }` → `7 + 3`. Matches the claimed exit.

---

## 4. Unique programs (not the examples)

Temp files under `%TEMP%\sting-m9-complete-verify\`. Different trait/type/method names and different arithmetic from the examples.

### Unique trait (`unique_trait.sting`)

```
trait Pulse {
    fn val(self) -> i32;
}

struct Cell {
    n: i32,
}

impl Pulse for Cell {
    fn val(self) -> i32 {
        return self.n;
    }
}

fn apply<T: Pulse>(x: T) -> i32 {
    return x.val();
}

fn main() -> i32 {
    return apply::<Cell>(Cell { n: 9 });
}
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Process exit: **9**

Not 11. Traits are not hardcoded to `trait_answer.sting` / `Answer` / `get` / `Point` / `11`.

### Unique comptime (`unique_comptime.sting`)

```
fn main() -> i32 {
    return comptime(10 - 3);
}
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Process exit: **7**

Not 14. Comptime is not hardcoded to `comptime_int.sting` / `2 + 3 * 4`.

Trait and comptime **ran** on programs that are not the examples.

---

## 5. Negative cases (independent of `tests/fail/`)

### Method call on a type with no impl

```
trait Pulse {
    fn val(self) -> i32;
}

struct Cell {
    n: i32,
}

struct Empty {
    n: i32,
}

impl Pulse for Cell {
    fn val(self) -> i32 {
        return self.n;
    }
}

fn main() -> i32 {
    let e: Empty = Empty { n: 2 };
    return e.val();
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic:

```
error: no method `val` on type `Empty`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m9-complete-verify\wrong_method.sting:21:14
  21 |     return e.val();
      |              ^
```

Sting `error:` + `file:line:col`. Checker rejection; it did not reach `cl.exe`.

### Comptime of a non-constant

```
fn main() -> i32 {
    let y: i32 = 5;
    return comptime(y + 1);
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- no `C2440`, no `cl.exe`
- Diagnostic:

```
error: comptime expression is not a compile-time integer
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m9-complete-verify\noconst_comptime.sting:3:21
  3 |     return comptime(y + 1);
      |                     ^
```

Both are Sting errors, exit 1, no exe.

---

## 6. `SPEC.md` incremental section

`SPEC.md` section **Incremental compile** (read 2026-12-21) says:

- cache format `whole-source-v2`
- compiler id: `CARGO_PKG_VERSION` + that format string + FNV-1a of the **running compiler binary** (`current_exe` bytes), as `len:hex`
- “The compiler id is not version-only.”

It does **not** say `whole-source-v1`. It does **not** describe a version-only identity. Matches `inc.rs` (`FORMAT = "whole-source-v2"` and `compiler_id()` including `file_fingerprint(current_exe)`).

The earlier M9 partial audit recorded stale spec bullets (`whole-source-v1`, version-only). That drift is closed in the current `SPEC.md`.

---

## 7. Git

`git log -1 --oneline`:

```
52c3726 Implement M9 trait+impl calls and comptime integer fold.
```

Matches the claimed checkpoint. Full hash `52c372669ca49c4eb2e1da4e579598aaffdf0571`. This pass did not commit.

Pre-existing untracked paths (not created by this pass): `PLAN.md`, `README.md`, `docs/`, `experiments/`, `harness/`, and leftover sidecars `comptime_int.exe.sting-inc`, `generic_id.exe.sting-inc`, `trait_answer.exe.sting-inc` at the repo root. This pass compiled into `%TEMP%`, not the repo root.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M2–M8** | Prior acceptance | **Held.** Tests 6+6+10+7+6+5+7 in the same cargo run. |
| **M9** | Provisional generics + one trait/impl + comptime `i32` fold; D6 open | **Verified.** Examples ran. Unique trait and comptime ran. Negatives are Sting errors. |

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 98 passed (43 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 7 M8 + 8 M9) | **98 passed** as claimed |
| `examples/trait_answer.sting` exits 11 | **Reproduced** (compiled and ran) |
| `examples/comptime_int.sting` exits 14 | **Reproduced** (compiled and ran) |
| `examples/generic_id.sting` exits 10 | **Reproduced** |
| method call on a type with no impl is a Sting error | **Reproduced** (exit 1, `no method`, no exe) |
| comptime of a non-constant is a Sting error | **Reproduced** (exit 1, `compile-time integer`, no exe) |
| unique trait / comptime programs (not the examples) run | **Reproduced** (exit 9 and 7) |
| `SPEC.md` incremental: whole-source-v2 + compiler fingerprint, not v1 / version-only | **Confirmed** |
| git `52c3726` | **Match** |
| D6 still open | **Confirmed** (`HANDOFF.md`, `PROGRESS.md`, `DECISIONS.md`, `SPEC.md`, `ROADMAP.md`, `KNOWN_ISSUES.md`) |

Trait slice: **reproduced** (`trait_answer` exit 11; unique program exit 9).
Comptime slice: **reproduced** (`comptime_int` exit 14; unique program exit 7).

---

## Defects

None that fail the stated claims (98 tests, three example exits, unique trait/comptime runs, two Sting-error negatives, SPEC incremental text, git checkpoint, D6 still open).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Backend is still emit-C + `cl.exe`. Traits and comptime lower through that C. Outside this verification’s pass/fail.
3. Produced exes were 108032 bytes. Distinct process exits (11 vs 9, 14 vs 7, 10) from same-sized binaries, so size alone is not a shortcut.
4. M9 is a **provisional** slice: one method per trait, turbofish required, comptime is an integer fold. D6 is still open, as claimed. Do not treat this as the final generics or traits model.
5. Pre-existing untracked `*.sting-inc` files at the repo root were not produced by this pass.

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

# then, using compiler\target\debug\sting.exe:
# compile+run examples\trait_answer.sting (exit 11)
# compile+run examples\comptime_int.sting (exit 14)
# compile+run examples\generic_id.sting (exit 10)
# compile+run unique_trait.sting (exit 9)
# compile+run unique_comptime.sting (exit 7)
# compile wrong_method.sting (exit 1, no exe)
# compile noconst_comptime.sting (exit 1, no exe)
# under %TEMP%\sting-m9-complete-verify\
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
