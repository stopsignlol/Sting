![Sting](docs/StingBanner.png)

# Sting 1.0

Sting is a native systems programming language designed for high semantic density, predictable safety, and fast iteration for both humans and AI agents. It ships a Rust-written seed compiler and a byte-identical Stage 2/3 self-hosting compiler written in Sting. The default seed emits C11, uses **zero external Cargo dependencies**, and invokes your system C compiler — no LLVM required. Cranelift is available as an opt-in backend (`--features cranelift`) for a smaller language subset.

[Quick reference](docs/STING_AI_REF.md) | [Release notes](docs/RELEASE_V1.md) | [Benchmarks](bench/suite/RESULTS_V1.md) | [Self-hosted compiler](docs/SELFHOST_COMPILER.md) | [Known limitations](KNOWN_ISSUES.md)

## At a Glance (Verified v1.0.0, Linux x86-64)

| Metric | Verified Result |
| --- | --- |
| Default Cargo dependencies | **0** (`cargo tree --locked` -> `sting v1.0.0`) |
| Standalone release compiler | **3.32 MiB** (`3,478,264 B`, no LLVM) |
| Checked compute (`n = 25,000`, 31 interleaved rounds) | **29.398 ms** vs checked Rust **35.034 ms** (`1.19x`) and checked C **36.550 ms** (`1.24x`) |
| Seed test suites | **663** default + **722** w/ Cranelift, **0 warnings**, **20/20** lexer lockstep |
| Self-hosted bootstrap | Byte-identical **Stage 2 == Stage 3** (`91,381` lines C11), **53/53** native corpus targets |
| Standard library (`stdlib/`) | **15** zero-dependency pure-Sting modules (`use std::...;`) |

Highlights: compile-time ownership & disjoint-field borrows, zero-annotation compiler-inferred reference returns, zero-cost compile-time capabilities (`needs(io, fs, net, proc, concurrency, clock)` & `needs()` purity), declarative `wire` binary layout synthesis, tuples & destructuring, `f"..."` string interpolation, OR-patterns & `match` guards, zero-alloc closures & `Vec` pipelines, RAII `Arena` & volatile-wiped `Secret<T>`, `spawn`/`Channel<T>`, bounded TCP/UDP/HTTP/HTTPS, bare-metal `#[repr(C, align(N))]` + `unsafe` MMIO (`sting obj --freestanding`), `--target=wasm32`, replayable `sting proof` + opt-in `--experimental-pco`, and machine-applicable `sting fix` + `sting lsp` quick-fixes.

## Build and run

Use stable Rust and a C11 compiler. Linux uses `cc`, GCC or Clang. Windows requires Visual Studio C++ Build Tools and a Windows SDK. Use OpenSSL 3 development headers and libraries for HTTPS programs.

From the repository root on Linux, run:

```sh
export CARGO_BUILD_JOBS=1
(cd compiler && cargo build --release --locked)
export STING_STD_PATH="$PWD/stdlib"
compiler/target/release/sting run examples/v1.sting
```

In Windows PowerShell, run:

```powershell
$env:CARGO_BUILD_JOBS = '1'
Push-Location compiler
cargo build --release --locked
Pop-Location
$env:STING_STD_PATH = (Resolve-Path stdlib).Path
.\compiler\target\release\sting.exe run examples\v1.sting
```

## Describe a packet

[This executable example](examples/v1.sting) defines a four-byte wire format. The compiler infers that the reference returned by `borrow` comes from its sole reference argument. The pure function returns the wire size and an owned message together.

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

The output is `Packet {len=12, bytes=4}`. Doubled braces print literal braces. The other braces insert local values.

## Everyday commands

With `sting` on your path, use `sting check file.sting` for diagnostics and `sting fix --dry-run file.sting` to preview suggested edits. For example, remove `io` from the example's `needs(io)` and preview the fix. Run `sting fix file.sting` to apply supported edits. Use `sting fmt --check file.sting` before formatting. The writer refuses to discard comments unless you pass `--drop-comments`.

Other built-in commands include `sting test [--changed]`, `sting bench`, `sting pkg`, `sting doc`, `sting lsp`, `sting obj [--freestanding]`, `sting proof`, and `--target=wasm32`.

Run Cargo commands in [compiler/](compiler/). Use `cargo test --no-fail-fast -- --quiet` for the seed and add `--features cranelift` for the optional backend. After building the release seed, run `bash compiler/tests/review_selfhost.sh --corpus` from the repository root on Linux.

## Repository layout

- [compiler/](compiler/) — Zero-dependency Rust seed compiler (`sting v1.0.0`), C11 runtimes, LSP, package CLI, proof checker, and 111 integration test suites
- [selfhost/](selfhost/) — Stage 2/3 self-hosted Sting compiler and lexer
- [stdlib/](stdlib/) — 15 pure-Sting modules (`base64`, `crc32`, `csv`, `hex`, `http_util`, `json`, `path`, `semver`, `sha256`, `sort`, `sql_lite`, `stats`, `toml_lite`, `url`, `ws`)
- [examples/](examples/) — Executable examples including `v1.sting` and `ws_tcp_echo.sting` (live RFC 6455 WebSocket-over-TCP)
- [browser/](browser/) — Pure-Sting headless DOM, CSS, layout, software rasterizer, and controlled events engine
- [tools/](tools/) — Pure-Sting binary inspection & ELF64/x86-64 CFG diffing (`bin_inspect/`), exact math & proof replay (`math_proof/`), and offline package solver (`sting_pkg/`)
- [bench/](bench/) — Interleaved runtime/rebuild benchmarks and AgentBench harness

See [verification history](PROGRESS.md) for the tested configurations and [known limitations](KNOWN_ISSUES.md) for platform and subset boundaries. The self-hosted compiler implements a subset of the seed language. The experimental proof-guided optimizer remains off by default.

## License

Dual-licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
