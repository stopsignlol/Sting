# M8 independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `cdbb0e1` (`cdbb0e1aae42713b723db97d8e28a94837fb9b2d`) `Add M8 JSON diagnostics, sting fmt, and whole-source incremental reuse.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** M8 was reproduced on this machine. `--error-format=json` on `use_after_move.sting` exits 1 and is parseable JSON with `line` 9 and `column` 12. `sting fmt` on a temp copy of `fmt_messy.sting` produces the claimed canonical form; a second `fmt` is a no-op. Invalid source is not rewritten (`fmt` exit 1). Unchanged source reuses the exe; a source-byte change rebuilds and the new process exit is used. A milestone is marked verified only when this pass reproduced JSON, fmt, and the cache behavior. All three were reproduced independently of the integration tests.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `compiler/tests/m8.rs`, `compiler/tests/fail/use_after_move.sting`, `examples/fmt_messy.sting`, `compiler/src/main.rs`, `compiler/src/lib.rs`, `compiler/src/diag.rs`, `compiler/src/fmt.rs`, `compiler/src/inc.rs`, `compiler/Cargo.toml`. `PLAN.md` was not edited.

Pipeline is still source → lex → parse → check → C11 emit → `cl.exe`. `compile_file` calls `inc::try_reuse` before `compile_source_in`. A parse or check error returns and never reaches `cl.exe`. `sting fmt` is parse-only (`format_source` lexes and parses; it does not type-check).

JSON diagnostics are one object per diagnostic on stderr (`CompileError::render_json` / `emit_json`): `file`, `line`, `column`, `severity`, `message`.

The incremental sidecar is `<exe>.sting-inc`. Format string is `whole-source-v1`. Fingerprints are FNV-1a of **whole file bytes** (crate root plus loaded `mod name;` files), not per-function. `compiler_id()` is `CARGO_PKG_VERSION` plus that format (`0.1.0:whole-source-v1`). There is no hash of `sting.exe` or of compiler sources. That is the claimed stale-exe gap.

No branch keys off `use_after_move`, `fmt_messy`, or a constant JSON line/column. Lib unit tests for M8 (`json_includes_line_column_severity`, `fmt_is_idempotent`, `fmt_rejects_invalid`, `fingerprint_changes_with_bytes`) use dummy filenames / temp files, not the example stems.

Independent programs for cache and fmt were written under `%TEMP%\sting-m8-verify\`, not under `examples/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo compiled the test profile in 11.60s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **35** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **6** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 81 passed, 0 failed.** Matches the implementer claim of 35 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 6 M8.

Lib tests observed: `check` (18), `codegen` (3), `diag` (1), `fmt` (2), `inc` (1), `lex` (3), `parse` (5), `span` (2) = 35. New relative to M7: `json_includes_line_column_severity`, `fmt_is_idempotent`, `fmt_rejects_invalid`, `fingerprint_changes_with_bytes`.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 5.42s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 10.81s.

M4 tests: `struct_field_exit_7`, `enum_match_green_exit_2`, `array_index_exit_20`, `slice_index_exit_6`, `two_module_exit_11`, `unknown_field_is_rejected`, `nonexhaustive_match_is_rejected`, `private_module_fn_is_rejected`, `generics_are_rejected`, `reference_is_rejected`. Finished in 11.06s.

M5 tests: `slice_return_is_sting_error_not_c2440`, `nonexhaustive_match_points_at_match`, `type_mismatch_is_rejected`, `wrong_arity_is_rejected`, `unknown_name_is_rejected`, `bad_return_type_is_rejected`, `existing_examples_still_run`. Finished in 24.26s.

M6 tests: `borrow_point_exits_8`, `use_after_move_is_sting_error_not_cl`, `double_move_is_rejected`, `moved_field_is_rejected`, `mut_ref_is_rejected`, `existing_examples_still_run`. Finished in 25.46s.

M7 tests: `ffi_putchar_prints_a_and_exits_65`, `bad_abi_is_sting_error`, `extern_non_i32_is_sting_error`, `extern_with_body_is_sting_error`, `existing_examples_still_run`. Finished in 7.86s.

M8 tests: `json_error_has_line_and_column`, `fmt_messy_canonical_and_idempotent`, `fmt_invalid_is_not_rewritten`, `incremental_reuses_unchanged_source`, `incremental_rebuilds_when_source_changes`, `existing_examples_still_run`. Finished in 9.48s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

The M8 suite already covers JSON, fmt, and cache. Sections 3–5 re-ran those behaviors with `compiler\target\debug\sting.exe` against temp files, not by trusting the integration-test assertions.

---

## 3. JSON diagnostic (`--error-format=json`)

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`; not a separate `cargo build`). Outputs under `%TEMP%\sting-m8-verify\` so this pass did not add workspace artifacts besides this report.

```
sting --error-format=json compiler\tests\fail\use_after_move.sting -o %TEMP%\sting-m8-verify\use_after_move.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr (raw, one line):

```
{"file":"C:\\Users\\Crusher\\Desktop\\Sting\\compiler\\tests\\fail\\use_after_move.sting","line":9,"column":12,"severity":"error","message":"use of moved value `p`"}
```

Python `json.loads` on that line succeeded. Parsed fields:

| Field | Value |
|---|---|
| `file` | `C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\use_after_move.sting` |
| `line` | **9** |
| `column` | **12** |
| `severity` | `error` |
| `message` | `use of moved value \`p\`` |

Matches the claimed JSON (`line` 9, `column` 12, exit 1). This was parsed, not grepped.

---

## 4. `sting fmt` idempotence

`fmt` rewrites in place (`format_file` writes the path). `examples/fmt_messy.sting` was **copied** to `%TEMP%\sting-m8-verify\fmt_messy.sting`. The example in the repo was not used as the rewrite target.

Original example bytes (CRLF on disk): `fn   main()->i32{return  2+3*4;}\r\n`

First `sting fmt` on the copy:

- Compiler process exit: **0**
- stdout/stderr: empty
- File after first fmt:

```
fn main() -> i32 {
    return 2 + 3 * 4;
}
```

That is the claimed canonical form (LF, 4-space indent, spaces around `->` / operators).

Second `sting fmt` on the same copy:

- Compiler process exit: **0**
- stdout/stderr: empty
- Bytes after second fmt **equal** bytes after first fmt

Second run is a no-op. `examples/fmt_messy.sting` was re-read after both runs; it was still the original messy source. Not restored because it was never rewritten.

---

## 5. Invalid programs are not rewritten

Temp file `%TEMP%\sting-m8-verify\fmt_bad.sting`, original bytes `fn main() -> i32 { return 1 }` (missing semicolon; would be a different valid program if fmt invented `;` and layout).

```
sting fmt %TEMP%\sting-m8-verify\fmt_bad.sting
```

- Compiler process exit: **1**
- stdout: empty
- File bytes after fmt: **identical** to the original (`fn main() -> i32 { return 1 }`)
- Not turned into a valid program
- stderr (human diagnostic):

```
error: expected `;` after `return` expression, found `}` (semicolons are required; there is no implicit return)
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m8-verify\fmt_bad.sting:1:29
  1 | fn main() -> i32 { return 1 }
    |                             ^
```

Extra (same claim, unclosed brace): `fn main() -> i32 { return 1; ` — fmt exit **1**, bytes unchanged.

---

## 6. Incremental cache (whole-source)

Temp program `%TEMP%\sting-m8-verify\inc\prog.sting` → `%TEMP%\sting-m8-verify\inc\prog.exe`. Observed via CLI stderr (`note: incremental: reused …`), SHA-256 of the exe, and `st_mtime_ns`. Reuse **was** observed.

### Unchanged source reuses the exe

Source: `fn main() -> i32 { return 42; }`

| Compile | Exit | stderr | exe SHA-256 | mtime_ns | process exit |
|---|---|---|---|---|---|
| 1 | 0 | empty (built) | `d8ca500f…f255a8` | `1797838940355406700` | **42** |
| 2 (same source, 1.2s later) | 0 | `note: incremental: reused …\prog.exe` | **same** | **same** | **42** |

Compile 2 did not rewrite the exe (hash and mtime unchanged). Sidecar `prog.exe.sting-inc` after compile 1:

```
{
  "format": "whole-source-v1",
  "compiler": "0.1.0:whole-source-v1",
  "root": "\\\\?\\C:\\Users\\Crusher\\AppData\\Local\\Temp\\sting-m8-verify\\inc\\prog.sting",
  "files": [
    {"path":"\\\\?\\C:\\Users\\Crusher\\AppData\\Local\\Temp\\sting-m8-verify\\inc\\prog.sting","fp":"36:5502e53a56bbae0b"}
  ]
}
```

One fingerprint for the whole crate-root file (`len:fnv1a64`), format `whole-source-v1`. Not a per-function map.

### Changed source rebuilds; new exit is used

One-byte-class change: `return 42` → `return 17`.

| Compile | Exit | reuse note | exe SHA-256 | process exit |
|---|---|---|---|---|
| 3 | 0 | **absent** (built) | `ac7e14a7…8e0bd8` (**changed**) | **17** |

Sidecar `fp` changed to `36:707327a2144924e5`. The new exe is the one that ran (exit 17, not the cached 42).

### Not function-level (extra, same cache)

These still **rebuilt** (no reuse note), which is what whole-file fingerprints do:

| Change | reuse? | process exit |
|---|---|---|
| comment-only (`return 17; // x`) | **no** | 17 |
| add unused `fn aux() -> i32 { return 1; }` | **no** | 17 |
| change unused `aux` body `1` → `2` | **no** | 17 |

A function-level cache could have reused work for unchanged `main`. This cache keys the entire source file. Changing a comment or a dead function still rebuilds.

### Known gap: compiler-code change without version bump

Observed, not a hypothetical: sidecar `compiler` is `0.1.0:whole-source-v1`. `Cargo.toml` version is `0.1.0`. `inc::compiler_id()` is only `env!("CARGO_PKG_VERSION")` plus `whole-source-v1`. No `sting.exe` hash, no compiler-source fingerprint.

This pass did **not** edit compiler source or rebuild a second `sting.exe`, so a stale exe after a silent compiler-code change was not executed end-to-end. The gap is present in the observed sidecar and in `inc.rs`. Bump `CARGO_PKG_VERSION` or delete `*.sting-inc` after compiler-code changes, as `KNOWN_ISSUES.md` states.

---

## 7. Git

`git log -1 --oneline`:

```
cdbb0e1 Add M8 JSON diagnostics, sting fmt, and whole-source incremental reuse.
```

Matches the claimed checkpoint. Full hash `cdbb0e1aae42713b723db97d8e28a94837fb9b2d`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M2–M7** | Prior acceptance | **Held.** Tests 6+6+10+7+6+5 in the same cargo run. |
| **M8** | JSON diagnostics, `sting fmt`, whole-source incremental | **Verified.** Tests 6/6. Direct JSON, fmt, and cache reproduced. |

M8 **acceptance held**.

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 81 passed (35 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 6 M8) | **81 passed** as claimed |
| `sting --error-format=json` on `use_after_move.sting` exits 1, JSON with line 9, column 12 | **Reproduced** (parsed; exit 1; no exe) |
| `sting fmt` on `fmt_messy.sting` produces canonical form; second fmt is a no-op | **Reproduced** on a temp copy; example left untouched |
| invalid programs are not rewritten; fmt exits 1 | **Reproduced** |
| incremental cache is whole-source, not function-level; unchanged source reuses the exe; changed source rebuilds | **Reproduced** (reuse note + identical hash/mtime; rebuild + exit 17; comment/unused-fn changes miss) |
| known gap: compiler-code changes without a version bump can reuse a stale exe | **Present** in sidecar/`compiler_id()` (version-only). Not end-to-end executed (would require editing compiler source). |
| git `cdbb0e1` | **Match** |

---

## Defects

None that fail M8 as specified (tests, parsed JSON line/column, fmt canonical + idempotence, invalid fmt not rewritten, observed cache hit/miss with new exit code, and git checkpoint all reproduced).

Observations that are **not** milestone failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Backend is emit-C + `cl.exe`, as described in HANDOFF.md. JSON/fmt/cache are front-end / driver. Outside this verification’s pass/fail.
3. Produced exes were 108032 bytes (MSVC CRT dominates). Distinct SHA-256 and exit codes (`42` vs `17`) from same-sized binaries, so size alone is not a shortcut.
4. `sting fmt` is AST-based: comments and original layout are dropped (`KNOWN_ISSUES.md`). Observed: a comment-only source change still misses the incremental cache because fingerprints are file bytes, not the printed AST.
5. `fmt` does not type-check. This pass used a parse error for the invalid-file check. A type-incorrect but parseable program would be rewritten; that is documented, not an M8 miss.
6. Compiler identity in the sidecar is `CARGO_PKG_VERSION` only. That is the documented stale-exe gap, not a failed M8 claim.
7. D3 remains open. PLAN.md’s M8 (memory model) is a different item. This slice’s M8 is diagnostics / fmt / incremental only.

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
# --error-format=json on compiler\tests\fail\use_after_move.sting (JSON parsed)
# fmt twice on a temp copy of examples\fmt_messy.sting
# fmt on invalid temp files (missing `;`, unclosed `{`)
# compile temp prog.sting twice (reuse), change return 42→17 (rebuild, exit 17),
# comment-only and unused-fn byte changes (rebuild)
# under %TEMP%\sting-m8-verify\
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
