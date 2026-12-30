# M27 independent verification (Cranelift i32 structs)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `ba9b0b3` (`ba9b0b3104f71052285247b1046d3060f765fef4`) `Add Cranelift i32 struct construct, field read, and field assign.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m27-verify\`.

**Verdict: verified.** Tests: **234** passed. `struct_point.sting`: C **7**, Cranelift **7**. `field_assign.sting`: C **7**, Cranelift **7**. Unique Cranelift `Pair { left: 3, right: 5 }` then `p.right = 13; return p.right` exits **13**, not 7; C of the same source also **13**. Cranelift `return_42` exits **42**. Default C `return_42` exits **42**. `enum_match` and `file_byte` with `--backend=cranelift`: compile exit **1**, diagnostic, **no exe**. Git is `ba9b0b3`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 234 passed | **234 passed, 0 failed, 0 ignored** |
| `struct_point.sting`: C exits 7, Cranelift exits 7 | **C 7, Cranelift 7** |
| `field_assign.sting`: C exits 7, Cranelift exits 7 | **C 7, Cranelift 7** |
| Unique Cranelift struct returning a field other than 7 | **Reproduced.** `p.right` after assign exits **13**. C of the same source also **13**. |
| Cranelift `return_42` exits 42 | **Cranelift 42**. Default C also **42**. |
| `enum_match` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| `file_byte` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| git `ba9b0b3` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, both backends of the two struct examples returned the claimed codes, a unique Cranelift struct returned 13 instead of the crate-test 7, enums and `file_byte` still failed with no exe, default C still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `compiler/Cargo.toml`, `compiler/Cargo.lock`, `compiler/tests/m27.rs`, `compiler/src/cranelift.rs`, `examples/struct_point.sting`, `examples/field_assign.sting`, `examples/enum_match.sting`, `examples/file_byte.sting`, `examples/return_42.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset (`compiler/src/cranelift.rs`): crate-root `fn name(i32...) -> i32` plus crate-root `struct` with `i32` fields. Body: `let` / `let mut` of `i32` or those structs, assignment to an i32 local or an i32 field of `let mut`, `return`, `if` / `else`, `while`. Expressions are decimal literals, local/parameter names, unary `-`, `+` `-` `*` `/`, comparisons, struct literals, field reads, and crate-local calls. Checked overflow and `/ 0` remain. Enums, modules, traits, `match`, methods, I/O (`extern "C"`), and `spawn` still go through `unsupported(...)` and do not call the C path.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`; lockfile `cranelift-codegen` 0.138.2). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m27.rs` (4) covers Cranelift/C `struct_point` → 7, Cranelift/C `field_assign` → 7, Cranelift `return_42` → 42, Cranelift reject of `enum_match` with no exe. This pass independently re-ran those four example compiles plus unique `Pair` (construct, field assign of `right`, return **13**) and Cranelift reject of `file_byte`. It did not independently re-run incremental C-vs-Cranelift reuse or `--backend=llvm`.

Independent programs were written under `%TEMP%\sting-m27-verify\`. They are not the crate-test sources.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 2.25s (crate already built). Wall clock for the run was 72.1 s (`elapsed_ms: 72083`). Cargo process exit: **0**. Actual counts:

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
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 234 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+7+6+5+4+6+10+7+6+5+7+8. Prior m26-verify total was 230; this pass adds 4 M27 tests (230+4 = 234).

M27 tests (4) finished in 1.75s. All four ok: `cranelift_struct_point_matches_c`, `cranelift_field_assign_matches_c`, `cranelift_return_42_still_exits_42`, `cranelift_rejects_enum_no_exe`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–7 re-ran the language claims with `compiler\target\debug\sting.exe` (11678208 bytes) against temp outputs, not by trusting the integration-test assertions.

---

## 3. `struct_point.sting` C and Cranelift

Source `examples/struct_point.sting`: crate-root `struct Point { x: i32, y: i32 }`, `Point { x: 7, y: 9 }`, `return p.x`. Expected 7.

```
sting examples\struct_point.sting -o %TEMP%\sting-m27-verify\struct_point_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Sidecar `"backend": "c"`
- Process exit: **7**
- Run stdout/stderr: empty

```
sting --backend=cranelift examples\struct_point.sting -o %TEMP%\sting-m27-verify\struct_point_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **7**
- Run stdout/stderr: empty
- SHA-256 differs from the C exe (`14363BDF…` cranelift vs `A86F687E…` C)

If Cranelift silently used C, the sidecar would be `"c"` and the sizes would match. They did not.

---

## 4. `field_assign.sting` C and Cranelift

Source `examples/field_assign.sting`: `let mut p: Point = Point { x: 1, y: 2 }`, `p.x = 7`, `return p.x`. Expected 7.

```
sting examples\field_assign.sting -o %TEMP%\sting-m27-verify\field_assign_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Sidecar `"backend": "c"`
- Process exit: **7**

```
sting --backend=cranelift examples\field_assign.sting -o %TEMP%\sting-m27-verify\field_assign_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **7**
- SHA-256 differs from the C exe (`DD70CF75…` cranelift vs `B1495CBB…` C)

---

## 5. Unique Cranelift struct (not 7)

Temp source (`%TEMP%\sting-m27-verify\pair13.sting`). Not the crate-test `Point` / `p.x` / 7. Different type name, different field names, construct `right: 5`, then assign `p.right = 13` and return that field.

```
struct Pair {
    left: i32,
    right: i32,
}

fn main() -> i32 {
    let mut p: Pair = Pair { left: 3, right: 5 };
    p.right = 13;
    return p.right;
}
```

```
sting --backend=cranelift pair13.sting -o %TEMP%\sting-m27-verify\pair13_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **13**
- Run stdout/stderr: empty

Same source with **no** `--backend` flag: compile **0**, sidecar `"c"`, process exit **13**. SHA-256 differs (`7E54932D…` cranelift vs `8D688CFD…` C).

If the backend ignored field assign and always returned the crate-test 7 (or 42, or the initializer 5), this would have been 7, 42, or 5. It was 13 on both backends.

---

## 6. Cranelift `enum_match` reject, Cranelift `file_byte` reject

```
sting --backend=cranelift examples\enum_match.sting -o %TEMP%\sting-m27-verify\enum_match_clif.exe
```

- Compiler process exit: **1**
- Exe produced: **no** (no `enum_match_clif.exe`, no sidecar)
- Compile stdout: empty
- Compile stderr (exact, LF, 146 bytes):

```
error: cranelift backend does not yet support enums
 --> C:\Users\Crusher\Desktop\Sting\examples\enum_match.sting:1:1
  1 | enum Color {
     | ^
```

If Cranelift silently used C, this would have written an exe and exited **2** (`Color::Green`). It did not.

```
sting --backend=cranelift examples\file_byte.sting -o %TEMP%\sting-m27-verify\file_byte_clif.exe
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

---

## 7. Cranelift `return_42`, default C `return_42`

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m27-verify\return42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes), sidecar `"backend": "cranelift"`
- Process exit: **42**

```
sting examples\return_42.sting -o %TEMP%\sting-m27-verify\return42_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes), sidecar `"backend": "c"`
- Process exit: **42**
- SHA-256 of the two `return_42` exes differ (`FE7F0D58…` cranelift vs `D5BD1BEC…` C). Different size, different code.

C remains the default. The Cranelift 42 exe is not the C 42 exe.

---

## 8. Git

```
$ git log -1 --oneline
ba9b0b3 Add Cranelift i32 struct construct, field read, and field assign.
```

Full hash `ba9b0b3104f71052285247b1046d3060f765fef4`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 234 passed | **234 passed** as claimed |
| `struct_point` C 7 / Cranelift 7 | **Reproduced.** Independent compile+run. Sidecars `c` / `cranelift`. Different SHA-256. |
| `field_assign` C 7 / Cranelift 7 | **Reproduced.** Independent compile+run. Sidecars `c` / `cranelift`. Different SHA-256. |
| Unique Cranelift struct other than 7 | **Reproduced.** `Pair` field assign of `right` exited **13**. C of the same source also **13**. |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42**. |
| default C `return_42` exits 42 | **Reproduced.** No-flag sidecar is `"c"`; exit **42**. |
| `enum_match` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `enums`. |
| `file_byte` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `` `extern "C"` calls ``. |
| git `ba9b0b3` | **Match** |

Passing programs ran. Unique struct used a different type, field, and value than the crate tests. Enums and `file_byte` still rejected with no exe. **Verified.**

---

## Defects

None that fail the stated operational claims (234, struct_point 7/7, field_assign 7/7, unique struct 13, Cranelift 42, default C 42, enum/file_byte reject, git).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. This cargo run reused an already-built test profile (2.25s compile). A from-scratch Cranelift dependency compile was not timed here. Wall clock 72 s is `--jobs 1` serial integration tests (M12 7.95s, M6 5.99s, M5 5.23s).
4. Crate tests cover incremental C-vs-Cranelift reuse and unknown-backend `llvm` (M24). This pass independently re-ran the four example compiles, unique `Pair` 13, Cranelift 42, default C 42, and Cranelift `file_byte` reject. It did not independently re-run reuse or `llvm`.
5. Cranelift remains incomplete: no enums / `match` / methods / I/O / spawn. That is the documented subset, not a silent C path. `enum_match` and `file_byte` are the explicit remaining rejects in this slice.
6. Cranelift exes are 111104 bytes vs C 108032 for every program in this pass (`struct_point`, `field_assign`, `pair13`, `return_42`). Size difference is not a claim failure.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m27-verify\:
# compile+run examples\struct_point.sting                    (C exit 7)
# compile+run examples\struct_point.sting --backend=cranelift (Cranelift exit 7)
# compile+run examples\field_assign.sting                    (C exit 7)
# compile+run examples\field_assign.sting --backend=cranelift (Cranelift exit 7)
# compile+run pair13.sting --backend=cranelift               (unique struct; exit 13)
# compile+run pair13.sting                                   (C of unique struct; exit 13)
# compile examples\enum_match.sting --backend=cranelift      (exit 1; no exe)
# compile examples\file_byte.sting --backend=cranelift       (exit 1; no exe)
# compile+run examples\return_42.sting --backend=cranelift   (Cranelift exit 42)
# compile+run examples\return_42.sting                       (C exit 42)
```

No commit.
