# M11 independent verification

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `f2c4720` (`f2c4720ef8a85f6ffdf1082b359071ba9d53711a`) `Add M11 requires/ensures contracts with const and runtime checks.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** The passing program ran. Both failure modes reproduced: compile-time constant `requires` (exit 1, Sting diagnostic, no exe) and runtime abort (exit 1, stderr contract violation). A unique non-example program with a satisfied `requires` also ran. This is not a prover.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 106 passed | **106 passed, 0 failed, 0 ignored** |
| `examples/contract_abs.sting` exits 7 | **7** |
| `examples/contract_runtime_fail.sting` exits 1 and prints a contract violation | **exit 1**; stderr `error: contract violation: requires` |
| `compiler/tests/fail/contract_const.sting` rejected at compile time, exit 1, no exe | **Sting `error:`, exit 1, no exe, no `cl.exe` / `C2440`** |
| constant calls checked at compile time; other calls abort at runtime | **Both reproduced** (const fixture + unique `pos(0)`; runtime `abs(load())`) |
| git `f2c4720` | `git log -1 --oneline` is exactly that commit |
| not a prover | **Confirmed.** Constant-folder in the checker plus `fprintf`/`exit(1)` in emitted C. No SMT, Lean, quantifiers, or `old()` |

Verified only because the passing program ran **and** both failure modes reproduced.

---

## 1. Source inspection

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `ROADMAP.md`, `examples/contract_abs.sting`, `examples/contract_runtime_fail.sting`, `compiler/tests/fail/contract_const.sting`, `compiler/tests/m11.rs`, `compiler/src/lib.rs`, `compiler/src/parse.rs` (`parse_contracts`), `compiler/src/check.rs` (`check_constant_contracts`, `eval_contract`), `compiler/src/codegen.rs` (`emit_contract_check`). `PLAN.md` was not edited.

Pipeline is still source → lex → parse → check → C11 emit → `cl.exe`. `compile_source_in` calls `check_source_in` before `codegen::emit_c` / `link::compile_c_to_exe`. A check error returns and never reaches `cl.exe`.

Compile-time path (`check.rs`): if the callee is not `extern "C"` and has no type params, `check_constant_contracts` tries to fold every argument as `i32`. If any argument is not a compile-time integer, it returns `Ok(())` and leaves the call to runtime. If all args fold and `requires` evaluates to `0`, it is `CompileError` at the call span: `contract violation: \`requires\` does not hold for this constant call`. `ensures` is folded only when the body is a const-evaluable `return`. That is a folder, not a solver.

Runtime path (`codegen.rs`): every function with `requires` / `ensures` still emits `if (!(expr)) { fprintf(stderr, "error: contract violation: {kind}\n"); exit(1); }` in the callee. Non-constant calls (and constant calls that held) therefore still carry a runtime abort.

Parser: one `requires` and one `ensures` per function. `extern "C"` cannot take contracts. Logical `&&` / `||` / `!` are unsupported. No SMT crate, no Lean, no Z3.

Independent programs were written under `%TEMP%\sting-m11-verify\`, not under `examples/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.09s (crate already built). Wall clock for the run was ~16 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **47** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m11.rs` | **4** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 106 passed, 0 failed.** Matches 47 lib + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 7 M8 + 8 M9 + 4 M11.

Lib tests named for this slice: `constant_requires_ok`, `constant_requires_violation`, `constant_ensures_violation`.

M11 tests: `contract_abs_exits_7`, `constant_contract_violation_is_sting_error`, `runtime_contract_violation_aborts`, `existing_examples_still_run`. Finished in 0.97s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Compile and run `examples/contract_abs.sting`

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m11-verify\` so this pass did not add workspace artifacts besides this report.

```
sting examples\contract_abs.sting -o %TEMP%\sting-m11-verify\contract_abs.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Compile stdout/stderr: empty
- Process exit: **7**
- Run stdout/stderr: empty

That is `abs(7)` with `requires x >= 0` / `ensures result >= 0`. Matches the claimed exit.

---

## 4. Compile and run `examples/contract_runtime_fail.sting`

```
sting examples\contract_runtime_fail.sting -o %TEMP%\sting-m11-verify\contract_runtime_fail.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140288 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact, 37 bytes including newline):

```
error: contract violation: requires
```

The call is `abs(load())` with `load` returning `0 - 1`. Arguments are not compile-time constants, so the checker does not reject the call. The compiled callee aborts. This is the runtime failure mode.

---

## 5. Compile `compiler/tests/fail/contract_const.sting`

```
sting compiler\tests\fail\contract_const.sting -o %TEMP%\sting-m11-verify\contract_const.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic:

```
error: contract violation: `requires` does not hold for this constant call
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\contract_const.sting:8:12
  8 |     return abs(0 - 1);
    |            ^
```

Sting `error:` + `file:line:col`. Checker rejection; it does not reach `cl.exe`. This is the compile-time failure mode.

---

## 6. Unique programs (not the examples)

### Satisfied `requires` (`pos_add.sting`)

Temp file `%TEMP%\sting-m11-verify\pos_add.sting`. Not `abs`. Not exit 7.

```
fn pos_add(a: i32, b: i32) -> i32
    requires a > 0
{
    return a + b;
}

fn main() -> i32 {
    return pos_add(3, 10);
}
```

- Compiler process exit: **0**
- Exe produced: **yes** (140288 bytes)
- Process exit: **13**

Not 7. Contracts are not hardcoded to `contract_abs.sting` / `abs(7)`.

### Constant violation (`pos_zero.sting`)

Temp file `%TEMP%\sting-m11-verify\pos_zero.sting`. Not `abs(0 - 1)`.

```
fn pos(n: i32) -> i32
    requires n > 0
{
    return n;
}

fn main() -> i32 {
    return pos(0);
}
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- no `C2440`, no `cl.exe`
- Diagnostic:

```
error: contract violation: `requires` does not hold for this constant call
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m11-verify\pos_zero.sting:8:12
  8 |     return pos(0);
    |            ^
```

Rejected in the checker before `codegen` / `cl.exe`. Same failure mode as `contract_const.sting`, different program.

---

## 7. Git

`git log -1 --oneline`:

```
f2c4720 Add M11 requires/ensures contracts with const and runtime checks.
```

Matches the claimed checkpoint. Full hash `f2c4720ef8a85f6ffdf1082b359071ba9d53711a`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 106 passed | **106 passed** as claimed |
| `contract_abs.sting` exits 7 | **Reproduced** |
| `contract_runtime_fail.sting` exits 1, prints a contract violation | **Reproduced** (`error: contract violation: requires`) |
| `contract_const.sting` is a compile-time Sting error, exit 1, no exe | **Reproduced** |
| constant calls checked at compile time; other calls abort at runtime | **Reproduced** (unique const fail + runtime `load()`) |
| unique satisfied `requires` program runs | **Reproduced** (exit 13) |
| unique constant violation rejected before `cl.exe` | **Reproduced** |
| git `f2c4720` | **Match** |
| not a prover | **Agreed.** Folder + runtime `exit(1)` only |

Passing program ran. Both failure modes reproduced. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Debug `sting.exe` only. No release binary.
3. Runtime stderr is `error: contract violation: requires` (codegen format). Compile-time stderr is `contract violation: \`requires\` does not hold for this constant call`. Different strings; both contain `contract violation`.
4. Successful constant calls still emit the runtime `if (!expr) exit(1)` in the callee. Belt-and-suspenders. The compile-time path is what rejects `abs(0 - 1)` / `pos(0)` before `cl.exe`.
5. One `requires` / one `ensures` per function. No `&&` / `||` / `!`. Compile-time `ensures` only folds a single const-evaluable `return`. That is the claimed slice, not a prover gap relative to this milestone.
6. Backend is still emit-C + `cl.exe`. Contract checks are C `fprintf`/`exit`, not a proof object.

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
# compile+run examples\contract_abs.sting (exit 7)
# compile+run examples\contract_runtime_fail.sting (exit 1, stderr contract violation)
# compile tests\fail\contract_const.sting (exit 1, no exe)
# compile+run %TEMP%\sting-m11-verify\pos_add.sting (exit 13)
# compile %TEMP%\sting-m11-verify\pos_zero.sting (exit 1, no exe)
```

No `PLAN.md`, `experiments/`, `harness/`, `BENCHMARKS.md`, or `compiler/` source was edited. This file is the only write from this pass.
