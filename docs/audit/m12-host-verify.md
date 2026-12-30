# M12 host-argument independent verification

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363.0). rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `7117312` (`711731266755966524892008bd0c6a580ef9d462`) `Let tcp_ask take a host from the program instead of hardcoding loopback.`
This pass did not commit. No compiler source was edited. This file is the only write.
No address other than **127.0.0.1** was contacted.

**Verdict: verified.** `tcp_ask` takes `(host, port, msg)`. The C helper feeds that `host` to `inet_pton`. 127.0.0.1 is not hardcoded as the destination. Localhost roundtrip exit 77. Empty host, invalid host, and connection refused exit 1. Two-arg `tcp_ask` is a compile-time arity error. Tests: 121 passed. This is still the bounded M12 slice, not `std.net` and not DNS.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 121 passed | **121 passed, 0 failed, 0 ignored** |
| `tcp_ask("127.0.0.1", port, msg)` works; localhost run exits 77 | **77** (unique temp program; listener 127.0.0.1:65153; peer 127.0.0.1:65154; payload `hi`) |
| empty host exits 1 | **exit 1**; stderr `error: missing tcp host` |
| invalid host exits 1 | **exit 1**; stderr `error: invalid tcp host` (`"not-an-ip"`) |
| connection refused exits 1 | **exit 1**; stderr `error: connection refused` (127.0.0.1, dropped listener) |
| two-arg `tcp_ask` is an arity error | **Confirmed.** Compile exit 1, no exe, `function \`tcp_ask\` takes 3 argument(s), but 2 were given` |
| helper uses `inet_pton` on the program's host argument | **Confirmed.** Quoted below. Invalid host failed at `inet_pton`, not at `connect` |
| no DNS | **Confirmed.** No `getaddrinfo` / `gethostbyname` / `getnameinfo` in `compiler/src`. Host path is `inet_pton(AF_INET, host, …)` only |
| 127.0.0.1 is not hardcoded as the only destination | **Confirmed.** Helper has no `127.0.0.1` and no `0x7F000001`. Destination comes from `host` |
| git `7117312` | `git log -1 --oneline` is exactly that commit |

Verified because the passing localhost program ran **and** empty host, invalid host, connection refused, and two-arg arity all reproduced independently. A second valid dotted IPv4 was **not** executed (this pass was forbidden to contact any host except 127.0.0.1). Hardcoding is still disproved by the helper plus the invalid-host path.

---

## 1. Source inspection

Files read (not edited): `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `compiler/src/codegen.rs` (`RUNTIME_HELPERS`, `tcp_ask`), `compiler/src/check.rs` (`register_builtins`, `tcp_ask_requires_host_argument`), `compiler/tests/m12.rs`, `compiler/tests/fail/tcp_arity.sting`. `PLAN.md` was not edited. `experiments/` and `harness/` were not edited.

Builtin signature (`compiler/src/check.rs`):

```
"tcp_ask",
vec![Ty::Str, Ty::I32, Ty::Str],
vec!["host".into(), "port".into(), "msg".into()],
```

Emitted C always includes `#include <ws2tcpip.h>` (needed for `inet_pton`) and `RUNTIME_HELPERS`. `compiler/src/codegen.rs` lines 403–429:

```
static int32_t tcp_ask(char const *host, int32_t port, char const *msg) {
    WSADATA wsa;
    SOCKET s;
    struct sockaddr_in addr;
    char buf[1];
    int n;
    int r;
    if (!host || host[0] == '\0') {
        fprintf(stderr, "error: missing tcp host\n");
        exit(1);
    }
    if (port < 1 || port > 65535) {
        fprintf(stderr, "error: invalid tcp port\n");
        exit(1);
    }
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
        fprintf(stderr, "error: WSAStartup failed\n");
        exit(1);
    }
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &addr.sin_addr) != 1) {
        fprintf(stderr, "error: invalid tcp host\n");
        WSACleanup();
        exit(1);
    }
```

Then `socket` / `connect` / `send` / `recv` one byte. There is no `addr.sin_addr.s_addr = htonl(0x7F000001u)` and no `"127.0.0.1"` in the helper. A crate test (`codegen::tests::builtins_emit_runtime_helpers`) asserts the emitted C contains `inet_pton` and does not contain `0x7F000001` or `127.0.0.1` when the source program itself does not mention that address.

`inet_pton(AF_INET, host, …)` parses a dotted IPv4. It does not resolve names. `"not-an-ip"` therefore cannot trigger DNS. This pass did not call any resolver.

Independent programs were written under `%TEMP%\sting-m12-host-verify\`, not under `examples/`. There is still no `examples/tcp_ask.sting`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.08s (crate already built). Wall clock for the run was ~30 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **51** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m12.rs` | **11** | 0 | 0 |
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

**Total: 121 passed, 0 failed.** Matches 51 + 11 + 4 + 6 + 6 + 10 + 7 + 6 + 5 + 7 + 8.

M12 tests (11): `file_byte_reads_temp_file`, `missing_file_is_runtime_error`, `tcp_ask_localhost_roundtrip`, `tcp_connection_refused_is_runtime_error`, `thread_val_exits_9`, `tcp_empty_host_is_runtime_error`, `tcp_invalid_host_is_runtime_error`, `tcp_two_arg_form_is_sting_error`, `spawn_keyword_is_rejected`, `string_as_i32_is_sting_error`, `existing_examples_still_run`. Finished in 5.24s.

Lib tests named for this change: `check::tests::tcp_ask_requires_host_argument`, `check::tests::builtins_typecheck`, `codegen::tests::builtins_emit_runtime_helpers`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–6 re-ran the host claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Localhost `tcp_ask("127.0.0.1", port, msg)` exits 77

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m12-host-verify\`.

This pass started a `System.Net.Sockets.TcpListener` bound to **127.0.0.1:0** (ephemeral port **65153**), compiled a unique program, and ran it. No public-internet address was used.

Temp source `%TEMP%\sting-m12-host-verify\tcp_ok3.sting`:

```
fn main() -> i32 {
    return tcp_ask("127.0.0.1", 65153, "hi");
}
```

Listener accepted, read payload `hi` (bytes `68 69`), wrote one response byte `77`.

- Bind address: **127.0.0.1:65153**
- Peer: **127.0.0.1:65154**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **77**
- Run stdout/stderr: empty

Exit 77 was read from `System.Diagnostics.Process.ExitCode` after `WaitForExit`. PowerShell `Start-Process -PassThru` left `.ExitCode` unset after the same run; that is a measurement quirk, not a Sting defect. The process did exit, the peer was loopback, and the payload was `hi`.

Matches the claimed localhost roundtrip. The program named the host; the listener was 127.0.0.1 only.

---

## 4. Empty host, invalid host, connection refused (exit 1)

### Empty host

Temp source `tcp_empty.sting`: `return tcp_ask("", 1, "hi");`

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stderr: `error: missing tcp host`

No connect. Matches the empty-host check in the helper.

### Invalid host

Temp source `tcp_badhost.sting`: `return tcp_ask("not-an-ip", 1, "hi");`

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stderr: `error: invalid tcp host`

That is the `inet_pton != 1` path. If the helper still hardcoded 127.0.0.1, this program would have attempted `connect` to loopback:1 and printed `connection refused`, not `invalid tcp host`. It did not. No DNS lookup was performed (`inet_pton` rejects the string locally).

### Connection refused

Bound `127.0.0.1:0`, recorded port **65146**, dropped the listener, then compiled and ran `tcp_ask("127.0.0.1", 65146, "hi")`. Still localhost only.

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- stderr: `error: connection refused`

---

## 5. Two-arg `tcp_ask` is an arity error

Temp source `tcp_arity.sting`: `return tcp_ask(80, "hi");`

- Compiler process exit: **1**
- Exe produced: **no**
- stderr:

```
error: function `tcp_ask` takes 3 argument(s), but 2 were given
 --> C:\Users\Crusher\AppData\Local\Temp\sting-m12-host-verify\tcp_arity.sting:1:27
  1 | fn main() -> i32 { return tcp_ask(80, "hi"); }
     |                           ^
```

The two-arg form is rejected before `cl.exe`. Host is a required argument.

---

## 6. Git

```
$ git log -1 --oneline
7117312 Let tcp_ask take a host from the program instead of hardcoding loopback.
```

Full hash `711731266755966524892008bd0c6a580ef9d462`. This pass did not commit. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) and `BENCHMARKS.md` modifications were left as found.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 121 passed | **121 passed** as claimed |
| localhost `tcp_ask("127.0.0.1", …)` exits 77 | **Reproduced** (unique program; peer 127.0.0.1) |
| empty host exits 1 | **Reproduced** (`error: missing tcp host`) |
| invalid host exits 1 | **Reproduced** (`error: invalid tcp host`) |
| connection refused exits 1 | **Reproduced** (`error: connection refused`) |
| two-arg `tcp_ask` is an arity error | **Reproduced** (compile exit 1, no exe) |
| helper uses `inet_pton` on the program host | **Reproduced** (source + invalid-host path) |
| no DNS | **Reproduced** (no resolver APIs; `inet_pton` only) |
| 127.0.0.1 not hardcoded as destination | **Reproduced** |
| git `7117312` | **Match** |

Passing program ran. Failure modes reproduced. **Verified.**

---

## Defects

None that fail the stated claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or program compiles.
2. Debug `sting.exe` only. No release binary.
3. No `examples/tcp_ask.sting`. The TCP claim is the localhost roundtrip, reproduced independently.
4. Every failed `connect()` prints `error: connection refused`, including whatever Winsock error `connect` actually returned. The claimed message matched.
5. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock lives in the generated helper, not in Sting source.
6. Host must be dotted IPv4. Names, IPv6, and DNS are out of scope for this slice. This pass did not run a second valid IPv4 (only 127.0.0.1 was allowed).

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

# then, using compiler\target\debug\sting.exe and %TEMP%\sting-m12-host-verify\:
# bind 127.0.0.1:0, compile+run tcp_ask("127.0.0.1", port, "hi") (exit 77, peer 127.0.0.1)
# compile+run tcp_ask("", 1, "hi") (exit 1, missing tcp host)
# compile+run tcp_ask("not-an-ip", 1, "hi") (exit 1, invalid tcp host)
# compile tcp_ask(80, "hi") (arity error, no exe)
# drop localhost listener, compile+run tcp_ask("127.0.0.1", port, "hi") (exit 1, connection refused)
```

No other hosts were contacted. No commit.
