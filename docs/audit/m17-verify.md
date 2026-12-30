# M17 independent verification (`file_write`)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `843a524` (`843a5240be9b70bfb35e6ba3d3972f652c004ac2`) `Add file_write to create or truncate a local file.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified.** Tests: **177** passed. Unique write `"Q"` then `file_byte(..., 0)` exits **81** (disk bytes `[81]`). Write to a missing directory exits **1**. Empty path exits **1**. `examples/return_42.sting` exits **42**. `examples/enum_payload.sting` exits **11**.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 177 passed | **177 passed, 0 failed, 0 ignored** |
| write `"X"` then `file_byte` index 0 exits 88 | **Covered by `file_write_then_read_exits_88`.** Independent program wrote `"Q"` (not `"X"`) and exited **81** |
| write to a missing directory exits 1 | **1** (`error: cannot open file`) |
| empty path exits 1 | **1** (`error: cannot open file`) |
| `return_42` exits 42 | **42** |
| `enum_payload` exits 11 | **11** |
| git `843a524` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, both failure modes (missing directory, empty path) reproduced independently, and a unique non-fixture write/read used a different byte and a temp path that is not compiled into the helper.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `examples/return_42.sting`, `examples/enum_payload.sting`, `examples/file_byte.sting`, `compiler/tests/m17.rs`, `compiler/src/check.rs` (`register_builtins`, `file_write`), `compiler/src/codegen.rs` (`file_write` helper). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

`file_write(path, data) -> i32` is a crate-root builtin. Generated C opens `path` with `fopen(path, "wb")`, writes `strlen(data)` bytes, `fflush`/`fclose`, returns `0`. Empty `path`, failed `fopen`, or a short/failed write prints `error: cannot open file` or `error: cannot write file` and `exit(1)`. The helper takes the path argument; no example filename (`file_byte.txt` or otherwise) is compiled into it.

Independent programs were written under `%TEMP%\sting-m17-verify\`, not under `examples/`.

This is **not** append, mkdir, directory listing, seek/write-at-index, or a binary `i32` write API.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.10s (already built). Wall clock for the run was ~44.6 s. Actual counts:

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
| integration `tests/m17.rs` | **5** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 177 passed, 0 failed.** Matches 66 + 4 + 18 + 10 + 7 + 5 + 7 + 5 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M17 tests (5): `return_42_still_exits_42`, `enum_payload_still_exits_11`, `file_write_then_read_exits_88`, `file_write_invalid_path_exits_nonzero`, `file_write_empty_path_exits_nonzero`. Finished in 2.31s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–7 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Unique write then read (not `"X"` / 88)

Temp source `%TEMP%\sting-m17-verify\write_q.sting`. Byte `"Q"` is ASCII **81**, not `"X"` / 88. Path is `%TEMP%\sting-m17-verify\q-byte-m17.bin`, not `file_byte.txt` and not the m17 test prefix.

```
fn main() -> i32 {
    file_write("C:/Users/Crusher/AppData/Local/Temp/sting-m17-verify/q-byte-m17.bin", "Q");
    return file_byte("C:/Users/Crusher/AppData/Local/Temp/sting-m17-verify/q-byte-m17.bin", 0);
}
```

```
sting write_q.sting -o %TEMP%\sting-m17-verify\write_q.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (156160 bytes)
- Compile stdout/stderr: empty
- Process exit: **81**
- Run stdout/stderr: empty
- File after run: exists, size **1**, bytes **`[81]`**, ASCII `Q`

Not 88. `file_write` / `file_byte` are not hardcoded to `"X"`, index 0 as the only working index-value pair, or an example filename.

---

## 4. Write to a missing directory

Temp source `%TEMP%\sting-m17-verify\missing_dir.sting`. Target
`%TEMP%\sting-m17-verify\no-such-dir-m17\file.bin`. Directory `no-such-dir-m17` was not created.

```
fn main() -> i32 {
    return file_write("C:/Users/Crusher/AppData/Local/Temp/sting-m17-verify/no-such-dir-m17/file.bin", "Q");
}
```

```
sting missing_dir.sting -o %TEMP%\sting-m17-verify\missing_dir.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (152064 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- stdout: empty
- stderr: `error: cannot open file`
- Directory still missing after the run (no mkdir)

Matches the claimed exit. Failed open is not silent success.

---

## 5. Empty path

Temp source `%TEMP%\sting-m17-verify\empty_path.sting`. Data `"Q"`, not the test fixture `"X"`.

```
fn main() -> i32 {
    return file_write("", "Q");
}
```

```
sting empty_path.sting -o %TEMP%\sting-m17-verify\empty_path.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (152064 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- stdout: empty
- stderr: `error: cannot open file`

Matches the claimed exit.

---

## 6. Compile and run `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m17-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 7. Compile and run `examples/enum_payload.sting`

```
sting examples\enum_payload.sting -o %TEMP%\sting-m17-verify\enum_payload.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Compile stdout/stderr: empty
- Process exit: **11**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 8. Git

```
$ git log -1 --oneline
843a524 Add file_write to create or truncate a local file.
```

Full hash `843a5240be9b70bfb35e6ba3d3972f652c004ac2`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 177 passed | **177 passed** as claimed |
| write `"X"` then `file_byte` 0 exits 88 | **Covered by cargo test**; unique `"Q"` read-back exited **81** |
| `file_write` to a missing directory | **Reproduced** (exit 1, `cannot open file`) |
| `file_write("", ...)` | **Reproduced** (exit 1, `cannot open file`) |
| `return_42` exits 42 | **Reproduced** |
| `enum_payload` exits 11 | **Reproduced** |
| git `843a524` | **Match** |

Passing programs ran. Failure modes reproduced. Unique write used a different byte and a path not hardcoded in the compiler. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. `file_write` is create/truncate of a `str` as bytes. Append, mkdir, directory listing, seek/write-at-index, and binary `i32` writes are not implemented (documented in `KNOWN_ISSUES.md` / `PROGRESS.md`).
4. Backend is still emit-C + `cl.exe`. The helper is `fopen(..., "wb")` + `fwrite`.
5. Unique write/read exe was 156160 bytes; missing/empty-path exes were 152064; `enum_payload.exe` was 140800; `return_42.exe` was 108032. Helper inclusion vs payload union size, not a language defect.
6. The claimed `"X"` / 88 path was not re-run as a standalone program; the independent check used `"Q"` / 81 so the result cannot be a hardcoded 88.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m17-verify\:
# compile+run unique write "Q" / file_byte 0 (exit 81, disk [81])
# compile+run write to missing directory (exit 1, cannot open file)
# compile+run file_write("", "Q") (exit 1, cannot open file)
# compile+run examples\return_42.sting (exit 42)
# compile+run examples\enum_payload.sting (exit 11)
```

No commit.
