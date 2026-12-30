# M29 independent verification (Cranelift modules)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `229b85a` (`229b85a00db3ee0e6ad9d278d0669348a89fd418`) `Add Cranelift mod name; loading and name::function calls.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m29-verify\`.

**Verdict: verified.** Tests: **241** passed. `modules.sting`: C **11**, Cranelift **11**. Unique two-file Cranelift `calc::score()` returns **19**, not 11; C of the same source also **19**. Cranelift `return_42` exits **42**. `file_byte` with `--backend=cranelift`: compile exit **1**, diagnostic, **no exe**. Git is `229b85a`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 241 passed | **241 passed, 0 failed, 0 ignored** |
| `modules.sting`: C exits 11, Cranelift exits 11 | **C 11, Cranelift 11** |
| Unique two-file Cranelift program whose module function returns a value other than 11 | **Reproduced.** `calc::score()` exits **19**. C of the same source also **19**. |
| Cranelift `return_42` exits 42 | **Cranelift 42**. Default C also **42**. |
| `file_byte` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| git `229b85a` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, both backends of `modules.sting` returned 11, a unique two-file Cranelift program returned 19 instead of the crate-test 11, `file_byte` still failed with no exe, Cranelift `return_42` still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `compiler/Cargo.toml`, `compiler/tests/m29.rs`, `compiler/src/cranelift.rs`, `compiler/src/inc.rs`, `examples/modules.sting`, `examples/util.sting`, `examples/file_byte.sting`, `examples/return_42.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset (`compiler/src/cranelift.rs`): crate-root and `mod name;` / `mod name { }` functions `fn name(i32...) -> i32` plus crate-root `struct` with `i32` fields and crate-root `enum` with unit variants and payloads of `i32` or those structs. Body: `let` / `let mut` of `i32`, those structs, or those enums, assignment to an i32 local or an i32 field of `let mut`, `return`, `if` / `else`, `while`. Expressions are decimal literals, local/parameter names, unary `-`, `+` `-` `*` `/`, comparisons, struct literals, field reads, enum variant construction, `match` that binds payloads and yields `i32`, and calls (`name` or `mod::name`). Checked overflow and `/ 0` remain. Traits, methods, I/O (`extern "C"`), and `spawn` still go through `unsupported(...)` and do not call the C path.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m29.rs` (3) covers Cranelift/C `modules.sting` → 11, Cranelift `return_42` → 42, Cranelift reject of `file_byte` with no exe. This pass independently re-ran those three example compiles plus unique `mod calc;` / `calc::score()` → **19**. It did not independently re-run incremental C-vs-Cranelift reuse or `--backend=llvm`.

Independent programs were written under `%TEMP%\sting-m29-verify\unique\`. They are not the crate-test sources (`examples/modules.sting` + `examples/util.sting`).

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.39s (crate already built). Wall clock for the run was 76.0 s (`elapsed_ms: 76011`). Cargo process exit: **0**. Actual counts:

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
| integration `tests/m27.rs` | **4** | 0 | 0 |
| integration `tests/m28.rs` | **4** | 0 | 0 |
| integration `tests/m29.rs` | **3** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 241 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+7+6+5+4+4+3+6+10+7+6+5+7+8. Prior m28-verify total was 238; this pass adds 3 M29 tests (238+3 = 241).

M29 tests (3) finished in 1.23s. All three ok: `cranelift_modules_matches_c`, `cranelift_return_42_still_exits_42`, `cranelift_rejects_io_no_exe`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` (11769856 bytes) against temp outputs, not by trusting the integration-test assertions.

---

## 3. `modules.sting` C and Cranelift

Source `examples/modules.sting`: `mod util;` then `return util::answer();`. `examples/util.sting`: `pub fn answer() -> i32 { return 11; }`. Expected 11.

```
sting examples\modules.sting -o %TEMP%\sting-m29-verify\modules_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Sidecar `"backend": "c"`
- Sidecar files: `modules.sting` and `util.sting`
- Process exit: **11**
- Run stdout/stderr: empty

```
sting --backend=cranelift examples\modules.sting -o %TEMP%\sting-m29-verify\modules_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Sidecar files: `modules.sting` and `util.sting`
- Process exit: **11**
- Run stdout/stderr: empty
- SHA-256 differs from the C exe (`6F0C8339…` cranelift vs `56CD684F…` C)

If Cranelift silently used C, the sidecar would be `"c"` and the sizes would match. They did not.

---

## 4. Unique two-file Cranelift module (not 11)

Temp sources (`%TEMP%\sting-m29-verify\unique\`). Not the crate-test `mod util;` / `util::answer()` / 11. Different module name (`calc`), different function (`score`), return **19**.

`calc.sting` (UTF-8 without BOM, LF, 41 bytes):

```
pub fn score() -> i32 {
    return 19;
}
```

`score19.sting` (UTF-8 without BOM, LF, 58 bytes). First bytes are `mod calc` (ASCII):

```
mod calc;

fn main() -> i32 {
    return calc::score();
}
```

```
sting --backend=cranelift score19.sting -o %TEMP%\sting-m29-verify\score19_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Sidecar files: `score19.sting` and `calc.sting`
- Process exit: **19**
- Run stdout/stderr: empty

Same source with **no** `--backend` flag: compile **0**, sidecar `"c"`, process exit **19**. SHA-256 differs (`D0B94096…` cranelift vs `FDF0BAB8…` C). C exe is 108032 bytes.

If the backend ignored the loaded module and always returned the crate-test 11 (or 42, or 0), this would have been 11, 42, or 0. It was 19 on both backends.

---

## 5. Cranelift `file_byte` reject

```
sting --backend=cranelift examples\file_byte.sting -o %TEMP%\sting-m29-verify\file_byte_clif.exe
```

- Compiler process exit: **1**
- Exe produced: **no** (no `file_byte_clif.exe`, no sidecar)
- Compile stdout: empty
- Compile stderr (exact, LF, 199 bytes):

```
error: cranelift backend does not yet support `extern "C"` calls
 --> C:\Users\Crusher\Desktop\Sting\examples\file_byte.sting:2:12
  2 |     return file_byte("file_byte.txt", 0);
     |            ^
```

If Cranelift silently used C, this would have written an exe. It did not.

---

## 6. Cranelift `return_42`

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m29-verify\return42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes), sidecar `"backend": "cranelift"`
- Process exit: **42**

Same source with **no** `--backend` flag (not a stated claim; recorded for the sidecar contrast): compile **0**, 108032 bytes, sidecar `"c"`, process exit **42**. SHA-256 of the two `return_42` exes differ (`C6F95587…` cranelift vs `412DC786…` C). Different size, different code.

C remains the default. The Cranelift 42 exe is not the C 42 exe.

---

## 7. Git

```
$ git log -1 --oneline
229b85a Add Cranelift mod name; loading and name::function calls.
```

Full hash `229b85a00db3ee0e6ad9d278d0669348a89fd418`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found except this file.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 241 passed | **241 passed** as claimed |
| `modules.sting` C 11 / Cranelift 11 | **Reproduced.** Independent compile+run. Sidecars `c` / `cranelift`. Different SHA-256. Both list `util.sting`. |
| Unique two-file Cranelift module other than 11 | **Reproduced.** `calc::score()` exited **19**. C of the same source also **19**. |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42**. |
| `file_byte` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `` `extern "C"` calls ``. |
| git `229b85a` | **Match** |

Passing programs ran. Unique module used a different file, module name, function name, and value than the crate tests. `file_byte` still rejected with no exe. **Verified.**

---

## Defects

None that fail the stated operational claims (241, modules 11/11, unique module 19, Cranelift 42, file_byte reject, git).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. This cargo run reused an already-built test profile (0.39s compile). A from-scratch Cranelift dependency compile was not timed here. Wall clock 76 s is `--jobs 1` serial integration tests (M12 8.27s, M6 5.60s, M5 5.19s).
4. Crate tests cover incremental C-vs-Cranelift reuse and unknown-backend `llvm` (M24). This pass independently re-ran `modules.sting` C+Cranelift, unique `calc::score()` 19, Cranelift 42, and Cranelift `file_byte` reject. It did not independently re-run reuse or `llvm`.
5. Cranelift remains incomplete: no methods / I/O / spawn / traits. That is the documented subset, not a silent C path. `file_byte` is the explicit remaining reject in this slice.
6. Cranelift exes are 111104 bytes vs C 108032 for `modules.sting` / unique `score19` / `return_42`. Size difference is not a claim failure.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m29-verify\:
# compile+run examples\modules.sting                    (C exit 11)
# compile+run examples\modules.sting --backend=cranelift (Cranelift exit 11)
# compile+run unique\score19.sting --backend=cranelift   (unique two-file; exit 19)
# compile+run unique\score19.sting                       (C of unique two-file; exit 19)
# compile examples\file_byte.sting --backend=cranelift    (exit 1; no exe)
# compile+run examples\return_42.sting --backend=cranelift (Cranelift exit 42)
```

No commit.
