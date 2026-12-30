# M16 independent verification (enum variant payloads)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `478ab7d` (`478ab7d1143e38105ed702156be997dc2b7e8fde`) `Add enum variant payloads that match can bind and return.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** Tests: **172** passed. `examples/enum_payload.sting` exits **11**. `examples/enum_payload_struct.sting` exits **6**. `examples/enum_match.sting` exits **2**. `examples/field_assign.sting` exits **7**. `examples/return_42.sting` exits **42**. Non-exhaustive and wrong-shape payload matches are compile errors (sting **1**, no exe). Unique `Flag::Code(23)` exits **23**.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 172 passed | **172 passed, 0 failed, 0 ignored** |
| `examples/enum_payload.sting` exits 11 | **11** |
| `examples/enum_payload_struct.sting` exits 6 | **6** |
| `enum_match` still exits 2 | **2** |
| `field_assign` still exits 7 | **7** |
| `return_42` still exits 42 | **42** |
| `payload_nonexhaustive` is a compile error, no exe | **exit 1**; no exe; `non-exhaustive \`match\`: variant \`Pair\` of \`Msg\` is not covered` |
| `payload_wrong_shape` is a compile error, no exe | **exit 1**; no exe; `variant \`Msg::Num\` has a tuple payload; matching the wrong payload shape` |
| git `478ab7d` | `git log -1 --oneline` is exactly that commit |

Verified because the passing programs ran **and** both failure modes (non-exhaustive payload match, wrong payload shape) reproduced independently. Cargo was not locked; `cargo test --jobs 1` finished. A unique non-example payload program also ran and returned a different value than the fixtures.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `DECISIONS.md`, `KNOWN_ISSUES.md`, `examples/enum_payload.sting`, `examples/enum_payload_struct.sting`, `examples/enum_match.sting`, `examples/field_assign.sting`, `examples/return_42.sting`, `compiler/tests/fail/payload_nonexhaustive.sting`, `compiler/tests/fail/payload_wrong_shape.sting`, `compiler/tests/m16.rs`, `compiler/src/check.rs` (`fill_enum_payloads`, `check_pat_shape`, `bind_pat_payload`, `check_match`, tuple/struct ctor), `compiler/src/codegen.rs` (C tagged union `tag` + `u.p_<Variant>`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Payloads: tuple `A(i32)` / `Dot(Point)` and struct `B { x: i32 }`. Allowed payload types are `i32` and named structs only. `match` binds the payload and can return it. Unit enums are unchanged.

Non-exhaustive match (checker, does not reach `cl.exe`):

```
non-exhaustive `match`: variant `{missing}` of `{enum}` is not covered
```

Wrong pattern form vs variant payload:

```
variant `{path}` has a tuple payload; matching the wrong payload shape
```

(and the other form mismatches: unit vs tuple/struct, tuple vs struct, field count).

Codegen: enums with payloads become C `struct { int32_t tag; union { … } u; }`. Tuple fields are `f_0`, `f_1`, … under `u.p_<Variant>`. Struct payload fields keep their names.

This is **not** nested patterns, `..` rest, tuple types as a language type, or enum/`str`/array/slice/ref/generic payloads. D3 remains open.

Independent programs were written under `%TEMP%\sting-m16-verify\`, not under `examples/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.07s (already built). Wall clock for the run was ~42 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **66** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m11.rs` | **4** | 0 | 0 |
| integration `tests/m12.rs` | **18** | 0 | 0 |
| integration `tests/m13.rs` | **10** | 0 | 0 |
| integration `tests/m14.rs` | **7** | 0 | 0 |
| integration `tests/m15.rs` | **5** | 0 | 0 |
| integration `tests/m16.rs` | **7** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 172 passed, 0 failed.** Matches 66 + 4 + 18 + 10 + 7 + 5 + 7 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M16 tests (7): `return_42_still_exits_42`, `field_assign_still_exits_7`, `enum_match_green_still_exits_2`, `payload_construct_match_returns_11`, `payload_struct_value_exits_6`, `payload_nonexhaustive_is_compile_error`, `payload_wrong_shape_is_compile_error`. Finished in 2.38s.

Lib tests named for this slice: `check::tests::accepts_payload_match`, `rejects_wrong_payload_shape`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–10 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Compile and run `examples/enum_payload.sting`

`Msg::Num(3)` + `Msg::Pair { x: 8 }`; match both and `return n + m`.

```
sting examples\enum_payload.sting -o %TEMP%\sting-m16-verify\enum_payload.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Compile stdout/stderr: empty
- Process exit: **11**
- Run stdout/stderr: empty

Matches the claimed exit. Tuple and struct payloads in one enum both bound and returned.

---

## 4. Compile and run `examples/enum_payload_struct.sting`

`Shape::Dot(Point { x: 6, y: 1 })`; match `Shape::Dot(p) => p.x`.

```
sting examples\enum_payload_struct.sting -o %TEMP%\sting-m16-verify\enum_payload_struct.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **6**
- Run stdout/stderr: empty

Matches the claimed exit. Named-struct payload (`Point`) bound and a field returned.

---

## 5. Compile and run `examples/enum_match.sting`

Unit `Color::Green`. Regression: payloads must not break unit enums.

```
sting examples\enum_match.sting -o %TEMP%\sting-m16-verify\enum_match.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **2**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 6. Compile and run `examples/field_assign.sting`

```
sting examples\field_assign.sting -o %TEMP%\sting-m16-verify\field_assign.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **7**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 7. Compile and run `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m16-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 8. Compile `compiler/tests/fail/payload_nonexhaustive.sting`

`match Msg::Num(1)` with only `Msg::Num(x)`; `Msg::Pair` is uncovered.

```
sting compiler\tests\fail\payload_nonexhaustive.sting -o %TEMP%\sting-m16-verify\payload_nonexhaustive.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: non-exhaustive `match`: variant `Pair` of `Msg` is not covered
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\payload_nonexhaustive.sting:7:12
  7 |     return match Msg::Num(1) {
     |            ^
```

Sting `error:` + `file:line:col`. Checker rejection; it does not reach `cl.exe`.

---

## 9. Compile `compiler/tests/fail/payload_wrong_shape.sting`

`Msg::Num` is a tuple variant; the arm uses struct form `Msg::Num { x }`.

```
sting compiler\tests\fail\payload_wrong_shape.sting -o %TEMP%\sting-m16-verify\payload_wrong_shape.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic (exact):

```
error: variant `Msg::Num` has a tuple payload; matching the wrong payload shape
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\payload_wrong_shape.sting:8:9
  8 |         Msg::Num { x } => x,
     |         ^
```

Checker rejection.

---

## 10. Unique payload program (not the example)

Temp source `%TEMP%\sting-m16-verify\flag_code_23.sting`. Different enum (`Flag`), different variant (`Code`), different value (`23`). The fixtures return 11 (`3 + 8`) and 6 (`Point.x`).

```
enum Flag {
    Code(i32),
}

fn main() -> i32 {
    let f: Flag = Flag::Code(23);
    return match f {
        Flag::Code(n) => n,
    };
}
```

```
sting flag_code_23.sting -o %TEMP%\sting-m16-verify\flag_code_23.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **23**
- Run stdout/stderr: empty

Payload construct/match is not hardcoded to `Msg`/`Shape` or the values 11 and 6.

---

## 11. Git

```
$ git log -1 --oneline
478ab7d Add enum variant payloads that match can bind and return.
```

Full hash `478ab7d1143e38105ed702156be997dc2b7e8fde`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

D3: still open (`DECISIONS.md`, `KNOWN_ISSUES.md`, `HANDOFF.md`). This pass did not treat enum payloads as a memory-model freeze.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 172 passed | **172 passed** as claimed |
| `enum_payload` exits 11 | **Reproduced** |
| `enum_payload_struct` exits 6 | **Reproduced** |
| `enum_match` exits 2 | **Reproduced** |
| `field_assign` exits 7 | **Reproduced** |
| `return_42` exits 42 | **Reproduced** |
| `payload_nonexhaustive`: sting exit 1, no exe | **Reproduced** |
| `payload_wrong_shape`: sting exit 1, no exe | **Reproduced** |
| unique payload program | **Reproduced** (`Flag::Code(23)`, exit 23) |
| git `478ab7d` | **Match** |

Passing programs ran. Failure modes reproduced. Unique program was not a fixture. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary.
3. Payload types are `i32` or named structs. Nested / literal / `ref` patterns, `..` rest, tuple types as a language type, and enum/`str`/array/slice/ref/generic payloads are not implemented (documented in `KNOWN_ISSUES.md` / `HANDOFF.md`).
4. Backend is still emit-C + `cl.exe`. Payloads lower to a C tagged union.
5. `enum_payload.exe` was 140800 bytes; the other success exes were 108032. Two payload variants in one union, not a language defect.
6. D3 remains open. This checker can change.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m16-verify\:
# compile+run examples\enum_payload.sting (exit 11)
# compile+run examples\enum_payload_struct.sting (exit 6)
# compile+run examples\enum_match.sting (exit 2)
# compile+run examples\field_assign.sting (exit 7)
# compile+run examples\return_42.sting (exit 42)
# compile tests\fail\payload_nonexhaustive.sting (sting exit 1, no exe)
# compile tests\fail\payload_wrong_shape.sting (sting exit 1, no exe)
# compile+run unique Flag::Code(23) (exit 23)
```

No commit.
