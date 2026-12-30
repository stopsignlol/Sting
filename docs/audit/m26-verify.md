# M26 independent verification (Cranelift if/else and while)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `c4233f0` (`c4233f0a03f9bc8b530325a94f124ce9e8d22999`) `Add Cranelift if/else, while, and crate-local i32 calls.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m26-verify\`.

**Verdict: verified.** Tests: **230** passed. `if_else.sting`: C **5**, Cranelift **5**. `while_countdown.sting`: C **6**, Cranelift **6**. Unique Cranelift while summing 1..8 exits **36**, not 6; C of the same source also **36**. Unique Cranelift `scale(32)` (i32 param, `<`, crate-local call, if/else) exits **64**. Cranelift `return_42` exits **42**. Default C `return_42` exits **42**. `struct_point` with `--backend=cranelift`: compile exit **1**, diagnostic, **no exe**. Git is `c4233f0`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 230 passed | **230 passed, 0 failed, 0 ignored** |
| `if_else.sting`: C exits 5, Cranelift exits 5 | **C 5, Cranelift 5** |
| `while_countdown.sting`: C exits 6, Cranelift exits 6 | **C 6, Cranelift 6** |
| `return_42`: both backends exit 42 | **Cranelift 42, default C 42** |
| `struct_point` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| Cranelift also accepts i32 parameters, comparisons, crate-local calls | **Reproduced.** `if_else` itself is `abs(0-5)` with `x < 0`. Independent `scale(32)` exits **64**. |
| git `c4233f0` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, both backends of the two examples returned the claimed codes, a unique Cranelift while returned 36 instead of the crate-test 6, structs still failed with no exe, default C still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `compiler/Cargo.toml`, `compiler/Cargo.lock`, `compiler/tests/m26.rs`, `compiler/src/cranelift.rs`, `examples/if_else.sting`, `examples/while_countdown.sting`, `examples/return_42.sting`, `examples/struct_point.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset (`compiler/src/cranelift.rs`): crate-root `fn name(i32...) -> i32` with `let` / `let mut` of `i32`, assignment, `return`, `if` / `else`, `while`. Expressions are decimal literals, local/parameter names, unary `-`, `+` `-` `*` `/`, comparisons, and crate-local calls to those functions. `if` / `while` conditions are i32 (`0` false, nonzero true). Checked overflow and `/ 0` remain. Structs, enums, modules, traits, `match`, methods, I/O, and `spawn` still go through `unsupported(...)` and do not call the C path.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`; lockfile `cranelift-codegen` 0.138.2). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m26.rs` (5) covers Cranelift/C `if_else` → 5, Cranelift/C `while_countdown` → 6, Cranelift `return_42` → 42, default C `return_42` → 42, Cranelift reject of `struct_point` with no exe. This pass independently re-ran those four example compiles plus a unique while (sum 1..8 → 36) and a unique parameterized if/call (`scale(32)` → 64). It did not independently re-run incremental C-vs-Cranelift reuse or `--backend=llvm`.

Independent programs were written under `%TEMP%\sting-m26-verify\`. They are not the crate-test sources.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 1.65s (crate already built). Wall clock for the run was 256.4 s (`elapsed_ms: 256437`). Cargo process exit: **0**. Actual counts:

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
| integration `tests/m26.rs` | **5** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 230 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+7+6+5+6+10+7+6+5+7+8. Prior m25-verify total was 225; this pass adds 5 M26 tests (225+5 = 230).

M26 tests (5) finished in 3.99s. All five ok: `cranelift_if_else_matches_c`, `cranelift_while_matches_c`, `cranelift_return_42_still_exits_42`, `default_c_return_42_still_exits_42`, `cranelift_rejects_struct_no_exe`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–7 re-ran the language claims with `compiler\target\debug\sting.exe` (11637248 bytes) against temp outputs, not by trusting the integration-test assertions.

---

## 3. `if_else.sting` C and Cranelift

Source `examples/if_else.sting`: crate-root `abs(x: i32)` with `if x < 0`, else, and `return abs(0 - 5)`. Expected 5.

```
sting examples\if_else.sting -o %TEMP%\sting-m26-verify\if_else_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Sidecar `"backend": "c"`
- Process exit: **5**
- Run stdout/stderr: empty

```
sting --backend=cranelift examples\if_else.sting -o %TEMP%\sting-m26-verify\if_else_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **5**
- Run stdout/stderr: empty
- SHA-256 differs from the C exe (`C0F6E7CD…` cranelift vs `20FCE69E…` C)

If Cranelift silently used C, the sidecar would be `"c"` and the sizes would match. They did not. This program is also the in-tree check of i32 parameters, `<`, and a crate-local call.

---

## 4. `while_countdown.sting` C and Cranelift

Source `examples/while_countdown.sting`: `n = 3`, accumulate `n` while `n` is nonzero. 3+2+1 = 6.

```
sting examples\while_countdown.sting -o %TEMP%\sting-m26-verify\while_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Sidecar `"backend": "c"`
- Process exit: **6**

```
sting --backend=cranelift examples\while_countdown.sting -o %TEMP%\sting-m26-verify\while_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **6**
- SHA-256 differs from the C exe (`3D055626…` cranelift vs `A356BFF7…` C)

---

## 5. Unique Cranelift while (not 6)

Temp source (`%TEMP%\sting-m26-verify\sum8.sting`). Not the crate-test countdown from 3. Sum of 1..8 is **36**.

```
fn main() -> i32 {
    let mut n: i32 = 8;
    let mut acc: i32 = 0;
    while n {
        acc = acc + n;
        n = n - 1;
    }
    return acc;
}
```

```
sting --backend=cranelift sum8.sting -o %TEMP%\sting-m26-verify\sum8_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **36**
- Run stdout/stderr: empty

Same source with **no** `--backend` flag: compile **0**, sidecar `"c"`, process exit **36**.

If the backend ignored the loop and always returned 6 (or 42), this would have been 6 or 42. It was 36 on both backends.

---

## 6. Unique Cranelift parameters / comparison / crate-local call

Temp source (`%TEMP%\sting-m26-verify\scale32.sting`). Not `examples/if_else.sting` (`abs(0-5)` → 5). `32 < 0` is false, so `scale` returns `32 + 32` = **64**.

```
fn scale(x: i32) -> i32 {
    if x < 0 {
        return 0 - x;
    } else {
        return x + x;
    }
}

fn main() -> i32 {
    return scale(32);
}
```

```
sting --backend=cranelift scale32.sting -o %TEMP%\sting-m26-verify\scale32_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **64**
- Run stdout/stderr: empty

Not 5, not 32, not 42. Parameters, `if`/`else`, `<`, and a crate-local call all executed.

---

## 7. Cranelift `struct_point` reject, Cranelift `return_42`, default C `return_42`

```
sting --backend=cranelift examples\struct_point.sting -o %TEMP%\sting-m26-verify\struct_clif.exe
```

- Compiler process exit: **1**
- Exe produced: **no** (no `struct_clif.exe`, no sidecar)
- Compile stdout: empty
- Compile stderr (exact, LF, 152 bytes):

```
error: cranelift backend does not yet support structs
 --> C:\Users\Crusher\Desktop\Sting\examples\struct_point.sting:1:1
  1 | struct Point {
     | ^
```

If Cranelift silently used C, this would have written an exe and exited **7** (`p.x`). It did not.

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m26-verify\return42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes), sidecar `"backend": "cranelift"`
- Process exit: **42**

```
sting examples\return_42.sting -o %TEMP%\sting-m26-verify\return42_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes), sidecar `"backend": "c"`
- Process exit: **42**
- `.text` at file offset **1024**: `B8 2A 00 00 00 C3` (`mov eax,42; ret`)
- SHA-256 of the two `return_42` exes differ (`80FC0987…` cranelift vs `1801DEF0…` C). Different size, different code.

C remains the default. The Cranelift 42 exe is not the C 42 exe.

---

## 8. Git

```
$ git log -1 --oneline
c4233f0 Add Cranelift if/else, while, and crate-local i32 calls.
```

Full hash `c4233f0a03f9bc8b530325a94f124ce9e8d22999`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 230 passed | **230 passed** as claimed |
| `if_else` C 5 / Cranelift 5 | **Reproduced.** Independent compile+run. Sidecars `c` / `cranelift`. Different SHA-256. |
| `while_countdown` C 6 / Cranelift 6 | **Reproduced.** Independent compile+run. Sidecars `c` / `cranelift`. Different SHA-256. |
| Unique Cranelift while other than 6 | **Reproduced.** Sum 1..8 exited **36**. C of the same source also **36**. |
| Unique Cranelift params / `<` / call | **Reproduced.** `scale(32)` exited **64**. |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42**. |
| default C `return_42` exits 42 | **Reproduced.** No-flag sidecar is `"c"`; encoding is MSVC `mov eax,42; ret`; exit **42**. |
| `struct_point` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `structs`. |
| git `c4233f0` | **Match** |

Passing programs ran. Unique while used a different bound than the crate tests. Structs still rejected with no exe. **Verified.**

---

## Defects

None that fail the stated operational claims (230, if_else 5/5, while 6/6, unique while 36, Cranelift 42, default C 42, struct reject, git).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. This cargo run reused an already-built test profile (1.65s compile). A from-scratch Cranelift dependency compile was not timed here. Wall clock 256 s is `--jobs 1` serial integration tests (M12 23.86s, M5 19.61s, M6 17.05s).
4. Crate tests cover incremental C-vs-Cranelift reuse and unknown-backend `llvm` (M24). This pass independently re-ran the four example compiles, unique while 36, unique `scale(32)` 64, Cranelift 42, and default C 42. It did not independently re-run reuse or `llvm`.
5. Cranelift remains incomplete: no structs / enums / `match` / methods / I/O / spawn. That is the documented subset, not a silent C path. `struct_point` is the explicit remaining reject in this slice.
6. Cranelift exes are 111104 bytes vs C 108032 for `return_42` and vs C 140800 for `if_else` / `while_countdown` (those C programs include a helper or loop and checked-arith helpers). Size difference is not a claim failure.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m26-verify\:
# compile+run examples\if_else.sting                         (C exit 5)
# compile+run examples\if_else.sting --backend=cranelift     (Cranelift exit 5)
# compile+run examples\while_countdown.sting                 (C exit 6)
# compile+run examples\while_countdown.sting --backend=cranelift (Cranelift exit 6)
# compile+run sum8.sting --backend=cranelift                 (unique while; exit 36)
# compile+run sum8.sting                                     (C of unique while; exit 36)
# compile+run scale32.sting --backend=cranelift              (params/cmp/call; exit 64)
# compile examples\struct_point.sting --backend=cranelift    (exit 1; no exe)
# compile+run examples\return_42.sting                       (C exit 42)
# compile+run examples\return_42.sting --backend=cranelift   (Cranelift exit 42)
```

No commit.
