# M30 independent verification (Cranelift file_byte / file_write)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `da38066` (`da380660763138d4891094d5720ac5377137e080`) `Add Cranelift file_byte and file_write builtins.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m30-verify\`.

**Verdict: verified.** Tests: **246** passed. Unique write `"Q"` then `file_byte(..., 0)`: C **81**, Cranelift **81**. Cranelift empty-path `file_write` exits **1**. Cranelift `return_42` exits **42**. `trait_answer` and `http_get` with `--backend=cranelift`: compile exit **1**, no exe. Git is `da38066`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 246 passed | **246 passed, 0 failed, 0 ignored** |
| write `"W"` then read byte 0 exits 87 on both backends | Crate test `cranelift_write_then_read_matches_c` passed. Independent program wrote `"Q"` (not `"W"`) and exited **81** on both backends |
| Cranelift `return_42` exits 42 | **Cranelift 42**. Default C also **42** |
| empty-path `file_write` exits non-zero | **Cranelift run exit 1** (`error: cannot open file`) |
| `trait_answer` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| `http_get` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| git `da38066` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, a unique write/read used a different byte and a temp path that is not the crate-test `"W"` / 87, empty-path `file_write` failed at run time with no success, traits and HTTP still failed with no exe, Cranelift `return_42` still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `compiler/Cargo.toml`, `compiler/tests/m30.rs`, `compiler/src/cranelift.rs`, `compiler/src/codegen.rs` (`file_byte` / `file_write` C helpers), `examples/file_byte.sting`, `examples/return_42.sting`, `examples/trait_answer.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset (`compiler/src/cranelift.rs`): crate-root and `mod name;` / `mod name { }` functions `fn name(i32...) -> i32` plus crate-root `struct` with `i32` fields and crate-root `enum` with unit variants and payloads of `i32` or those structs. Body: `let` / `let mut` of `i32`, those structs, or those enums, assignment to an i32 local or an i32 field of `let mut`, `return`, `if` / `else`, `while`. Expressions are decimal literals, string literals as `file_byte` / `file_write` arguments, local/parameter names, unary `-`, `+` `-` `*` `/`, comparisons, struct literals, field reads, enum variant construction, `match` that binds payloads and yields `i32`, calls (`name` or `mod::name`), and `file_byte` / `file_write`. Checked overflow and `/ 0` remain. Traits, methods, HTTP / other `extern "C"`, and `spawn` still go through `unsupported(...)` and do not call the C path. `file_byte` and `file_write` are the only `extern "C"` names allowed through that check.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m30.rs` (5) covers Cranelift/C write `"W"` then `file_byte` → 87, Cranelift empty-path `file_write` non-zero, Cranelift `return_42` → 42, Cranelift reject of `http_get` with no exe, Cranelift reject of `trait_answer` with no exe. This pass independently re-ran unique `"Q"` write/read on both backends, Cranelift empty-path `file_write`, Cranelift `trait_answer`, Cranelift `http_get`, and Cranelift `return_42`. It did not independently re-run incremental C-vs-Cranelift reuse or `--backend=llvm`.

Independent programs were written under `%TEMP%\sting-m30-verify\`. They are not the crate-test sources (temp `"W"` / 87).

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.33s (crate already built). Wall clock for the run was 83.0 s (`elapsed_ms: 82983`). Cargo process exit: **0**. Actual counts:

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
| integration `tests/m30.rs` | **5** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 246 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+7+6+5+4+4+3+6+5+10+7+6+5+7+8. Prior m29-verify total was 241; this pass adds 5 M30 tests (241+5 = 246).

M30 tests (5) finished in 1.76s. All five ok: `cranelift_rejects_traits_no_exe`, `cranelift_rejects_http_no_exe`, `cranelift_return_42_still_exits_42`, `cranelift_failed_open_exits_nonzero`, `cranelift_write_then_read_matches_c`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–7 re-ran the language claims with `compiler\target\debug\sting.exe` (11816448 bytes) against temp outputs, not by trusting the integration-test assertions.

---

## 3. Unique write `"Q"` then read byte 0 (not `"W"` / 87)

Temp source `%TEMP%\sting-m30-verify\write_q.sting` (UTF-8 without BOM, LF, 190 bytes). First bytes are `fn main` (ASCII). Path is a temp file this pass chose, not `file_byte.txt` and not the crate-test `"W"` helper. ASCII `'Q'` is 81.

```
fn main() -> i32 {
    file_write("C:/Users/Crusher/AppData/Local/Temp/sting-m30-verify/q.bin", "Q");
    return file_byte("C:/Users/Crusher/AppData/Local/Temp/sting-m30-verify/q.bin", 0);
}
```

```
sting write_q.sting -o %TEMP%\sting-m30-verify\write_q_c.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (156160 bytes)
- Sidecar `"backend": "c"`
- Process exit: **81**
- Run stdout/stderr: empty
- Disk after run: `q.bin` is 1 byte `[81]`

```
sting --backend=cranelift write_q.sting -o %TEMP%\sting-m30-verify\write_q_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (125952 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **81**
- Run stdout/stderr: empty
- Disk after run: `q.bin` is 1 byte `[81]`
- SHA-256 differs from the C exe (`51119F96…` cranelift vs `53D73829…` C)

If Cranelift silently used C, the sidecar would be `"c"` and the sizes would match. They did not. If the backend ignored the written byte and always returned the crate-test 87 (or 42, or 0), this would have been 87, 42, or 0. It was 81 on both backends.

---

## 4. Cranelift empty-path `file_write`

Temp source `%TEMP%\sting-m30-verify\empty_path.sting` (UTF-8 without BOM, LF, 49 bytes):

```
fn main() -> i32 { return file_write("", "X"); }
```

```
sting --backend=cranelift empty_path.sting -o %TEMP%\sting-m30-verify\empty_path_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (125952 bytes), sidecar `"backend": "cranelift"`
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact, LF, 25 bytes):

```
error: cannot open file
```

Non-zero as claimed. Compile succeeded; the failure is at run time, matching the C helper (`path[0] == '\0'` → `cannot open file`).

---

## 5. Cranelift `trait_answer` reject

```
sting --backend=cranelift examples\trait_answer.sting -o %TEMP%\sting-m30-verify\trait_answer_clif.exe
```

- Compiler process exit: **1**
- Exe produced: **no** (no `trait_answer_clif.exe`, no sidecar)
- Compile stdout: empty
- Compile stderr (exact, LF, 187 bytes):

```
error: cranelift backend does not yet support generic functions
 --> C:\Users\Crusher\Desktop\Sting\examples\trait_answer.sting:15:1
  15 | fn through<T: Answer>(x: T) -> i32 {
      | ^
```

The first unsupported item in that file is `fn through<T: Answer>`. If Cranelift silently used C, this would have written an exe (C `trait_answer` exits 11). It did not.

---

## 6. Cranelift `http_get` reject

Temp source `%TEMP%\sting-m30-verify\http_get.sting` (UTF-8 without BOM, LF, 59 bytes):

```
fn main() -> i32 { return http_get("127.0.0.1", 1, "/"); }
```

```
sting --backend=cranelift http_get.sting -o %TEMP%\sting-m30-verify\http_get_clif.exe
```

- Compiler process exit: **1**
- Exe produced: **no** (no `http_get_clif.exe`, no sidecar)
- Compile stdout: empty
- Compile stderr (exact, LF, 243 bytes):

```
error: cranelift backend does not yet support `extern "C"` calls
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m30-verify\http_get.sting:1:27
  1 | fn main() -> i32 { return http_get("127.0.0.1", 1, "/"); }
     |                           ^
```

`http_get` is not in the Cranelift builtin allowlist (`file_byte` / `file_write` only). If Cranelift silently used C, this would have written an exe. It did not.

---

## 7. Cranelift `return_42`

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m30-verify\return42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (125952 bytes), sidecar `"backend": "cranelift"`
- Process exit: **42**

Same source with **no** `--backend` flag (not a stated claim; recorded for the sidecar contrast): compile **0**, 108032 bytes, sidecar `"c"`, process exit **42**. SHA-256 of the two `return_42` exes differ (`3977C943…` cranelift vs `90217767…` C). Different size, different code.

C remains the default. The Cranelift 42 exe is not the C 42 exe.

---

## 8. Git

```
$ git log -1 --oneline
da38066 Add Cranelift file_byte and file_write builtins.
```

Full hash `da380660763138d4891094d5720ac5377137e080`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found except this file.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 246 passed | **246 passed** as claimed |
| write `"W"` then read 87 on both backends | Crate test passed. Independent `"Q"` write/read exited **81** on C and Cranelift. Disk `[81]`. Sidecars `c` / `cranelift`. Different SHA-256. |
| Unique byte other than `"W"` | **Reproduced.** `"Q"` → **81**, not 87 |
| Cranelift empty-path `file_write` non-zero | **Reproduced.** Run exit **1**. `error: cannot open file` |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42** |
| `trait_answer` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `generic functions` |
| `http_get` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `` `extern "C"` calls `` |
| git `da38066` | **Match** |

Passing programs ran. Unique write/read used a different byte and a temp path than the crate tests. Empty-path write failed at run time. Traits and HTTP still rejected with no exe. **Verified.**

---

## Defects

None that fail the stated operational claims (246, unique Q 81/81, empty-path non-zero, Cranelift 42, trait/http reject, git).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. This cargo run reused an already-built test profile (0.33s compile). A from-scratch Cranelift dependency compile was not timed here. Wall clock 83 s is `--jobs 1` serial integration tests (M12 8.95s, M5 6.39s, M6 6.04s).
4. Crate tests cover incremental C-vs-Cranelift reuse and unknown-backend `llvm` (M24). This pass independently re-ran unique `"Q"` write/read on both backends, Cranelift empty-path `file_write`, Cranelift 42, and Cranelift trait/HTTP rejects. It did not independently re-run reuse or `llvm`.
5. Cranelift remains incomplete: no methods / HTTP / spawn / traits. That is the documented subset, not a silent C path. `file_byte` / `file_write` are now in the subset; HTTP and traits are the explicit remaining rejects in this slice.
6. Cranelift `write_q` / empty-path / `return_42` exes are all 125952 bytes. C `write_q` is 156160; C `return_42` is 108032. Size difference is not a claim failure. Cranelift always emits the file helpers into the object; C only emits them when the source uses them.
7. `trait_answer` is rejected as `generic functions` (the first unsupported item), not as `traits`. The compile still exits 1 with no exe.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m30-verify\:
# compile+run unique write_q.sting                         (C exit 81; q.bin [81])
# compile+run unique write_q.sting --backend=cranelift      (Cranelift exit 81; q.bin [81])
# compile+run unique empty_path.sting --backend=cranelift   (compile 0; run 1)
# compile examples\trait_answer.sting --backend=cranelift   (exit 1; no exe)
# compile unique http_get.sting --backend=cranelift         (exit 1; no exe)
# compile+run examples\return_42.sting --backend=cranelift  (Cranelift exit 42)
```

No commit.
