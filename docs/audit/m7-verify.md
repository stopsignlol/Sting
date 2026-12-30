# M7 independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `bd97bd6` (`bd97bd651dfb97ebf62b88430bde418854952054`) `Add M7 extern C FFI and a tiny CRT std module.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** M7 was reproduced on this machine. `ffi_putchar` exit 65 and stdout bytes `41 0D 0A` were measured independently of the implementer claim. Invalid externs are Sting diagnostics. A unique program with different `putchar`/`abs` arguments is not explained by hardcoding the example. A milestone is marked verified only when this pass reproduced it.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `compiler/tests/m7.rs`, `compiler/tests/fail/extern_bad_abi.sting`, `compiler/tests/fail/extern_with_body.sting`, `compiler/tests/fail/extern_non_i32.sting`, `examples/ffi_putchar.sting`, `examples/std.sting`, `examples/return_42.sting`, `examples/borrow_point.sting`, and the pipeline (`lib.rs`, `parse.rs`, `check.rs`, `codegen.rs`, `ast.rs`). `PLAN.md` was not edited.

Pipeline is source → lex → parse → check → C11 emit → `cl.exe`. `compile_file` / `compile_source_in` call `check_source_in` before `codegen::emit_c` / `link::compile_c_to_exe`. A parse or check error returns and never reaches `cl.exe`.

`examples/std.sting` is an ordinary module file (`pub extern "C" fn putchar` / `abs`). `examples/ffi_putchar.sting` loads it with `mod std;` and calls `std::putchar(65)`, `std::putchar(10)`, `std::abs(0 - 65)`. There is no compiler search path for `std`.

No branch keys off input filename, example stem, or a constant exit code 65. `lib.rs` `file_stem` is only the default `.exe` name. `link.rs` `file_stem` is only the temp `.c` / `.obj` name. `codegen.rs` walks the checked AST. For `extern_c` callees it emits the unprefixed C identifier (`putchar`, `abs`), not a Sting-prefixed wrapper. Compiler `src/` does not mention `ffi_putchar`.

`extern "Rust"` is rejected in the parser (`unsupported ABI`). An `extern "C"` body is rejected in the parser (`a body is not allowed`). Non-`i32` extern params/returns are rejected in the checker. None of these reach `cl.exe`.

A compiler that special-cased `ffi_putchar.sting` to print `A` and exit 65 would be defective. None found in source. Independent extra programs (not in the claimed set), compiled from `%TEMP%\sting-m7-verify\`, are in §5.

Lib unit tests for M7 (`accepts_extern_c_i32`, `rejects_unsupported_abi`, `rejects_extern_non_i32`, `parses_extern_c_declaration`, `rejects_extern_with_body`, `extern_c_is_unprefixed_prototype`) use dummy source strings / filename `t.sting`, not the example stems.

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
| lib (`src/lib.rs`) | **31** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 71 passed, 0 failed.** Matches the implementer claim of 31 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7.

Lib tests observed: `check` (18), `codegen` (3), `lex` (3), `parse` (5), `span` (2) = 31. New relative to M6: `accepts_extern_c_i32`, `rejects_extern_non_i32`, `rejects_unsupported_abi`, `extern_c_is_unprefixed_prototype`, `parses_extern_c_declaration`, `rejects_extern_with_body`.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 4.45s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 10.96s.

M4 tests: `struct_field_exit_7`, `enum_match_green_exit_2`, `array_index_exit_20`, `slice_index_exit_6`, `two_module_exit_11`, `unknown_field_is_rejected`, `nonexhaustive_match_is_rejected`, `private_module_fn_is_rejected`, `generics_are_rejected`, `reference_is_rejected`. Finished in 11.26s.

M5 tests: `slice_return_is_sting_error_not_c2440`, `nonexhaustive_match_points_at_match`, `type_mismatch_is_rejected`, `wrong_arity_is_rejected`, `unknown_name_is_rejected`, `bad_return_type_is_rejected`, `existing_examples_still_run`. Finished in 24.40s.

M6 tests: `borrow_point_exits_8`, `use_after_move_is_sting_error_not_cl`, `double_move_is_rejected`, `moved_field_is_rejected`, `mut_ref_is_rejected`, `existing_examples_still_run`. Finished in 25.62s.

M7 tests: `ffi_putchar_prints_a_and_exits_65`, `bad_abi_is_sting_error`, `extern_non_i32_is_sting_error`, `extern_with_body_is_sting_error`, `existing_examples_still_run`. Finished in 7.96s.

The M7 suite already re-runs `return_42` (exit 42) and `borrow_point` (exit 8). M5/M6 `existing_examples_still_run` still compile and run `add`, `struct_point`, `enum_match`, `array_index`, `slice_index`, and `modules` in the same cargo run.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

---

## 3. Compile and run `examples/ffi_putchar.sting`

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`; not a separate `cargo build`). Outputs written under `%TEMP%\sting-m7-verify\` so this pass did not add workspace artifacts besides this report.

CLI: `sting <input.sting> -o <output.exe>`.

```
sting examples\ffi_putchar.sting -o %TEMP%\sting-m7-verify\ffi_putchar.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (110080 bytes)
- Compile stdout/stderr: empty
- `cl.exe` was off PATH; MSVC was still invoked successfully

The process was then run twice: Python `subprocess` pipe capture, and stdout redirected to a binary file. Both measurements:

| Capture | Process exit | stdout length | stdout bytes |
|---|---|---|---|
| pipe | **65** | 3 | **`41 0D 0A`** |
| binary file | **65** | 3 | **`41 0D 0A`** |

That is `A`, CR, LF. stderr was empty both times. This matches the claimed `41 0D 0A`. It was not taken from `PROGRESS.md` or from the M7 test (which allows either `A\n` or `A\r\n`).

`examples/ffi_putchar.sting` and `examples/std.sting` both exist. The compile succeeding with `mod std;` is the evidence that `std.sting` next to the source was loaded; it is not injected by the compiler.

---

## 4. Earlier examples still run

Independently recompiled and run with the same `sting.exe` (not relying on the integration-test subprocesses):

| Input | Compile exit | Exe produced | Process exit | Claimed |
|---|---|---|---|---|
| `examples/return_42.sting` | 0 | yes | **42** | 42 |
| `examples/borrow_point.sting` | 0 | yes | **8** | 8 |

Compile stdout/stderr empty. The M5/M6 suites already executed the other named examples in the same `cargo test` run (`add` 14, `struct_point` 7, `enum_match` 2, `array_index` 20, `slice_index` 6, `modules` 11).

---

## 5. Invalid externs are Sting diagnostics

Required check: one invalid extern (wrong ABI string). Extra: an `extern "C"` with a body. Temp outputs under `%TEMP%\sting-m7-verify\`.

### Wrong ABI (`compiler/tests/fail/extern_bad_abi.sting`)

```
extern "Rust" fn foo() -> i32;

fn main() -> i32 {
    return 0;
}
```

```
sting compiler\tests\fail\extern_bad_abi.sting -o %TEMP%\sting-m7-verify\extern_bad_abi.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic:

```
error: unsupported ABI `Rust`; only `extern "C"` is supported
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\extern_bad_abi.sting:1:8
  1 | extern "Rust" fn foo() -> i32;
    |        ^
```

Contains `error:` and `file:line:col`. Parser rejection; does not reach `cl.exe`.

### Body (`compiler/tests/fail/extern_with_body.sting`)

Not required by the named “one invalid extern” step; run to confirm the plural claim.

- Compiler process exit: **1**
- Exe produced: **no**
- no `C2440`, no `cl.exe`
- Diagnostic: `error: extern "C" function must be a declaration ending with `;`; a body is not allowed` at `extern_with_body.sting:1:28` (the `{`).

---

## 6. Unique FFI program (not the example)

Temp files under `%TEMP%\sting-m7-verify\`. Different filename, different `putchar`/`abs` arguments, no `examples/` path.

### Direct `extern "C"` (`not_an_example_z.sting`)

```
extern "C" fn putchar(c: i32) -> i32;
extern "C" fn abs(n: i32) -> i32;

fn main() -> i32 {
    putchar(90);
    putchar(10);
    return abs(0 - 17);
}
```

Compile exit **0**, exe produced. Process exit **17**. stdout bytes **`5A 0D 0A`** (`Z`, CR, LF). Same bytes when stdout was redirected to a file.

That is not `A` / 65. FFI is not hardcoded to `examples/ffi_putchar.sting`.

### Copied `std.sting` + `mod std;` (`not_an_example_b.sting`)

`examples/std.sting` copied next to a new source that is not the claimed example:

```
mod std;

fn main() -> i32 {
    std::putchar(66);
    return std::abs(3);
}
```

Compile exit **0**. Process exit **3**. stdout bytes **`42`** (`B`, no newline because this program did not call `putchar(10)`). Confirms `mod std;` loads a sibling `std.sting` for a non-example path, and that `putchar(66)` / `abs(3)` are not pinned to the example’s 65/`A`.

Neither result is explained by filename tables or a hardcoded 65 / `41 0D 0A`.

---

## 7. Git

`git log -1 --oneline`:

```
bd97bd6 Add M7 extern C FFI and a tiny CRT std module.
```

Matches the claimed checkpoint. Full hash `bd97bd651dfb97ebf62b88430bde418854952054`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M2** | Native exe for `return_42` and `add`; negatives | **Held.** Tests 6/6. Direct exit 42. |
| **M3** | Variables, extra functions, `if`/`else`, `while`, multiple returns | **Held.** Tests 6/6 in the same cargo run. |
| **M4** | Structs, unit enums + `match`, arrays, slices, modules | **Held.** Tests 10/10 in the same cargo run. |
| **M5** | Type errors are Sting `error:` + `file:line:col`; no `cl.exe` leak | **Held.** Tests 7/7 in the same cargo run. |
| **M6** | Moves / shared `&T`; use-after-move does not hit `cl.exe`; `&mut` rejected | **Held.** Tests 6/6. Direct `borrow_point` exit 8. |
| **M7** | `extern "C"` CRT FFI via `examples/std.sting`; invalid externs are Sting diagnostics | **Verified.** Tests 5/5. Direct `ffi_putchar` exit 65, bytes `41 0D 0A`. Unique program exit 17, bytes `5A 0D 0A`. |

M7 **acceptance held**.

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 71 passed (31 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7) | **71 passed** as claimed |
| `examples/ffi_putchar.sting` calls CRT `putchar`/`abs` through `examples/std.sting` | **Reproduced** (source + successful compile of `mod std;`; unique `mod std;` copy also ran) |
| exit 65, stdout bytes `41 0D 0A` | **Reproduced** (pipe and file redirect) |
| invalid externs are Sting diagnostics | **Reproduced** (`extern_bad_abi` exit 1, no exe; `extern_with_body` same) |
| earlier examples still run (`return_42`, `borrow_point`) | **Reproduced** (42 and 8) |
| FFI not hardcoded to the example | **Reproduced** (`not_an_example_z` exit 17, bytes `5A 0D 0A`) |
| git `bd97bd6` | **Match** |

---

## Defects

None that fail M7 as specified (tests, named-example exit/stdout bytes, invalid-extern Sting diagnostics, unique FFI program, and git checkpoint all reproduced).

Observations that are **not** milestone failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Backend is emit-C + `cl.exe`, as described in HANDOFF.md. FFI is CRT linkage through that backend. Invalid externs stop at parse/check. Outside this verification’s pass/fail.
3. Produced FFI exes were 110080 bytes (MSVC CRT dominates). Distinct stdout/exit from same-sized binaries (`ffi_putchar` vs `not_an_example_z`), so size alone is not a shortcut.
4. The M7 integration test allows stdout `A\n` **or** `A\r\n`. This host produced `A\r\n` (`41 0D 0A`) from CRT text mode, matching `PROGRESS.md` / `KNOWN_ISSUES.md`. The looser test assertion is not a failure of the claimed bytes.
5. `extern "C"` is i32-only in this slice (`KNOWN_ISSUES.md`). Non-i32 is a Sting diagnostic (`extern_non_i32` test passed). Not an M7 miss.
6. D3 remains open. This pass did not treat M7 as a memory-model freeze.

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
# compile+run examples\ffi_putchar.sting (pipe + binary-file stdout capture)
# compile+run examples\return_42.sting and examples\borrow_point.sting
# compile compiler\tests\fail\extern_bad_abi.sting and extern_with_body.sting
# compile+run not_an_example_z.sting and not_an_example_b.sting
# under %TEMP%\sting-m7-verify\
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
