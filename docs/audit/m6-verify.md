# M6 independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `eb11e35` (`eb11e35ce5fd09686b97fbfdac48668606e4ef32`) `Add M6 ownership foundation: moves, shared &T, reject &mut.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** M6 was reproduced on this machine. Use-after-move is a Sting diagnostic at `use_after_move.sting:9:12` and does not reach `cl.exe`. Shared `&T` compiles (`borrow_point` exit 8). `&mut` is rejected by the **parser**, not by `cl.exe`. D3 remains open. A milestone is marked verified only when this pass reproduced it.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `DECISIONS.md`, `SPEC.md`, `ROADMAP.md`, `compiler/tests/m2.rs`, `compiler/tests/m3.rs`, `compiler/tests/m4.rs`, `compiler/tests/m5.rs`, `compiler/tests/m6.rs`, `compiler/tests/fail/use_after_move.sting`, `compiler/tests/fail/double_move.sting`, `compiler/tests/fail/moved_field.sting`, `examples/borrow_point.sting`, and the pipeline (`lib.rs`, `parse.rs`, `check.rs`, `ast.rs`). `PLAN.md` was read only to confirm D3 is still marked `PROVISIONAL`; it was not edited.

Pipeline is source → lex → parse → check → C11 emit → `cl.exe`. `compile_file` / `compile_source_in` call `check_source_in` before `codegen::emit_c` / `link::compile_c_to_exe`. A parse or check error returns and never reaches `cl.exe`.

No branch keys off input filename, example stem, or a constant exit code. `lib.rs` `file_stem` is only the default `.exe` name. `link.rs` `file_stem` is only the temp `.c` / `.obj` name. `codegen.rs` walks the checked AST. Compiler `src/` does not mention `borrow_point` or `use_after_move`.

`&mut T` is **not** accepted by the parser. `parse.rs` `parse_type` and `parse_unary` consume `&`, then if the next token is `mut` they return `mutable references \`&mut T\` are not in this compiler slice`. There is no `&mut` AST node. The checker never sees it. `ast.rs` comments that `` `&mut T` is parsed and rejected ``; the observed behavior is parse-time rejection, not a mut-ref type that the checker later refuses.

A compiler that special-cased `borrow_point.sting` / `use_after_move.sting` would be defective. None found in source.

Independent extra program (not in the claimed set), compiled from `%TEMP%\sting-m6-verify\`:

| Source | Run exit |
|---|---|
| `struct Cell { n: i32 }` + `fn read(c: &Cell) -> i32 { return c.n; }` + `Cell { n: 91 }` / shared `&c` as `not_an_example_91.sting` | **91** |

That result is not explained by filename tables or hardcoded 42/14/7/2/20/6/11/8.

Lib unit tests for M6 (`accepts_shared_borrow`, `rejects_use_after_move`, `rejects_double_move`, `rejects_use_of_moved_field`, `rejects_mut_ref`, `i32_is_copy`) use the dummy filename `t.sting`, not the example stems.

**D3 is still open.** `PLAN.md` §3.2 still marks Memory `PROVISIONAL (D3)`. `DECISIONS.md` says the M6 checker is not D3 and may change. `KNOWN_ISSUES.md`, `HANDOFF.md`, `SPEC.md`, and `ROADMAP.md` all state D3 is open. This pass did not treat M6 as a memory-model freeze.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished test profile in 0.05s (crate already built). Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **25** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 60 passed, 0 failed.** Matches the implementer claim of 25 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6.

Lib tests observed: `check` (14), `codegen` (2), `lex` (3), `parse` (4), `span` (2) = 25. New relative to M5: `accepts_shared_borrow`, `i32_is_copy`, `rejects_double_move`, `rejects_mut_ref`, `rejects_use_after_move`, `rejects_use_of_moved_field`.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 4.59s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 11.19s.

M4 tests: `struct_field_exit_7`, `enum_match_green_exit_2`, `array_index_exit_20`, `slice_index_exit_6`, `two_module_exit_11`, `unknown_field_is_rejected`, `nonexhaustive_match_is_rejected`, `private_module_fn_is_rejected`, `generics_are_rejected`, `reference_is_rejected`. Finished in 10.81s.

M5 tests: `slice_return_is_sting_error_not_c2440`, `nonexhaustive_match_points_at_match`, `type_mismatch_is_rejected`, `wrong_arity_is_rejected`, `unknown_name_is_rejected`, `bad_return_type_is_rejected`, `existing_examples_still_run`. Finished in 24.46s.

M6 tests: `borrow_point_exits_8`, `use_after_move_is_sting_error_not_cl`, `double_move_is_rejected`, `moved_field_is_rejected`, `mut_ref_is_rejected`, `existing_examples_still_run`. Finished in 25.40s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

The M4 test named `reference_is_rejected` still passed. It no longer rejects `&` in the lexer. The body is `let x: &i32 = 1;` and asserts a type mismatch (`expected` / `&i32`). Shared `&T` is in the language now. That is a renamed leftover, not an M6 failure.

---

## 3. Compile and run claimed examples

Binary: `compiler\target\debug\sting.exe` (already present after tests; not rebuilt). Outputs written under `%TEMP%\sting-m6-verify\` so this pass did not add workspace artifacts besides this report.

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
| `examples/borrow_point.sting` | 0 | yes | **8** | 8 |

No example file was missing. Each compile succeeded with empty stdout/stderr. `cl.exe` was off PATH; MSVC was still invoked successfully.

---

## 4. Use-after-move is a Sting error

Fixture exists: `compiler/tests/fail/use_after_move.sting`

```
struct Point {
    x: i32,
    y: i32,
}

fn main() -> i32 {
    let p: Point = Point { x: 1, y: 2 };
    let q: Point = p;
    return p.x;
}
```

```
sting compiler\tests\fail\use_after_move.sting -o %TEMP%\sting-m6-verify\use_after_move.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (stderr, captured via `cmd /c` so PowerShell did not wrap native stderr):

```
error: use of moved value `p`
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\use_after_move.sting:9:12
  9 |     return p.x;
    |            ^
```

Contains `error:` and `file:line:col`. Points at `p` in `return p.x` (`:9:12`), matching `PROGRESS.md`.

Same method, not required by the named claim but part of M6 tests:

| Input | Exit | Exe | Diagnostic |
|---|---|---|---|
| `compiler/tests/fail/double_move.sting` | 1 | no | `use of moved value \`p\`` at `:8:20` |
| `compiler/tests/fail/moved_field.sting` | 1 | no | `use of moved field \`inner\`` at `:12:12` |

Neither stderr contained `cl.exe` or `C2440`.

---

## 5. `&mut` is rejected by the parser

The parser does **not** accept `&mut` syntax. Both `&mut T` in a type and `&mut expr` are hard errors in `parse.rs` before check or codegen. This pass still compiled programs so the diagnostic is observed, not inferred.

Temp files under `%TEMP%\sting-m6-verify\`. All three: compiler exit **1**, no exe, no `C2440`, no `cl.exe`.

### Type and expression (`let r: &mut i32 = &mut x;`)

```
error: mutable references `&mut T` are not in this compiler slice
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m6-verify\mut_ref.sting:3:13
  3 |     let r: &mut i32 = &mut x;
    |             ^
```

Span is the `mut` in the type (`:3:13`). Parse stops at the first `&mut`; the initializer is not reached.

### Type only (`let r: &mut i32 = &x;`)

Same message at `mut_type.sting:3:13`.

### Expression only (`let r: &i32 = &mut x;`)

Same message at `mut_expr.sting:3:20` (the `mut` after `&` in the initializer).

Rejected by sting, not by `cl.exe`. Because the parser never accepts `&mut`, the checker has no mut-ref case to run.

---

## 6. Git

`git log -1 --oneline`:

```
eb11e35 Add M6 ownership foundation: moves, shared &T, reject &mut.
```

Matches the claimed checkpoint. Full hash `eb11e35ce5fd09686b97fbfdac48668606e4ef32`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M2** | Native exe for `return_42` and `add`; negatives | **Held.** Tests 6/6. Direct exits 42 and 14. |
| **M3** | Variables, extra functions, `if`/`else`, `while`, multiple returns | **Held.** Tests 6/6 in the same cargo run. |
| **M4** | Structs, unit enums + `match`, arrays, slices, modules | **Held.** Tests 10/10. Direct exits 7, 2, 20, 6, 11. |
| **M5** | Type errors are Sting `error:` + `file:line:col`; no `cl.exe` leak | **Held.** Tests 7/7 in the same cargo run. |
| **M6** | Moves / shared `&T`; use-after-move does not hit `cl.exe`; `&mut` rejected; D3 open | **Verified.** Tests 6/6. Direct `borrow_point` exit 8. Use-after-move `:9:12`. Unique program exit 91. |

M6 **acceptance held**. D3 **still open**.

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 60 passed (25 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6) | **60 passed** as claimed |
| `borrow_point.exe` exits 8 | **Reproduced** |
| `use_after_move.sting` exits 1, diagnostic at `:9:12`, no exe, no `cl.exe` | **Reproduced** |
| earlier examples still exit 42, 14, 7, 2, 20, 6, 11 | **Reproduced** |
| `&mut` is rejected with a diagnostic | **Reproduced** (parser rejects; does not reach check or `cl.exe`) |
| git `eb11e35` | **Match** |
| D3 still open | **Confirmed** (`PLAN.md` still `PROVISIONAL`) |

---

## Defects

None that fail M6 as specified (tests, named-example exit codes, use-after-move Sting diagnostic, `&mut` rejection, unique program, git checkpoint, and D3 still open all reproduced).

Observations that are **not** milestone failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Backend is emit-C + `cl.exe`, as described in HANDOFF.md. Ownership errors stop at parse/check, before that step. Outside this verification’s pass/fail.
3. All produced exes were 108032 bytes (MSVC CRT dominates). Distinct exit codes from same-sized binaries, so size alone is not a shortcut.
4. The parser does not accept `&mut`. The claim is still true (Sting diagnostic, exit 1, no exe). It is not a checker-level `&mut T` rejection.
5. M4 integration test `reference_is_rejected` still passes but now asserts a type mismatch on `let x: &i32 = 1;`, not lexer rejection of `&`. Shared `&T` is accepted in M6.
6. `ast.rs` says `` `&mut T` is parsed and rejected ``. Observed: parse errors and never builds a mut-ref node.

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
# plus use_after_move / double_move / moved_field, three &mut temp sources,
# and not_an_example_91.sting under %TEMP%\sting-m6-verify\
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
