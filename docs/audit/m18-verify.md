# M18 independent verification (`http_post`)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `28b0ce0` (`28b0ce0698e94db277c0f5983805d5ca3e1c87a5`) `Add http_post with Content-Length and a local POST test.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** Tests: **182** passed. Unique local POST of `"pong"` to `/submit` exits **201**. Server saw method `POST`, path `/submit`, `Content-Length: 4`, body `pong`. Local GET still **200**. `return_42` still **42**. Non-HTTP reply and connection refused both exit **1**, not 201.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 182 passed | **182 passed, 0 failed, 0 ignored** |
| local POST of ping to `/submit` exits 201 | **Covered by `http_post_local_201_observes_method_and_body`.** Independent program posted `"pong"` (not `"ping"`) and exited **201** |
| server saw POST `/submit`, Content-Length: 4, body ping | **Independent wire capture:** `POST /submit HTTP/1.1`, `Content-Length: 4`, body `pong` (not `ping`) |
| local GET still 200 | **exit 200** (unique temp program; listener 127.0.0.1:54065; peer 127.0.0.1:54066) |
| `return_42` still 42 | **42** |
| non-HTTP reply exits 1, not 201 | **exit 1**; stderr `error: not an HTTP response`; not 201 |
| connection refused exits 1, not 201 | **exit 1**; stderr `error: connection refused`; not 201 |
| git `28b0ce0` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, a unique non-fixture POST body was observed on a live 127.0.0.1 listener, GET and `return_42` still ran, and both failure modes reproduced as exit 1.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `examples/return_42.sting`, `compiler/tests/m18.rs`, `compiler/src/check.rs` (`register_builtins`, `http_post`), `compiler/src/codegen.rs` (`sting_http_exchange`, `http_post`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Builtin signature (`compiler/src/check.rs`):

```
"http_post",
vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str],
vec!["host".into(), "port".into(), "path".into(), "body".into()],
```

Return type `i32`.

Emitted POST (`compiler/src/codegen.rs`):

```
nreq = snprintf(
    req,
    sizeof(req),
    "POST %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %u\r\n\r\n",
    path,
    host,
    port,
    blen
);
```

Body bytes are a second `send` of `strlen(body)` after the headers. `http_post` then returns the parsed status integer. Empty/invalid path, failed send, short reply, or a non-`HTTP/1.x ddd` first line `exit(1)`. There is no `SSL_*`, Schannel, `WinHttp`, or `WinINet` in `compiler/src`. Link is still `ws2_32.lib`.

A crate test (`codegen::tests::builtins_emit_runtime_helpers`) asserts the emitted C contains `http_post(`.

There is no `examples/http_post.sting`. Independent programs were written under `%TEMP%\sting-m18-verify\`.

This is **not** chunked POST, custom headers, cookies, redirects, multipart, TLS, or HTTP/2.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.08s (crate already built). Wall clock for the run was ~47.6 s. Actual counts:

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
| integration `tests/m18.rs` | **5** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 182 passed, 0 failed.** Matches 66 + 4 + 18 + 10 + 7 + 5 + 7 + 5 + 5 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M18 tests (5): `return_42_still_exits_42`, `http_get_local_200_still_works`, `http_post_local_201_observes_method_and_body`, `http_post_non_http_reply_exits_nonzero`, `http_post_connection_refused_exits_nonzero`. Finished in 5.08s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Unique local POST `"pong"` exits 201

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m18-verify\`.

Listener bound **127.0.0.1:0** (ephemeral port **54062**). Reply was `HTTP/1.1 201 Created` with `Content-Length: 0`. Body is `"pong"` (ASCII 4 bytes), not the crate-test `"ping"`. A hardcoded-`ping` or hardcoded-201-without-a-request implementation would not match the captured body.

Temp source `%TEMP%\sting-m18-verify\post_pong.sting`:

```
fn main() -> i32 {
    return http_post("127.0.0.1", 54062, "/submit", "pong");
}
```

```
sting post_pong.sting -o %TEMP%\sting-m18-verify\post_pong.exe
```

- Bind address: **127.0.0.1:54062**
- Peer: **127.0.0.1:54063**
- Compiler process exit: **0**
- Exe produced: **yes** (148480 bytes)
- Compile stdout/stderr: empty
- Process exit: **201**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF), 90 bytes:

```
POST /submit HTTP/1.1
Host: 127.0.0.1:54062
Connection: close
Content-Length: 4

pong
```

Request hex:

```
50 4f 53 54 20 2f 73 75 62 6d 69 74 20 48 54 54 50 2f 31 2e 31 0d 0a
48 6f 73 74 3a 20 31 32 37 2e 30 2e 30 2e 31 3a 35 34 30 36 32 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
43 6f 6e 74 65 6e 74 2d 4c 65 6e 67 74 68 3a 20 34 0d 0a
0d 0a
70 6f 6e 67
```

First line starts `50 4f 53 54 20 2f 73 75 62 6d 69 74` = `POST /submit`. Trailing body `70 6f 6e 67` = `pong`, not `ping`.

Confirmed on the wire:

| Field | Observed |
|---|---|
| method | **POST** |
| path | **/submit** |
| Content-Length | **4** |
| body | **pong** |

Matches the claimed 201 and the claimed request shape. Body is not hardcoded to `"ping"`.

---

## 4. Local GET still 200, and `return_42` still 42

### GET

Listener **127.0.0.1:54065**. Reply `HTTP/1.1 200 OK` with `Content-Length: 0`.

Temp source:

```
fn main() -> i32 { return http_get("127.0.0.1", 54065, "/"); }
```

- Bind address: **127.0.0.1:54065**
- Peer: **127.0.0.1:54066**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (60 bytes):

```
GET / HTTP/1.1
Host: 127.0.0.1:54065
Connection: close

```

Matches the claimed GET 200. POST did not break GET.

### `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m18-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 5. Non-HTTP reply and connection refused (exit 1, not 201)

### Non-HTTP reply

Listener **127.0.0.1:54067**. Reply bytes `not-an-http-reply!!` (19 bytes). Body `"x"`, path `/`.

- Bind address: **127.0.0.1:54067**
- Peer: **127.0.0.1:54068**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: not an HTTP response
```

Not 201. Not 200. Server still saw `POST / HTTP/1.1` with `Content-Length: 1` and body `x`.

### Connection refused

Bound `127.0.0.1:0`, recorded port **54069**, dropped the listener, then compiled and ran `http_post("127.0.0.1", 54069, "/", "x")`. Still localhost only.

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: connection refused
```

Not 201. Not 200.

---

## 6. Git

```
$ git log -1 --oneline
28b0ce0 Add http_post with Content-Length and a local POST test.
```

Full hash `28b0ce0698e94db277c0f5983805d5ca3e1c87a5`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 182 passed | **182 passed** as claimed |
| local POST `/submit` exits 201 | **Reproduced** with body `"pong"` (exit 201; peer 127.0.0.1) |
| server saw POST `/submit`, Content-Length 4, body | **Reproduced** (`pong`, not the fixture `ping`) |
| local GET still 200 | **Reproduced** |
| `return_42` exits 42 | **Reproduced** |
| non-HTTP reply exits 1, not 201 | **Reproduced** (`error: not an HTTP response`) |
| connection refused exits 1, not 201 | **Reproduced** (`error: connection refused`) |
| git `28b0ce0` | **Match** |

Passing programs ran. Failure modes reproduced. Unique POST used a different body than the crate test. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. No `examples/http_post.sting`. The POST claim is the localhost roundtrip, reproduced independently.
4. Crate tests `http_post_non_http_reply_exits_nonzero` and `http_post_connection_refused_exits_nonzero` assert `code != 0` and `code != 200`, not `code == 1`. The helper does `exit(1)`. This independent run measured **1** in both cases, and neither was 201.
5. Crate POST fixture is `"ping"`. This pass posted `"pong"` so the body is not hardcoded to `"ping"`. Both are 4 bytes; the captured bytes were `70 6f 6e 67`, not `70 69 6e 67`.
6. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock and the HTTP parse live in the generated helper, not in Sting source.
7. POST sends no `Content-Type`. Host must be dotted IPv4 (or the existing M13 hostname path). Chunked POST, custom headers, cookies, redirects, multipart, TLS, and HTTP/2 are out of scope for this slice.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m18-verify\:
# bind 127.0.0.1:0, compile+run http_post(..., "/submit", "pong") (exit 201; captured POST /submit, Content-Length: 4, body pong)
# bind 127.0.0.1:0, compile+run http_get(..., "/") (exit 200)
# compile+run examples\return_42.sting (exit 42)
# bind 127.0.0.1:0, non-HTTP reply, compile+run http_post (exit 1, not an HTTP response)
# drop localhost listener, compile+run http_post (exit 1, connection refused)
```

No other hosts were contacted. No commit.
