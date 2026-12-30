# M24 independent verification (optional Cranelift backend)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC 14.44.35207).
Git: `d9a73b1` (`d9a73b14f46415e934525dea54850189c8be207d`) `Add optional Cranelift backend; C remains the default.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m24-verify\`.

**Verdict: verified.** Tests: **218** passed. Cranelift `return_42` exits **42**. Cranelift `add` (`2+3*4`) exits **14**. Unique Cranelift `7*7` exits **49** (not 42, not 14). `let x = 99` with `--backend=cranelift` is compile exit **1**, diagnostic, no exe; the same program with no flag exits **99** via C. Default (no flag) `return_42` still **42**. Git is `d9a73b1`. Cranelift runtime wrapping was **not** independently observed: constant overflow is a compile error on both backends, and the Cranelift subset rejects `let`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 218 passed | **218 passed, 0 failed, 0 ignored** |
| C remains the default | **Yes.** No `--backend` writes sidecar `"backend": "c"`, uses MSVC `mov eax,42; ret`, and compiles `let`. |
| `--backend=cranelift` on `examples/return_42.sting` exits 42 | **exit 42** |
| `--backend=cranelift` on `examples/add.sting` exits 14 | **exit 14** |
| `let` with `--backend=cranelift` exits 1, diagnostic, no exe | **compile exit 1**; stderr `error: cranelift backend does not yet support \`let\``; **no exe**. Discriminator value was **99**, not the crate-test `1`. |
| unsupported programs are not silently compiled as C | **Held.** Same `let x = 99` compiles under C and exits **99**. Cranelift produced no exe. |
| Cranelift arithmetic is wrapping | **IR wrapping (`iadd`/`imul`/`ineg`); runtime wrapping not observed.** Constant `2000000000 + 2000000000` is a **compile** error on both backends. Cranelift cannot compile `overflow_add.sting` (`let`). C runtime overflow **aborts**. Wrapping is not treated as a runtime pass. |
| git `d9a73b1` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, independent Cranelift compiles of `return_42` and `add` returned 42 and 14, a unique `7*7` program returned 49 (machine code is `imul`, not a hardcoded 42/14), default C still returned 42, `let` was a Cranelift diagnostic with no exe rather than a silent C compile, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `DECISIONS.md`, `SPEC.md`, `KNOWN_ISSUES.md`, `compiler/Cargo.toml`, `compiler/Cargo.lock`, `compiler/tests/m24.rs`, `compiler/src/main.rs`, `compiler/src/cranelift.rs`, `compiler/src/codegen.rs` (runtime overflow helpers), `compiler/src/check.rs` (constant overflow), `examples/return_42.sting`, `examples/add.sting`, `examples/overflow_add.sting`, `examples/vars.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Default backend in `main.rs` is `Backend::C`. `--backend=cranelift` is explicit. Unknown backends (`llvm`) are rejected.

Cranelift subset (`compiler/src/cranelift.rs`): crate-root `fn name() -> i32 { return <expr>; }` with decimal literals, unary `-`, and `+` `-` `*` `/`. Lowering uses wrapping `iadd` / `isub` / `imul` / `ineg` / `sdiv`, not `sadd_overflow`. Unsupported constructs call `unsupported(...)`, which is `error: cranelift backend does not yet support …` and does not call the C path.

The type checker rejects constant `i32` overflow (`checked_add` etc.) **before** either backend. C runtime overflow uses `sting_rt_add` and `exit(1)` with `error: arithmetic overflow`. Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`; lockfile `cranelift-codegen` 0.138.2). LLVM is not a compiler dependency.

Crate tests (`compiler/tests/m24.rs`, 6): `cranelift_return_42_exits_42`, `cranelift_add_exits_14`, `cranelift_rejects_let_with_diagnostic_and_no_exe` (uses `let x: i32 = 1`), `default_compile_still_uses_c`, `cranelift_does_not_reuse_c_artifact`, `unknown_backend_is_rejected`. This pass independently re-ran 42 / 14 / default 42 / `let` / unique arithmetic. It did not independently re-run incremental C-vs-Cranelift reuse or `--backend=llvm`.

Independent programs were written under `%TEMP%\sting-m24-verify\`. They are not the crate-test sources.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.86s (crate already built; Cranelift was not compiled from scratch in this pass). Wall clock for the run was ~80.0 s. Actual counts:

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
| integration `tests/m24.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 218 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+6+6+6+10+7+6+5+7+8. Prior m23 total was 212; this pass adds the 6 M24 tests.

M24 tests (6) finished in 1.62s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Cranelift `return_42` and `add`

Binary: `compiler\target\debug\sting.exe` (11533824 bytes).

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m24-verify\return_42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **42**
- Run stdout/stderr: empty
- PE: x64, linker 14.44, subsystem Windows CUI, entry `0x1270`
- `.text` at file offset **1024**: `55 48 89 E5 B8 2A 00 00 00 48 89 EC 5D C3` (`push rbp; mov rbp,rsp; mov eax,42; mov rsp,rbp; pop rbp; ret`). That is the Cranelift frame used by `experiments/cranelift-link`, not MSVC `B8 2A 00 00 00 C3`.

```
sting --backend=cranelift examples\add.sting -o %TEMP%\sting-m24-verify\add_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Process exit: **14**
- Run stdout/stderr: empty
- `.text` at 1024: `55 48 89 E5 6B 0D 0D 00 00 00 03 8D 41 02 48 89 EC 5D C3` — `imul ecx, [rip+disp], 3` loading the dword **4**, then `lea eax, [rcx+2]`. That is `4*3+2`, not `mov eax,14`. `mov eax,14` is **absent** from this exe.

---

## 4. Default (no flag) still C, still 42

```
sting examples\return_42.sting -o %TEMP%\sting-m24-verify\return_42_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Sidecar `"backend": "c"` (same source fingerprint as the Cranelift sidecar)
- Process exit: **42**
- `.text` at 1024: `B8 2A 00 00 00 C3` (`mov eax,42; ret`). The Cranelift frame sequence is **absent**.
- SHA-256 of the two `return_42` exes differ (`3A51A8FC…` cranelift vs `5B591284…` C). Same size, different code.

C remains the default. The Cranelift 42 exe is not the C 42 exe.

---

## 5. `let` with `--backend=cranelift` (discriminator 99)

Temp source (`%TEMP%\sting-m24-verify\let99.sting`). Not the crate-test `let x: i32 = 1` (which would exit **1** if silently compiled as C, colliding with a compile-error exit).

```
fn main() -> i32 {
    let x: i32 = 99;
    return x;
}
```

```
sting --backend=cranelift let99.sting -o %TEMP%\sting-m24-verify\let99.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- Compile stdout: empty
- Compile stderr (exact, LF, 166 bytes):

```
error: cranelift backend does not yet support `let`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m24-verify\let99.sting:2:5
  2 |     let x: i32 = 99;
     |     ^
```

Same source with **no** `--backend` flag:

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes), sidecar `"backend": "c"`
- Process exit: **99**

If Cranelift silently used C, this would have written an exe and exited **99**. It did not. Unsupported is a Sting diagnostic and no exe.

---

## 6. Unique Cranelift expression (`7*7`, and `6*7`)

Temp source (`%TEMP%\sting-m24-verify\mul49.sting`). Not `examples/return_42.sting`. `6*7` equals 42 and would not discriminate a hardcoded-42 path, so this pass used **`7*7`** as the unique program and also ran `6*7` because that was the example in the request.

```
fn main() -> i32 {
    return 7 * 7;
}
```

```
sting --backend=cranelift mul49.sting -o %TEMP%\sting-m24-verify\mul49.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes), sidecar `"backend": "cranelift"`
- Process exit: **49**
- `.text` at 1024: `55 48 89 E5 6B 05 05 00 00 00 07 48 89 EC 5D C3` then dword **7** — `imul eax, [rip+disp], 7`. `mov eax,49` is **absent**. If the backend ignored the expression and always returned 42 (or 14), this would have been 42 or 14.

`return 6 * 7` (`mul42.sting`): compile **0**, run **42**, encoding `imul eax, [rip+disp], 6` against dword **7**. Exit 42 here is `6*7`, not the `return_42` constant load (`B8 2A 00 00 00`).

---

## 7. Overflow: wrapping vs abort

Cranelift lowering is wrapping (`iadd` / `imul` / `ineg`). That is source, not a runtime measurement.

Practical independent runtime wrapping **cannot be observed** with the current Cranelift subset:

1. Every Cranelift expression is literals plus operators, so overflow is constant.
2. The checker rejects constant overflow **before** backend selection.
3. The C runtime overflow example uses `let`, which Cranelift rejects.

| Program | C | Cranelift |
|---|---|---|
| `return 2000000000 + 2000000000;` | compile exit **1**, `error: arithmetic overflowed \`i32\``, no exe | **same compile error**, no exe |
| `examples/overflow_add.sting` (`let a/b = 2000000000; return a + b`) | compile **0**; run exit **1**; stderr `error: arithmetic overflow` | compile exit **1**, `does not yet support \`let\``, no exe |

C runtime overflow **aborts** (checked). Cranelift did not get as far as running an overflowing add, so wrapping was **not** measured. This pass does **not** treat wrapping as a runtime pass. It also does not treat the constant-overflow compile error as Cranelift wrapping, and does not treat it as a Cranelift checked-overflow implementation: it is the shared checker.

Difference vs C: C aborts on **runtime** overflow (`sting_rt_add`). Cranelift claims wrapping in IR and cannot compile the runtime-overflow program. Constant overflow is checked on both.

---

## 8. Git

```
$ git log -1 --oneline
d9a73b1 Add optional Cranelift backend; C remains the default.
```

Full hash `d9a73b14f46415e934525dea54850189c8be207d`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 218 passed | **218 passed** as claimed |
| C remains the default | **Reproduced.** No-flag sidecar is `"c"`; encoding is MSVC `mov eax,42; ret`; `let` compiles. |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42**. Machine code is the Cranelift frame+`mov eax,42`. |
| Cranelift `add` exits 14 | **Reproduced.** Exit **14**. Machine code computes `4*3+2`, not a hardcoded 14. |
| `let` cranelift: exit 1, diagnostic, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `let`. Discriminator 99 would have been the C result. |
| no silent C fallback | **Reproduced** by the 99 `let` pair. |
| unique Cranelift expression | **Reproduced.** `7*7` exited **49**. `6*7` exited **42** via `imul`, not the `return_42` constant. |
| Cranelift arithmetic wrapping | **IR wrapping confirmed. Runtime wrapping not independently observed.** Constant overflow is a compile error on both backends. C runtime overflow aborts. |
| git `d9a73b1` | **Match** |

Passing programs ran. Unique arithmetic used a different expression and a different exit than the crate tests. **Verified.**

---

## Defects

None that fail the stated operational claims (218, default C, cranelift 42/14, `let` reject, no silent C, git).

Observations that are **not** claim failures:

1. Runtime wrapping of Cranelift `i32` add was **not** independently observed. The subset plus the constant-overflow checker make it impractical. Do not read this as a measured wrapping pass. Do not read the constant-overflow compile error as Cranelift implementing checked overflow.
2. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
3. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC 14.44.35207.
4. This cargo run reused an already-built test profile (0.86s compile). A from-scratch Cranelift dependency compile was not timed here.
5. Crate tests cover incremental C-vs-Cranelift reuse and unknown-backend `llvm`. This pass independently re-ran 42, 14, default 42, `let` 99, unique `7*7`/`6*7`, and overflow. It did not independently re-run reuse or `llvm`.
6. Cranelift remains incomplete: no `let` / `if` / calls / I/O / spawn. That is the documented subset, not a silent C path.
7. Exe size is CRT-dominated (108032 bytes for the small programs). Same as the cranelift-link experiment exe.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m24-verify\:
# compile+run examples\return_42.sting --backend=cranelift   (exit 42)
# compile+run examples\add.sting --backend=cranelift         (exit 14)
# compile+run examples\return_42.sting  (no flag)            (exit 42)
# compile let99.sting --backend=cranelift                    (exit 1; no exe)
# compile+run let99.sting (no flag)                          (exit 99)
# compile+run mul49.sting --backend=cranelift  (return 7*7)  (exit 49)
# compile+run mul42.sting --backend=cranelift  (return 6*7)  (exit 42)
# compile ov_const.sting both backends                       (compile error)
# compile+run examples\overflow_add.sting (C)                (run exit 1)
# compile examples\overflow_add.sting --backend=cranelift    (let unsupported)
```

No commit.
