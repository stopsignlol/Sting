# HTTP body-byte independent verification

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `fc8b602` (`fc8b602f9c3e0f33e2175e39411aeb7ef77de162`) `Add http_get_byte to read one HTTP/1.1 body byte by index.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** `http_get_byte(host, port, path, index) -> i32` returns one body byte from the same HTTP/1.1 GET as `http_get`. Local body `Hi!` index 0 exits **72** (`H`). Index 1 exits **105** (`i`). Index 3 (past the 3-byte body) exits **1**, not 0. Empty body index 0 exits **1**. Tests: **128** passed. This is still the bounded M12 slice, not `std.net`, and not chunked/TLS.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 128 passed | **128 passed, 0 failed, 0 ignored** |
| local body `Hi!` index 0 exits 72 (`H`) | **exit 72** (unique temp program; listener 127.0.0.1:65349; peer 127.0.0.1:65350) |
| index 1 is 105 (`i`) | **exit 105** (listener 127.0.0.1:65351; peer 127.0.0.1:65352) |
| index past the body exits 1, not 0 | **exit 1**; stderr `error: http body index out of range`; not 0 |
| empty body exits 1 | **exit 1**; stderr `error: http body index out of range`; not 0 and not 200 |
| git `fc8b602` | `git log -1 --oneline` is exactly that commit |

Verified because index 0 and index 1 both ran against a live `Hi!` body **and** out-of-range plus empty-body both reproduced independently as exit 1, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `compiler/src/codegen.rs` (`sting_http_exchange`, `http_get`, `http_get_byte`), `compiler/src/check.rs` (`register_builtins`), `compiler/tests/m12.rs`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited.

Builtin signature (`compiler/src/check.rs`):

```
"http_get_byte",
vec![Ty::Str, Ty::I32, Ty::Str, Ty::I32],
vec!["host".into(), "port".into(), "path".into(), "index".into()],
```

Return type `i32`.

`http_get_byte` calls the shared helper `sting_http_exchange`, then:

```
if (index < 0 || index >= body_len) {
    fprintf(stderr, "error: http body index out of range\n");
    exit(1);
}
return (int32_t)(unsigned char)body[index];
```

Body length is bytes after `\r\n\r\n`, truncated to `Content-Length` when that header is present and smaller than the received tail. There is no chunked decoder. Status is discarded (`(void)status`).

A crate test (`codegen::tests::builtins_emit_runtime_helpers`) asserts the emitted C contains `http_get_byte(`. There is no `SSL_*`, Schannel, `WinHttp`, or `WinINet` in `compiler/src`. Link is still `ws2_32.lib`.

There is no `examples/http_get_byte.sting`. Independent programs were written under `%TEMP%\sting-http-body-verify\`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.12s (crate already built). Wall clock for the run was ~31 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **51** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m12.rs` | **18** | 0 | 0 |
| integration `tests/m11.rs` | **4** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 128 passed, 0 failed.** Matches 51 + 18 + 4 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M12 tests (18) include `http_get_byte_reads_body`, `http_get_byte_past_body_is_error`, `http_get_byte_empty_body_is_error`. Finished in 7.21s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–5 re-ran the body-byte claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Localhost body `Hi!` — index 0 and index 1

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-http-body-verify\`.

Listener bound **127.0.0.1:0**. Reply was:

```
HTTP/1.1 200 OK
Content-Length: 3
Connection: close

Hi!
```

`Hi!` is three bytes: `H`=72, `i`=105, `!`=33. A status-as-exit-code implementation would return 200, not 72.

### Index 0

Temp source:

```
fn main() -> i32 { return http_get_byte("127.0.0.1", 65349, "/", 0); }
```

- Bind address: **127.0.0.1:65349**
- Peer: **127.0.0.1:65350**
- Compiler process exit: **0**
- Exe produced: **yes** (147968 bytes)
- Compile stdout/stderr: empty
- Process exit: **72**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF):

```
GET / HTTP/1.1
Host: 127.0.0.1:65349
Connection: close

```

Request hex (first 16 bytes): `47 45 54 20 2f 20 48 54 54 50 2f 31 2e 31 0d 0a` = `GET / HTTP/1.1\r\n`.

Matches the claimed 72 (`H`). Not 200.

### Index 1

Same body. Temp source used port **65351** and index **1**.

- Bind address: **127.0.0.1:65351**
- Peer: **127.0.0.1:65352**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **105**
- Run stdout/stderr: empty

Same `GET / HTTP/1.1` request shape. 105 is `i`, the second body byte. The builtin is not hardcoded to index 0 or to `'H'`.

---

## 4. Index past the body, and empty body (exit 1, not 0)

### Index 3 on body `Hi!` (length 3)

Same 200 reply with `Content-Length: 3` and body `Hi!`. Index **3** is one past the last valid index (2).

- Bind address: **127.0.0.1:65353**
- Peer: **127.0.0.1:65354**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: http body index out of range
```

Not 0. Not 72. Not 200. Server still saw `GET / HTTP/1.1`.

### Empty body, index 0

Listener **127.0.0.1:65355**. Reply `HTTP/1.1 200 OK` with `Content-Length: 0` and no body bytes.

- Bind address: **127.0.0.1:65355**
- Peer: **127.0.0.1:65356**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: http body index out of range
```

Not 0. Not 200. Empty body does not invent a byte.

---

## 5. Git

```
$ git log -1 --oneline
fc8b602 Add http_get_byte to read one HTTP/1.1 body byte by index.
```

Full hash `fc8b602f9c3e0f33e2175e39411aeb7ef77de162`. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 128 passed | **128 passed** as claimed |
| localhost `http_get_byte` body `Hi!` index 0 | **Reproduced** (exit 72; peer 127.0.0.1) |
| index 1 | **Reproduced** (exit 105) |
| index past the body exits 1, not 0 | **Reproduced** (`error: http body index out of range`) |
| empty body exits 1 | **Reproduced** (same message; not 0 / not 200) |
| git `fc8b602` | **Match** |

Passing programs ran. Failure modes reproduced. Index 1 was not the crate-test index. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary.
3. No `examples/http_get_byte.sting`. The body-byte claim is the localhost roundtrip, reproduced independently.
4. Crate tests `http_get_byte_past_body_is_error` and `http_get_byte_empty_body_is_error` assert `code != 0` (empty also `code != 200`), not `code == 1`. The helper does `exit(1)`. This independent run measured **1** in both cases.
5. Crate body fixture is index 0 only. This pass also ran index 1 (105) so the return is the indexed byte, not a constant `'H'`.
6. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock and the HTTP parse live in the generated helper, not in Sting source.
7. Body length follows `Content-Length` when present. No chunked decoding, TLS, HTTP/2, cookies, or redirects. That is the claimed bound.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-http-body-verify\:
# bind 127.0.0.1:0, body Hi!, compile+run http_get_byte(..., 0) (exit 72)
# bind 127.0.0.1:0, body Hi!, compile+run http_get_byte(..., 1) (exit 105)
# bind 127.0.0.1:0, body Hi!, compile+run http_get_byte(..., 3) (exit 1, out of range)
# bind 127.0.0.1:0, empty body, compile+run http_get_byte(..., 0) (exit 1, out of range)
```

No other hosts were contacted. No commit.
