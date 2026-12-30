# M32 independent verification (Cranelift http_post / http_post_byte)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `3aa56e0` (`3aa56e0500f8588b1fcb8d682ac08106474b16be`) `Add Cranelift http_post and http_post_byte.`
This pass did not commit. No compiler source was edited. This file is the only write under the repo.
Temp programs were written under `%TEMP%\sting-m32-verify\`.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** Tests: **256** passed. Local `http_post` 201: C **201**, Cranelift **201**. Cranelift request was `POST /submit`, `Content-Length: 4`, body `pong` (not crate-test `wxyz`). Cranelift `http_post_byte` of body `"Z"` (not the crate-test `"K"`) exits **90**. Cranelift `return_42` exits **42**. `trait_answer` with `--backend=cranelift`: compile exit **1**, no exe. Git is `3aa56e0`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 256 passed | **256 passed, 0 failed, 0 ignored** |
| local `http_post` exits 201 on both backends | **C 201**, **Cranelift 201**. Reply body was `HELLO` (not empty), so a body-as-exit-code implementation would not return 201 |
| server saw POST, Content-Length 4, body `wxyz` | Crate test used `wxyz`. Independent Cranelift run posted **`pong`**: `POST /submit HTTP/1.1`, `Content-Length: 4`, body `pong` |
| Cranelift `http_post_byte` of response body `K` exits 75 | Crate test `cranelift_http_post_byte_matches_c` passed (`K`=75). Independent program used body `"Z"` and exited **90** |
| Cranelift `return_42` exits 42 | **Cranelift 42** |
| `trait_answer` `--backend=cranelift`: compile exit 1, no exe | **compile exit 1**, diagnostic, **no exe** |
| git `3aa56e0` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, a live POST on 127.0.0.1 returned 201 on both backends with a body that is not 201, the Cranelift wire capture was `POST` + `Content-Length: 4` + `pong` (not `wxyz`), Cranelift `http_post_byte` index 0 of `"Z"` returned 90 (not 75, not 200), traits still failed with no exe, Cranelift `return_42` still returned 42, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `compiler/Cargo.toml`, `compiler/tests/m32.rs`, `compiler/src/cranelift.rs`, `compiler/src/http_rt.c`, `compiler/src/link.rs`, `compiler/src/check.rs` (builtin signatures only), `compiler/src/codegen.rs` (`http_post` / `http_post_byte` helpers only), `examples/return_42.sting`, `examples/trait_answer.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Cranelift subset now allows `http_post` / `http_post_byte` through `is_allowed_builtin` (`file_byte` / `file_write` / `http_get` / `http_get_byte` / `http_post` / `http_post_byte`). Other `extern "C"` names, including `http_get_header` / `http_post_header`, still hit `unsupported(..., "extern \"C\" calls")`. When the program uses HTTP, Cranelift compiles `compiler/src/http_rt.c` via `link::compile_c_to_obj` and links that object with `ws2_32.lib`. The Cranelift object itself imports `http_post(i64, i32, i64, i64) -> i32` and `http_post_byte(i64, i32, i64, i64, i32) -> i32`. No silent C fallback of the Sting program: sidecar `"backend"` is `cranelift`, and the HTTP Cranelift exe is a different size and SHA-256 than the C exe of the same source.

Cranelift pin: **0.138.2** (`Cargo.toml` `=0.138.2`). LLVM is not a compiler dependency. Default backend remains C.

Crate tests: `compiler/tests/m32.rs` (5) covers Cranelift/C `http_post` 201 with observed `wxyz`, Cranelift/C `http_post_byte` of `"K"` → 75, Cranelift `return_42` → 42, Cranelift reject of `trait_answer` with no exe, Cranelift reject of `http_get_header` with no exe. This pass independently re-ran unique localhost `http_post` 201 on both backends (request body `"pong"`, reply body `HELLO`), Cranelift `http_post_byte` of `"Z"` → 90, Cranelift `trait_answer`, and Cranelift `return_42`. It did not independently re-run the header-reject crate fixture.

Independent programs were written under `%TEMP%\sting-m32-verify\`. They are not the crate-test sources (crate request body `"wxyz"` / response byte `"K"` / 75).

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.31s (crate already built). Wall clock for the run was 114.7 s (`elapsed_ms: 114676`). Cargo process exit: **0**. Actual counts:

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
| integration `tests/m32.rs` | **5** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 256 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+6+5+6+4+6+5+7+6+5+4+4+3+6+5+5+5+10+7+6+5+7+8. Prior m31-verify total was 251; this pass adds 5 M32 tests (251+5 = 256).

M32 tests (5) finished in 2.73s. All five ok: `cranelift_rejects_traits_no_exe`, `cranelift_rejects_http_header_no_exe`, `cranelift_return_42_still_exits_42`, `cranelift_http_post_201_matches_c_and_observes_body`, `cranelift_http_post_byte_matches_c`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` (11852288 bytes) against temp outputs, not by trusting the integration-test assertions.

---

## 3. Localhost `http_post` 201 on both backends

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m32-verify\`.

Listener bound **127.0.0.1**. Reply was HTTP/1.1 201 **with a 5-byte body** `HELLO` (`Content-Length: 5`), so a body-as-exit-code implementation would not return 201. Request body is `"pong"` (not crate-test `"wxyz"`). Sources are UTF-8 without BOM, LF, first bytes `66 6E 20 6D 61 69 6E 28` (`fn main(`).

### C (default)

Temp source `%TEMP%\sting-m32-verify\http_post_pong_c.sting` (78 bytes):

```
fn main() -> i32 { return http_post("127.0.0.1", 58483, "/submit", "pong"); }
```

```
sting http_post_pong_c.sting -o %TEMP%\sting-m32-verify\http_post_pong_c.exe
```

- Bind address: **127.0.0.1:58483**
- Peer: **127.0.0.1:58484**
- Compiler process exit: **0**
- Exe produced: **yes** (151040 bytes)
- Sidecar `"backend": "c"`
- Compile stdout/stderr: empty
- Process exit: **201**
- Run stdout/stderr: empty
- SHA-256: `D817553115DDEFEC81441F0B8B403B8753B0198E8F46E31A9D14FB53CC0A1488`

Server captured request (ASCII, CRLF):

```
POST /submit HTTP/1.1
Host: 127.0.0.1:58483
Connection: close
Content-Length: 4

pong
```

Request hex (first 16 bytes): `50 4F 53 54 20 2F 73 75 62 6D 69 74 20 48 54 54` = `POST /submit HTT`.

### Cranelift

Temp source `%TEMP%\sting-m32-verify\http_post_pong_clif.sting` (78 bytes):

```
fn main() -> i32 { return http_post("127.0.0.1", 58486, "/submit", "pong"); }
```

```
sting --backend=cranelift http_post_pong_clif.sting -o %TEMP%\sting-m32-verify\http_post_pong_clif.exe
```

- Bind address: **127.0.0.1:58486**
- Peer: **127.0.0.1:58487**
- Compiler process exit: **0**
- Exe produced: **yes** (168960 bytes)
- Sidecar `"backend": "cranelift"`
- Compile stdout/stderr: empty
- Process exit: **201**
- Run stdout/stderr: empty
- SHA-256: `181A676A7114A60B470EC6EF7AF639CD6AFB6DD96D30E458E8F79D59700823AF` (differs from C)

Raw request captured for the Cranelift run (90 bytes, ASCII, CRLF):

```
POST /submit HTTP/1.1
Host: 127.0.0.1:58486
Connection: close
Content-Length: 4

pong
```

Full request hex:

```
50 4F 53 54 20 2F 73 75 62 6D 69 74 20 48 54 54 50 2F 31 2E 31 0D 0A
48 6F 73 74 3A 20 31 32 37 2E 30 2E 30 2E 31 3A 35 38 34 38 36 0D 0A
43 6F 6E 6E 65 63 74 69 6F 6E 3A 20 63 6C 6F 73 65 0D 0A
43 6F 6E 74 65 6E 74 2D 4C 65 6E 67 74 68 3A 20 34 0D 0A
0D 0A
70 6F 6E 67
```

Method is `POST`, path `/submit`, `Content-Length: 4`, trailing body `70 6F 6E 67` = `pong`. Not `wxyz` (`77 78 79 7A`). Body `HELLO` did not become the exit code on either backend.

If Cranelift silently used C, the sidecar would be `"c"` and the sizes would match. They did not. If Cranelift still rejected `http_post` as `extern "C"`, compile would have been 1 with no exe (that was M31). Compile was 0 and the process exited 201.

---

## 4. Cranelift `http_post_byte` of `"Z"` (not crate-test `"K"` / 75)

Crate fixture is response body `"K"` (ASCII 75). This pass used body `"Z"` (ASCII 90) so a hardcoded 75, a status-as-exit-code 200, or a silent ignore of the response body would fail. Request body was `"pong"`, not crate-test `"wxyz"`.

Listener bound **127.0.0.1:58488**. Reply:

```
HTTP/1.1 200 OK
Content-Length: 1
Connection: close

Z
```

Temp source `%TEMP%\sting-m32-verify\http_post_byte_z_clif.sting` (86 bytes):

```
fn main() -> i32 { return http_post_byte("127.0.0.1", 58488, "/submit", "pong", 0); }
```

```
sting --backend=cranelift http_post_byte_z_clif.sting -o %TEMP%\sting-m32-verify\http_post_byte_z_clif.exe
```

- Bind address: **127.0.0.1:58488**
- Peer: **127.0.0.1:58489**
- Compiler process exit: **0**
- Exe produced: **yes** (168960 bytes)
- Sidecar `"backend": "cranelift"`
- Process exit: **90**
- Run stdout/stderr: empty

Server first line: `POST /submit HTTP/1.1`. Same `Host` / `Connection: close` / `Content-Length: 4` / body `pong` shape.

90 is `Z`, the first response-body byte. Not 75 (`K`). Not 200. The builtin is not hardcoded to the crate-test byte.

---

## 5. Cranelift `trait_answer` reject

```
sting --backend=cranelift examples\trait_answer.sting -o %TEMP%\sting-m32-verify\trait_answer_clif.exe
```

- Compiler process exit: **1**
- Exe produced: **no** (no `trait_answer_clif.exe`, no sidecar)
- Compile stdout: empty
- Compile stderr (exact, LF, 186 bytes):

```
error: cranelift backend does not yet support generic functions
 --> C:\Users\Crusher\Desktop\Sting\examples\trait_answer.sting:15:1
  15 | fn through<T: Answer>(x: T) -> i32 {
      | ^
```

The first unsupported item in that file is `fn through<T: Answer>`. If Cranelift silently used C, this would have written an exe (C `trait_answer` exits 11). It did not. HTTP POST in the subset did not accidentally enable traits.

---

## 6. Cranelift `return_42`

```
sting --backend=cranelift examples\return_42.sting -o %TEMP%\sting-m32-verify\return42_clif.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (125952 bytes), sidecar `"backend": "cranelift"`
- Process exit: **42** (`System.Diagnostics.Process.ExitCode` 42)

C remains the default. The Cranelift HTTP POST exe is 168960 bytes (HTTP runtime object linked). The Cranelift `return_42` exe is 125952 bytes (no HTTP object). Size difference is consistent with linking `http_rt.c` only when HTTP is used.

---

## 7. Git

```
$ git log -1 --oneline
3aa56e0 Add Cranelift http_post and http_post_byte.
```

Full hash `3aa56e0500f8588b1fcb8d682ac08106474b16be`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found except this file.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 256 passed | **256 passed** as claimed |
| local `http_post` 201 on both backends | **Reproduced.** C **201**, Cranelift **201**. Reply body `HELLO`. Sidecars `c` / `cranelift`. Different SHA-256 |
| Unique request body other than `"wxyz"` | **Reproduced.** Cranelift POST body **`pong`**, `Content-Length: 4` |
| Unique response body byte other than `"K"` | **Reproduced.** Cranelift `http_post_byte` `"Z"` index 0 exited **90**, not 75 |
| Cranelift `return_42` exits 42 | **Reproduced.** Independent compile+run exited **42** |
| `trait_answer` cranelift: exit 1, no exe | **Reproduced.** Exit **1**. No exe. Diagnostic names `generic functions` |
| git `3aa56e0` | **Match** |

Passing programs ran. Unique request body was not the crate-test `"wxyz"`. Unique response byte was not the crate-test `"K"`. Traits still rejected with no exe. **Verified.**

---

## Defects

None that fail the stated operational claims (256, C/Cranelift `http_post` 201/201, Cranelift POST of `pong` with `Content-Length: 4`, Cranelift `"Z"` → 90, Cranelift 42, trait reject, git).

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. This cargo run compiled the test profile in 0.31s (already built). Wall clock 115 s is `--jobs 1` serial integration tests (M12 8.92s, M6 8.71s, M5 7.82s, M31 7.02s, M32 2.73s).
4. Crate tests cover Cranelift/C `http_post` of `"wxyz"` and `http_post_byte` of `"K"`, plus Cranelift reject of `http_get_header`. This pass independently re-ran unique localhost `http_post` 201 on both backends with `"pong"`, Cranelift `http_post_byte` of `"Z"`, Cranelift 42, and Cranelift trait reject. It did not independently re-run the header-reject crate fixture.
5. Cranelift remains incomplete: no methods / extra headers / spawn / traits. That is the documented subset, not a silent C path. `http_post` / `http_post_byte` are now in the subset; traits are the explicit remaining reject in this slice.
6. Cranelift HTTP POST / `http_post_byte` exes are 168960 bytes. Cranelift `return_42` is 125952. C HTTP POST is 151040. Size difference is not a claim failure. Cranelift links `http_rt.c` when the source uses HTTP.
7. `trait_answer` is rejected as `generic functions` (the first unsupported item), not as `traits`. The compile still exits 1 with no exe.
8. Independent run exit codes were read from `System.Diagnostics.Process.ExitCode`.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m32-verify\:
# bind 127.0.0.1, reply 201 + HELLO, compile+run http_post(..., "pong")            (C exit 201)
# bind 127.0.0.1, reply 201 + HELLO, compile+run --backend=cranelift               (Cranelift exit 201; captured POST /submit, Content-Length: 4, body pong)
# bind 127.0.0.1, reply body Z, cranelift http_post_byte(..., "pong", 0)           (Cranelift exit 90)
# compile examples\trait_answer.sting --backend=cranelift                         (exit 1; no exe)
# compile+run examples\return_42.sting --backend=cranelift                        (Cranelift exit 42)
```

No other hosts were contacted. No commit.
