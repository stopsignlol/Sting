# M28 independent verification (Cranelift enums and match)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `bec0bb9` (`bec0bb9e8c137af40c57e4721a82a850548a56a1`) `Add Cranelift unit and payload enums with match.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m28-verify\`.

**Verdict: verified.** Tests: **238** passed. `enum_match.sting`: C **2**, Cranelift **2**. `enum_payload.sting`: C **11**, Cranelift **11**. Unique Cranelift payload `Status::Ok(17)` plus `Status::Fail { code: 6 }` then `n + m` exits **23**, not 11; C of the same source also **23**. Cranelift `return_42` exits **42**. `file_byte` with `--backend=cranelift`: compile exit **1**, diagnostic, **no exe**. Git is `bec0bb9`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 238 passed | **238 passed, 0 failed, 0 ignored** |
| `enum_match.sting`: C exits 2, Cranelift exits 2 | **C 2, Cranelift 2** |
| `enum_payload.sting`: C exits 11, Cranelift exits 11 | **C 11, Cranelift 11** |
| Unique Cranelift payload returning a value other than 11 | **Reproduced.** `17 + 6` exits **23**. C of the same source also **23**. |
| Cranelift `return_42` exits 42 | **Cranelift 42**. Default C also **42**. |
| `file_byte` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| git `bec0bb9` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, both backends of the two enum examples returned the claimed codes, a unique Cranelift payload returned 23 instead of the crate-test 11, `file_byte` still failed with no exe, Cranelift `return_42` still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `compiler/Cargo.toml`, `compiler/tests/m28.rs`, `compiler/src/cranelift.rs`, `examples/enum_match.sting`, `examples/enum_payload.sting`, `examples/file_byte.sting`, `examples/return_42.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset (`compiler/src/cranelift.rs`): crate-root `fn name(i32...) -> i32` plus crate-root `struct` with `i32` fields and crate-root `enum` with unit variants and payloads of `i32` or those structs. Body: `let` / `let mut` of `i32`, those structs, or those enums, assignment to an i32 local or an i32 field of `let mut`, `return`, `if` / `else`, `while`. Expressions are decimal literals, local/parameter names, unary `-`, `+` `-` `*` `/`, comparisons, struct literals, field reads, enum variant construction, `match` that binds payloads and yields `i32`, and crate-local calls. Checked overflow and `/ 0` remain. Modules, traits, methods, I/O (`extern "C"`), and `spawn` still go through `unsupported(...)` and do not call the C path.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m28.rs` (4) covers Cranelift/C `enum_match` → 2, Cranelift/C `enum_payload` → 11, Cranelift `return_42` → 42, Cranelift reject of `file_byte` with no exe. This pass independently re-ran those four example compiles plus unique `Status` (tuple payload 17, struct payload 6, return **23**). It did not independently re-run incremental C-vs-Cranelift reuse or `--backend=llvm`.

Independent programs were written under `%TEMP%\sting-m28-verify\`. They are not the crate-test sources.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.23s (crate already built). Wall clock for the run was 75.4 s (`elapsed_ms: 75410`). Cargo process exit: **0**. Actual counts:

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
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 238 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+7+6+5+4+4+6+10+7+6+5+7+8. Prior m27-verify total was 234; this pass adds 4 M28 tests (234+4 = 238).

M28 tests (4) finished in 2.11s. All four ok: `cranelift_enum_match_matches_c`, `cranelift_enum_payload_matches_c`, `cranelift_return_42_still_exits_42`, `cranelift_rejects_io_no_exe`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–7 re-ran the language claims with `compiler\target\debug\sting.exe` (11765760 bytes) against temp outputs, not by trusting the integration-test assertions.

---

## 3. `enum_match.sting` C and Cranelift

Source `examples/enum_match.sting`: crate-root `enum Color { Red, Green, Blue }`, `Color::Green`, `match` arms 1/2/3. Expected 2.

```
sting examples\enum_match.sting -o %TEMP%\sting-m28-verify\enum_match_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Sidecar `"backend": "c"`
- Process exit: **2**
- Run stdout/stderr: empty

```
sting --backend=cranelift examples\enum_match.sting -o %TEMP%\sting-m28-verify\enum_match_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **2**
- Run stdout/stderr: empty
- SHA-256 differs from the C exe (`DC55BF24…` cranelift vs `B8503F9D…` C)

If Cranelift silently used C, the sidecar would be `"c"` and the sizes would match. They did not.

---

## 4. `enum_payload.sting` C and Cranelift

Source `examples/enum_payload.sting`: `Msg::Num(3)` and `Msg::Pair { x: 8 }`, two `match` binds, `return n + m`. Expected 11.

```
sting examples\enum_payload.sting -o %TEMP%\sting-m28-verify\enum_payload_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Sidecar `"backend": "c"`
- Process exit: **11**

```
sting --backend=cranelift examples\enum_payload.sting -o %TEMP%\sting-m28-verify\enum_payload_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **11**
- SHA-256 differs from the C exe (`E82FF8A7…` cranelift vs `D2B0378F…` C)

---

## 5. Unique Cranelift payload (not 11)

Temp source (`%TEMP%\sting-m28-verify\status23.sting`). Not the crate-test `Msg` / `Num(3)` / `Pair { x: 8 }` / 11. Different type name, different variant names, tuple payload **17**, struct payload **6**, return their sum.

```
enum Status {
    Ok(i32),
    Fail { code: i32 },
}

fn main() -> i32 {
    let a: Status = Status::Ok(17);
    let b: Status = Status::Fail { code: 6 };
    let n: i32 = match a {
        Status::Ok(x) => x,
        Status::Fail { code } => code,
    };
    let m: i32 = match b {
        Status::Ok(x) => x,
        Status::Fail { code } => code,
    };
    return n + m;
}
```

Written as UTF-8 without BOM, LF endings, 376 bytes. First bytes are `enum Sta` (ASCII).

```
sting --backend=cranelift status23.sting -o %TEMP%\sting-m28-verify\status23_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **23**
- Run stdout/stderr: empty

Same source with **no** `--backend` flag: compile **0**, sidecar `"c"`, process exit **23**. SHA-256 differs (`796D736B…` cranelift vs `6EA7A0F5…` C). C exe is 140800 bytes.

If the backend ignored payload binds and always returned the crate-test 11 (or 42, or one arm 17, or one arm 6), this would have been 11, 42, 17, or 6. It was 23 on both backends.

---

## 6. Cranelift `file_byte` reject

```
sting --backend=cranelift examples\file_byte.sting -o %TEMP%\sting-m28-verify\file_byte_clif.exe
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

## 7. Cranelift `return_42`

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m28-verify\return42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (111104 bytes), sidecar `"backend": "cranelift"`
- Process exit: **42**

Same source with **no** `--backend` flag (not a stated claim; recorded for the sidecar contrast): compile **0**, 108032 bytes, sidecar `"c"`, process exit **42**. SHA-256 of the two `return_42` exes differ (`8A3545F4…` cranelift vs `37E0661C…` C). Different size, different code.

C remains the default. The Cranelift 42 exe is not the C 42 exe.

---

## 8. Git

```
$ git log -1 --oneline
bec0bb9 Add Cranelift unit and payload enums with match.
```

Full hash `bec0bb9e8c137af40c57e4721a82a850548a56a1`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found except this file.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 238 passed | **238 passed** as claimed |
| `enum_match` C 2 / Cranelift 2 | **Reproduced.** Independent compile+run. Sidecars `c` / `cranelift`. Different SHA-256. |
| `enum_payload` C 11 / Cranelift 11 | **Reproduced.** Independent compile+run. Sidecars `c` / `cranelift`. Different SHA-256. |
| Unique Cranelift payload other than 11 | **Reproduced.** `Status` tuple+struct payloads exited **23**. C of the same source also **23**. |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42**. |
| `file_byte` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `` `extern "C"` calls ``. |
| git `bec0bb9` | **Match** |

Passing programs ran. Unique payload used a different type, variants, and values than the crate tests. `file_byte` still rejected with no exe. **Verified.**

---

## Defects

None that fail the stated operational claims (238, enum_match 2/2, enum_payload 11/11, unique payload 23, Cranelift 42, file_byte reject, git).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. This cargo run reused an already-built test profile (0.23s compile). A from-scratch Cranelift dependency compile was not timed here. Wall clock 75 s is `--jobs 1` serial integration tests (M12 9.82s, M6 6.12s, M5 6.05s).
4. Crate tests cover incremental C-vs-Cranelift reuse and unknown-backend `llvm` (M24). This pass independently re-ran the four example compiles, unique `Status` 23, Cranelift 42, and Cranelift `file_byte` reject. It did not independently re-run reuse or `llvm`.
5. Cranelift remains incomplete: no methods / I/O / spawn / modules / traits. That is the documented subset, not a silent C path. `file_byte` is the explicit remaining reject in this slice.
6. Cranelift exes are 111104 bytes vs C 108032 for `enum_match` / `return_42` and vs C 140800 for `enum_payload` / unique `Status` (those C programs include match helpers). Size difference is not a claim failure.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m28-verify\:
# compile+run examples\enum_match.sting                    (C exit 2)
# compile+run examples\enum_match.sting --backend=cranelift (Cranelift exit 2)
# compile+run examples\enum_payload.sting                    (C exit 11)
# compile+run examples\enum_payload.sting --backend=cranelift (Cranelift exit 11)
# compile+run status23.sting --backend=cranelift             (unique payload; exit 23)
# compile+run status23.sting                                 (C of unique payload; exit 23)
# compile examples\file_byte.sting --backend=cranelift        (exit 1; no exe)
# compile+run examples\return_42.sting --backend=cranelift   (Cranelift exit 42)
```

No commit.
