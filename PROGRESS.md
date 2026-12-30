# Sting release verification

## 1.0.0 | December 30, 2026

The Linux seed and its 15 standard modules are installed on sting-node. The promoted binary is 3,478,264 bytes (3.32 MiB), SHA-256 `bff74cff7a4025885037c522eefcb419de2c2d55475506e6234611a8d7fec3ab`. It passed live import, wire round-trip and WebSocket smoke checks. The prior M104 binary is preserved as `sting.m104.bak` (10,042,016 bytes).

| Milestone | Linux verification |
| --- | --- |
| Default features removed | 659 default tests and 718 with Cranelift |
| Boolean comparisons, formatter protection and dynamic buffers | 661 default tests |
| Loops, aliases, interpolation, literal matching and standard imports | 663 default tests |
| Self-host sync | 663 default tests, 53 native targets plus eight fixtures |
| Final 1.0.0 build | 663 default tests and 722 with Cranelift across 111 results each, no failures or Rust warnings |

The original lexer tags remain unchanged. Both final configurations passed 20/20 M39 cases. Cargo's default dependency tree contains only `sting v1.0.0`. Stage 1 was 452,072 bytes and Stage 2 was 486,520 bytes. Stage 2 and Stage 3 produced identical C at 2,555,989 bytes and 91,381 lines. The corpus includes all 15 standard tests, 19 examples, the package tool, six binary inspection targets, six math targets and six browser targets.

## Reproduce

From the project root on Linux with GCC, Rust, Python and OpenSSL 3 development files installed, run

```sh
export PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=1
cd compiler
cargo tree --locked
cargo build --release --locked
STING_TEST_TLS=1 cargo test --no-fail-fast -- --quiet
STING_TEST_TLS=1 cargo test --features cranelift --no-fail-fast -- --quiet
ASAN_OPTIONS=detect_leaks=1 UBSAN_OPTIONS=halt_on_error=1 STING_TEST_TLS=1 STING_REVIEW_SANITIZERS=address,undefined cargo test --test m101_review --test m102_http --test m108_tuples_conv_udp -- --quiet
cd ..
bash compiler/tests/review_selfhost.sh --corpus
bash compiler/tests/v1-runtime.sh compiler/target/release/sting
```

The optional backend ran in a separate target directory. The focused Rust test runs passed 13, 3 and 4 tests respectively. Runtime scripts compile C with `gcc -std=c11 -O2 -Wall -Wextra -Werror`. The concurrent fixture uses 300 buffer handles per worker, checks retained content and rejects stale handles after release. The showcase ran under ASan, UBSan and leak detection. Both concurrent programs passed those checks and TSan. See the [release notes](docs/RELEASE_V1.md) for the TSan startup issue.

The [fresh benchmark](bench/suite/RESULTS_V1.md) used the installed compiler. Windows CI has been defined but has no verified run recorded here.
