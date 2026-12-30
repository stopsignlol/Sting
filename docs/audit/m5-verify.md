# M5 independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `73f4c7d` (`73f4c7d9608bfadd0c5bac73d7caa32d52ed3a56`) `Fix slice-return leak and non-exhaustive match spans; add M5 type checking.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** M5 was reproduced on this machine. The two named defect fixes were reproduced. M2–M4 still held in the same `cargo test` run. A milestone is marked verified only when this pass reproduced it.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `compiler/tests/m2.rs`, `compiler/tests/m3.rs`, `compiler/tests/m4.rs`, `compiler/tests/m5.rs`, `compiler/tests/fail/return_slice.sting`, `examples/*.sting` (the claimed set plus `util.sting`), and the pipeline (`lib.rs`, `main.rs`, `lex.rs`, `parse.rs`, `check.rs`, `codegen.rs`, `link.rs`, `diag.rs`).

Pipeline is source → lex → parse → check → C11 emit → `cl.exe`. `compile_file` calls `check_source_in` before `codegen::emit_c` / `link::compile_c_to_exe`. A type error returns from check and never reaches `cl.exe`.

No branch keys off input filename, example stem, or a constant exit code. `lib.rs` `file_stem` is only the default `.exe` name. `link.rs` `file_stem` is only the temp `.c` / `.obj` name. `codegen.rs` walks the checked AST.

Slice-return ban is in `check.rs`: function return types that resolve to `Ty::Slice` error at the return-type span (`cannot return slice … (it would dangle)`). A `return` of a slice value is also rejected. Non-exhaustive `match` uses `expr.span` (`match_span`) of the `match` expression, not the uncovered variant in the `enum` item.

A compiler that special-cased `return_slice.sting` / example stems would be defective. None found in source.

Independent extra program (not in the claimed set), compiled from `%TEMP%\sting-m5-verify\`:

| Source | Run exit |
|---|---|
| `fn main() -> i32 { return 73; }` as `not_an_example_73.sting` | **73** |

That result is not explained by filename tables or hardcoded 42/14/7/2/20/6/11.

Lib unit tests for M5 (`rejects_slice_return_type`, `rejects_returning_array_as_slice`, `nonexhaustive_match_points_at_match_not_variant`) use the dummy filename `t.sting`, not the example stems.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished test profile in 0.07s (crate already built). Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **19** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 48 passed, 0 failed.** Matches the implementer claim of 19 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5.

Lib tests observed: `check` (8), `codegen` (2), `lex` (3), `parse` (4), `span` (2) = 19. New relative to M4: `nonexhaustive_match_points_at_match_not_variant`, `rejects_returning_array_as_slice`, `rejects_slice_return_type`.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 4.74s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 10.90s.

M4 tests: `struct_field_exit_7`, `enum_match_green_exit_2`, `array_index_exit_20`, `slice_index_exit_6`, `two_module_exit_11`, `unknown_field_is_rejected`, `nonexhaustive_match_is_rejected`, `private_module_fn_is_rejected`, `generics_are_rejected`, `reference_is_rejected`. Finished in 11.00s.

M5 tests: `slice_return_is_sting_error_not_c2440`, `nonexhaustive_match_points_at_match`, `type_mismatch_is_rejected`, `wrong_arity_is_rejected`, `unknown_name_is_rejected`, `bad_return_type_is_rejected`, `existing_examples_still_run`. Finished in 24.33s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

---

## 3. Compile and run claimed examples

Binary: `compiler\target\debug\sting.exe` (already present after tests; not rebuilt). Outputs written under `%TEMP%\sting-m5-verify\` so this pass did not add workspace artifacts besides this report.

CLI: `sting <input.sting> -o <output.exe>`. All claimed sources exist (`examples/util.sting` is loaded by `modules.sting`; it is not itself a claimed exe).

| Input | Compile exit | Exe produced | Process exit | Claimed |
|---|---|---|---|---|
| `examples/return_42.sting` | 0 | yes | **42** | 42 |
| `examples/add.sting` | 0 | yes | **14** | 14 |
| `examples/struct_point.sting` | 0 | yes | **7** | 7 |
| `examples/enum_match.sting` | 0 | yes | **2** | 2 |
| `examples/array_index.sting` | 0 | yes | **20** | 20 |
| `examples/slice_index.sting` | 0 | yes | **6** | 6 |
| `examples/modules.sting` | 0 | yes | **11** | 11 |

No example file was missing. Each compile succeeded with empty stdout/stderr. `cl.exe` was off PATH; MSVC was still invoked successfully.

---

## 4. Defect fix: returning a slice is a Sting error

Fixture exists: `compiler/tests/fail/return_slice.sting`

```
fn first() -> [i32] {
    let a: [i32; 2] = [1, 2];
    return a;
}

fn main() -> i32 {
    return 0;
}
```

```
sting compiler\tests\fail\return_slice.sting -o %TEMP%\sting-m5-verify\return_slice.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (stderr, captured via `cmd /c` so PowerShell did not wrap native stderr):

```
error: cannot return slice `[i32]`; returning a slice is not allowed (it would dangle)
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\return_slice.sting:1:15
  1 | fn first() -> [i32] {
    |               ^
```

Contains `error:` and `file:line:col`. Points at the slice return type (`:1:15`), matching `KNOWN_ISSUES.md` / `PROGRESS.md`. M4 had recorded this program leaking to MSVC `C2440`. This pass did not reproduce that leak.

---

## 5. Type mismatch and non-exhaustive match

Temp files under `%TEMP%\sting-m5-verify\`. This pass did not add a file under `compiler/`.

### Type mismatch

Source: `struct Point { x: i32 }` then `return p;` from `fn main() -> i32`.

```
error: expected `i32`, found `Point`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m5-verify\type_mismatch.sting:4:12
  4 |     return p;
    |            ^
```

Compiler exit **1**, no exe, no `C2440`, no `cl.exe`.

### Non-exhaustive match

Source (same shape as `tests/m5.rs`): `enum C { A, B }` then `match C::A { C::A => 1 }` (B uncovered).

```
error: non-exhaustive `match`: variant `B` of `C` is not covered
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m5-verify\nonexh.sting:6:12
  6 |     return match C::A {
    |            ^
```

Compiler exit **1**, no exe. Line:column is **6:12**, the `match` keyword, not the enum variant. M4 verification recorded this diagnostic at the uncovered variant (`enum C { A, B }` / `:1:13`). That span defect is fixed.

---

## 6. Other type errors are Sting errors (not `cl.exe`)

Same temp-dir method as §5. All four: compiler exit **1**, no exe, no `C2440`, no `cl.exe`.

### Wrong arity

```
error: function `add` takes 2 argument(s), but 1 were given
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m5-verify\wrong_arity.sting:3:12
  3 |     return add(1);
    |            ^
```

### Unknown name

```
error: undefined variable `missing`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m5-verify\unknown_name.sting:2:12
  2 |     return missing;
    |            ^
```

### Bad return type

```
error: expected `i32`, found `Point`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m5-verify\bad_return.sting:3:12
  3 |     return Point { x: 1 };
    |            ^
```

---

## 7. Git

`git log -1 --oneline`:

```
73f4c7d Fix slice-return leak and non-exhaustive match spans; add M5 type checking.
```

Matches the claimed checkpoint. Full hash `73f4c7d9608bfadd0c5bac73d7caa32d52ed3a56`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M2** | Native exe for `return_42` and `add`; negatives | **Held.** Tests 6/6. Direct exits 42 and 14. |
| **M3** | Variables, extra functions, `if`/`else`, `while`, multiple returns | **Held.** Tests 6/6 in the same cargo run. |
| **M4** | Structs, unit enums + `match`, arrays, slices, modules | **Held.** Tests 10/10. Direct exits 7, 2, 20, 6, 11. |
| **M5** | Type errors are Sting `error:` + `file:line:col`; no `cl.exe` leak; slice return rejected; non-exhaustive `match` points at the `match` | **Verified.** Tests 7/7. Direct slice-return / mismatch / match / arity / name / return-type compiles all exit 1 with Sting diagnostics. Unique program exit 73. |

M5 **acceptance held**.

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 48 passed (19 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5) | **48 passed** as claimed |
| examples still exit 42, 14, 7, 2, 20, 6, 11 | **Reproduced** |
| returning a slice is a Sting error at file:line:col, exit 1, no exe, no C2440 | **Reproduced** (`return_slice.sting:1:15`) |
| non-exhaustive match diagnostic points at the match | **Reproduced** (`nonexh.sting:6:12`) |
| type mismatch, wrong arity, unknown name, bad return type are Sting errors | **Reproduced** |
| git `73f4c7d` | **Match** |

---

## Defects

None that fail M5 as specified (tests, named-example exit codes, slice-return Sting diagnostic, match span, and other type errors all reproduced).

Observations that are **not** milestone failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Backend is emit-C + `cl.exe`, as described in HANDOFF.md. Type errors now stop before that step. Outside this verification’s pass/fail.
3. All produced exes were 108032 bytes (MSVC CRT dominates). Distinct exit codes from same-sized binaries, so size alone is not a shortcut.
4. Slice-return diagnostic points at the declared return type (`fn first() -> [i32]`), not at `return a;`. That is the checker’s function-signature rule; still a Sting `error:` with `file:line:col`.
5. `compiler/tests/fail/unsupported_struct.sting` remains `trait Foo {}` (filename leftover from pre-M4). Not an M5 failure.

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

# then, using compiler\target\debug\sting.exe, compile+run each claimed example
# plus return_slice.sting, type_mismatch / nonexh / wrong_arity / unknown_name /
# bad_return temp sources, and not_an_example_73.sting
# under %TEMP%\sting-m5-verify\
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
