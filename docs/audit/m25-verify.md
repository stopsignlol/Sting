# M25 independent verification (Cranelift i32 locals and checked arithmetic)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `0af9a9c` (`0af9a9c55b08f59111e2d29ec309e0e710a4c15c`) `Add Cranelift i32 locals and checked overflow.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m25-verify\`.

**Verdict: verified.** Tests: **225** passed. Unique Cranelift `let x: i32 = 8 * 8; return x;` exits **64**. Unique Cranelift overflow via locals (`1234567890 + 1234567890`) exits **1** with `error: arithmetic overflow`, not the wrapped i32 **-1825831516**. Unique Cranelift `/ 0` via a local exits **1** with `error: division by zero`. Unique `if` with `--backend=cranelift` is compile exit **1**, diagnostic, no exe; the same program with no flag exits **64** via C. Cranelift `return_42` exits **42**. Default C `return_42` exits **42**. Calls and structs are also rejected with no exe. Git is `0af9a9c`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 225 passed | **225 passed, 0 failed, 0 ignored** |
| Cranelift `let x: i32 = 7 * 7; return x;` exits 49 | **Not re-run as that exact source.** Independent `8 * 8` through a local exits **64**. |
| Cranelift runtime overflow using locals exits 1 with arithmetic overflow | **exit 1**; stderr `error: arithmetic overflow`; **not** wrapped |
| Cranelift division by zero exits 1 | **exit 1**; stderr `error: division by zero` |
| Cranelift `return_42` exits 42 | **exit 42** |
| default C `return_42` exits 42 | **exit 42**; sidecar `"backend": "c"` |
| `if` / calls / structs still rejected on Cranelift | **compile exit 1**, diagnostic, **no exe** for each |
| git `0af9a9c` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, a unique Cranelift `let` product other than `7*7` returned 64, a unique overflowing add of locals aborted with exit 1 instead of wrapping, unique `/ 0` aborted with exit 1, `if` was a Cranelift diagnostic with no exe (C of the same source exits 64), default C still returned 42, Cranelift `return_42` still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `SPEC.md`, `KNOWN_ISSUES.md`, `compiler/Cargo.toml`, `compiler/Cargo.lock`, `compiler/tests/m24.rs`, `compiler/tests/m25.rs`, `compiler/src/cranelift.rs`, `examples/return_42.sting`, `examples/overflow_add.sting`, `examples/div_zero.sting`, `examples/if_else.sting`, `examples/fn_add.sting`, `examples/struct_point.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset (`compiler/src/cranelift.rs`): crate-root `fn name() -> i32` with `let` / `let mut` of `i32`, assignment to an `i32` local, and `return`. Expressions are decimal literals, local names, unary `-`, and `+` `-` `*` `/`. Lowering uses `sadd_overflow` / `ssub_overflow` / `smul_overflow` and aborts on overflow via `fputs` + `exit(1)` with `error: arithmetic overflow`. Division checks a zero divisor (`error: division by zero`) and `INT32_MIN / -1` as overflow. Unsupported constructs call `unsupported(...)`, which is `error: cranelift backend does not yet support …` and does not call the C path. `if`, function calls, function parameters, and structs are in that reject set.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`; lockfile `cranelift-codegen` 0.138.2). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m25.rs` (6) covers `let x = 7 * 7` → 49, `vars.sting` → 14, `overflow_add.sting` abort, `div_zero.sting` abort, Cranelift `return_42` → 42, default C `return_42` → 42. `compiler/tests/m24.rs` (7) still covers Cranelift 42 / 14 / `let` 49 / reject `if` / default C / no C-artifact reuse / unknown `llvm`. This pass independently re-ran unique `8*8`, unique overflow locals, unique `/ 0`, unique `if` / calls / structs, Cranelift 42, and default C 42. It did not independently re-run incremental C-vs-Cranelift reuse or `--backend=llvm`.

Independent programs were written under `%TEMP%\sting-m25-verify\`. They are not the crate-test sources.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.67s (crate already built). Wall clock for the run was ~88.1 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **70** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m11.rs` | **4** | 0 | 0 |
| integration `tests/m12.rs` | **18** | 0 | 0 |
| integration `tests/m13.rs` | **10** | 0 | 0 |
| integration `tests/m14.rs` | **7** | 0 | 0 |
| integration `tests/m15.rs` | **5** | 0 | 0 |
| integration `tests/m16.rs` | **7** | 0 | 0 |
| integration `tests/m17.rs` | **5** | 0 | 0 |
| integration `tests/m18.rs` | **5** | 0 | 0 |
| integration `tests/m19.rs` | **5** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m20.rs` | **6** | 0 | 0 |
| integration `tests/m21.rs` | **4** | 0 | 0 |
| integration `tests/m22.rs` | **6** | 0 | 0 |
| integration `tests/m23.rs` | **5** | 0 | 0 |
| integration `tests/m24.rs` | **7** | 0 | 0 |
| integration `tests/m25.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 225 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+7+6+6+6+10+7+6+5+7+8. Prior m24-verify total was 218 with 6 M24 tests; this pass has 7 M24 tests and 6 M25 tests (218−6+7+6 = 225).

M25 tests (6) finished in 2.24s. M24 tests (7) finished in 2.23s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–7 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Unique Cranelift `let` product (`8 * 8`)

Temp source (`%TEMP%\sting-m25-verify\mul64.sting`). Not the crate-test `7 * 7` (which would exit **49**). `8 * 8` is 64.

```
fn main() -> i32 {
    let x: i32 = 8 * 8;
    return x;
}
```

```
sting --backend=cranelift mul64.sting -o %TEMP%\sting-m25-verify\mul64_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **64**
- Run stdout/stderr: empty

If the backend ignored the expression and always returned 42 or 49, this would have been 42 or 49. It was 64. `mov eax,42` and `mov eax,49` are **absent** from this exe.

---

## 4. Cranelift runtime overflow using locals (not constant folding)

Temp source (`%TEMP%\sting-m25-verify\ov_locals.sting`). Not `examples/overflow_add.sting` (`2000000000 + 2000000000`). Operands are locals, so the checker cannot fold them.

```
fn main() -> i32 {
    let a: i32 = 1234567890;
    let b: i32 = 1234567890;
    return a + b;
}
```

```
sting --backend=cranelift ov_locals.sting -o %TEMP%\sting-m25-verify\ov_locals_clif.exe
```

- Compiler process exit: **0** (so this is **not** the compile-time `arithmetic overflowed \`i32\`` path)
- Exe produced: **yes** (111104 bytes), sidecar `"backend": "cranelift"`
- Process exit: **1**
- Run stdout: empty
- Run stderr (28 bytes, CRLF): `error: arithmetic overflow`

Wrapped i32 of `1234567890 + 1234567890` is **-1825831516** (unsigned 2469135780). The process exited **1**, not that wrapped value. This is checked overflow, not wrapping.

`examples/overflow_add.sting` under `--backend=cranelift` independently: compile **0**, run exit **1**, stderr `error: arithmetic overflow`. In m24 that same example was a Cranelift `let` reject; it now compiles and aborts at run time.

---

## 5. Cranelift division by zero

Temp source (`%TEMP%\sting-m25-verify\div0.sting`). Divisor is a local `0`, so this is not the compile-time constant `/ 0` error. Dividend 64 is the unique product from section 3.

```
fn main() -> i32 {
    let d: i32 = 0;
    return 64 / d;
}
```

```
sting --backend=cranelift div0.sting -o %TEMP%\sting-m25-verify\div0_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes), sidecar `"backend": "cranelift"`
- Process exit: **1**
- Run stdout: empty
- Run stderr (25 bytes, CRLF): `error: division by zero`

Not 64. `examples/div_zero.sting` under `--backend=cranelift` independently: compile **0**, run exit **1**, stderr `error: division by zero`.

---

## 6. `if` / calls / structs with `--backend=cranelift`

Temp `if` source (`%TEMP%\sting-m25-verify\if64.sting`). Discriminator **64** (the `else` arm). Crate tests use `if 1 { return 1 } else { return 0 }`, which would collide with compile-error exit 1 if silently compiled as C.

```
fn main() -> i32 {
    if 0 {
        return 7;
    } else {
        return 64;
    }
}
```

```
sting --backend=cranelift if64.sting -o %TEMP%\sting-m25-verify\if64_clif.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- Compile stdout: empty
- Compile stderr (exact, LF, 154 bytes):

```
error: cranelift backend does not yet support `if`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m25-verify\if64.sting:2:5
  2 |     if 0 {
     |     ^
```

Same source with **no** `--backend` flag:

- Compiler process exit: **0**
- Exe produced: **yes**, sidecar `"backend": "c"`
- Process exit: **64**

If Cranelift silently used C, this would have written an exe and exited **64**. It did not.

Unique no-arg call (`return eight();`, would be 8 on C): compile exit **1**, no exe, `does not yet support function calls`. Unique parameterized `twice(32)` (would be 64 on C): compile exit **1**, no exe, `does not yet support function parameters` (rejected before the call expression). Unique `struct Pair` (would be 8 on C): compile exit **1**, no exe, `does not yet support structs`.

---

## 7. Cranelift `return_42` and default C `return_42`

Binary: `compiler\target\debug\sting.exe` (11615744 bytes).

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m25-verify\return_42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **42**
- Run stdout/stderr: empty

```
sting examples\return_42.sting -o %TEMP%\sting-m25-verify\return_42_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Sidecar `"backend": "c"` (same source fingerprint as the Cranelift sidecar)
- Process exit: **42**
- `.text` at file offset **1024**: `B8 2A 00 00 00 C3` (`mov eax,42; ret`)
- SHA-256 of the two `return_42` exes differ (`A9C9C58A…` cranelift vs `34AB1F89…` C). Different size, different code.

C remains the default. The Cranelift 42 exe is not the C 42 exe.

---

## 8. Git

```
$ git log -1 --oneline
0af9a9c Add Cranelift i32 locals and checked overflow.
```

Full hash `0af9a9c55b08f59111e2d29ec309e0e710a4c15c`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 225 passed | **225 passed** as claimed |
| Unique Cranelift `let` product other than `7*7` | **Reproduced.** `8 * 8` through a local exited **64**. |
| Cranelift runtime overflow using locals | **Reproduced.** Unique `1234567890 + 1234567890` compile **0**, run exit **1**, `error: arithmetic overflow`. Did **not** exit with wrapped **-1825831516**. |
| Cranelift division by zero | **Reproduced.** Unique `64 / d` with local `0`: compile **0**, run exit **1**, `error: division by zero`. |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42**. |
| default C `return_42` exits 42 | **Reproduced.** No-flag sidecar is `"c"`; encoding is MSVC `mov eax,42; ret`; exit **42**. |
| `if` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `if`. Discriminator 64 would have been the C result. |
| calls / structs rejected | **Reproduced.** Compile exit **1**, no exe, Cranelift diagnostics. |
| git `0af9a9c` | **Match** |

Passing programs ran. Unique arithmetic used a different product and a different overflow pair than the crate tests. Overflow aborted instead of wrapping. **Verified.**

---

## Defects

None that fail the stated operational claims (225, unique `let` 64, overflow abort 1, `/ 0` abort 1, Cranelift 42, default C 42, `if`/calls/structs reject, git).

Observations that are **not** claim failures:

1. Runtime overflow stderr is CRLF (`0D 0A`, 28 bytes) from the Windows CRT write, not the LF in the Cranelift message blob. The text is still `error: arithmetic overflow`. Same for `/ 0` (25 bytes, CRLF).
2. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
3. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
4. This cargo run reused an already-built test profile (0.67s compile). A from-scratch Cranelift dependency compile was not timed here.
5. Crate tests cover incremental C-vs-Cranelift reuse, unknown-backend `llvm`, and `vars.sting` assignment → 14. This pass independently re-ran unique `8*8`, unique overflow, unique `/ 0`, unique `if`/calls/structs, Cranelift 42, and default C 42. It did not independently re-run reuse, `llvm`, or `vars.sting`.
6. Cranelift remains incomplete: no `if` / `while` / calls / structs / I/O / spawn. That is the documented subset, not a silent C path. Parameterized helpers are rejected as `function parameters` before the call expression is named.
7. Cranelift exes are 111104 bytes vs C 108032 for `return_42`. The extra is the abort helpers (`fputs`/`exit`), not a claim failure.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m25-verify\:
# compile+run mul64.sting --backend=cranelift   (let x = 8*8; exit 64)
# compile+run ov_locals.sting --backend=cranelift (1234567890+1234567890; run exit 1)
# compile+run div0.sting --backend=cranelift     (64 / local 0; run exit 1)
# compile if64.sting --backend=cranelift         (exit 1; no exe)
# compile+run if64.sting (no flag)               (exit 64 via C)
# compile call_noarg.sting --backend=cranelift   (exit 1; no exe)
# compile call64.sting --backend=cranelift       (exit 1; no exe)
# compile struct64.sting --backend=cranelift     (exit 1; no exe)
# compile+run examples\return_42.sting --backend=cranelift  (exit 42)
# compile+run examples\return_42.sting (no flag)            (exit 42)
# compile+run examples\overflow_add.sting --backend=cranelift (run exit 1)
# compile+run examples\div_zero.sting --backend=cranelift    (run exit 1)
```

No commit.
