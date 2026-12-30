# M0–M3 independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1.
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `1819c0b` (`1819c0bf942c2e8b83dafd471778ef78e8389875`) `Add seed compiler: native Windows exe via C backend (M0-M3).`
This pass did not commit. No compiler source was edited.

**Verdict: verified.** M0, M1, M2, and M3 were reproduced on this machine. A milestone is marked verified only when this pass reproduced it.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `SPEC.md`, `PROGRESS.md`, `compiler/tests/m2.rs`, `compiler/tests/m3.rs`, `compiler/tests/fail/*`, `examples/*.sting`, and compiler pipeline (`lib.rs`, `main.rs`, `lex.rs`, `parse.rs`, `check.rs`, `codegen.rs`, `link.rs`).

Pipeline is source → lex → parse → check → C11 emit → `cl.exe` after `vcvars64.bat`. No branch keys off input filename, example stem, or a constant exit code. `codegen.rs` emits the checked AST (`return 42;` for that program; `return ((2) + (((3) * (4))));` for `2+3*4`). Lexer lists `struct` and other unsupported keywords as `Unsupported`; parser calls `reject_unsupported()` and errors.

A compiler that special-cased `return_42.sting` / `add.sting` would be defective. None found in source.

Independent extra programs (not in the claimed set), compiled from `%TEMP%\sting-m0-m3-verify\`:

| Source | Run exit |
|---|---|
| `fn main() -> i32 { return 99; }` as `not_an_example_99.sting` | **99** |
| `fn main() -> i32 { return 1+2*3; }` as `not_add_example.sting` | **7** |

Those results are not explained by filename tables or a hardcoded 42/14.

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
| lib (`src/lib.rs`) | **13** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 25 passed, 0 failed.** Matches the implementer claim of 13 lib + 6 M2 + 6 M3, all passed. Bin and doc suites are empty; they were not claimed.

Lib tests observed: `check` (3), `codegen` (2), `lex` (3), `parse` (3), `span` (2) = 13.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 5.90s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 13.87s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

---

## 3. Compile and run claimed examples

Binary: `compiler\target\debug\sting.exe` (already present after tests; not rebuilt). Outputs written under `%TEMP%\sting-m0-m3-verify\` so this pass did not add workspace artifacts besides this report.

CLI: `sting <input.sting> -o <output.exe>`. All seven example sources exist.

| Input | Compile exit | Exe produced | Process exit | Claimed |
|---|---|---|---|---|
| `examples/return_42.sting` | 0 | yes | **42** | 42 |
| `examples/add.sting` | 0 | yes | **14** | 14 |
| `examples/vars.sting` | 0 | yes | **14** | 14 |
| `examples/fn_add.sting` | 0 | yes | **14** | 14 |
| `examples/if_else.sting` | 0 | yes | **5** | 5 |
| `examples/while_countdown.sting` | 0 | yes | **6** | 6 |
| `examples/multi_return.sting` | 0 | yes | **10** | 10 |

No example file was missing. Each compile succeeded with empty stdout/stderr. `cl.exe` was off PATH; MSVC was still invoked successfully.

---

## 4. Invalid program: missing semicolon

Source: `compiler/tests/fail/missing_semi.sting` (exists; `return 42` with no semicolon).

```
sting compiler\tests\fail\missing_semi.sting -o %TEMP%\sting-m0-m3-verify\missing_semi.exe
```

- Compiler process exit: **1**
- Exe produced: **no** (`missing_semi.exe` did not exist after the run)
- Diagnostic (stderr):

```
error: expected `;` after `return` expression, found `}` (semicolons are required; there is no implicit return)
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\missing_semi.sting:3:1
  3 | }
    | ^
```

Line:column is **3:1**, as claimed. Contains `error:` and `file:line:col`.

---

## 5. Unsupported syntax is rejected, not ignored

Source: `compiler/tests/fail/unsupported_struct.sting` (exists; `struct Point {}` then `fn main`).

```
sting compiler\tests\fail\unsupported_struct.sting -o %TEMP%\sting-m0-m3-verify\unsupported_struct.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- Diagnostic:

```
error: unsupported syntax `struct`; this compiler slice does not implement it
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\unsupported_struct.sting:1:1
  1 | struct Point {}
    | ^
```

`struct` is a hard error at 1:1. The following `fn main() -> i32 { return 0; }` was not compiled through. This matches SPEC.md “Unsupported (hard error, never ignored).”

---

## 6. Git

`git log -1 --oneline`:

```
1819c0b Add seed compiler: native Windows exe via C backend (M0-M3).
```

Matches the claimed checkpoint. Full hash `1819c0bf942c2e8b83dafd471778ef78e8389875`. Branch `master`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M0** | `compiler/` is package `sting`; `cargo test --jobs 1` builds `sting.exe` | **Verified.** Package name `sting` in `Cargo.toml`. Tests ran; `compiler\target\debug\sting.exe` exists and compiled programs. |
| **M1** | Lexer + recursive-descent parser; diagnostics `error:` and ` --> file:line:col` | **Verified.** Lib parse/lex tests passed; missing-semi and unsupported-struct diagnostics match that shape. |
| **M2** | Native exe for `return_42` and `add`; negative diagnostics; no exe on failure | **Verified.** Exits 42 and 14 reproduced outside the test harness. Four negative fixtures passed in `m2.rs`; missing-semi and unsupported-struct re-run here. |
| **M3** | Variables, extra functions, `if`/`else`, `while`, multiple returns | **Verified.** `vars` 14, `fn_add` 14, `if_else` 5, `while_countdown` 6, `multi_return` 10, plus M3 integration tests including immutable-assign reject. |

M2 and M3 **acceptance held**.

---

## Defects

None that fail M0–M3 as specified.

Observations that are **not** milestone failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Backend is emit-C + `cl.exe`, not Cranelift. That is the seed described in HANDOFF.md; it is outside this verification’s pass/fail.
3. All produced exes were 108032 bytes (MSVC CRT dominates). The 99 and `1+2*3` programs were the same size and different exit codes, so size alone is not a shortcut.

---

## Commands run (complete)

```
cd C:\Users\Crusher\Desktop\Sting
git log -1 --oneline

cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1

# then, using compiler\target\debug\sting.exe, compile+run each example
# and the two fail fixtures, plus two unique non-example programs
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
