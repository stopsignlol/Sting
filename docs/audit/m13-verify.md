# M13 independent verification (runtime index, `str`, hostname DNS)

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `480b582` (`480b58253c8c3c9ef525bac4a79370c83f14fc51`) `Add runtime index checks, a str type, and hostname DNS for TCP/HTTP.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted. Hostname `localhost` resolved to loopback; the `.invalid` name was used only so the local resolver would fail it.

**Verdict: verified.** Runtime `a[i]` oob exits **1** with `index out of bounds`. `str_hi` exits **11**. `return_42` exits **42**. `http_get("localhost", port, "/")` against a 127.0.0.1 listener exits **200**. `http_get_byte` on body `Hi!` index 0 exits **72**. Constant `a[2]` on `[i32; 2]` is a compile error (exit 1, no exe). Unresolved `.invalid` host exits **1** with `error: host not found`. Tests: **140** passed. This is still not full M12, not `std.net`, and not IPv6/TLS.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 140 passed | **140 passed, 0 failed, 0 ignored** |
| `examples/index_oob.sting` exits 1 with index out of bounds | **exit 1**; stderr `error: index out of bounds` |
| `examples/str_hi.sting` exits 11 | **11** |
| `http_get("localhost", port, "/")` exits 200 | **exit 200** (unique temp program; listener 127.0.0.1:53241; peer 127.0.0.1:53242) |
| `return_42` exits 42 | **42** |
| `http_get_byte` body `Hi!` index 0 exits 72 | **exit 72** (unique temp program; listener 127.0.0.1:53243; peer 127.0.0.1:53251) |
| constant `a[2]` on `[i32; 2]` is a compile error | **Confirmed.** Compile exit 1, no exe, `index \`2\` is out of bounds for array of length 2` |
| unresolved host is an error | **exit 1**; stderr `error: host not found` (`this.host.does.not.resolve.invalid`) |
| git `480b582` | `git log -1 --oneline` is exactly that commit |

Verified because the passing programs ran **and** both failure modes (runtime oob, constant oob, unresolved host) reproduced independently. Cargo was not locked; the first `cargo test --jobs 1` finished.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `examples/index_oob.sting`, `examples/str_hi.sting`, `examples/return_42.sting`, `compiler/tests/m13.rs`, `compiler/tests/fail/const_index_oob.sting`, `compiler/src/check.rs` (`register_builtins`, `ExprKind::Index`, `Ty::Str`), `compiler/src/codegen.rs` (`sting_check_index`, `sting_tcp_connect` / `getaddrinfo`, `http_get_byte`). `PLAN.md` was not edited. `experiments/` and `harness/` were not edited. `BENCHMARKS.md` was not edited. `compiler/` source was not edited.

Runtime index: non-constant `a[i]` typechecks. Emitted C wraps the index in `sting_check_index(i, len)`, which prints `error: index out of bounds` and `exit(1)` when `i < 0 || i >= len`. Constant `Int(n)` indexes on `Ty::Array` are rejected in the checker before codegen:

```
if n < 0 || (n as i32) >= *len {
    return Err(self.error(
        index.span,
        format!("index `{n}` is out of bounds for array of length {len}"),
    ));
}
```

`str`: `Ty::Str` exists. Locals, parameters, and returns of string literals typecheck. Emitted C type is `char const*`. This is still C string pointers, not a general string library.

DNS: `sting_tcp_connect` still tries `inet_pton(AF_INET, host, …)` first. On failure it calls `getaddrinfo` with `hints.ai_family = AF_INET`. Failure prints `error: host not found` and `exit(1)`. IPv6 is not requested. `http_get` / `http_get_byte` / `tcp_ask` share that connect helper.

Independent programs were written under `%TEMP%\sting-m13-verify\`, not under `examples/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.54s. Wall clock for the run was ~46 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **53** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m11.rs` | **4** | 0 | 0 |
| integration `tests/m12.rs` | **18** | 0 | 0 |
| integration `tests/m13.rs` | **10** | 0 | 0 |
| integration `tests/m2.rs` | **6** | 0 | 0 |
| integration `tests/m3.rs` | **6** | 0 | 0 |
| integration `tests/m4.rs` | **10** | 0 | 0 |
| integration `tests/m5.rs` | **7** | 0 | 0 |
| integration `tests/m6.rs` | **6** | 0 | 0 |
| integration `tests/m7.rs` | **5** | 0 | 0 |
| integration `tests/m8.rs` | **7** | 0 | 0 |
| integration `tests/m9.rs` | **8** | 0 | 0 |
| doc-tests | 0 | 0 | 0 |

**Total: 140 passed, 0 failed.** Matches 53 + 4 + 18 + 10 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M13 tests (10): `constant_index_oob_is_sting_error`, `http_get_byte_hi_still_72`, `return_42_still_exits_42`, `localhost_hostname_http_get`, `runtime_array_index_ok`, `str_where_i32_required_is_sting_error`, `runtime_slice_index_oob_aborts`, `runtime_array_index_oob_aborts`, `str_let_param_return_exits_11`, `unresolved_hostname_is_runtime_error`. Finished in 4.15s.

Lib tests named for this slice: `check::tests::constant_array_index_oob_is_compile_error`, `check::tests::str_let_param_and_return_check`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–8 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Compile and run `examples/index_oob.sting`

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m13-verify\`.

Source is a length-2 array indexed by a non-constant `i = 2`. Compile must succeed; abort is at run time.

```
sting examples\index_oob.sting -o %TEMP%\sting-m13-verify\index_oob.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (140800 bytes)
- Compile stdout/stderr: empty
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact):

```
error: index out of bounds
```

Matches the claimed runtime abort.

---

## 4. Compile and run `examples/str_hi.sting`

`wrap(s: str) -> str` plus `let s: str = "hi"`. Exit is a literal 11; the strings are not the exit code.

```
sting examples\str_hi.sting -o %TEMP%\sting-m13-verify\str_hi.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **11**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 5. Compile and run `examples/return_42.sting`

```
sting examples\return_42.sting -o %TEMP%\sting-m13-verify\return_42.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (108032 bytes)
- Compile stdout/stderr: empty
- Process exit: **42**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 6. Localhost `http_get("localhost", port, "/")` exits 200

There is no `examples/http_get.sting`. This pass started a listener bound to **127.0.0.1:0** (ephemeral port **53241**), compiled a unique program that named host `localhost`, and ran it. No public-internet address was used.

Temp source `%TEMP%\sting-m13-verify\http_localhost.sting`:

```
fn main() -> i32 { return http_get("localhost", 53241, "/"); }
```

Reply was `HTTP/1.1 200 OK` with `Content-Length: 0`.

- Bind address: **127.0.0.1:53241**
- Peer: **127.0.0.1:53242**
- Compiler process exit: **0**
- Exe produced: **yes** (147968 bytes)
- Process exit: **200**
- Run stdout/stderr: empty

Server captured request (ASCII, CRLF):

```
GET / HTTP/1.1
Host: localhost:53241
Connection: close

```

Request hex (first 16 bytes): `47 45 54 20 2f 20 48 54 54 50 2f 31 2e 31 0d 0a` = `GET / HTTP/1.1\r\n`.

The program named `localhost`. The peer that arrived on the IPv4 loopback listener was `127.0.0.1`. Host DNS `GetHostAddresses("localhost")` on this machine returns `::1` and `127.0.0.1`; the helper asks `getaddrinfo` for `AF_INET` only, so the connect used IPv4 loopback.

Matches the claimed 200.

---

## 7. `http_get_byte` body `Hi!` index 0 exits 72

Listener **127.0.0.1:53243**. Reply body exactly `Hi!` (3 bytes, `Content-Length: 3`). Index **0** should be `'H'` = 72, not the status 200.

Temp source:

```
fn main() -> i32 { return http_get_byte("localhost", 53243, "/", 0); }
```

- Bind address: **127.0.0.1:53243**
- Peer: **127.0.0.1:53251**
- Compiler process exit: **0**
- Exe produced: **yes** (147968 bytes)
- Process exit: **72**
- Run stdout/stderr: empty
- Server first line: `GET / HTTP/1.1`

Not 200. Body byte 0 of `Hi!` is 72.

---

## 8. Constant `a[2]` on `[i32; 2]` is a compile error

Unique temp source `%TEMP%\sting-m13-verify\const_index_oob.sting` (not the crate fixture):

```
fn main() -> i32 {
    let a: [i32; 2] = [1, 2];
    return a[2];
}
```

```
sting const_index_oob.sting -o %TEMP%\sting-m13-verify\const_index_oob.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic:

```
error: index `2` is out of bounds for array of length 2
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m13-verify\const_index_oob.sting:3:14
  3 |     return a[2];
    |              ^
```

Sting `error:` + `file:line:col`. Checker rejection; it does not reach `cl.exe`. Contrast with `index_oob.sting`, where `i` is a local and compile succeeded.

---

## 9. Unresolved host is a runtime error

Temp source `%TEMP%\sting-m13-verify\dns_fail.sting`:

```
fn main() -> i32 { return tcp_ask("this.host.does.not.resolve.invalid", 1, "hi"); }
```

`.invalid` is reserved (RFC 2606). This pass did not require a successful public-internet lookup. The local resolver was available: `GetHostAddresses("localhost")` returned `::1, 127.0.0.1`; `GetHostAddresses("this.host.does.not.resolve.invalid")` failed with `No such host is known`.

- Compiler process exit: **0**
- Exe produced: **yes** (142336 bytes)
- Process exit: **1**
- stdout: empty
- stderr (exact):

```
error: host not found
```

Non-zero, as claimed. That is the `getaddrinfo` failure path in `sting_tcp_connect`, not `invalid tcp host` (`inet_pton` miss without DNS) and not `connection refused`.

---

## 10. Git

```
$ git log -1 --oneline
480b582 Add runtime index checks, a str type, and hostname DNS for TCP/HTTP.
```

Full hash `480b58253c8c3c9ef525bac4a79370c83f14fc51`. Matches the claimed checkpoint. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 140 passed | **140 passed** as claimed |
| `index_oob` exits 1 with index out of bounds | **Reproduced** |
| `str_hi` exits 11 | **Reproduced** |
| `http_get("localhost", …)` exits 200 | **Reproduced** (peer 127.0.0.1) |
| `return_42` exits 42 | **Reproduced** |
| `http_get_byte` `Hi!`[0] exits 72 | **Reproduced** |
| constant `a[2]` compile error | **Reproduced** (exit 1, no exe) |
| unresolved host is an error | **Reproduced** (`error: host not found`) |
| git `480b582` | **Match** |

Passing programs ran. Failure modes reproduced. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary.
3. No `examples/http_get.sting`. The HTTP claims used unique temp programs against a 127.0.0.1 listener.
4. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock and `getaddrinfo` live in the generated helper, not in Sting source.
5. DNS is IPv4 (`AF_INET`) only. This machine's `localhost` also has `::1`; the helper did not use it. The peer was `127.0.0.1`.
6. `str` is `char const*` in the C backend. There is no length, mutation, or concatenation API.
7. Constant-index oob is a compile error; runtime-index oob is `exit(1)`. That split is the claimed behavior, not a defect.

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m13-verify\:
# compile+run examples\return_42.sting (exit 42)
# compile+run examples\str_hi.sting (exit 11)
# compile+run examples\index_oob.sting (exit 1, index out of bounds)
# compile unique const a[2] on [i32; 2] (compile exit 1, no exe)
# bind 127.0.0.1:0, compile+run http_get("localhost", port, "/") (exit 200; peer 127.0.0.1)
# bind 127.0.0.1:0, compile+run http_get_byte("localhost", port, "/", 0) body Hi! (exit 72)
# compile+run tcp_ask("this.host.does.not.resolve.invalid", 1, "hi") (exit 1, host not found)
```

No other hosts were contacted. No commit.
