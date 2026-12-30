# M9 independent verification (partial) + cache fix

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (it locates MSVC itself).
Git: `1241ada` (`1241adae191efec7b4f087aabf9d4d7c61546a68`) `Fix incremental compiler identity; add provisional M9 generics.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: cache fix verified. Generic slice reproduced. M9 is not complete.**

`examples/generic_id.sting` exits **10**. Missing and unknown type arguments are Sting diagnostics (exit 1, no exe). `trait`, `impl`, and `comptime` are **rejected**, not ignored, and not implemented. Incremental reuse holds for unchanged source; tampering the sidecar `compiler` field forces a rebuild. The sidecar compiler id includes an independently recomputed FNV-1a of `sting.exe` bytes.

Because traits and comptime are only rejected, this is **not** a finished generics / trait / comptime milestone. D6 remains open. A milestone is marked complete only when this pass reproduced the claimed language, not when unsupported keywords error.

---

## 1. Source inspection (shortcuts)

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `DECISIONS.md`, `SPEC.md`, `ARCHITECTURE.md`, `compiler/tests/m8.rs`, `compiler/tests/m9.rs`, `compiler/tests/fail/missing_type_arg.sting`, `compiler/tests/fail/wrong_type_arg.sting`, `compiler/tests/fail/unsupported_struct.sting`, `compiler/tests/fail/comptime_rejected.sting`, `examples/generic_id.sting`, `compiler/src/inc.rs`, `compiler/src/main.rs`, `compiler/src/lex.rs`, `compiler/src/parse.rs`. `PLAN.md` was not edited.

Pipeline is still source → lex → parse → check → C11 emit → `cl.exe`. `compile_file` calls `inc::try_reuse` before compiling. A parse or check error returns and never reaches `cl.exe`.

`inc.rs` cache format is `whole-source-v2`. `compiler_id()` is `CARGO_PKG_VERSION` + that format + `file_fingerprint(current_exe)` (`len:fnv1a64` of the running binary’s bytes). `try_reuse` returns false when `rec.compiler != compiler_id()`. Sidecar path is `<exe>.sting-inc`.

`trait`, `impl`, and `comptime` are in the lexer `UNSUPPORTED` keyword list. The parser’s `reject_unsupported` emits `unsupported syntax \`{name}\`; this compiler slice does not implement it`. They are not parsed as language and then dropped.

No branch keys off `generic_id` as a filename. Independent programs for type-arg errors, keyword rejection, a unique generic, and the cache were written under `%TEMP%\sting-m9-verify\`, not under `examples/`.

`SPEC.md` still lists cache format `whole-source-v1` and a version-only compiler id in the bullet list, then a later sentence that the id includes `current_exe` bytes. Observed sidecar is `whole-source-v2` with the binary fingerprint. Doc drift, not a compiler-claim miss.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.07s (crate already built). Wall clock for the run was ~105s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **38** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **6** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 91 passed, 0 failed.** Matches the implementer claim of 38 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 7 M8 + 6 M9.

Lib tests named for this slice: `accepts_generic_id_i32`, `rejects_missing_type_argument`, `compiler_id_includes_running_binary`.

M2 tests: `return_42_exits_42`, `add_exits_14_mul_before_add`, `missing_semicolon_is_rejected`, `unknown_type_is_rejected`, `missing_main_is_rejected`, `unsupported_syntax_is_rejected`. Finished in 4.99s.

M3 tests: `vars_and_assignment_exit_14`, `function_besides_main_exit_14`, `if_else_multiple_returns_abs_exit_5`, `while_loop_sums_to_6`, `multiple_returns_in_one_fn_exit_10`, `assign_to_immutable_is_rejected`. Finished in 11.19s.

M4 tests: `struct_field_exit_7`, `enum_match_green_exit_2`, `array_index_exit_20`, `slice_index_exit_6`, `two_module_exit_11`, `unknown_field_is_rejected`, `nonexhaustive_match_is_rejected`, `private_module_fn_is_rejected`, `generics_are_rejected`, `reference_is_rejected`. Finished in 11.86s.

M4 `generics_are_rejected` still passes: `Vec<i32>` is an unknown type. It is not a claim that all generic syntax is rejected.

M5 tests: `slice_return_is_sting_error_not_c2440`, `nonexhaustive_match_points_at_match`, `type_mismatch_is_rejected`, `wrong_arity_is_rejected`, `unknown_name_is_rejected`, `bad_return_type_is_rejected`, `existing_examples_still_run`. Finished in 24.68s.

M6 tests: `borrow_point_exits_8`, `use_after_move_is_sting_error_not_cl`, `double_move_is_rejected`, `moved_field_is_rejected`, `mut_ref_is_rejected`, `existing_examples_still_run`. Finished in 25.75s.

M7 tests: `ffi_putchar_prints_a_and_exits_65`, `bad_abi_is_sting_error`, `extern_non_i32_is_sting_error`, `extern_with_body_is_sting_error`, `existing_examples_still_run`. Finished in 8.13s.

M8 tests: `json_error_has_line_and_column`, `fmt_messy_canonical_and_idempotent`, `fmt_invalid_is_not_rewritten`, `incremental_reuses_unchanged_source`, `incremental_misses_when_compiler_identity_changes`, `incremental_rebuilds_when_source_changes`, `existing_examples_still_run`. Finished in 12.10s. (7 tests; the compiler-identity miss is new relative to the M8 audit.)

M9 tests: `generic_id_exits_10`, `missing_type_arg_is_sting_error`, `wrong_type_arg_is_sting_error`, `trait_is_rejected`, `comptime_is_rejected`, `existing_examples_still_run`. Finished in 4.53s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

The M8/M9 suites already cover cache identity and generics. Sections 3–6 re-ran those behaviors with `compiler\target\debug\sting.exe` against temp files, not by trusting the integration-test assertions.

---

## 3. Compile and run `examples/generic_id.sting`

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`; not a separate `cargo build`). Outputs under `%TEMP%\sting-m9-verify\` so this pass did not add workspace artifacts besides this report.

```
sting examples\generic_id.sting -o %TEMP%\sting-m9-verify\generic_id.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **10**

That is `id::<i32>(7)` + `id::<Point>(Point { x: 3 })` + `Wrapper::<i32> { value: a }` → `7 + 3`. Matches the claimed exit.

### Unique generic (not the example)

Temp file `%TEMP%\sting-m9-verify\not_an_example.sting`: `id::<i32>(4)` into `Wrapper::<i32>`, return `w.value + 3`. Compile exit **0**. Process exit **7**. Not 10. Generics are not hardcoded to `generic_id.sting`.

---

## 4. Missing and unknown type arguments

Independent programs under `%TEMP%\sting-m9-verify\`, not the `tests/fail/` fixtures.

### Missing type argument (`id(1)` with no turbofish)

```
fn id<T>(x: T) -> T {
    return x;
}

fn main() -> i32 {
    return id(1);
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic:

```
error: missing type argument for `id`; expected `id::<T>`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m9-verify\missing_targ.sting:6:12
  6 |     return id(1);
    |            ^
```

### Unknown type argument (`id::<Nope>(1)`)

```
fn id<T>(x: T) -> T {
    return x;
}

fn main() -> i32 {
    return id::<Nope>(1);
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- no `C2440`, no `cl.exe`
- Diagnostic:

```
error: unknown type `Nope`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m9-verify\unknown_targ.sting:6:17
  6 |     return id::<Nope>(1);
    |                 ^
```

Both are Sting `error:` + `file:line:col`. Checker rejections; they do not reach `cl.exe`.

---

## 5. `trait`, `impl`, and `comptime` are rejected

Independent temp programs. Each is a parse-time unsupported-keyword diagnostic. None produced an exe.

### `trait`

```
trait Foo {}

fn main() -> i32 {
    return 0;
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- Diagnostic: `error: unsupported syntax \`trait\`; this compiler slice does not implement it` at `trait.sting:1:1`

### `comptime`

```
comptime fn foo() -> i32 {
    return 1;
}

fn main() -> i32 {
    return 0;
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- Diagnostic: `error: unsupported syntax \`comptime\`; this compiler slice does not implement it` at `comptime.sting:1:1`

### `impl` (claimed rejected; extra)

```
impl Point {
    fn zero() -> i32 {
        return 0;
    }
}

fn main() -> i32 {
    return 0;
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- Diagnostic: `error: unsupported syntax \`impl\`; this compiler slice does not implement it` at `impl.sting:1:1`

They are not ignored. They are also not implemented. That is why M9 is partial.

---

## 6. Incremental cache: compiler binary identity

Temp program `%TEMP%\sting-m9-verify\inc\prog.sting` → `%TEMP%\sting-m9-verify\inc\prog.exe`. Observed via CLI stderr (`note: incremental: reused …`), SHA-256 of the exe, and `LastWriteTimeUtc`. Sidecar is `prog.exe.sting-inc`. Format **was** found.

Source: `fn main() -> i32 { return 42; }`

### Unchanged source reuses the exe

| Compile | Exit | stderr | exe SHA-256 | mtime UTC | process exit |
|---|---|---|---|---|---|
| 1 | 0 | empty (built) | `554ADFB0…121C6F6B` | `2026-12-21T07:57:18.1687323Z` | — |
| 2 (same source, 2s later) | 0 | `note: incremental: reused …\prog.exe` | **same** | **same** | — |

Compile 2 did not rewrite the exe (hash and mtime unchanged).

Sidecar after compile 1:

```
{
  "format": "whole-source-v2",
  "compiler": "0.1.0:whole-source-v2:1030656:b88e26dd1cb53afd",
  "root": "\\\\?\\C:\\Users\\Crusher\\AppData\\Local\\Temp\\sting-m9-verify\\inc\\prog.sting",
  "files": [
    {"path":"\\\\?\\C:\\Users\\Crusher\\AppData\\Local\\Temp\\sting-m9-verify\\inc\\prog.sting","fp":"35:a3c65192ac0b0643"}
  ]
}
```

Python FNV-1a-64 of `compiler\target\debug\sting.exe` (1030656 bytes) produced **`1030656:b88e26dd1cb53afd`**. That matches the sidecar `compiler` field exactly. The incremental key includes a hash of the running compiler binary, not only `CARGO_PKG_VERSION`.

### Tampering the sidecar `compiler` field rebuilds

The `compiler` string was replaced with `tampered-compiler-identity`. Source bytes were not changed.

| Compile | Exit | reuse note | exe SHA-256 | mtime UTC |
|---|---|---|---|---|
| 3 | 0 | **absent** (built) | `0A4B38CD…D8F500F5` (**changed**) | `2026-12-21T07:57:26.7158791Z` (**changed**) |

Sidecar after compile 3 restored `compiler` to `0.1.0:whole-source-v2:1030656:b88e26dd1cb53afd`. Process exit of the rebuilt exe: **42**.

Same source, different PE hash after compile 3, is MSVC link non-determinism. It is evidence `cl.exe` ran again; a reuse would have kept hash and mtime from compile 1.

The M8 stale-exe gap (version-only identity) is **closed** for a changed `sting.exe` fingerprint / tampered sidecar field, as claimed.

---

## 7. Git

`git log -1 --oneline`:

```
1241ada Fix incremental compiler identity; add provisional M9 generics.
```

Matches the claimed checkpoint. Full hash `1241adae191efec7b4f087aabf9d4d7c61546a68`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone results

| Milestone | Claim | This pass |
|---|---|---|
| **M2–M7** | Prior acceptance | **Held.** Tests 6+6+10+7+6+5 in the same cargo run. |
| **M8** | JSON / fmt / whole-source incremental, plus compiler-identity miss | **Held.** Tests 7/7 in the same cargo run. Direct reuse + tamper miss reproduced. |
| **Cache fix** | Incremental key hashes the running compiler binary; tampered sidecar rebuilds | **Verified.** Sidecar FNV matches `sting.exe`; tamper rebuilt. |
| **M9** | Provisional `fn` / `struct` generics, turbofish required | **Partial, reproduced as partial.** Generic slice ran. Traits / `impl` / `comptime` are rejected only. D6 open. **Not complete.** |

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 91 passed (38 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 7 M8 + 6 M9) | **91 passed** as claimed |
| incremental key includes a hash of the running compiler binary | **Reproduced.** Sidecar `0.1.0:whole-source-v2:1030656:b88e26dd1cb53afd` equals independent FNV-1a of `sting.exe` |
| tampering the sidecar `compiler` field causes a rebuild | **Reproduced** (reuse note gone; hash and mtime changed; sidecar restored) |
| `examples/generic_id.sting` exits 10 | **Reproduced** |
| missing or unknown type arguments are Sting errors | **Reproduced** (exit 1, `error:` + line/col, no exe) |
| `trait`, `impl`, and `comptime` are rejected, not ignored | **Reproduced** (each exit 1, unsupported-syntax diagnostic, no exe) |
| M9 is partial; D6 open | **Agreed.** Rejection is not an implementation. |
| git `1241ada` | **Match** |

Generic slice: **reproduced** (`generic_id` exit 10; unique program exit 7).

---

## Defects

None that fail the stated claims (91 tests, generic_id exit 10, type-arg Sting errors, keyword rejection, sidecar binary fingerprint, tamper rebuild, git checkpoint).

M9 is **not complete**. `trait` / `impl` / `comptime` diagnostics prove the tokens are not ignored. They do not prove a traits or comptime feature exists. D6 is still open. Do not treat this slice as a finished generics model.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Backend is still emit-C + `cl.exe`. Generics are monomorphized into that C. Outside this verification’s pass/fail.
3. Produced exes were 108032 bytes. Distinct process exits (10 vs 7) from same-sized binaries, so size alone is not a shortcut.
4. `SPEC.md` incremental bullets still say format `whole-source-v1` and a version-only compiler id. Observed sidecar is `whole-source-v2` plus exe FNV. `KNOWN_ISSUES.md` / `DECISIONS.md` match the binary. Spec bullets are stale relative to the compiler.
5. Rebuild of identical source after tamper produced a different PE hash. Expected for MSVC; used only as evidence that `cl.exe` ran.
6. Turbofish is required. That is the claimed slice, not a missing inference bug relative to this milestone.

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
# compile+run examples\generic_id.sting (exit 10)
# compile missing_targ.sting and unknown_targ.sting (exit 1, no exe)
# compile trait.sting, comptime.sting, impl.sting (exit 1, no exe)
# compile+run not_an_example.sting (exit 7)
# compile temp inc\prog.sting twice (reuse), tamper sidecar compiler field, compile again (rebuild)
# FNV-1a of sting.exe compared to sidecar compiler field
# under %TEMP%\sting-m9-verify\
```

No `PLAN.md`, `experiments/`, `harness/`, or `compiler/` source was edited. This file is the only write from this pass.
