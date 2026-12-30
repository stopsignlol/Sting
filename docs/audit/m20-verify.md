# M20 independent verification (`http_get_header` / `http_post_header`)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `77eb184` (`77eb184d75c76f60a01cebfa5da8ea584ae9c5b3`) `Add one extra GET/POST header and reject CR/LF injection.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** Tests: **193** passed. Local GET sending `X-Test: abc` (not the crate-test `X-Sting: yes`) exits **200**; the server saw the header line `X-Test: abc`. `http_get` still **200**. `http_post` still **201**. `return_42` still **42**.

CR/LF injection is recorded separately below. It is **not** a demonstrated runtime reject of a raw CR or LF byte in a header. The language cannot put those bytes in a string literal.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 193 passed | **193 passed, 0 failed, 0 ignored** |
| local GET with a custom header exits 200 and the server saw that header | **exit 200**; unique header **`X-Test: abc`** present as its own request line; listener 127.0.0.1:54374; peer 127.0.0.1:54375 |
| a header value with a newline is rejected | **Compile error**, but see injection section. Two-character `\n` is `string escapes are not in this compiler slice`. A **raw LF** or **raw CR** byte inside the quotes is `unterminated string literal`. Neither compiled. Neither reached `invalid http header`. |
| `http_get` still 200 | **exit 200** (path `/m20get`; listener 127.0.0.1:54376) |
| `http_post` still 201 | **exit 201** (path `/m20post`, body `"pong"`; listener 127.0.0.1:54378) |
| `return_42` still 42 | **42** |
| git `77eb184` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, a live GET on 127.0.0.1 used a **different** header than the crate test, that header line was present in the captured bytes, `http_get` / `http_post` / `return_42` still ran, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `examples/return_42.sting`, `compiler/tests/m20.rs`, `compiler/src/check.rs` (`register_builtins`, `http_get_header` / `http_post_header`), `compiler/src/codegen.rs` (`sting_http_exchange`, `sting_http_reject_crlf`, `http_get_header`), `compiler/src/lex.rs` (string literals). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Builtin signatures (`compiler/src/check.rs`):

```
"http_get_header",
vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str, Ty::Str],
vec!["host", "port", "path", "name", "value"],

"http_post_header",
vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str, Ty::Str, Ty::Str],
vec!["host", "port", "path", "body", "name", "value"],
```

Return type `i32` for both.

Generated GET with an extra header (`compiler/src/codegen.rs`):

```
nreq = snprintf(
    req,
    sizeof(req),
    "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n%s: %s\r\n\r\n",
    path,
    host,
    port,
    hdr_name,
    hdr_value
);
```

Before that, if `hdr_name` is set:

```
sting_http_reject_crlf(hdr_name, "header");
sting_http_reject_crlf(hdr_value, "header");
```

`sting_http_reject_crlf` is `strchr` for `'\r'` or `'\n'`, then `error: invalid http header` and `exit(1)`. That is a **runtime** check on the C `char const*` after the program is already compiled and running.

Lexer (`compiler/src/lex.rs`): inside `"..."`,

- a real `'\n'` or `'\r'` is `unterminated string literal`
- a `'\\'` is `unsupported syntax: string escapes are not in this compiler slice`

There are no string escapes in this slice, and there is no other `str` constructor that this pass found besides string literals. So a Sting program cannot put a CR or LF byte into a `str` value that would reach `sting_http_reject_crlf`.

The crate test `header_value_with_newline_is_rejected` compiles `"yes\\nno"` (backslash + `n` in the source). It accepts stderr containing **either** `string escapes` **or** `invalid http header`. That is the two-character escape, not a raw CR/LF byte.

This is **not** multiple custom headers, cookies, redirects, chunked, TLS, or HTTP/2.

Independent programs were written under `%TEMP%\sting-m20-verify\`. There is no `examples/http_get_header.sting`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.11s (crate already built). Wall clock for the run was ~52.0 s. Actual counts:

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
| integration `tests/m20.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 193 passed, 0 failed.** Matches 66 + 4 + 18 + 10 + 7 + 5 + 7 + 5 + 5 + 5 + 6 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M20 tests (6): `header_value_with_newline_is_rejected`, `http_get_header_x_sting_yes_is_observed`, `http_post_header_x_sting_yes_is_observed`, `http_post_without_extra_header_still_201`, `http_get_without_extra_header_still_200`, `return_42_still_exits_42`. Finished in 2.31s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Unique local GET, header `X-Test: abc`

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m20-verify\`.

Reply on the listener: `HTTP/1.1 200 OK` with `Content-Length: 0`. Header name/value are **`X-Test` / `abc`**, path `/m20`. Crate tests use `X-Sting: yes` and path `/`. A hardcoded-`X-Sting` implementation would not match the captured line.

Temp source `%TEMP%\sting-m20-verify\get_header.sting`:

```
fn main() -> i32 { return http_get_header("127.0.0.1", 54374, "/m20", "X-Test", "abc"); }
```

```
sting get_header.sting -o %TEMP%\sting-m20-verify\get_header.exe
```

- Bind address: **127.0.0.1:54374**
- Peer: **127.0.0.1:54375**
- Compiler process exit: **0**
- Exe produced: **yes** (149504 bytes)
- Compile stdout/stderr: empty
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF), 76 bytes:

```
GET /m20 HTTP/1.1
Host: 127.0.0.1:54374
Connection: close
X-Test: abc

```

Request hex:

```
47 45 54 20 2f 6d 32 30 20 48 54 54 50 2f 31 2e 31 0d 0a
48 6f 73 74 3a 20 31 32 37 2e 30 2e 30 2e 31 3a 35 34 33 37 34 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
58 2d 54 65 73 74 3a 20 61 62 63 0d 0a
0d 0a
```

`58 2d 54 65 73 74 3a 20 61 62 63 0d 0a` is the line `X-Test: abc` followed by CRLF. It is not `X-Sting: yes`. Path bytes `2f 6d 32 30` are `/m20`, not `/`.

Confirmed on the wire:

| Field | Observed |
|---|---|
| method | **GET** |
| path | **/m20** |
| extra header line | **`X-Test: abc`** |
| exit | **200** |

The custom header was observed. That is the verification condition.

---

## 4. CR/LF injection (escape vs raw bytes)

The implementer said the newline case failed with `string escapes are not in this compiler slice`. That is the two-character sequence backslash + `n`. This pass compiled three sources. None produced an exe. No request was sent.

### 4a. Two-character escape `\n` in the value

Source bytes contain `5c 6e` (`\` then `n`) inside the value quotes, not byte `0a`.

```
fn main() -> i32 { return http_get_header("127.0.0.1", 1, "/", "X-Test", "yes\nno"); }
```

- Compiler process exit: **1**
- Exe produced: **no**
- stderr (exact first line):

```
error: unsupported syntax: string escapes are not in this compiler slice
```

Diagnostic at column 74, the backslash. This matches the crate test and the implementer's note. It is **not** `invalid http header`. It is not a reject of a CR or LF byte, because those bytes are not in the source string.

### 4b. Literal LF byte (`0a`) inside the value quotes

Source hex around the value: `22 79 65 73 0a 6e 6f 22` = `"yes` + LF + `no"`.

```
fn main() -> i32 { return http_get_header("127.0.0.1", 1, "/", "X-Test", "yes
no"); }
```

- Compiler process exit: **1**
- Exe produced: **no**
- stderr:

```
error: unterminated string literal
```

The language **cannot write an LF byte inside a string literal**. The lexer treats LF as the end of an unterminated string. This is not a header-injection check. No extra request line was sent because nothing compiled.

### 4c. Literal CR byte (`0d`) inside the value quotes

Source hex around the value: `22 79 65 73 0d 6e 6f 22` = `"yes` + CR + `no"`.

- Compiler process exit: **1**
- Exe produced: **no**
- stderr: `error: unterminated string literal`

Same for a literal LF or CR in the **header name** (`"X-Test\nX-Injected"` / `"X-Test\rX-Injected"`): compile exit **1**, `unterminated string literal`, no exe.

### Injection result

| Case | Byte in source | Compile | Message | Wire extra line |
|---|---|---|---|---|
| `"yes\nno"` (backslash + n) | `5c 6e` | fail, exit 1 | `string escapes are not in this compiler slice` | not sent |
| `"yes` + LF + `no"` | `0a` | fail, exit 1 | `unterminated string literal` | not sent |
| `"yes` + CR + `no"` | `0d` | fail, exit 1 | `unterminated string literal` | not sent |
| LF/CR in header **name** | `0a` / `0d` | fail, exit 1 | `unterminated string literal` | not sent |
| runtime `sting_http_reject_crlf` | — | **not reached** from Sting | would print `invalid http header` | not exercised |

**CR/LF injection is not actually rejected as an HTTP header error in this pass.** It is blocked earlier: this slice cannot put CR or LF into a `str` literal at all. The generated C does contain a runtime `strchr` check, but no Sting program this pass could compile would hit it. That is not the same as observing `error: invalid http header` for a raw CR or LF byte.

It is also not a defect of the form "compiled and sent an extra line." Nothing compiled. No extra line was sent.

---

## 5. `http_get` still 200, `http_post` still 201, `return_42` still 42

### GET

Listener **127.0.0.1:54376**. Reply `HTTP/1.1 200 OK` with `Content-Length: 0`. Path `/m20get`, not crate-test `/`.

Temp source:

```
fn main() -> i32 { return http_get("127.0.0.1", 54376, "/m20get"); }
```

- Bind address: **127.0.0.1:54376**
- Peer: **127.0.0.1:54377**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (66 bytes):

```
GET /m20get HTTP/1.1
Host: 127.0.0.1:54376
Connection: close

```

No extra `X-Test` / `X-Sting` line. `http_get_header` did not break `http_get`.

### POST

Listener **127.0.0.1:54378**. Reply `HTTP/1.1 201 Created` with `Content-Length: 0`. Body `"pong"` (not crate-test `"ping"`), path `/m20post`.

Temp source:

```
fn main() -> i32 { return http_post("127.0.0.1", 54378, "/m20post", "pong"); }
```

- Bind address: **127.0.0.1:54378**
- Peer: **127.0.0.1:54379**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **201**
- Run stdout/stderr: empty

Server captured request (91 bytes):

```
POST /m20post HTTP/1.1
Host: 127.0.0.1:54378
Connection: close
Content-Length: 4

pong
```

Trailing body hex `70 6f 6e 67` = `pong`, not `ping`. `http_post` still 201.

### `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m20-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes**
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 6. Git

```
$ git log -1 --oneline
77eb184 Add one extra GET/POST header and reject CR/LF injection.
```

Full hash `77eb184d75c76f60a01cebfa5da8ea584ae9c5b3`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 193 passed | **193 passed** as claimed |
| local GET custom header observed, exit 200 | **Reproduced** with **`X-Test: abc`** on `/m20` (not crate-test `X-Sting: yes`) |
| header value with newline rejected | **Compile error** for `\n` escape and for raw CR/LF; see injection result |
| `http_get` still 200 | **Reproduced** on `/m20get` |
| `http_post` still 201 | **Reproduced** with body `"pong"` |
| `return_42` exits 42 | **Reproduced** |
| git `77eb184` | **Match** |

Passing programs ran. Unique GET used a different header and path than the crate test. The custom header line was present in the captured bytes. **Verified.**

### Injection result (separate)

**Not a runtime CR/LF reject.** A raw CR or LF byte cannot appear inside a Sting string literal (`unterminated string literal`). The crate-test "newline" is the two-character escape `\n`, which is `string escapes are not in this compiler slice`. `invalid http header` / `sting_http_reject_crlf` was not reached. No extra header line was sent, because none of those programs compiled.

---

## Defects

None that fail the stated claims (header observed, tests 193, GET 200, POST 201, return_42, git).

Observations that are **not** claim failures:

1. The crate test `header_value_with_newline_is_rejected` does **not** put a CR or LF byte in the source string. It puts backslash + `n`. Its assertion accepts `string escapes` **or** `invalid http header`, so it passes without ever testing raw CR/LF or the runtime check.
2. A literal CR or LF inside quotes is `unterminated string literal`, not `invalid http header`. The language cannot write that byte in a `str` literal. If string escapes or another `str` constructor are added later, the runtime `strchr` check would be the remaining guard; this pass could not exercise it.
3. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
4. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
5. No `examples/http_get_header.sting`. The header claim is the localhost roundtrip, reproduced independently with `X-Test: abc`.
6. This pass did not independently re-run `http_post_header` on the wire. The required live check was GET with a different header. Crate tests still passed `http_post_header_x_sting_yes_is_observed`.
7. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock and the HTTP parse live in the generated helper. One extra header only. Host must be dotted IPv4 (or the existing M13 hostname path). Cookies, redirects, multipart, TLS, and HTTP/2 are out of scope for this slice.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m20-verify\:
# bind 127.0.0.1:0, compile+run http_get_header(..., "/m20", "X-Test", "abc") (exit 200; line X-Test: abc)
# bind 127.0.0.1:0, compile+run http_get(..., "/m20get") (exit 200)
# bind 127.0.0.1:0, compile+run http_post(..., "/m20post", "pong") (exit 201)
# compile+run examples\return_42.sting (exit 42)
# compile value "yes\\nno" (exit 1, string escapes)
# compile value with literal LF byte (exit 1, unterminated string literal)
# compile value with literal CR byte (exit 1, unterminated string literal)
```

No other hosts were contacted. No commit.
