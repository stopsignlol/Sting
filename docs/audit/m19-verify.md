# M19 independent verification (`http_post_byte`)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `b63ec3a` (`b63ec3a09ff2e0f410c481f96292ecdd7c5b0169`) `Add http_post_byte to read one byte from a POST response body.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** Tests: **187** passed. Local POST whose response body is `"OK"`: index 0 exits **79** (`O`), index 1 exits **75** (`K`). Index 2 (past the 2-byte body) exits **1**, not 0. `http_post` still **201**. `http_get` still **200**. `return_42` still **42**.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 187 passed | **187 passed, 0 failed, 0 ignored** |
| local POST, response body `OK`, index 0 exits 79 | **exit 79** (unique temp program; POST body `"xyz"` not `"ping"`; listener 127.0.0.1:54231; peer 127.0.0.1:54232) |
| index 1 is 75 (`K`) | **exit 75** (listener 127.0.0.1:54233; peer 127.0.0.1:54234). Crate tests do not cover index 1 |
| index 2 past the body exits 1, not 0 | **exit 1**; stderr `error: http body index out of range`; not 0 |
| `http_post` still 201 | **exit 201** (unique body `"pong"`; listener 127.0.0.1:54237; peer 127.0.0.1:54238) |
| `http_get` still 200 | **exit 200** (listener 127.0.0.1:54239; peer 127.0.0.1:54240) |
| `return_42` still 42 | **42** |
| git `b63ec3a` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, index 0 and index 1 both ran against a live `"OK"` body on 127.0.0.1, an index past the body reproduced as exit 1, `http_post` / `http_get` / `return_42` still ran, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `examples/return_42.sting`, `compiler/tests/m19.rs`, `compiler/src/check.rs` (`register_builtins`, `http_post_byte`), `compiler/src/codegen.rs` (`sting_http_exchange`, `http_post`, `http_post_byte`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Builtin signature (`compiler/src/check.rs`):

```
"http_post_byte",
vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str, Ty::I32],
vec!["host".into(), "port".into(), "path".into(), "body".into(), "index".into()],
```

Return type `i32`.

`http_post_byte` calls the shared helper `sting_http_exchange` with method `POST` and the request body, then:

```
if (index < 0 || index >= body_len) {
    fprintf(stderr, "error: http body index out of range\n");
    exit(1);
}
return (int32_t)(unsigned char)body[index];
```

Status is discarded (`(void)status`). Body length is bytes after `\r\n\r\n`, truncated to `Content-Length` when that header is present and smaller than the received tail. There is no chunked decoder.

Emitted POST (`compiler/src/codegen.rs`, shared with `http_post`):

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

Body bytes are a second `send` of `strlen(body)` after the headers. Empty/invalid path, failed send, short reply, or a non-`HTTP/1.x ddd` first line `exit(1)`. There is no `SSL_*`, Schannel, `WinHttp`, or `WinINet` in `compiler/src`. Link is still `ws2_32.lib`.

A crate test (`codegen::tests::builtins_emit_runtime_helpers`) asserts the emitted C contains `http_post_byte(`.

There is no `examples/http_post_byte.sting`. Independent programs were written under `%TEMP%\sting-m19-verify\`.

This is **not** chunked POST, custom headers, cookies, redirects, multipart, TLS, or HTTP/2.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.09s (crate already built). Wall clock for the run was ~48.0 s. Actual counts:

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
| integration `tests/m19.rs` | **5** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 187 passed, 0 failed.** Matches 66 + 4 + 18 + 10 + 7 + 5 + 7 + 5 + 5 + 5 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M19 tests (5): `return_42_still_exits_42`, `http_post_byte_ok_index_0_exits_79`, `http_post_byte_past_body_exits_1`, `http_post_still_returns_status`, `http_get_local_200_still_works`. Finished in 2.27s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Unique local POST, response body `"OK"`, index 0 and index 1

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m19-verify\`.

Reply on each listener: `HTTP/1.1 201 Created` with `Content-Length: 2` and body `"OK"`. Request body is `"xyz"` (ASCII 3 bytes), path `/m19`, not the crate-test `"ping"` / `/submit`. A hardcoded-79-without-a-request or hardcoded-`ping` implementation would not match the captured body. Index 1 is not in `compiler/tests/m19.rs`.

### Index 0 (`O` = 79)

Temp source `%TEMP%\sting-m19-verify\post_byte_0.sting`:

```
fn main() -> i32 {
    return http_post_byte("127.0.0.1", 54231, "/m19", "xyz", 0);
}
```

```
sting post_byte_0.sting -o %TEMP%\sting-m19-verify\post_byte_0.exe
```

- Bind address: **127.0.0.1:54231**
- Peer: **127.0.0.1:54232**
- Compiler process exit: **0**
- Exe produced: **yes** (148480 bytes)
- Compile stdout/stderr: empty
- Process exit: **79**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF), 86 bytes:

```
POST /m19 HTTP/1.1
Host: 127.0.0.1:54231
Connection: close
Content-Length: 3

xyz
```

Request hex:

```
50 4f 53 54 20 2f 6d 31 39 20 48 54 54 50 2f 31 2e 31 0d 0a
48 6f 73 74 3a 20 31 32 37 2e 30 2e 30 2e 31 3a 35 34 32 33 31 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
43 6f 6e 74 65 6e 74 2d 4c 65 6e 67 74 68 3a 20 33 0d 0a
0d 0a
78 79 7a
```

First line starts `50 4f 53 54 20 2f 6d 31 39` = `POST /m19`. Trailing body `78 79 7a` = `xyz`, not `ping`.

### Index 1 (`K` = 75)

Temp source `%TEMP%\sting-m19-verify\post_byte_1.sting`:

```
fn main() -> i32 {
    return http_post_byte("127.0.0.1", 54233, "/m19", "xyz", 1);
}
```

- Bind address: **127.0.0.1:54233**
- Peer: **127.0.0.1:54234**
- Compiler process exit: **0**
- Exe produced: **yes** (148480 bytes)
- Compile stdout/stderr: empty
- Process exit: **75**
- Run stdout/stderr: empty
- Captured request: same shape as index 0 (`POST /m19`, `Content-Length: 3`, body `xyz`) against a fresh `"OK"` reply

Confirmed on the wire for both index 0 and 1:

| Field | Observed |
|---|---|
| method | **POST** |
| path | **/m19** |
| Content-Length | **3** |
| request body | **xyz** |
| response body | **OK** (2 bytes) |
| index 0 exit | **79** (`O`) |
| index 1 exit | **75** (`K`) |

Matches the claimed 79 and the requested 75. Request body is not hardcoded to `"ping"`. Index 1 is not a crate-test echo.

---

## 4. Index past the body exits 1, not 0

Listener **127.0.0.1:54235**. Same `"OK"` 2-byte body. Index **2** is past `body_len`.

Temp source:

```
fn main() -> i32 {
    return http_post_byte("127.0.0.1", 54235, "/m19", "xyz", 2);
}
```

- Bind address: **127.0.0.1:54235**
- Peer: **127.0.0.1:54236**
- Compiler process exit: **0**
- Exe produced: **yes** (148480 bytes)
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: http body index out of range
```

Not 0. Not 79. Not 75. Server still saw `POST /m19 HTTP/1.1` with `Content-Length: 3` and body `xyz`. The POST succeeded; the out-of-range index is what exited 1.

---

## 5. `http_post` still 201, `http_get` still 200, `return_42` still 42

### POST status

Listener **127.0.0.1:54237**. Reply `HTTP/1.1 201 Created` with `Content-Length: 0`. Body `"pong"` (not crate-test `"ping"`), path `/submit`.

Temp source:

```
fn main() -> i32 {
    return http_post("127.0.0.1", 54237, "/submit", "pong");
}
```

- Bind address: **127.0.0.1:54237**
- Peer: **127.0.0.1:54238**
- Compiler process exit: **0**
- Exe produced: **yes** (148480 bytes)
- Process exit: **201**
- Run stdout/stderr: empty

Server captured request (90 bytes):

```
POST /submit HTTP/1.1
Host: 127.0.0.1:54237
Connection: close
Content-Length: 4

pong
```

Trailing body hex `70 6f 6e 67` = `pong`, not `ping`. `http_post_byte` did not break `http_post`.

### GET

Listener **127.0.0.1:54239**. Reply `HTTP/1.1 200 OK` with `Content-Length: 0`.

Temp source:

```
fn main() -> i32 { return http_get("127.0.0.1", 54239, "/"); }
```

- Bind address: **127.0.0.1:54239**
- Peer: **127.0.0.1:54240**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (60 bytes):

```
GET / HTTP/1.1
Host: 127.0.0.1:54239
Connection: close

```

Matches the claimed GET 200. POST-byte did not break GET.

### `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m19-verify\return_42_example.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 6. Git

```
$ git log -1 --oneline
b63ec3a Add http_post_byte to read one byte from a POST response body.
```

Full hash `b63ec3a09ff2e0f410c481f96292ecdd7c5b0169`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 187 passed | **187 passed** as claimed |
| local POST, body `"OK"`, index 0 exits 79 | **Reproduced** with request body `"xyz"` (exit 79; peer 127.0.0.1) |
| index 1 exits 75 | **Reproduced** (crate tests do not cover this) |
| index 2 past body exits 1, not 0 | **Reproduced** (`error: http body index out of range`) |
| `http_post` still 201 | **Reproduced** with body `"pong"` |
| `http_get` still 200 | **Reproduced** |
| `return_42` exits 42 | **Reproduced** |
| git `b63ec3a` | **Match** |

Passing programs ran. Out-of-range index reproduced. Unique POST used a different request body and path than the crate test. Index 1 was measured independently. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. No `examples/http_post_byte.sting`. The POST-byte claim is the localhost roundtrip, reproduced independently.
4. Crate tests cover index 0 (79) and index 2 (1). They do not cover index 1. This pass measured **75** for index 1 against the same `"OK"` body.
5. Crate POST fixture is `"ping"` / `/submit`. This pass posted `"xyz"` / `/m19` so the request is not hardcoded to `"ping"`. Captured trailing bytes were `78 79 7a`, not `70 69 6e 67`.
6. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock and the HTTP parse live in the generated helper, not in Sting source. Status from the POST is discarded by `http_post_byte`; only one body byte is returned.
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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m19-verify\:
# bind 127.0.0.1:0, reply body OK, compile+run http_post_byte(..., "/m19", "xyz", 0) (exit 79)
# bind 127.0.0.1:0, reply body OK, compile+run http_post_byte(..., "/m19", "xyz", 1) (exit 75)
# bind 127.0.0.1:0, reply body OK, compile+run http_post_byte(..., "/m19", "xyz", 2) (exit 1, http body index out of range)
# bind 127.0.0.1:0, compile+run http_post(..., "/submit", "pong") (exit 201)
# bind 127.0.0.1:0, compile+run http_get(..., "/") (exit 200)
# compile+run examples\return_42.sting (exit 42)
```

No other hosts were contacted. No commit.
