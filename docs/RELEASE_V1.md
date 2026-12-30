# Sting 1.0.0 release notes

December 30, 2026 | Linux x86-64 verified | Windows CI configured

The default Rust seed has no external Cargo dependencies. It generates C11 and invokes a host C compiler. The optional Cranelift backend remains a subset. The [README](../README.md) covers installation and the [quick reference](STING_AI_REF.md) covers source syntax.

## Migrating from 0.1

- Comparisons produce `bool`. Replace `let ok: i32 = x > 0;` with `let ok = x > 0;` or `let bit = (x > 0) as i32;`. A boolean condition works directly in `requires` and `ensures`.
- Run `sting fmt --check` to inspect formatting status. File writes that discard comments require `--drop-comments`. Editor formatting declines commented documents.
- Set `STING_STD_PATH` to the directory containing standard modules, or install `stdlib` beside the compiler or in its parent installation directory. Use `mod std::hex;` or `use std::hex::err_invalid_char;`.
- Code that expected allocation 65 to fail should enforce its own resource limit. Byte limits are still per buffer. Handle allocation and release are synchronized in threaded programs.
- Build with `cargo build --release --features cranelift` from `compiler/` to enable the optional backend. The default build rejects explicit Cranelift requests.

## Language and tooling

The seed supports statement loops, module-local type aliases, literal string and boolean matches, pure substring tests, and identifier interpolation with escaped braces. It retains M108 tuples, integer conversions and UDP. [The packet example](../examples/v1.sting) encodes and decodes a wire value, borrows it with an inferred lifetime, and returns an owned interpolated message in a tuple.

To try a checked edit, replace `needs(io)` with `needs()` on the example's entry point in a scratch copy. Run `sting fix --dry-run copy.sting` and then `sting fix copy.sting`. The verified edit adds `io` back to the existing annotation.

## Verification

| Linux check | Result |
| --- | --- |
| Default seed | 663 passed, no failures or Rust warnings |
| Seed with Cranelift | 722 passed, no failures or Rust warnings |
| Lexer lockstep | 20/20 in each configuration |
| Self-hosted C output | Identical Stage 2 and Stage 3, 2,555,989 bytes and 91,381 lines each |
| Native self-host corpus | 53/53 plus eight additional fixtures |
| Release seed | 3,478,264 bytes (3.32 MiB) |

The native WebSocket echo and concurrent buffer fixture passed ASan, UBSan, leak detection and TSan. One earlier TSan launch terminated without a diagnostic. Five consecutive executions of that binary passed with address randomization disabled. The final script uses `setarch -R` for TSan when supported. Windows source paths were reviewed. A hosted MSVC result is pending.

The [benchmark record](../bench/suite/RESULTS_V1.md) includes raw timings and tool versions. Median process time on checked compute at 25,000 was 29.398 ms for Sting, 35.034 ms for Rust and 36.550 ms for C. The optional cache increased rebuild time on this example.

Read [known limitations](../KNOWN_ISSUES.md) and [reproduction commands](../PROGRESS.md) before deployment.
