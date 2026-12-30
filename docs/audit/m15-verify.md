# M15 independent verification (field assignment, `&mut T`)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `093fa6a` (`093fa6a27b88f4ada0ac0f6f452de116876e186a`) `Add field assignment and a conservative &mut T borrow slice.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** Tests: **163** passed. `examples/field_assign.sting` exits **7**. `examples/mut_ref_field.sting` exits **7**. Assignment to an immutable field and overlapping `&` / `&mut` are compile errors (sting **1**, no exe). `return_42` exits **42**. Unique `r.h = 19` exits **19**. Unique two `&mut` of the same binding is rejected (sting **1**, no exe). **D3 is open.**

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 163 passed | **163 passed, 0 failed, 0 ignored** |
| `examples/field_assign.sting` exits 7 | **7** |
| `examples/mut_ref_field.sting` exits 7 | **7** |
| `assign_immutable_field.sting` is a compile error, no exe | **exit 1**; no exe; `cannot assign to field \`x\` of immutable binding \`p\`` |
| `overlap_borrow.sting` is a compile error, no exe | **exit 1**; no exe; `cannot borrow \`p\` as \`&mut\` because it is already borrowed` |
| `return_42` exits 42 | **42** |
| git `093fa6a` | `git log -1 --oneline` is exactly that commit |
| D3 open | **Confirmed.** `PLAN.md` §3.2 still `PROVISIONAL` (D3) |

Verified because the passing programs ran **and** both failure modes (immutable field assign, overlapping borrow) reproduced independently. Cargo was not locked; `cargo test --jobs 1` finished. A unique non-example field assign also ran, and a unique non-example overlapping borrow was rejected.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `DECISIONS.md`, `KNOWN_ISSUES.md`, `examples/field_assign.sting`, `examples/mut_ref_field.sting`, `examples/return_42.sting`, `compiler/tests/fail/assign_immutable_field.sting`, `compiler/tests/fail/overlap_borrow.sting`, `compiler/tests/m15.rs`, `compiler/src/check.rs` (`check_assign_target`, `check_place_writable`, `ExprKind::Borrow`), `compiler/src/codegen.rs` (`Stmt::Assign`, field `->` vs `.`). `PLAN.md` was read only to confirm D3 is still `PROVISIONAL`; it was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Field assignment: `check_assign_target` accepts `Name` and `Field`. An immutable struct binding is:

```
cannot assign to field `{field}` of immutable binding `{root_name}`; use `let mut` or `&mut`
```

A parameter or local of type `&mut T` is writable (`var.mutable || Ty::Ref { mutable: true }`). Shared `&T` is:

```
cannot assign to field `{field}` through a shared reference
```

Anything else as an assignment target is `invalid assignment target` (so `*r = expr` is not this slice). Loans are whole-variable. A second `&mut` of an already-borrowed binding is rejected; a shared `&` while a mutable loan exists is rejected; use of the original binding while it is mutably borrowed is rejected.

Codegen: `p.x = 7` becomes C `p.x = 7`. Field access through `Ty::Ref` uses `->`.

This is **not** D3. `PLAN.md` §3.2 is still the three-candidate matrix. `DECISIONS.md` says the checker can change when D3 is decided. It does not implement NLL, reborrows, or field-level loans.

Independent programs were written under `%TEMP%\sting-m15-verify\`, not under `examples/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.09s. Wall clock for the run was ~38 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **64** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m11.rs` | **4** | 0 | 0 |
| integration `tests/m12.rs` | **18** | 0 | 0 |
| integration `tests/m13.rs` | **10** | 0 | 0 |
| integration `tests/m14.rs` | **7** | 0 | 0 |
| integration `tests/m15.rs` | **5** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 163 passed, 0 failed.** Matches 64 + 4 + 18 + 10 + 7 + 5 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M15 tests (5): `return_42_still_exits_42`, `field_assign_exits_7`, `mut_ref_field_exits_7`, `assign_immutable_field_is_sting_error`, `overlapping_borrows_are_sting_error`. Finished in 1.14s.

Lib tests named for this slice: `check::tests::accepts_field_assign_on_mut_struct`, `rejects_field_assign_on_immutable_struct`, `accepts_mut_ref_field_assign`, `rejects_overlapping_shared_and_mut`, `rejects_use_while_mutably_borrowed`, `rejects_mut_borrow_of_immutable`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–8 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Compile and run `examples/field_assign.sting`

`let mut p: Point = Point { x: 1, y: 2 }; p.x = 7; return p.x;`

```
sting examples\field_assign.sting -o %TEMP%\sting-m15-verify\field_assign.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **7**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 4. Compile and run `examples/mut_ref_field.sting`

`fn set_x(p: &mut Point) -> i32 { p.x = 7; return p.x; }` then `return set_x(&mut p);`.

```
sting examples\mut_ref_field.sting -o %TEMP%\sting-m15-verify\mut_ref_field.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **7**
- Run stdout/stderr: empty

Matches the claimed exit. Field assignment through `&mut Point` ran.

---

## 5. Compile `compiler/tests/fail/assign_immutable_field.sting`

`let p: Point = Point { x: 1, y: 2 }; p.x = 7;` (`p` is not `let mut`).

```
sting compiler\tests\fail\assign_immutable_field.sting -o %TEMP%\sting-m15-verify\assign_immutable_field.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: cannot assign to field `x` of immutable binding `p`; use `let mut` or `&mut`
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\assign_immutable_field.sting:8:5
  8 |     p.x = 7;
     |     ^
```

Sting `error:` + `file:line:col`. Checker rejection; it does not reach `cl.exe`.

---

## 6. Compile `compiler/tests/fail/overlap_borrow.sting`

Shared `&p` then `&mut p` of the same `Point`.

```
sting compiler\tests\fail\overlap_borrow.sting -o %TEMP%\sting-m15-verify\overlap_borrow.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: cannot borrow `p` as `&mut` because it is already borrowed
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\overlap_borrow.sting:9:25
  9 |     let m: &mut Point = &mut p;
     |                         ^
```

Checker rejection.

---

## 7. Compile and run `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m15-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 8. Unique field assignment (not the example)

Temp source `%TEMP%\sting-m15-verify\rect_h_assign.sting`. Different type (`Rect`), different field (`h`), different value (`19`). The fixture is `p.x = 7`.

```
struct Rect {
    w: i32,
    h: i32,
}

fn main() -> i32 {
    let mut r: Rect = Rect { w: 4, h: 5 };
    r.h = 19;
    return r.h;
}
```

```
sting rect_h_assign.sting -o %TEMP%\sting-m15-verify\rect_h_assign.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **19**
- Run stdout/stderr: empty

Field assignment is not hardcoded to `Point.x` or the value 7.

---

## 9. Unique overlapping borrow (not the example file)

Temp source `%TEMP%\sting-m15-verify\two_mut_cell.sting`. Two simultaneous `&mut` of the same `Cell`. The fixture is shared `&Point` then `&mut Point`.

```
struct Cell {
    v: i32,
}

fn main() -> i32 {
    let mut c: Cell = Cell { v: 3 };
    let a: &mut Cell = &mut c;
    let b: &mut Cell = &mut c;
    return a.v;
}
```

```
sting two_mut_cell.sting -o %TEMP%\sting-m15-verify\two_mut_cell.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: use of mutably borrowed `c`
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m15-verify\two_mut_cell.sting:8:29
  8 |     let b: &mut Cell = &mut c;
     |                             ^
```

Rejected. The second `&mut c` evaluates `c` while a mutable loan exists, so this path reports `use of mutably borrowed` rather than the fixture’s `already borrowed`. Both are overlapping-borrow rejections. No exe.

---

## 10. Git and D3

```
$ git log -1 --oneline
093fa6a Add field assignment and a conservative &mut T borrow slice.
```

Full hash `093fa6a27b88f4ada0ac0f6f452de116876e186a`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

D3: `PLAN.md` §3.2 is still `PROVISIONAL` (candidates A/B/C, experiment not run). `HANDOFF.md`, `DECISIONS.md`, `KNOWN_ISSUES.md`, and `PROGRESS.md` all state D3 is open and this checker can change. This pass did not treat field assign / `&mut` as a memory-model freeze.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 163 passed | **163 passed** as claimed |
| `field_assign` exits 7 | **Reproduced** |
| `mut_ref_field` exits 7 | **Reproduced** |
| `assign_immutable_field`: sting exit 1, no exe | **Reproduced** |
| `overlap_borrow`: sting exit 1, no exe | **Reproduced** |
| `return_42` exits 42 | **Reproduced** |
| unique field assign | **Reproduced** (`r.h = 19`, exit 19) |
| unique overlapping borrow | **Reproduced** (two `&mut Cell`; exit 1, no exe) |
| git `093fa6a` | **Match** |
| D3 open | **Confirmed** |

Passing programs ran. Failure modes reproduced. Unique programs were not the fixtures. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary.
3. Unique two-`&mut` reports `use of mutably borrowed`, not the fixture’s `already borrowed`. Still a compile error, still no exe.
4. `check_assign_target` only allows `Name` and `Field`. `*r = expr` is therefore `invalid assignment target`. That limit is documented in HANDOFF; this pass did not re-run a unique `*r = expr` program.
5. Loans are whole-variable. NLL, reborrows, and field-level loans are not implemented. D3 remains open.
6. Backend is still emit-C + `cl.exe`. Field assign and `&mut` lower to C `=` / `&` / `->`.
7. M6 still has `mut_ref_is_rejected`, which rejects `&mut` of an immutable `let` (`let x: i32 = 1; let r: &mut i32 = &mut x`). That is consistent with this slice, not a leftover parser ban of all `&mut`.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m15-verify\:
# compile+run examples\field_assign.sting (exit 7)
# compile+run examples\mut_ref_field.sting (exit 7)
# compile+run examples\return_42.sting (exit 42)
# compile tests\fail\assign_immutable_field.sting (sting exit 1, no exe)
# compile tests\fail\overlap_borrow.sting (sting exit 1, no exe)
# compile+run unique Rect r.h = 19 (exit 19)
# compile unique two &mut Cell (compile exit 1, no exe)
```

No commit.
