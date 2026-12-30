# M21 independent verification (string escapes / decoded CR/LF header reject)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `dfd2dbb` (`dfd2dbb4c231489809b4d6231f2d7914cf2b8891`) `Decode string escapes and reject CR/LF in HTTP headers before send.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** Tests: **201** passed. GET header value `"abc\r\nX-Inject: 1"` compiles, then exits **1** with `error: invalid http header`; the listener accepted **no** TCP connection and received **no** bytes. `X-Sting: yes` still **200**. Decoded `"A\n"` byte 0 is **65**, byte 1 is **10**. `return_42` still **42**.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 201 passed | **201 passed, 0 failed, 0 ignored** |
| string literals decode `\n`, `\r`, `\t`, `\\`, `\"` | **Reproduced.** `"A\n"` file bytes `41 0a`; `\r`=`0d` (exit 13), `\t`=`09` (exit 9), `\\`=`5c` (exit 92), `\"`=`22` (exit 34) |
| GET value `"abc\r\nX-Inject: 1"` compiles, exits 1, `invalid http header`, request not sent | **Compile 0**; run **1**; stderr `error: invalid http header`; **no accept, 0 bytes** (listener 127.0.0.1:54641) |
| `X-Sting: yes` still exits 200 | **exit 200**; server saw line `X-Sting: yes` on path `/m21ok` (listener 127.0.0.1:54643; peer 127.0.0.1:54644) |
| `return_42` still exits 42 | **42** |
| git `dfd2dbb` | `git log -1 --oneline` is exactly that commit |

Verified because the cargo suite finished, the injection program was produced and ran against a live 127.0.0.1 listener that received nothing, a normal header was observed on a unique path, decoded `"A\n"` bytes were 65 then 10, and git matched.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `examples/return_42.sting`, `compiler/tests/m21.rs`, `compiler/src/lex.rs` (string escapes), `compiler/src/codegen.rs` (`sting_http_reject_crlf`, `sting_http_exchange`, `emit_c_string`), `compiler/src/check.rs` (`http_get_header`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Lexer (`compiler/src/lex.rs`): inside `"..."`, `\\` then `n`/`r`/`t`/`\\`/`"` pushes `'\n'`/`'\r'`/`'\t'`/`'\\'`/`'"'`. Unknown escapes are `unsupported syntax: unknown string escape`. A raw `'\n'` or `'\r'` inside quotes is still `unterminated string literal`.

`emit_c_string` re-encodes those decoded bytes as C `\\n` `\\r` `\\t` `\\\\` `\\\"`, so the generated C literal contains the same control bytes after the C compiler runs.

`sting_http_reject_crlf` is `strchr` for `'\r'` or `'\n'`, then `error: invalid http header` and `exit(1)`. In `sting_http_exchange` that check runs **before** `sting_tcp_connect`. A decoded CR or LF in the header name or value cannot reach `send`.

Independent programs were written under `%TEMP%\sting-m21-verify\`. There is no `examples/` program for this slice.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.10s (crate already built). Wall clock for the run was ~54.8 s. Actual counts:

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
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 201 passed, 0 failed.** Matches 70+4+18+10+7+5+7+5+5+5+6+6+4+6+10+7+6+5+7+8.

M21 tests (4): `decoded_newline_escape_is_a_byte`, `header_crlf_escape_is_rejected_before_send`, `normal_header_without_crlf_still_works`, `return_42_still_exits_42`. Finished in 1.63s.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–5 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Injection: value `"abc\r\nX-Inject: 1"`

Listener bound **127.0.0.1:54641**. Accept timeout 2.5s. Reply would have been `HTTP/1.1 200 OK` if anything had connected. Path `/m21inj` (crate test uses `/`). Header name `X-Test` (crate test uses `X-Test` as well; the path is the unique marker).

Temp source `%TEMP%\sting-m21-verify\inject.sting`:

```
fn main() -> i32 { return http_get_header("127.0.0.1", 54641, "/m21inj", "X-Test", "abc\r\nX-Inject: 1"); }
```

Source value bytes (not raw CR/LF): `61 62 63 5c 72 5c 6e 58 2d 49 6e 6a 65 63 74 3a 20 31` = `abc` + `\` `r` + `\` `n` + `X-Inject: 1`. No raw `0d`/`0a` in the `.sting` file.

```
sting inject.sting -o %TEMP%\sting-m21-verify\inject.exe
```

- Bind address: **127.0.0.1:54641**
- Compiler process exit: **0**
- Exe produced: **yes** (149504 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact):

```
error: invalid http header
```

- Listener **accepted: no**. Peer: none. Captured bytes: **0**.

The program compiled. It did not connect. It did not send. A request containing `X-Inject: 1` was not observed. That is the verification condition.

---

## 4. Normal custom header `X-Sting: yes`

Listener **127.0.0.1:54643**. Reply `HTTP/1.1 200 OK` with `Content-Length: 0`. Path `/m21ok`, not crate-test `/`.

Temp source:

```
fn main() -> i32 { return http_get_header("127.0.0.1", 54643, "/m21ok", "X-Sting", "yes"); }
```

- Bind address: **127.0.0.1:54643**
- Peer: **127.0.0.1:54644**
- Compiler process exit: **0**
- Exe produced: **yes** (149504 bytes)
- Compile stdout/stderr: empty
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF), 79 bytes:

```
GET /m21ok HTTP/1.1
Host: 127.0.0.1:54643
Connection: close
X-Sting: yes

```

Request hex:

```
47 45 54 20 2f 6d 32 31 6f 6b 20 48 54 54 50 2f 31 2e 31 0d 0a
48 6f 73 74 3a 20 31 32 37 2e 30 2e 30 2e 31 3a 35 34 36 34 33 0d 0a
43 6f 6e 6e 65 63 74 69 6f 6e 3a 20 63 6c 6f 73 65 0d 0a
58 2d 53 74 69 6e 67 3a 20 79 65 73 0d 0a
0d 0a
```

`58 2d 53 74 69 6e 67 3a 20 79 65 73 0d 0a` is the line `X-Sting: yes` followed by CRLF. Path bytes are `/m21ok`, not `/`. The CR/LF reject did not break a header without CR/LF.

---

## 5. Decoded escapes

Binary: `compiler\target\debug\sting.exe`. Outputs under `%TEMP%\sting-m21-verify\`.

### `"A\n"` — byte 0 is 65, byte 1 is 10

Temp source wrote `"A\n"` with `file_write`, then checked both bytes. Combined program returns **10** only if index 0 is 65 and index 1 is 10; otherwise 65 or 1.

- Combined check process exit: **10**
- Written file hex: **`41 0a`** (2 bytes). That is `A` then LF. The escape decoded; it is not the two source characters `\` and `n` (`5c 6e`).
- Separate program returning `file_byte(..., 0)`: **65**
- Separate program returning `file_byte(..., 1)`: **10**

### Other claimed escapes (index 1 of `"A…"`)

| Source | Written hex | Exit | Expected |
|---|---|---|---|
| `"A\n"` | `41 0a` | **10** | 10 (LF) |
| `"A\r"` | `41 0d` | **13** | 13 (CR) |
| `"A\t"` | `41 09` | **9** | 9 (tab) |
| `"A\\"` | `41 5c` | **92** | 92 (backslash) |
| `"A\""` | `41 22` | **34** | 34 (quote) |

All five claimed escapes decoded to the corresponding byte. Crate test `decoded_newline_escape_is_a_byte` only checks `\n` via `"A\nB"` index 1. This pass also checked `\r`, `\t`, `\\`, and `\"` on the written file bytes.

### `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m21-verify\return_42.exe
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
dfd2dbb Decode string escapes and reject CR/LF in HTTP headers before send.
```

Full hash `dfd2dbb4c231489809b4d6231f2d7914cf2b8891`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 201 passed | **201 passed** as claimed |
| string literals decode `\n` `\r` `\t` `\\` `\"` | **Reproduced** (file bytes + exit codes) |
| `"abc\r\nX-Inject: 1"` compiles, exits 1, invalid http header, not sent | **Reproduced.** Compile **0**. Run **1**. No TCP accept. 0 bytes. |
| `X-Sting: yes` still 200 | **Reproduced** on `/m21ok` |
| `return_42` exits 42 | **Reproduced** |
| git `dfd2dbb` | **Match** |

Passing programs ran. Injection was a compiled runtime reject before connect, not a compile error. Unique GET used a different path than the crate test. **Verified.**

Injection request sent: **no**.

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary. `cl.exe` was not on PATH; layout discovery still found MSVC.
3. No `examples/` program for header injection or string-escape checks. The claims were reproduced independently under `%TEMP%\sting-m21-verify\`.
4. The crate test writes `"A\nB"` and checks index 1 only. This pass also returned index 0 (**65**) and checked `\r` `\t` `\\` `\"`.
5. Injection source contains the two-character escapes `\r\n` (`5c 72 5c 6e`), not raw CR/LF bytes. That is the intended post-escape case. Raw CR/LF inside quotes remains `unterminated string literal` (lexer); this pass did not re-run that m20 compile-fail path.
6. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. The CR/LF check lives in the generated helper and runs before `connect`/`send`. One extra header only. Host must be dotted IPv4 (or the existing M13 hostname path). Cookies, redirects, multipart, TLS, and HTTP/2 are out of scope for this slice.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m21-verify\:
# bind 127.0.0.1:0, compile+run http_get_header(..., "/m21inj", "X-Test", "abc\r\nX-Inject: 1")
#   (compile 0; run 1; invalid http header; no accept)
# bind 127.0.0.1:0, compile+run http_get_header(..., "/m21ok", "X-Sting", "yes")
#   (exit 200; line X-Sting: yes)
# compile+run file_write("A\n") then file_byte 0 / 1 (exits 65 and 10; file 41 0a)
# compile+run file_write of \r \t \\ \" (exits 13, 9, 92, 34)
# compile+run examples\return_42.sting (exit 42)
```

No other hosts were contacted. No commit.
