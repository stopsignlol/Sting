# M23 independent verification (`spawn f()` / `join(handle)`)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `4e88937` (`4e88937d3e491a05f3f85ff692d9559e44f23077`) `Add spawn f() and join(handle) for no-arg i32 functions.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m23-verify\`.

**Verdict: verified.** Tests: **212** passed. Unique `join(spawn seventeen())` exits **17**. `examples/spawn_join.sting` (`join(spawn nine())`) exits **9**. A second join of the same handle exits **1** with `error: invalid thread handle`. `return_42` still **42**. Git is `4e88937`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 212 passed | **212 passed, 0 failed, 0 ignored** |
| `join(spawn nine())` exits 9 | **exit 9** (`examples/spawn_join.sting`, independent compile+run) |
| unique spawn/join of a value other than 9 | **exit 17** (`fn seventeen()` temp program; not the crate-test `nine()`) |
| second join of the same handle exits 1 with invalid thread handle | **exit 1**; stderr `error: invalid thread handle`; not 17 and not 0 |
| `return_42` still exits 42 | **42** |
| git `4e88937` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, a unique non-9 spawn/join returned 17, the example nine program returned 9, double-join reproduced as exit 1 with the claimed stderr, `return_42` still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `examples/spawn_join.sting`, `examples/return_42.sting`, `examples/thread_val.sting`, `compiler/tests/m23.rs`, `compiler/src/codegen.rs` (`sting_spawn` / `join`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

`spawn f()` is parsed as a primary with empty `()`. Codegen emits `sting_spawn(<fn>)`. The C helper `CreateThread`s a `DWORD WINAPI` trampoline that calls the no-arg `i32` function. Handles are table slots `1..=8` (`STING_MAX_THREADS`), not raw OS `HANDLE` values. `join(handle)` clears the live flag, waits, reads `GetExitCodeThread`, and closes the handle. A second join, or `join` of a slot that is not live, prints `error: invalid thread handle` and `exit(1)`.

Crate tests (`compiler/tests/m23.rs`, 5): `return_42_still_exits_42`, `thread_val_still_exits_9`, `spawn_join_nine_exits_9`, `second_join_exits_nonzero`, `join_invalid_handle_exits_nonzero`. The second-join crate test uses `nine()` and asserts `code != 0`, `code != 9`, and stderr contains `invalid thread handle`. It does not assert `code == 1`. This independent pass used a different function (`seventeen`) and measured **1**.

Independent programs were written under `%TEMP%\sting-m23-verify\`. They are not the crate-test sources.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.07s (crate already built). Wall clock for the run was ~57.1 s. Actual counts:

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
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 212 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+6+10+7+6+5+7+8.

M23 tests (5) finished in 2.04s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–5 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Unique spawn/join returning 17

Temp source (`%TEMP%\sting-m23-verify\spawn_seventeen.sting`). Not `examples/spawn_join.sting`. Not the crate-test `nine()`.

```
fn seventeen() -> i32 {
    return 17;
}

fn main() -> i32 {
    return join(spawn seventeen());
}
```

Binary: `compiler\target\debug\sting.exe`. Output: `%TEMP%\sting-m23-verify\spawn_seventeen.exe`.

- Compiler process exit: **0**
- Exe produced: **yes** (141824 bytes)
- Compile stdout/stderr: empty
- Process exit: **17**
- Run stdout/stderr: empty

If `spawn`/`join` ignored the callee and always returned the crate-test 9, this would have exited **9**. It exited **17**.

### `examples/spawn_join.sting` (claimed 9)

```
fn nine() -> i32 {
    return 9;
}

fn main() -> i32 {
    return join(spawn nine());
}
```

```
sting examples\spawn_join.sting -o %TEMP%\sting-m23-verify\spawn_join.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (141824 bytes)
- Process exit: **9**
- Run stdout/stderr: empty

Matches the claimed exit. Together with 17, the joined value is the spawned function's return, not a hardcoded 9.

---

## 4. Second join of the same handle

Temp source (`%TEMP%\sting-m23-verify\join_twice.sting`). Uses `seventeen()`, not the crate-test `nine()`.

```
fn seventeen() -> i32 {
    return 17;
}

fn main() -> i32 {
    let h: i32 = spawn seventeen();
    join(h);
    return join(h);
}
```

The first `join(h)` consumes the slot. A second join of a still-valid handle that re-returned 17 would exit **17**. A compile error would have failed the compiler process, not the program.

- Compiler process exit: **0** (double-join compiles)
- Exe produced: **yes** (141824 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact, CRLF, 30 bytes `65-72-72-6F-72-3A-20-69-6E-76-61-6C-69-64-20-74-68-72-65-61-64-20-68-61-6E-64-6C-65-0D-0A`):

```
error: invalid thread handle
```

Not 0. Not 17. Not 9. Runtime error, not a compile error.

The crate test `second_join_exits_nonzero` asserts nonzero and not 9. This independent run measured **1**.

---

## 5. `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m23-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 6. Git

```
$ git log -1 --oneline
4e88937 Add spawn f() and join(handle) for no-arg i32 functions.
```

Full hash `4e88937d3e491a05f3f85ff692d9559e44f23077`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 212 passed | **212 passed** as claimed |
| `join(spawn nine())` exits 9 | **Reproduced.** Independent compile+run of `examples/spawn_join.sting` exited **9**. |
| unique spawn/join of a non-9 value | **Reproduced.** `seventeen()` exited **17**, not 9. |
| second join exits 1, `invalid thread handle` | **Reproduced.** Exit **1**. Not 17. Compiled successfully; failed at runtime. |
| `return_42` exits 42 | **Reproduced** |
| git `4e88937` | **Match** |

Passing programs ran. The unique spawn used a different function and return value than the crate test. Double-join used that same unique function. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. Handles are `i32` table slots `1..=8`, not typed `JoinHandle` values. `STING_MAX_THREADS` is 8; further spawns print `error: too many threads` and `exit(1)`. Out of scope for this slice.
4. The crate test `second_join_exits_nonzero` asserts nonzero and not 9, not `code == 1`. This independent run measured **1**.
5. Crate tests also cover `thread_val(9)` still 9 and `join(0)` as an invalid handle. This pass independently re-ran unique spawn 17, example spawn 9, double-join, and `return_42`. It did not independently re-run `thread_val` or `join(0)`.
6. If join ignored the spawned function, 17 would have been 9 (or 0). Measured 17. That is the discriminator against a hardcoded nine-only path.
7. Backend is still emit-C + `cl.exe`. Spawn is `CreateThread` of a no-arg `-> i32` function. Closures, spawn with arguments, a typed handle, work stealing, and D4 automatic parallelism are out of scope for this slice.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m23-verify\:
# compile+run spawn_seventeen.sting          (exit 17)
# compile+run examples\spawn_join.sting      (exit 9)
# compile+run join_twice.sting               (exit 1; error: invalid thread handle)
# compile+run examples\return_42.sting       (exit 42)
```

No commit.
