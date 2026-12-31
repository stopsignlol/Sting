<p align="center">
  <img src="docs/StingBanner.png" alt="Sting Programming Language" width="760">
</p>

<p align="center">
  <strong>A native systems programming language built for humans and AI agents.</strong><br>
  Zero LLVM · Zero external Cargo dependencies · 3.32 MiB compiler · Byte-identical self-hosting · Faster than checked Rust.
</p>

<p align="center">
  <a href="https://github.com/stopsignlol/Sting/actions/workflows/ci.yml"><img src="https://github.com/stopsignlol/Sting/actions/workflows/ci.yml/badge.svg" alt="Sting CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License"></a>
  <a href="docs/RELEASE_V1.md"><img src="https://img.shields.io/badge/release-v1.0.0-brightgreen.svg" alt="Sting v1.0.0"></a>
  <a href="compiler/Cargo.toml"><img src="https://img.shields.io/badge/cargo%20deps-0-success.svg" alt="Zero Cargo Dependencies"></a>
  <a href="docs/SELFHOST_COMPILER.md"><img src="https://img.shields.io/badge/self--hosted-Stage%202%20%3D%3D%20Stage%203-informational.svg" alt="Self-Hosted Stage 2/3"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick Start</a> ·
  <a href="#language-tour">Language Tour</a> ·
  <a href="#why-sting">Why Sting</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#how-sting-compares">How Sting Compares</a> ·
  <a href="#built-in-pure-sting">Built in Pure Sting</a> ·
  <a href="docs/STING_AI_REF.md">AI Quick Reference</a> ·
  <a href="docs/RELEASE_V1.md">Release Notes</a>
</p>

---

Sting combines Rust-familiar syntax, compile-time ownership without `'a` lifetime annotations, zero-cost compile-time capabilities (`needs(...)`), declarative `wire` binary layouts, and machine-applicable `sting fix` diagnostics inside a **3.32 MiB standalone compiler** with **zero external Cargo dependencies** and **no LLVM**.

The seed compiler lowers checked Sting to clean ISO C11 (invoking GCC, Clang, or MSVC), and ships alongside a **byte-identical Stage 2/3 self-hosted compiler** written in Sting that compiles **53/53** real-world programs natively — from an RFC 6455 WebSocket server and a transactional SQL engine to an ELF64/x86-64 binary differ and a headless browser engine.

## Quick Start

Requires stable Rust and a C11 compiler (`cc`/`gcc`/`clang` on Linux; Visual Studio C++ Build Tools + Windows SDK on Windows; OpenSSL 3 headers/libs only if building HTTPS programs). Zero crates are downloaded for the default build.

**Linux / macOS:**

```sh
git clone https://github.com/stopsignlol/Sting.git && cd Sting
(cd compiler && cargo build --release --locked)
export STING_STD_PATH="$PWD/stdlib"
./compiler/target/release/sting run examples/v1.sting
```

**Windows (PowerShell):**

```powershell
git clone https://github.com/stopsignlol/Sting.git; Set-Location Sting
Push-Location compiler; cargo build --release --locked; Pop-Location
$env:STING_STD_PATH = (Resolve-Path stdlib).Path
.\compiler\target\release\sting.exe run examples\v1.sting
```

**Try the AI edit-check-fix loop:**

```sh
sting check examples/v1.sting            # Fast syntax, type, borrow, and capability check
sting fix --dry-run examples/v1.sting    # Preview deterministic byte-span compiler fixes
sting fix examples/v1.sting              # Apply verified edits automatically
sting test --changed examples/v1.sting   # Dependency-hashed selective test execution
```

## Language Tour

[`examples/v1.sting`](examples/v1.sting) packs eight core Sting features into 26 lines: a declarative `wire` binary format with compile-time magic/range constraints, zero-`'a` compiler-inferred reference returns (`borrow`), compile-time `needs()` purity, local type aliases, tuples with destructuring, `f"..."` string interpolation, checked `Result`, and automatic resource cleanup.

```rust
type Count = i32;

wire Packet {
    magic: u16le = 0xCAFE,
    len: u16le where <= 64,
}

fn borrow(p: &Packet) -> &Packet needs() { p }

fn describe(p: &Packet) -> (Count, String) needs() {
    let size: Count = Packet::wire_size();
    let len = borrow(p).len as i32;
    let message = f"Packet {{len={len}, bytes={size}}}";
    return (size, message);
}

fn main() -> i32 needs(io) {
    let p = Packet { magic: 0xCAFE, len: 12 };
    let bytes = buf_new(4);
    let encoded: Result<(), i32> = p.encode(bytes);
    if !encoded.is_ok() { return 1; }
    let decoded = Packet::decode(bytes, 0).unwrap();
    let (size, message) = describe(&decoded);
    println(message.as_str());
    return size - 4;
}
```

Output: `Packet {len=12, bytes=4}` (exit code `0`). Remove `io` from `needs(io)` on `main` and run `sting fix --dry-run` to watch the compiler synthesize the exact byte-span patch adding `io` back.

## Why Sting

- **Zero LLVM, zero external dependencies, 3.32 MiB binary:** `cargo tree --locked` resolves to `sting v1.0.0` alone. Cold builds from scratch finish in seconds instead of downloading and compiling hundreds of megabytes of LLVM.
- **Memory safety without GC or `'a` lifetime annotations:** Compile-time ownership, disjoint struct-field borrows (`swap(&mut p.x, &mut p.y)`), compiler-inferred reference returns, deterministic LIFO `defer`, recursive auto-`Drop`, RAII `Arena`, and zero-alloc capturing closures.
- **Zero-cost compile-time capabilities (`needs(...)`) & `Secret<T>`:** Declare `needs()` (pure) or `needs(io, fs, net, proc, concurrency, clock)` checked statically across the call graph with **0 bytes of runtime overhead** — plus non-`Copy` volatile-wiped `Secret<T>` that rejects accidental leaks to `io`/`fs`/`net`.
- **Declarative `wire` layouts & bare-metal control:** Define endian-checked binary protocols/headers with `wire` (auto-generating pure `needs()` `wire_size`, `decode`, and `encode`), or drop down to `#[repr(C, align(N))]`, `unsafe` volatile MMIO + `memory_fence()`, `sting obj --freestanding` (`nm -u` zero-`libc` verified), portable SIMD (`vec4i32`/`vec4f64`), and `--target=wasm32`.
- **Engineered for AI coding loops:** Compact grammar, boolean comparisons, `loop`, `if let`/`while let`/`let ... else`, OR-patterns & `match` guards, machine-readable `--error-format=json` with `"fix"` byte spans, `sting fix`, `sting lsp` (`hover`, `definition`, `codeAction`), `sting test --changed`, and a 41-line [AI Quick Reference](docs/STING_AI_REF.md).
- **Checked performance & replayable proofs:** Overflow-checked math via `__builtin_*_overflow` beats checked Rust and checked C out of the box, paired with independently replayable `sting proof` certificates and opt-in `--experimental-pco`.

## Benchmarks

Measured across **31 interleaved rounds** (3 warmup rounds, randomized order, seed 104) on Linux x86-64 (`i7-9700`, GCC 13.3.0 `-O3`, `rustc 1.100.1 -O` with overflow checks enabled, Sting 1.0.0 `--release`). Full commands, checksums, and raw JSON samples are in [`bench/suite/RESULTS_V1.md`](bench/suite/RESULTS_V1.md).

| Workload | Sting 1.0.0 (median / p95) | Checked Rust (median / p95) | Checked C (median / p95) | Sting Lead |
| --- | ---: | ---: | ---: | ---: |
| **Hello** (launch + exit `42`) | **0.328** / 0.404 ms | 0.462 / 0.529 ms | 0.347 / 0.401 ms | **1.41×** vs Rust |
| **Compute 3,000** (checked prime/Collatz/GCD) | **1.059** / 1.088 ms | 1.365 / 1.413 ms | 1.194 / 1.266 ms | **1.29×** vs Rust |
| **Compute 25,000** (checked prime/Collatz/GCD) | **29.398** / 30.185 ms | 35.034 / 35.154 ms | 36.550 / 36.770 ms | **1.19×** vs Rust, **1.24×** vs C |

*Transparency note:* Sting also includes an opt-in Unix function-level object cache (`STING_FUNC_CACHE`). Because it measured 16.0% slower on the small 8-function rebuild benchmark (`65.552 ms` vs `56.504 ms`), it remains disabled by default.

## How Sting Compares

| Capability | Sting 1.0 | Blood | Rust | Go | C |
| --- | --- | --- | --- | --- | --- |
| **Default backend** | ISO C11 (zero LLVM) | LLVM | LLVM | Custom SSA | Native C |
| **Compiler dependencies / size** | **0 crates / 3.32 MiB** | LLVM toolchain | Large LLVM toolchain | Go toolchain | Host C compiler |
| **Memory safety** | Compile-time ownership, no GC | Compile-time ownership, no GC | Borrow checker, no GC | Garbage collected | Manual |
| **Lifetime annotations (`'a`)** | **None (compiler-inferred)** | None | Explicit `'a` | N/A (GC) | N/A |
| **Capabilities / effects** | **Zero-cost `needs(...)` + `Secret<T>`** | Typed `needs` / `fails` effects | External crates / manual | None | None |
| **Declarative binary layouts** | **Built-in `wire` synthesis** | `@derive` macros | Proc-macro crates | Reflection / manual | Manual structs |
| **Compiler auto-fix & AI ref** | **`sting fix`, JSON `"fix"`, LSP, 41-line ref** | `AGENTS.md` + incremental store | `cargo fix` / rust-analyzer | `go fix` / `gopls` | External linters |
| **Checked arithmetic speed** | **Beats checked Rust (1.19×)** | Native LLVM | Checked debug / wrapping rel | Wrapping | UB (signed) |
| **Proof-assisted verification** | **Replayable `sting proof` + opt-in PCO** | Property tests / model check | External tools | Testing only | External tools |
| **Self-hosting** | **Stage 2 == Stage 3 (53/53 corpus)** | Self-hosting (pre-alpha) | Self-hosted | Self-hosted | Self-hosted |

## Built in Pure Sting

Instead of stopping at toy examples, this repository verifies **53/53** real Sting programs natively through the self-hosted Stage 2 compiler (plus sanitizer runs under ASan, UBSan, LSan, and TSan):

- **Self-Hosted Compiler ([`selfhost/`](selfhost/)):** Standalone Sting compiler and lexer producing a byte-identical Stage 2/3 fixed point (`2,555,989` bytes / `91,381` lines of `-Wall -Wextra -Werror` C11).
- **15 Zero-Dependency Standard Library Modules ([`stdlib/`](stdlib/)):** Importable anywhere via `use std::...;` — `ws` (RFC 6455 WebSockets with SHA-1/Base64), `sql_lite` (parameterized transactional relational engine with `BEGIN`/`COMMIT`/`ROLLBACK`), `json`, `sha256`, `base64`, `hex`, `crc32`, `csv`, `toml_lite`, `http_util`, `url`, `path`, `semver`, `stats`, and `sort`.
- **Headless Browser Engine ([`browser/`](browser/)):** Pure-Sting HTML/DOM parser, CSS specificity cascade, box layout, RGB24 software rasterizer (BMP/PPM), and controlled events suite (39/39 checks, zero Chromium).
- **Binary Inspection & Reverse-Engineering Suite ([`tools/bin_inspect/`](tools/bin_inspect/)):** ELF64/PE32/Mach-O/Wasm parsers, x86-64 disassembler (`19,773/19,773` lengths & mnemonics matched against `objdump`), ELF64 + normalized x86-64 CFG binary differ, and PCAP decoder.
- **Exact Math & Verification Tools ([`tools/math_proof/`](tools/math_proof/)):** Arbitrary-precision `BigInt`, exact rational linear algebra, forward/reverse automatic differentiation, symbolic differentiation, DPLL SAT solver, Radix-2 FFT, and a pure-Sting SHA-256 proof certificate replayer.
- **Live Concurrent WebSocket Server ([`examples/ws_tcp_echo.sting`](examples/ws_tcp_echo.sting)):** End-to-end loopback RFC 6455 WebSocket-over-TCP server and client (`spawn`, `Channel<T>`, `tcp_*`, SHA-1+Base64 `101` upgrade, masked echo, `PING`/`PONG`, `Close(1000)`), verified clean under ASan, UBSan, LSan, and TSan.

## Toolchain Commands

| Command | Purpose |
| --- | --- |
| `sting <file.sting> -o <out>` | Compile to a native executable (`--release` / `-O3`, `--debug` / `-O0`, `--target=wasm32`) |
| `sting run <file.sting>` | Compile (or reuse incremental cache) and execute |
| `sting check [--error-format=json] <file>` | Fast lex, parse, type, borrow, and capability check |
| `sting fix [--dry-run] <file.sting>` | Preview or apply deterministic compiler-generated fixes |
| `sting test [--changed] <file.sting>` | Run test executable (`--changed` skips unchanged dependency graphs) |
| `sting fmt [--check] [--drop-comments] <file>` | Format canonical syntax (refuses to discard comments unless `--drop-comments`) |
| `sting bench [--iters N] [--json] <file>` | Built-in microbenchmark runner (`min`/`median`/`mean`/`iqr`/`max`) |
| `sting obj [--freestanding] <file> -o <out>` | Emit C-callable or bare-metal freestanding object files |
| `sting lsp` | Zero-dependency stdio JSON-RPC 2.0 Language Server (`diagnostics`, `hover`, `definition`, `codeAction`) |
| `sting pkg <init\|check\|lock\|verify\|build\|run\|test>` | Offline package manifest & deterministic SHA-256 lockfile CLI |
| `sting doc <file.sting> [-o out.md]` | Generate Markdown API documentation |
| `sting proof <file.proof> [--certify]` | Replay exact-integer proof certificates |

## Verification & Known Boundaries

Linux x86-64 is verified across **663** default tests + **722** Cranelift tests (`0` Rust warnings, `20/20` lexer lockstep), **53/53** self-hosted corpus targets, and ASan/UBSan/LSan/TSan fixtures. Reproduce from the repository root on Linux:

```sh
export CARGO_BUILD_JOBS=1
(cd compiler && cargo tree --locked && cargo test --locked --no-fail-fast -- --quiet && cargo test --locked --features cranelift --no-fail-fast -- --quiet && cargo build --locked --release)
bash compiler/tests/review_selfhost.sh --corpus
bash compiler/tests/v1-runtime.sh compiler/target/release/sting
```

Read [`docs/RELEASE_V1.md`](docs/RELEASE_V1.md), [`PROGRESS.md`](PROGRESS.md), and [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) for full details and honest limitations (including the opt-in Cranelift subset, self-hosted subset boundaries, comment-safe formatter guard, and experimental PCO flag).

## License

Licensed under the [MIT License](LICENSE).
