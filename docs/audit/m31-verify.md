# M31 independent verification (Cranelift http_get / http_get_byte)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `cd2b1f3` (`cd2b1f354c2dfb5e67e6601e8a7e9b5c6da78dfc`) `Add Cranelift http_get and http_get_byte.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m31-verify\`.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** Tests: **251** passed. Local `http_get` 200: C **200**, Cranelift **200**. Cranelift `http_get_byte` of body `"Z"` (not the crate-test `"Y"`) exits **90**. Cranelift `return_42` exits **42**. `trait_answer` with `--backend=cranelift`: compile exit **1**, no exe. Git is `cd2b1f3`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 251 passed | **251 passed, 0 failed, 0 ignored** |
| local `http_get` 200 exits 200 on both backends | **C 200**, **Cranelift 200**. Reply body was `HELLO` (not empty), so a body-as-exit-code implementation would not return 200 |
| Cranelift `http_get_byte` of body `Y` exits 89 | Crate test `cranelift_http_get_byte_matches_c` passed (`Y`=89). Independent program used body `"Z"` and exited **90** |
| Cranelift `return_42` exits 42 | **Cranelift 42** |
| `trait_answer` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| git `cd2b1f3` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, a live GET on 127.0.0.1 returned 200 on both backends with a body that is not 200, Cranelift `http_get_byte` index 0 of `"Z"` returned 90 (not 89, not 200), traits still failed with no exe, Cranelift `return_42` still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `compiler/Cargo.toml`, `compiler/tests/m31.rs`, `compiler/src/cranelift.rs`, `compiler/src/http_rt.c`, `compiler/src/link.rs`, `compiler/src/check.rs` (builtin signatures only), `examples/return_42.sting`, `examples/trait_answer.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset now allows `http_get` / `http_get_byte` through `is_allowed_builtin` (`file_byte` / `file_write` / `http_get` / `http_get_byte`). Other `extern "C"` names, including `http_post`, still hit `unsupported(..., "extern \"C\" calls")`. When the program uses HTTP, Cranelift compiles `compiler/src/http_rt.c` via `link::compile_c_to_obj` and links that object with `ws2_32.lib`. The Cranelift object itself imports `http_get(i64, i32, i64) -> i32` and `http_get_byte(i64, i32, i64, i32) -> i32`. No silent C fallback of the Sting program: sidecar `"backend"` is `cranelift`, and the HTTP Cranelift exe is a different size and SHA-256 than the C exe of the same source.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m31.rs` (5) covers Cranelift/C `http_get` 200, Cranelift/C `http_get_byte` of `"Y"` → 89, Cranelift/C chunked `"Y"` → 89, Cranelift `return_42` → 42, Cranelift reject of `trait_answer` with no exe. This pass independently re-ran unique localhost `http_get` 200 on both backends (body `HELLO`), Cranelift `http_get_byte` of `"Z"` → 90, Cranelift `trait_answer`, and Cranelift `return_42`. It did not independently re-run the chunked crate fixture.

Independent programs were written under `%TEMP%\sting-m31-verify\`. They are not the crate-test sources (crate body `"Y"` / 89).

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 3.56s. Wall clock for the run was 121.9 s (`elapsed_ms: 121898`). Cargo process exit: **0**. Actual counts:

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
| integration `tests/m31.rs` | **5** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 251 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+5+7+6+5+4+4+3+6+5+5+10+7+6+5+7+8. Prior m30-verify total was 246; this pass adds 5 M31 tests (246+5 = 251).

M31 tests (5) finished in 5.21s. All five ok: `cranelift_rejects_traits_no_exe`, `cranelift_return_42_still_exits_42`, `cranelift_http_get_byte_matches_c`, `cranelift_http_get_byte_chunked_matches_c`, `cranelift_http_get_200_matches_c`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` (11847168 bytes) against temp outputs, not by trusting the integration-test assertions.

---

## 3. Localhost `http_get` 200 on both backends

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m31-verify\`.

Listener bound **127.0.0.1:0**. Reply was HTTP/1.1 200 **with a 5-byte body** `HELLO` (`Content-Length: 5`), so a body-as-exit-code implementation would not return 200. Sources are UTF-8 without BOM, LF, first bytes `66 6E 20 6D 61 69 6E 28` (`fn main(`).

### C (default)

Temp source `%TEMP%\sting-m31-verify\http_200_c3.sting` (63 bytes):

```
fn main() -> i32 { return http_get("127.0.0.1", 58071, "/"); }
```

```
sting http_200_c3.sting -o %TEMP%\sting-m31-verify\http_200_c3.exe
```

- Bind address: **127.0.0.1:58071**
- Peer: **127.0.0.1:58072**
- Compiler process exit: **0**
- Exe produced: **yes** (151040 bytes)
- Sidecar `"backend": "c"`
- Compile stdout/stderr: empty
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF):

```
GET / HTTP/1.1
Host: 127.0.0.1:58071
Connection: close

```

Request hex (first 16 bytes): `47 45 54 20 2F 20 48 54 54 50 2F 31 2E 31 0D 0A` = `GET / HTTP/1.1\r\n`.

### Cranelift

Temp source `%TEMP%\sting-m31-verify\http_200_clif3.sting` (63 bytes):

```
fn main() -> i32 { return http_get("127.0.0.1", 58073, "/"); }
```

```
sting --backend=cranelift http_200_clif3.sting -o %TEMP%\sting-m31-verify\http_200_clif3.exe
```

- Bind address: **127.0.0.1:58073**
- Peer: **127.0.0.1:58075**
- Compiler process exit: **0**
- Exe produced: **yes** (167936 bytes)
- Sidecar `"backend": "cranelift"`
- Compile stdout/stderr: empty
- Process exit: **200**
- Run stdout/stderr: empty
- SHA-256 differs from the C exe (`CA83AA2C…` cranelift vs `D2CCE2A3…` C)

Same `GET / HTTP/1.1` / `Host` / `Connection: close` shape. Body `HELLO` did not become the exit code on either backend.

If Cranelift silently used C, the sidecar would be `"c"` and the sizes would match. They did not. If Cranelift still rejected `http_get` as `extern "C"`, compile would have been 1 with no exe (that was M30). Compile was 0 and the process exited 200.

---

## 4. Cranelift `http_get_byte` of `"Z"` (not crate-test `"Y"` / 89)

Crate fixture is body `"Y"` (ASCII 89). This pass used body `"Z"` (ASCII 90) so a hardcoded 89, a status-as-exit-code 200, or a silent ignore of the body would fail.

Listener bound **127.0.0.1:0**. Reply:

```
HTTP/1.1 200 OK
Content-Length: 1
Connection: close

Z
```

Temp source `%TEMP%\sting-m31-verify\http_byte_z_clif3.sting` (71 bytes):

```
fn main() -> i32 { return http_get_byte("127.0.0.1", 58076, "/", 0); }
```

```
sting --backend=cranelift http_byte_z_clif3.sting -o %TEMP%\sting-m31-verify\http_byte_z_clif3.exe
```

- Bind address: **127.0.0.1:58076**
- Peer: **127.0.0.1:58077**
- Compiler process exit: **0**
- Exe produced: **yes** (167936 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **90**
- Run stdout/stderr: empty

Server first line: `GET / HTTP/1.1`. Same `Host` / `Connection: close` shape.

90 is `Z`, the first body byte. Not 89 (`Y`). Not 200. The builtin is not hardcoded to the crate-test byte.

---

## 5. Cranelift `trait_answer` reject

```
sting --backend=cranelift examples\trait_answer.sting -o %TEMP%\sting-m31-verify\trait_answer_clif.exe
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

The first unsupported item in that file is `fn through<T: Answer>`. If Cranelift silently used C, this would have written an exe (C `trait_answer` exits 11). It did not. HTTP GET in the subset did not accidentally enable traits.

---

## 6. Cranelift `return_42`

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m31-verify\return42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (125952 bytes), sidecar `"backend": "cranelift"`
- Process exit: **42** (`System.Diagnostics.Process.ExitCode` and `$LASTEXITCODE` both 42)

C remains the default. The Cranelift HTTP GET exe is 167936 bytes (HTTP runtime object linked). The Cranelift `return_42` exe is 125952 bytes (no HTTP object). Size difference is consistent with linking `http_rt.c` only when HTTP is used.

---

## 7. Git

```
$ git log -1 --oneline
cd2b1f3 Add Cranelift http_get and http_get_byte.
```

Full hash `cd2b1f354c2dfb5e67e6601e8a7e9b5c6da78dfc`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found except this file.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 251 passed | **251 passed** as claimed |
| local `http_get` 200 on both backends | **Reproduced.** C **200**, Cranelift **200**. Body `HELLO`. Sidecars `c` / `cranelift`. Different SHA-256 |
| Unique body byte other than `"Y"` | **Reproduced.** Cranelift `http_get_byte` `"Z"` index 0 exited **90**, not 89 |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42** |
| `trait_answer` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `generic functions` |
| git `cd2b1f3` | **Match** |

Passing programs ran. Unique body byte was not the crate-test `"Y"`. Traits still rejected with no exe. **Verified.**

---

## Defects

None that fail the stated operational claims (251, C/Cranelift `http_get` 200/200, Cranelift `"Z"` → 90, Cranelift 42, trait reject, git).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. This cargo run compiled the test profile in 3.56s. Wall clock 122 s is `--jobs 1` serial integration tests (M12 12.10s, M6 7.83s, M5 5.81s, M31 5.21s).
4. Crate tests cover chunked `"Y"` on both backends. This pass independently re-ran unique localhost `http_get` 200 on both backends, Cranelift `http_get_byte` of `"Z"`, Cranelift 42, and Cranelift trait reject. It did not independently re-run the chunked fixture.
5. Cranelift remains incomplete: no methods / POST / spawn / traits. That is the documented subset, not a silent C path. `http_get` / `http_get_byte` are now in the subset; traits are the explicit remaining reject in this slice.
6. Cranelift HTTP GET / `http_get_byte` exes are 167936 bytes. Cranelift `return_42` is 125952. C HTTP GET is 151040. Size difference is not a claim failure. Cranelift links `http_rt.c` when the source uses HTTP.
7. `trait_answer` is rejected as `generic functions` (the first unsupported item), not as `traits`. The compile still exits 1 with no exe.
8. Independent run exit codes were read from `System.Diagnostics.Process.ExitCode`. PowerShell `Start-Process -PassThru` did not populate `ExitCode` for the HTTP child processes on this host; that is a verifier quirk, not a Sting defect. Compile exits from `Start-Process -Wait` were populated (0 / 1).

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m31-verify\:
# bind 127.0.0.1:0, body HELLO, compile+run http_get            (C exit 200)
# bind 127.0.0.1:0, body HELLO, compile+run --backend=cranelift (Cranelift exit 200)
# bind 127.0.0.1:0, body Z, cranelift http_get_byte(..., 0)     (Cranelift exit 90)
# compile examples\trait_answer.sting --backend=cranelift       (exit 1; no exe)
# compile+run examples\return_42.sting --backend=cranelift      (Cranelift exit 42)
```

No other hosts were contacted. No commit.
