# M12 independent verification (bounded slice)

Date: 2026-12-21. Host: Windows 10. rustc 1.98.1 (48a229cea 2026-09-01), cargo 1.98.1 (797e8a9bc 2026-08-05).
`cl.exe` was **not** on PATH. The compiler still produced native exes (layout discovery finds MSVC).
Git: `728494c` (`728494ce735827bc264237d35a716dd917a94b47`) `Add bounded M12 file I/O, localhost TCP, and join-thread builtins.`
This pass did not commit. No compiler source was edited. This file is the only write.

**Verdict: verified for the bounded slice only.** File I/O ran. Localhost TCP ran. Join-thread ran. Missing-file and connection-refused failures reproduced. A unique non-example file program ran. This is **not** full M12, **not** `std.net`, and **not** the PLAN.md / ROADMAP backend swap.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `cargo test --jobs 1`: 117 passed | **117 passed, 0 failed, 0 ignored** |
| `file_byte` example exits 65 | **65** (`examples/file_byte.sting`, CWD `examples/`) |
| localhost `tcp_ask` exits 77 | **77** (no `examples/tcp_ask.sting`; unique temp program + 127.0.0.1 listener) |
| `thread_val` exits 9 | **9** |
| missing file exits 1 | **exit 1**; stderr `error: cannot open file` |
| connection refused exits 1 | **exit 1**; stderr `error: connection refused` |
| `tcp_ask` connects only to 127.0.0.1 | **Confirmed.** Host is not an argument; emitted C hardcodes `htonl(0x7F000001u)`. Independent listener bound `127.0.0.1`; peer was `127.0.0.1`. Passing a host string is a Sting type error. No public-internet contact. |
| `spawn` is a diagnostic | **Confirmed.** Compile exit 1, no exe, `unsupported syntax \`spawn\`` |
| git `728494c` | `git log -1 --oneline` is exactly that commit |
| not full M12 | **Confirmed.** See “What full M12 still lacks” |

Verified only because the passing programs ran **and** both failure modes reproduced, and because a unique file program was not hardcoded to the example.

---

## 1. Source inspection

Files read: `HANDOFF.md`, `PROGRESS.md`, `KNOWN_ISSUES.md`, `SPEC.md`, `ROADMAP.md`, `examples/file_byte.sting`, `examples/file_byte.txt`, `examples/thread_val.sting`, `compiler/tests/fail/spawn.sting`, `compiler/tests/m12.rs`, `compiler/src/check.rs` (`register_builtins`), `compiler/src/codegen.rs` (`RUNTIME_HELPERS`), `compiler/src/link.rs` (`ws2_32.lib`), `compiler/src/lex.rs` (`UNSUPPORTED` includes `"spawn"`), `compiler/src/parse.rs` (`reject_unsupported`). `PLAN.md` was read, not edited. `experiments/` and `harness/` were not edited.

Pipeline is still source → lex → parse → check → C11 emit → `cl.exe`. Builtins are crate-root functions always in scope:

- `file_byte(path: str, index: i32) -> i32`
- `tcp_ask(port: i32, msg: str) -> i32`
- `thread_val(n: i32) -> i32`

`tcp_ask` has **no host parameter**. The emitted helper sets `addr.sin_addr.s_addr = htonl(0x7F000001u)` (127.0.0.1) and connects to that address on `port`. The language cannot name a host other than 127.0.0.1. That is a current limitation of this slice, not an accidental omission in the example. This pass did not attempt to reach an external host.

There is **no** `examples/tcp_ask.sting`. The HANDOFF / PROGRESS claim is the localhost roundtrip (listener 127.0.0.1, response byte 77), which lives in `compiler/tests/m12.rs` and was reproduced here with a unique temp program.

`spawn` is in the lexer `UNSUPPORTED` list. The parser turns it into `unsupported syntax \`spawn\`; this compiler slice does not implement it` with `file:line:col`. It is not a language feature.

Independent programs were written under `%TEMP%\sting-m12-verify\`, not under `examples/`.

---

## 2. `cargo test --jobs 1`

Working directory: `C:\Users\Crusher\Desktop\Sting\compiler`

```
$env:CARGO_BUILD_JOBS = "1"
cargo test --jobs 1
```

Cargo finished the test profile in 0.07s (crate already built). Wall clock for the run was ~29 s. Actual counts:

| Suite | Passed | Failed | Ignored |
|---|---|---|---|
| lib (`src/lib.rs`) | **50** | 0 | 0 |
| bin (`src/main.rs`) | 0 | 0 | 0 |
| integration `tests/m12.rs` | **8** | 0 | 0 |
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

**Total: 117 passed, 0 failed.** Matches 50 lib + 8 M12 + 4 M11 + 6 M2 + 6 M3 + 10 M4 + 7 M5 + 6 M6 + 5 M7 + 7 M8 + 8 M9.

M12 tests: `file_byte_reads_temp_file`, `missing_file_is_runtime_error`, `tcp_ask_localhost_roundtrip`, `tcp_connection_refused_is_runtime_error`, `thread_val_exits_9`, `spawn_keyword_is_rejected`, `string_as_i32_is_sting_error`, `existing_examples_still_run`. Finished in 4.31s.

Lib tests named for this slice: `check::tests::builtins_typecheck`, `codegen::tests::builtins_emit_runtime_helpers`.

Host note (not a Sting language failure): each Rust link printed `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'; ignored`. Tests still passed.

Sections 3–8 re-ran the language claims with `compiler\target\debug\sting.exe` against temp outputs, not by trusting the integration-test assertions.

---

## 3. Compile and run `examples/file_byte.sting`

Binary: `compiler\target\debug\sting.exe` (present after `cargo test`). Outputs under `%TEMP%\sting-m12-verify\` so this pass did not add workspace artifacts besides this report.

`examples/file_byte.txt` is one byte: `65` (`A`). The source path is CWD-relative `"file_byte.txt"`. Compiled and run with CWD `examples/`.

```
sting examples\file_byte.sting -o %TEMP%\sting-m12-verify\file_byte.exe
```

- Compiler process exit: **0**
- Exe produced: **yes** (154112 bytes)
- Compile stdout/stderr: empty
- Process exit: **65**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 4. Compile and run `examples/thread_val.sting`

```
sting examples\thread_val.sting -o %TEMP%\sting-m12-verify\thread_val.exe
```

- Compiler process exit: **0**
- Exe produced: **yes**
- Compile stdout/stderr: empty
- Process exit: **9**
- Run stdout/stderr: empty

Matches the claimed exit.

---

## 5. Localhost `tcp_ask` (no checked-in example)

There is no `examples/tcp_ask.sting`. This pass started a `System.Net.Sockets.TcpListener` bound to **127.0.0.1:0** (ephemeral port **65072**), compiled a unique program, and ran it. No public-internet address was used.

Temp source `%TEMP%\sting-m12-verify\tcp_ask.sting`:

```
fn main() -> i32 {
    return tcp_ask(65072, "hi");
}
```

Listener accepted, read payload `hi` (2 bytes), wrote one response byte `77`.

- Bind address: **127.0.0.1:65072**
- Peer: **127.0.0.1:65074**
- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **77**
- Run stdout/stderr: empty

Matches the claimed localhost roundtrip. The peer was loopback.

### Host cannot be named

Temp source `tcp_host.sting`: `return tcp_ask("127.0.0.1", 80);`

- Compiler process exit: **1**
- Exe produced: **no**
- stderr: `error: expected \`i32\`, found \`str\`` at the string argument

Temp source `tcp_arity.sting`: `return tcp_ask(80, "hi", "extra");`

- Compiler process exit: **1**
- Exe produced: **no**
- stderr: `error: function \`tcp_ask\` takes 2 argument(s), but 3 were given`

The builtin is `(port, msg)` only. The host is baked into the C helper as `127.0.0.1`. **Current limitation:** the language cannot name a host other than 127.0.0.1.

---

## 6. Missing file and connection refused

### Missing file

Temp program `file_byte` of `%TEMP%\sting-m12-verify\no-such-file-m12.bin` (file not created).

- Compiler process exit: **0** (compile succeeds; failure is at run time)
- Exe produced: **yes**
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact):

```
error: cannot open file
```

### Connection refused

Bound `127.0.0.1:0`, recorded port **65076**, dropped the listener, then compiled `tcp_ask(65076, "hi")` and ran it. Still localhost only.

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **1**
- Run stdout: empty
- Run stderr (exact):

```
error: connection refused
```

Both failure modes reproduced as claimed.

---

## 7. Unique file program (not the example)

Temp file `%TEMP%\sting-m12-verify\unique.bin` bytes `88,89,90,104,105,33` (`XYZ` + `h` `i` `!`). Index **3**, not 0. Path is not `file_byte.txt`. Expected byte 104 (`h`), not 65.

Temp source `%TEMP%\sting-m12-verify\unique_read.sting`:

```
fn main() -> i32 {
    return file_byte("C:/Users/Crusher/AppData/Local/Temp/sting-m12-verify/unique.bin", 3);
}
```

- Compiler process exit: **0**
- Exe produced: **yes**
- Process exit: **104**

Not 65. `file_byte` is not hardcoded to the example filename or index 0.

---

## 8. `spawn` is a diagnostic

```
sting compiler\tests\fail\spawn.sting -o %TEMP%\sting-m12-verify\spawn.exe
```

- Compiler process exit: **1**
- Exe produced: **no**
- stdout: empty
- stderr does **not** contain `C2440` or `cl.exe`
- Diagnostic:

```
error: unsupported syntax `spawn`; this compiler slice does not implement it
 --> C:\Users\Crusher\Desktop\Sting\compiler\tests\fail\spawn.sting:2:5
  2 |     spawn foo();
    |     ^
```

Sting `error:` + `file:line:col`. Lexer/parser rejection; it does not reach `cl.exe`. `spawn` is not implemented.

---

## 9. Git

`git log -1 --oneline`:

```
728494c Add bounded M12 file I/O, localhost TCP, and join-thread builtins.
```

Matches the claimed checkpoint. Full hash `728494ce735827bc264237d35a716dd917a94b47`. Untracked trees (`PLAN.md`, `docs/`, `experiments/`, `harness/`, `README.md`) were not committed by this pass.

---

## Milestone result

| Claim | This pass |
|---|---|
| `cargo test --jobs 1`: 117 passed | **117 passed** as claimed |
| `file_byte` example exits 65 | **Reproduced** |
| localhost `tcp_ask` exits 77 | **Reproduced** (unique program; no example file) |
| `thread_val` exits 9 | **Reproduced** |
| missing file exits 1 | **Reproduced** (`error: cannot open file`) |
| connection refused exits 1 | **Reproduced** (`error: connection refused`) |
| `tcp_ask` is 127.0.0.1 only | **Reproduced** (hardcoded helper + type error on host string + loopback peer) |
| unique `file_byte` (other path, index 3) | **Reproduced** (exit 104) |
| `spawn` is a diagnostic | **Reproduced** |
| git `728494c` | **Match** |
| not full M12 | **Agreed** |

Passing programs ran. Both failure modes reproduced. Unique file program was not the example. **Verified for the bounded slice only.**

---

## What full M12 still lacks

This pass verifies the **bounded** file / localhost-TCP / join-thread slice. It does not close ROADMAP M12 or PLAN.md systems-net.

1. **ROADMAP M12** (“Replace or keep the C backend after D11”) is **not started**. The pipeline is still C11 emit + `cl.exe`. There is no Cranelift in this crate. PLAN.md §12’s default remains “Cranelift first”; that decision is not closed here.
2. **`std.net` is absent.** No HTTP/1.1, pooling, TLS, browser TLS profile, DNS, or named hosts. `examples/std.sting` is an ordinary module file, not a stdlib search path.
3. **Host is not a language argument.** `tcp_ask(port, msg)` always connects to 127.0.0.1. There is no public-internet client in this slice.
4. **File I/O is one-byte local `fopen`/`fgetc`.** No write, no directory API, no sandbox policy.
5. **TCP is one connect / send / recv-one-byte.** No listen builtin, no TLS, no HTTP.
6. **`thread_val` is one `CreateThread` + join of an `i32`.** D4 automatic parallelism is open. `spawn` is a rejected keyword, not a runtime.
7. **No general string type.** String literals exist only as `str` arguments to builtins; the `str` keyword is still rejected.

Those gaps are the claimed bound, not defects of this slice.

---

## Defects

None that fail the stated bounded-slice claims.

Observations that are **not** claim failures:

1. `LINK : warning LNK4044: unrecognized option '/fuse-ld=lld'` while linking the Rust `sting` binary. Host rustc/MSVC mismatch. Did not fail tests or example compiles.
2. Debug `sting.exe` only. No release binary.
3. No `examples/tcp_ask.sting`. The TCP claim is the localhost roundtrip, reproduced independently.
4. Every failed `connect()` prints `error: connection refused`, including whatever Winsock error `connect` actually returned. The claimed message matched.
5. Backend is still emit-C + `cl.exe` + `ws2_32.lib`. Winsock lives in the generated helper, not in Sting source.
6. `tcp_ask` cannot name a host. Confirmed as a **current limitation** of the language slice.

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

# then, using compiler\target\debug\sting.exe:
# compile+run examples\file_byte.sting from CWD examples\ (exit 65)
# compile+run examples\thread_val.sting (exit 9)
# compile+run %TEMP%\sting-m12-verify\unique_read.sting (exit 104)
# compile+run missing-file program (exit 1, cannot open file)
# compile tests\fail\spawn.sting (exit 1, no exe)
# bind 127.0.0.1:0, compile+run unique tcp_ask (exit 77, peer 127.0.0.1)
# compile tcp_ask("127.0.0.1", 80) (type error, no exe)
# drop localhost listener, compile+run tcp_ask (exit 1, connection refused)
```

No `PLAN.md`, `experiments/`, `harness/`, `BENCHMARKS.md`, or `compiler/` source was edited. This file is the only write from this pass.
