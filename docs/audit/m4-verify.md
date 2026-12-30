# M4 independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1.
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `55fdf77` (`55fdf77a5fcbb7c1b2dd40a8570ee1ce14038a0a`) `Add M4: structs, enums, match, arrays, slices, and modules.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** M4 was reproduced on this machine. M2 and M3 still held in the same `cargo test` run. A milestone is marked verified only when this pass reproduced it.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `compiler/tests/m2.rs`, `compiler/tests/m3.rs`, `compiler/tests/m4.rs`, `compiler/tests/fail/*`, `examples/*.sting` (the claimed set plus `util.sting`), and the pipeline (`lib.rs`, `main.rs`, `lex.rs`, `parse.rs`, `check.rs`, `codegen.rs`, `link.rs`).

Pipeline is source → lex → parse → check → C11 emit → `cl.exe`. No branch keys off input filename, example stem, or a constant exit code. `codegen.rs` walks the checked AST: struct fields become C designated initializers (`f_x`), unit enums become `typedef int32_t` plus integer constants, `match` becomes nested `?:`, arrays become `{ .d = { ... } }`, slices are `{ data, len }` fat structs. `mod name;` loads `{dir}/{name}.sting` next to the file that contains the item.

A compiler that special-cased `struct_point.sting` / `enum_match.sting` / `array_index.sting` / `slice_index.sting` / `modules.sting` would be defective. None found in source.

Independent extra programs (not in the claimed set), compiled from `%TEMP%\sting-m4-verify\`:

| Source | Run exit |
|---|---|
| `struct Blob { a: i32, b: i32 }` returning `q.a` where `a: 99`, as `not_struct_point_99.sting` | **99** |
| `enum Kind { X, Y, Z }` matching `Kind::Z => 8`, as `not_enum_match_8.sting` | **8** |
| `[i32; 4] = [1, 77, 3, 4]` returning `xs[1]`, as `not_array_index_77.sting` | **77** |

Those results are not explained by filename tables or hardcoded 7/2/20/6/11.

Lib unit tests for M4 (`accepts_struct_field`, `rejects_nonexhaustive_match`, `parses_struct_and_field`) use the dummy filename `t.sting`, not the example stems.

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
| lib (`src/lib.rs`) | **16** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 38 passed, 0 failed.** Matches the implementer claim of 16 lib + 6 M2 + 6 M3 + 10 M4.

Lib tests observed: `check` (5), `codegen` (2), `lex` (3), `parse` (4), `span` (2) = 16.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 4.53s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 11.02s.

M4 tests: `struct_field_exit_7`, `enum_match_green_exit_2`, `array_index_exit_20`, `slice_index_exit_6`, `two_module_exit_11`, `unknown_field_is_rejected`, `nonexhaustive_match_is_rejected`, `private_module_fn_is_rejected`, `generics_are_rejected`, `reference_is_rejected`. Finished in 11.39s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

---

## 3. Compile and run claimed examples

Binary: `compiler\target\debug\sting.exe` (already present after tests; not rebuilt). Outputs written under `%TEMP%\sting-m4-verify\` so this pass did not add workspace artifacts besides this report.

CLI: `sting <input.sting> -o <output.exe>`. All claimed sources exist (`examples/util.sting` is loaded by `modules.sting`; it is not itself a claimed exe).

| Input | Compile exit | Exe produced | Process exit | Claimed |
|---|---|---|---|---|
| `examples/struct_point.sting` | 0 | yes | **7** | 7 |
| `examples/enum_match.sting` | 0 | yes | **2** | 2 |
| `examples/array_index.sting` | 0 | yes | **20** | 20 |
| `examples/slice_index.sting` | 0 | yes | **6** | 6 |
| `examples/modules.sting` | 0 | yes | **11** | 11 |
| `examples/return_42.sting` | 0 | yes | **42** | 42 |
| `examples/add.sting` | 0 | yes | **14** | 14 |

No example file was missing. Each compile succeeded with empty stdout/stderr. `cl.exe` was off PATH; MSVC was still invoked successfully.

---

## 4. M2 / M3 still pass

Confirmed from the **same** `cargo test --jobs 1` output above, not by assumption:

- `tests/m2.rs`: **6 passed; 0 failed** (includes `return_42_exits_42` and `add_exits_14_mul_before_add`).
- `tests/m3.rs`: **6 passed; 0 failed**.
- Direct re-run of `return_42.exe` (exit 42) and `add.exe` (exit 14) outside the harness.

---

## 5. Invalid M4 programs are rejected

There is no existing `compiler/tests/fail/` fixture for a bad field, non-exhaustive match, or missing module. `compiler/tests/fail/unsupported_struct.sting` now contains `trait Foo {}` (struct is implemented). Negative M4 cases in `tests/m4.rs` are inline `check_source` strings. This pass used temp files under `%TEMP%\sting-m4-verify\` and did not add a file under `compiler/`.

### Unknown field

Source: `fn main` with `struct Point { x: i32 }` then `return p.y;`.

```
sting %TEMP%\sting-m4-verify\bad_field.sting -o %TEMP%\sting-m4-verify\bad_field.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- Diagnostic (stderr):

```
error: no field `y` on struct `Point`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m4-verify\bad_field.sting:4:14
  4 |     return p.y;
    |              ^
```

Contains `error:` and `file:line:col`.

### Non-exhaustive match

```
error: non-exhaustive match: variant `B` of `C` is not covered
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m4-verify\nonexh.sting:1:13
  1 | enum C { A, B }
    |             ^
```

Compiler exit **1**, no exe. Line:column points at the missing variant in the enum definition, not at the `match`. Still a diagnostic; not an M4 failure.

### Missing module

```
error: cannot read module file `C:\Users\Crusher\AppData\Local\Temp\sting-m4-verify\does_not_exist.sting`: The system cannot find the file specified. (os error 2)
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m4-verify\missing_mod.sting:1:5
  1 | mod does_not_exist;
    |     ^
```

Compiler exit **1**, no exe.

---

## 6. Git

`git log -1 --oneline`:

```
55fdf77 Add M4: structs, enums, match, arrays, slices, and modules.
```

Matches the claimed checkpoint. Full hash `55fdf77a5fcbb7c1b2dd40a8570ee1ce14038a0a`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M2** | Native exe for `return_42` and `add`; negatives | **Held.** Tests 6/6. Direct exits 42 and 14. |
| **M3** | Variables, extra functions, `if`/`else`, `while`, multiple returns | **Held.** Tests 6/6 in the same cargo run. |
| **M4** | Structs, unit enums + `match`, arrays, slices, modules | **Verified.** Tests 10/10. Direct exits 7, 2, 20, 6, 11. Unique non-example programs 99, 8, 77. Invalid field / match / module rejected with diagnostics and no exe. |

M4 **acceptance held**.

Claimed limitations, checked from source and (where cheap) a temp compile:

| Claim | Evidence |
|---|---|
| No ownership | Lexer errors on `&`. M4 test `reference_is_rejected` passed. |
| No generics | Parser errors on `Ty<T>`. M4 test `generics_are_rejected` passed. |
| Unit enums only | Parser errors on `A(i32)`: `enum variant payloads are not in this compiler slice`. Temp compile exit 1, no exe. |
| No field assignment | `p.x = 2;` parse error `expected ';' after expression, found '='`. Temp compile exit 1, no exe. |
| Non-constant indexes not bounds-checked | `check.rs` only checks `ExprKind::Int` on `[T; N]`. Slice indexes and non-literal array indexes emit C `data[i]` / `d[i]` with no runtime check. |
| Slices cannot be returned | **Partially true.** Returning `[i32; 3]` from `fn take() -> [i32]` is not a Sting diagnostic. `cl.exe` fails with `C2440: 'return': cannot convert from 'sting_a_i32_3' to 'sting_s_i32'`. No exe. See defects. |
| C backend temporary | Confirmed. `codegen.rs` emits C11; `link.rs` invokes `cl.exe`. No Cranelift in this crate. |

---

## Defects

None that fail M4 as specified (tests and named-example exit codes all reproduced).

Observations that are **not** milestone failures:

1. Returning a slice is rejected by **MSVC**, not by the Sting checker. `assignable` allows array→slice; `Stmt::Return` codegen calls `emit_expr` rather than `emit_as`. The pipeline produces no exe, but the diagnostic is `cl.exe failed` / C2440, not a Sting `error:` at the `return`. If C conversion were ever emitted for a local array, the slice would dangle. This matches the spirit of “slices cannot be returned” only at the C layer.
2. Non-exhaustive-match diagnostics point at the uncovered variant in the `enum` item, not at the `match` expression.
3. `compiler/tests/fail/unsupported_struct.sting` is now `trait Foo {}`. Filename is leftover from pre-M4.
4. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
5. Backend is emit-C + `cl.exe`, as described in HANDOFF.md. Outside this verification’s pass/fail.
6. All produced exes were 108032 bytes (MSVC CRT dominates). Distinct exit codes from same-sized binaries, so size alone is not a shortcut.

---

## Commands run (complete)

```
cd C:\Users\Crusher\Desktop\Sting
git log -1 --oneline

cd C:\Users\Crusher\Desktop\Sting\compiler
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1

# then, using compiler\target\debug\sting.exe, compile+run each claimed example
# plus three unique non-example programs and three invalid M4 sources
# under %TEMP%\sting-m4-verify\
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
