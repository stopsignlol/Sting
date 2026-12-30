# D11 — Can the core stay under 25 MB?

Date: 2026-12-21

The Cranelift stub's release binary is 5,517,824 bytes (5.26 MiB, 5.52 MB).
That is under 25 MB and under 25 MiB. The cheapest test supports keeping
the Tier 0 budget. It does not measure the real core. This stub has no
parser, checker, diagnostics, formatter, `std.core`, or `std.sys`.

Prior art is in `docs/prior-art/d11-core-size.md`. The stub is in
`experiments/d11/`. It is not the Sting compiler and not Phase 1.

## Hypothesis

A host-only Cranelift codegen binary, built in release with no LLVM, stays
under the section 11 Tier 0 budget of 25 MB. If that stub is already over
25 MB, the budget fails before a frontend exists. If the stub is under
25 MB, the budget is still open for the real core, and the cheapest test
has not falsified it.

## Method

Survey first. Candidates, licences, and published sizes are in the prior-art
note. No copyleft source was copied. Cranelift was linked as crates.

Then three small Rust binaries, one Cargo workspace, same release flags:

| Binary | What it does | Dependencies |
|---|---|---|
| `d11-baseline` | `println!("hello, world")` | none |
| `d11-c-emit` | writes a 71-byte `hello.c` | none |
| `d11-cranelift-stub` | emits one COFF object with `main`, a hello string, and a call to `puts` | Cranelift 0.138.2, host ISA |

The stub checks that the object starts with COFF machine `0x8664` and
contains the bytes `hello, world`. The object was then linked and run.
`dumpbin` confirmed `main`, an undefined `puts`, Windows x64 argument
passing in `rcx`, and a return of 0.

Machine:

- HP Notebook, Intel Core i3-6100U @ 2.30 GHz, 2 cores, 4 logical processors
- 12,770,508,800 bytes RAM (Windows `TotalPhysicalMemory`)
- Microsoft Windows 10 Home, 10.0.18363, 64-bit

Toolchain:

- `rustc 1.98.1 (48a229cea 2026-09-01)`, host `x86_64-pc-windows-msvc`
- `cargo 1.98.1 (797e8a9bc 2026-08-05)`
- rustc reports LLVM 22.1.8. That is the host Rust toolchain. The stub
  does not link LLVM. `Cargo.lock` contains no `llvm` or `inkwell` crate.
  `dumpbin /dependents` on the stub lists KERNEL32, ntdll, VCRUNTIME140,
  and UCRT api-ms DLLs. No LLVM DLL.
- Linker: Microsoft Incremental Linker 14.44.35228.0, from VS Build Tools
  2022, MSVC 14.44.35207. `link.exe` is not on `PATH`. rustc found it.

Release flags actually passed to rustc, taken from `cargo build -v`:

```
-C opt-level=3 -C embed-bitcode=no -C codegen-units=16 -C target-cpu=x86-64
```

Also set for the measurement, and not contradicted by that rustc line:
`lto = false`, `debug = false`, `strip = none`, `panic = unwind`,
`incremental = false`, `jobs = 2`.

The user-level Cargo config on this machine sets thin LTO, `codegen-units
= 4`, `-C target-cpu=native`, and `-C link-arg=-fuse-ld=lld`. An empty
`RUSTFLAGS` did not override that config. The first baseline link warned
`LNK4044: unrecognized option '/fuse-ld=lld'; ignored` and still produced
a working binary. The measurement set `RUSTFLAGS=-C target-cpu=x86-64`,
which replaced the config rustflags. The recorded sizes are from that
override, not from the machine's global config.

Cranelift features, from `cargo tree -e features`: `cranelift-codegen`
default features `std`, `host-arch`, `timing`, `unwind`, plus `gimli`.
`all-arch` and `all-native-arch` were not enabled. `cranelift-object`
default feature `unwind` was left on.

Sizes are `Get-Item` lengths of the release `.exe` files. PDB files are
reported separately and are not part of the exe length. The binaries were
not stripped. Section 11 says release distributions use `strip --all`.
An unstripped binary is the larger number. If the unstripped stub is under
budget, a stripped copy of the same build is also under budget.

`cl out\hello.obj` failed with unresolved `puts` and `mainCRTStartup`.
Linking the same object with `libcmt.lib libucrt.lib libvcruntime.lib
kernel32.lib` produced `hello-cranelift.exe`, which printed `hello, world`
and exited 0. The C file from `d11-c-emit` compiled with `cl` and also
printed `hello, world`.

Cold release compilation of the Cranelift dependency graph on this machine
took about 13 minutes and finished. The stub source then failed once on
`global_value`; Cranelift 0.138.2 names that instruction `symbol_value`.
After that fix the stub rebuilt in 7 seconds. The failure was in the stub
source, not in Cranelift.

## Result

| Artifact | Bytes | MiB | MB |
|---|---:|---:|---:|
| `d11-baseline.exe` | 131,072 | 0.125 | 0.131 |
| `d11-c-emit.exe` | 145,920 | 0.139 | 0.146 |
| `d11-cranelift-stub.exe` | 5,517,824 | 5.262 | 5.518 |
| `d11_cranelift_stub.pdb` | 2,609,152 | 2.488 | 2.609 |
| emitted `hello.obj` | 288 | — | — |
| linked `hello-cranelift.exe` | 111,104 | 0.106 | 0.111 |
| linked `hello-c.exe` | 111,104 | 0.106 | 0.111 |

Budget comparisons for the stub exe, 5,517,824 bytes:

| Budget reading | Limit (bytes) | Stub is under? | Headroom (bytes) |
|---|---:|---|---:|
| 25 MB as 25,000,000 | 25,000,000 | yes | 19,482,176 |
| 25 MiB as 26,214,400 | 26,214,400 | yes | 20,696,576 |

Cranelift contribution, stated as differences between binaries built with
the same flags:

- stub minus baseline: 5,386,752 bytes
- stub minus C emitter: 5,371,904 bytes

Those differences are not a section-level attribution. The stub also uses
file I/O and more formatting than the baseline. They are an upper bound on
"everything this stub has that a no-dependency hello-world does not."
`cargo tree -p d11-cranelift-stub` shows the Cranelift crates
(`cranelift-codegen`, `cranelift-frontend`, `cranelift-module`,
`cranelift-native`, `cranelift-object`) and their small dependencies
(`regalloc2`, `gimli`, `object`, `cranelift-assembler-x64`, and the rest
listed by that command). No LLVM crate is in the tree.

The rlibs are much larger than the linked exe.
`libcranelift_codegen-*.rlib` is 33,888,202 bytes and
`libcranelift_assembler_x64-*.rlib` is 28,204,076 bytes. Those files are
compile artifacts. The linker dropped unused code. The shipped size is the
exe. `dumpbin` section sizes on the stub: `.text` 0x43B000 (4,435,968
bytes), `.rdata` 0xDE000 (909,312 bytes).

Reference sizes collected for the survey, not produced by this stub:

| Artifact | Bytes | Note |
|---|---:|---|
| Wasmtime v51.0.2 Windows zip | 12,588,489 | measured download |
| Wasmtime v51.0.2 `wasmtime.exe` | 40,321,024 | measured after unzip; over 25 MB |
| Zig 0.17.1 Windows x86_64 zip | 100,343,666 | ziglang.org index; compressed distro |
| rustc 1.98.1 `rustc_driver-*.dll` on this machine | 192,110,592 | compiler plus LLVM |
| TinyCC 0.9.27 win64 zip | 478 KB published | LGPL-2.1, size floor only |

## Decision

D11's cheapest test supports the 25 MB Tier 0 budget. A host-only
Cranelift stub that emits a hello-world COFF object is 5.52 MB in release
on this machine, with no LLVM in the binary.

The budget is not closed. The stub is codegen only. Phase 1 still has to
add a frontend, diagnostics, a formatter, and later `std.core` and
`std.sys`. Two published artifacts already miss 25 MB on a related
reading: unzipped `wasmtime.exe` is 40,321,024 bytes, and the Zig 0.17.1
Windows zip is 100,343,666 bytes before unpacking. Those are different
products. They are the reason a 5.52 MB stub does not prove the core will
fit.

Keep the 25 MB budget as the target. Do not raise it, and do not lower it,
on this measurement. Re-measure when a real compiler binary exists. A
build with `all-native-arch` was not done; that would be a larger binary
and is outside this cheapest test.

No blocker stopped the measurement. Cranelift 0.138.2 built and ran on
this laptop. The generated object needed an explicit CRT link line after
`cl hello.obj` failed; after that link, the program printed `hello, world`.
