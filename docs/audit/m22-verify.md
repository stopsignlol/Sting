# M22 independent verification (HTTP/1.1 chunked body decode)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `0ece743` (`0ece743c8562d0c0bb4963d5ae04e8a4b7952181`) `Decode HTTP/1.1 chunked response bodies for GET and POST byte helpers.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** Tests: **207** passed. Local chunked GET of decoded body `"Hi"` index 0 exits **72** (`H`); index 1 exits **105** (`i`). The wire form was real chunks `2\r\nHi\r\n0\r\n\r\n`, not a `Content-Length` body. A truncated chunk exits **1** with `error: invalid http chunk`, not 72. `Content-Length: 3` body `"Hi!"` index 0 still **72**. `return_42` still **42**.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 207 passed | **207 passed, 0 failed, 0 ignored** |
| local chunked GET, decoded body `"Hi"`, index 0 exits 72 | **exit 72** (unique temp program; listener 127.0.0.1:54848; peer 127.0.0.1:54849) |
| same body index 1 is 105 (`i`) | **exit 105** (listener 127.0.0.1:54850; peer 127.0.0.1:54852) |
| truncated chunk exits 1 with `invalid http chunk` | **exit 1**; stderr `error: invalid http chunk`; not 72 and not 200 |
| `Content-Length` body `"Hi!"` index 0 still 72 | **exit 72** (listener 127.0.0.1:54873; peer 127.0.0.1:54885) |
| `return_42` still exits 42 | **42** |
| git `0ece743` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, index 0 and index 1 both ran against a live **chunked** `"Hi"` body whose on-wire bytes were `2\r\nHi\r\n0\r\n\r\n` with no `Content-Length`, truncated chunk reproduced as exit 1, `Content-Length` still returned 72, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `examples/return_42.sting`, `compiler/tests/m22.rs`, `compiler/src/codegen.rs` (`sting_http_is_chunked`, `sting_http_decode_chunked`, `sting_http_exchange`, `http_get_byte`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

`sting_http_is_chunked` scans response headers for `transfer-encoding:` (case-insensitive) then `chunked` bounded by CR/LF/comma/space/tab/semicolon.

`sting_http_decode_chunked` walks hex sizes, requires `\r\n` after the size and after each payload, copies payload bytes in place, and returns the decoded length. Missing digits, truncated payload (`src + size + 2 > end`), or a missing trailing CRLF print `error: invalid http chunk` and `exit(1)`. Size-zero ends the body. There is no partial-byte return.

`sting_http_exchange` applies that decoder when the header is chunked; otherwise it still truncates by `Content-Length` when present. `http_get_byte` then returns `(unsigned char)body[index]` or `error: http body index out of range`.

A crate test (`codegen::tests::builtins_emit_runtime_helpers`) asserts the emitted C contains `sting_http_decode_chunked` and `invalid http chunk`. There is no `SSL_*`, Schannel, `WinHttp`, or `WinINet` in `compiler/src`. Link is still `ws2_32.lib`.

There is no `examples/` program for chunked GET. Independent programs were written under `%TEMP%\sting-m22-verify\`. Paths `/m22c0`, `/m22c1`, `/m22trunc`, `/m22cl` are not the crate-test `/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.10s (crate already built). Wall clock for the run was ~55.4 s. Actual counts:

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
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 207 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+6+10+7+6+5+7+8.

M22 tests (6): `return_42_still_exits_42`, `chunked_get_hi_index_0_exits_72`, `chunked_post_hi_index_0_exits_72`, `truncated_chunk_exits_nonzero`, `malformed_chunk_size_exits_nonzero`, `content_length_body_still_works`. Finished in 2.61s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Chunked GET, decoded body `"Hi"`

The listener wrote these 78 bytes. There is **no** `Content-Length` header. After `\r\n\r\n` the body is exactly `2\r\nHi\r\n0\r\n\r\n` (`32 0d 0a 48 69 0d 0a 30 0d 0a 0d 0a`). If the runtime treated that tail as the body, index 0 would be `'2'` (exit **50**), not `'H'` (72).

```
HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n2\r\nHi\r\n0\r\n\r\n
```

Reply hex:

```
48 54 54 50 2f 31 2e 31 20 32 30 30 20 4f 4b 0d 0a
54 72 61 6e 73 66 65 72 2d 45 6e 63 6f 64 69 6e 67 3a 20 63 68 75 6e 6b 65 64 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
0d 0a
32 0d 0a 48 69 0d 0a 30 0d 0a 0d 0a
```

Binary: `compiler\target\debug\sting.exe`. Outputs under `%TEMP%\sting-m22-verify\`.

### Index 0 → 72 (`H`)

Listener **127.0.0.1:54848**. Path `/m22c0` (crate test uses `/`).

Temp source:

```
fn main() -> i32 { return http_get_byte("127.0.0.1", 54848, "/m22c0", 0); }
```

- Bind address: **127.0.0.1:54848**
- Peer: **127.0.0.1:54849**
- Compiler process exit: **0**
- Exe produced: **yes** (151040 bytes)
- Compile stdout/stderr: empty
- Process exit: **72**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF), 65 bytes:

```
GET /m22c0 HTTP/1.1
Host: 127.0.0.1:54848
Connection: close

```

Request hex:

```
47 45 54 20 2f 6d 32 32 63 30 20 48 54 54 50 2f 31 2e 31 0d 0a
48 6f 73 74 3a 20 31 32 37 2e 30 2e 30 2e 31 3a 35 34 38 34 38 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
0d 0a
```

Path bytes are `/m22c0`. Exit 72 is `'H'`, the first decoded payload byte, not `'2'` (50) from the chunk-size digit.

### Index 1 → 105 (`i`)

Listener **127.0.0.1:54850**. Path `/m22c1`. Same 78-byte chunked reply.

Temp source:

```
fn main() -> i32 { return http_get_byte("127.0.0.1", 54850, "/m22c1", 1); }
```

- Bind address: **127.0.0.1:54850**
- Peer: **127.0.0.1:54852**
- Compiler process exit: **0**
- Exe produced: **yes** (151040 bytes)
- Compile stdout/stderr: empty
- Process exit: **105**
- Run stdout/stderr: empty

Captured request line: `GET /m22c1 HTTP/1.1`. Exit 105 is `'i'`. Together with index 0, the decoded body is `"Hi"`.

---

## 4. Truncated chunk

Listener **127.0.0.1:54861**. Path `/m22trunc`. Reply is the same chunked headers, then size `5` and only `"Hi"` (2 bytes). No payload CRLF, no last-chunk `0`. A decoder that returned a partial body would exit **72**.

Reply hex (71 bytes):

```
48 54 54 50 2f 31 2e 31 20 32 30 30 20 4f 4b 0d 0a
54 72 61 6e 73 66 65 72 2d 45 6e 63 6f 64 69 6e 67 3a 20 63 68 75 6e 6b 65 64 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
0d 0a
35 0d 0a 48 69
```

Temp source:

```
fn main() -> i32 { return http_get_byte("127.0.0.1", 54861, "/m22trunc", 0); }
```

- Bind address: **127.0.0.1:54861**
- Peer: **127.0.0.1:54869**
- Compiler process exit: **0**
- Exe produced: **yes** (151040 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact):

```
error: invalid http chunk
```

Not 72. Not 200. Not 0. The GET `/m22trunc` was received (68 bytes). The runtime rejected the truncated chunk instead of returning `'H'`.

The crate test `truncated_chunk_exits_nonzero` asserts `code != 0`, `code != 72`, and stderr contains `invalid http chunk`. This independent run measured **1**.

---

## 5. `Content-Length` body `"Hi!"` index 0 still 72

Listener **127.0.0.1:54873**. Path `/m22cl`. Reply is **not** chunked:

```
HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nHi!
```

Reply hex (60 bytes):

```
48 54 54 50 2f 31 2e 31 20 32 30 30 20 4f 4b 0d 0a
43 6f 6e 74 65 6e 74 2d 4c 65 6e 67 74 68 3a 20 33 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
0d 0a
48 69 21
```

Temp source:

```
fn main() -> i32 { return http_get_byte("127.0.0.1", 54873, "/m22cl", 0); }
```

- Bind address: **127.0.0.1:54873**
- Peer: **127.0.0.1:54885**
- Compiler process exit: **0**
- Exe produced: **yes** (151040 bytes)
- Compile stdout/stderr: empty
- Process exit: **72**
- Run stdout/stderr: empty

Captured request line: `GET /m22cl HTTP/1.1`. Chunked decode did not break the existing `Content-Length` path.

### `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m22-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 6. Git

```
$ git log -1 --oneline
0ece743 Decode HTTP/1.1 chunked response bodies for GET and POST byte helpers.
```

Full hash `0ece743c8562d0c0bb4963d5ae04e8a4b7952181`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 207 passed | **207 passed** as claimed |
| chunked GET `"Hi"` index 0 exits 72 | **Reproduced.** Wire was `2\r\nHi\r\n0\r\n\r\n`, no `Content-Length`. Exit **72**, not 50. |
| chunked GET `"Hi"` index 1 exits 105 | **Reproduced** (exit **105**) |
| truncated chunk exits 1, `invalid http chunk` | **Reproduced.** Exit **1**. Not 72. |
| `Content-Length` `"Hi!"` index 0 still 72 | **Reproduced** |
| `return_42` exits 42 | **Reproduced** |
| git `0ece743` | **Match** |

Passing programs ran. Unique GETs used different paths than the crate test. The chunked replies were real transfer-encoding chunks, confirmed by hex. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. No `examples/` program for chunked GET. The claims were reproduced independently under `%TEMP%\sting-m22-verify\`.
4. The crate test `truncated_chunk_exits_nonzero` asserts nonzero and not 72, not `code == 1`. This independent run measured **1**.
5. Crate tests also cover chunked POST (`chunked_post_hi_index_0_exits_72`) and a non-hex size (`zz`). This pass independently re-ran GET index 0, GET index 1, truncated GET, and `Content-Length` GET. It did not independently re-run POST or the `zz` size.
6. If the decoder were absent, chunked index 0 would be `'2'` (50). Measured 72. That is the discriminator against a `Content-Length` lookalike and against treating the raw chunk framing as the body.
7. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Response cap remains 2048 bytes. Host must be dotted IPv4 (or the existing M13 hostname path). Chunked **request** bodies, trailers as a language API, cookies, redirects, multipart, TLS, and HTTP/2 are out of scope for this slice.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m22-verify\:
# bind 127.0.0.1:0, write Transfer-Encoding: chunked + 2\r\nHi\r\n0\r\n\r\n
#   compile+run http_get_byte(..., "/m22c0", 0)  (exit 72)
#   compile+run http_get_byte(..., "/m22c1", 1)  (exit 105)
# bind 127.0.0.1:0, write chunked headers + 5\r\nHi (truncated)
#   compile+run http_get_byte(..., "/m22trunc", 0)
#   (exit 1; error: invalid http chunk)
# bind 127.0.0.1:0, Content-Length: 3 body Hi!
#   compile+run http_get_byte(..., "/m22cl", 0)  (exit 72)
# compile+run examples\return_42.sting (exit 42)
```

No other hosts were contacted. No commit.
