# HTTP GET independent verification

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `3a6264e` (`3a6264e245be4c695f88b43f571c4dea3e7cee03`) `Add HTTP/1.1 GET builtin that returns the numeric status code.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** `http_get(host, port, path) -> i32` returns the HTTP/1.1 status code. Localhost 200 and 404 ran. Garbage reply and connection refused exit **1**, not 200. The server saw `GET / HTTP/1.1`. No TLS. No response-body API. Tests: **125** passed. This is still the bounded M12 slice, not `std.net`.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 125 passed | **125 passed, 0 failed, 0 ignored** |
| `http_get` to a local 200 server returns status 200 | **exit 200** (unique temp program; listener 127.0.0.1:65261; peer 127.0.0.1:65262) |
| a 404 server returns 404 | **exit 404** (path `/missing`; listener 127.0.0.1:65263; peer 127.0.0.1:65264) |
| garbage reply exits 1, not 200 | **exit 1**; stderr `error: not an HTTP response`; not 200 |
| connection refused exits 1, not 200 | **exit 1**; stderr `error: connection refused`; not 200 |
| request is `GET / HTTP/1.1` | **Confirmed on the wire.** First line `GET / HTTP/1.1`; hex starts `47 45 54 20 2f 20 48 54 54 50 2f 31 2e 31 0d 0a` |
| git `3a6264e` | `git log -1 --oneline` is exactly that commit |
| no TLS | **Confirmed.** No SSL/TLS APIs in `compiler/src`. Link is `ws2_32.lib` only. Helper is raw TCP |
| no response body | **Confirmed.** Builtin returns `i32` status only. 200 reply included body `HELLO`; process exit was still **200**, not 72 |

Verified because the 200 and 404 programs ran **and** garbage / refused both reproduced independently, the listener captured the GET line, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `compiler/src/codegen.rs` (`http_get`, `sting_tcp_connect`), `compiler/src/check.rs` (`register_builtins`), `compiler/src/link.rs` (`ws2_32.lib`), `compiler/tests/m12.rs`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited.

Builtin signature (`compiler/src/check.rs`):

```
"http_get",
vec![Ty::Str, Ty::I32, Ty::Str],
vec!["host".into(), "port".into(), "path".into()],
```

Return type `i32`. There is no body-out parameter and no string result.

Emitted request (`compiler/src/codegen.rs`):

```
nreq = snprintf(
    req,
    sizeof(req),
    "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n\r\n",
    path,
    host,
    port
);
```

Connect is the existing `sting_tcp_connect`: `inet_pton(AF_INET, host, …)` then `socket` / `connect`. Empty host, invalid host, and failed `connect` `exit(1)`. There is no `SSL_*`, Schannel, `WinHttp`, `WinINet`, `getaddrinfo`, or `gethostbyname` in `compiler/src`. `link.rs` passes `ws2_32.lib` only.

Status parse: recv until the first `\r\n` (or 511 bytes). Require `HTTP/1.` + digit + space + three digits. Return that integer. Short or non-matching bytes print `error: not an HTTP response` and `exit(1)`. The helper never copies a body into the return value.

A crate test (`codegen::tests::builtins_emit_runtime_helpers`) asserts the emitted C contains `http_get(` and `GET %s HTTP/1.1`.

There is no `examples/http_get.sting`. Independent programs were written under `%TEMP%\sting-http-get-verify\`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.08s (crate already built). Wall clock for the run was ~31 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **51** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m12.rs` | **15** | 0 | 0 |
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

**Total: 125 passed, 0 failed.** Matches 51 + 15 + 4 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M12 tests (15): `file_byte_reads_temp_file`, `missing_file_is_runtime_error`, `tcp_ask_localhost_roundtrip`, `tcp_connection_refused_is_runtime_error`, `tcp_empty_host_is_runtime_error`, `tcp_invalid_host_is_runtime_error`, `tcp_two_arg_form_is_sting_error`, `http_get_local_200`, `http_get_local_404`, `http_non_http_response_is_error`, `http_connection_refused_is_runtime_error`, `thread_val_exits_9`, `spawn_keyword_is_rejected`, `string_as_i32_is_sting_error`, `existing_examples_still_run`. Finished in 6.70s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the HTTP claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Localhost `http_get("127.0.0.1", port, "/")` exits 200

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-http-get-verify\`.

Listener bound **127.0.0.1:0** (ephemeral port **65261**). Reply was HTTP/1.1 200 **with a 5-byte body** `HELLO`, so a body-as-exit-code implementation would not return 200.

Temp source `%TEMP%\sting-http-get-verify\http_200.sting`:

```
fn main() -> i32 { return http_get("127.0.0.1", 65261, "/"); }
```

- Bind address: **127.0.0.1:65261**
- Peer: **127.0.0.1:65262**
- Compiler process exit: **0**
- Exe produced: **yes** (147456 bytes)
- Compile stdout/stderr: empty
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF):

```
GET / HTTP/1.1
Host: 127.0.0.1:65261
Connection: close

```

Request hex (first 16 bytes): `47 45 54 20 2f 20 48 54 54 50 2f 31 2e 31 0d 0a` = `GET / HTTP/1.1\r\n`.

Matches the claimed 200 and the claimed request line. Body `HELLO` did not become the exit code.

---

## 4. Localhost 404

Listener **127.0.0.1:65263**. Reply `HTTP/1.1 404 Not Found` with `Content-Length: 0`. Path `/missing`.

Temp source:

```
fn main() -> i32 { return http_get("127.0.0.1", 65263, "/missing"); }
```

- Bind address: **127.0.0.1:65263**
- Peer: **127.0.0.1:65264**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **404**
- Run stdout/stderr: empty

Server first line: `GET /missing HTTP/1.1`. Same `Host` / `Connection: close` shape as the 200 case.

Matches the claimed 404.

---

## 5. Garbage reply and connection refused (exit 1, not 200)

### Garbage reply

Listener **127.0.0.1:65265**. Reply bytes `not-an-http-reply!!` (19 bytes, not the short-read `< 12` path used by the crate test's `"hello"`).

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: not an HTTP response
```

Not 200. Server still saw `GET / HTTP/1.1`.

### Connection refused

Bound `127.0.0.1:0`, recorded port **65267**, dropped the listener, then compiled and ran `http_get("127.0.0.1", 65267, "/")`. Still localhost only.

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: connection refused
```

Not 200.

---

## 6. Git

```
$ git log -1 --oneline
3a6264e Add HTTP/1.1 GET builtin that returns the numeric status code.
```

Full hash `3a6264e245be4c695f88b43f571c4dea3e7cee03`. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 125 passed | **125 passed** as claimed |
| localhost `http_get` 200 | **Reproduced** (exit 200; peer 127.0.0.1) |
| localhost `http_get` 404 | **Reproduced** (exit 404) |
| garbage reply exits 1, not 200 | **Reproduced** (`error: not an HTTP response`) |
| connection refused exits 1, not 200 | **Reproduced** (`error: connection refused`) |
| request is `GET / HTTP/1.1` | **Reproduced** (captured on 127.0.0.1 listener) |
| no TLS | **Reproduced** (source + `ws2_32.lib` only) |
| no response body | **Reproduced** (`i32` status; body `HELLO` ignored) |
| git `3a6264e` | **Match** |

Passing programs ran. Failure modes reproduced. Wire request matched. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary.
3. No `examples/http_get.sting`. The HTTP claim is the localhost roundtrip, reproduced independently.
4. Crate tests `http_non_http_response_is_error` and `http_connection_refused_is_runtime_error` assert `code != 0` and `code != 200`, not `code == 1`. The helper does `exit(1)`. This independent run measured **1** in both cases.
5. Crate garbage fixture is `b"hello"` (5 bytes, `got < 12` path). This pass used a 19-byte non-HTTP reply so the `HTTP/1.x` check also fired. Same exit 1.
6. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock lives in the generated helper, not in Sting source.
7. Host must be dotted IPv4. Names, IPv6, DNS, TLS, HTTP/2, cookies, redirects, and a body API are out of scope for this slice.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-http-get-verify\:
# bind 127.0.0.1:0, compile+run http_get("127.0.0.1", port, "/") (exit 200; captured GET / HTTP/1.1)
# bind 127.0.0.1:0, compile+run http_get(..., "/missing") (exit 404)
# bind 127.0.0.1:0, non-HTTP reply, compile+run http_get (exit 1, not an HTTP response)
# drop localhost listener, compile+run http_get (exit 1, connection refused)
```

No other hosts were contacted. No commit.
