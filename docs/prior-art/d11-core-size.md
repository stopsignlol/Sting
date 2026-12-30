# D11 prior art: can a core compiler stay under 25 MB?

Date: 2026-12-21. Question from PLAN.md section 13: can the Tier 0 core
(compiler, `std.core`, `std.sys`, formatter, diagnostics) stay under 25 MB
with no bundled LLVM? This survey covers codegen backends and published
compiler distributions. It does not design the Sting compiler.

Size figures below are archive or file sizes as published, not estimates,
unless a sentence says otherwise. "MiB" is 1024-based when the source used
that unit. Byte counts are exact.

## Candidates

### 1. Cranelift (`cranelift-*` crates in bytecodealliance/wasmtime)

Licence: Apache-2.0 WITH LLVM-exception. Confirmed in
`cranelift/codegen/LICENSE` and on crates.io for `cranelift` 0.139.0
(published 2026-12-21, MSRV 1.98.0). The LLVM exception lets a compiled
program embed Cranelift object code without the Apache NOTICE conditions
in sections 4(a), 4(b), and 4(d). Safe to study and to link. Do not copy
Cranelift sources into the Sting tree; bind the crates.

What it is: a retargetable machine-code generator. It is not a language
compiler. Frontends lower to CLIF; `cranelift-object` writes ELF, COFF, or
Mach-O through the `object` crate; `cranelift-jit` emits executable memory.

Dependency weight: Rust, no C toolchain, no LLVM. `cranelift-codegen` 0.140
dev `Cargo.toml` depends on `regalloc2`, `cranelift-assembler-x64`,
`hashbrown`, `target-lexicon`, `smallvec`, `bumpalo`, `gimli` (unwind
feature), and a few small crates. ISA features are explicit: `x86`,
`arm64`, `s390x`, `riscv64`, `pulley`, with `host-arch` as the default.
`all-native-arch` compiles every native ISA into one binary. The host-only
build is the relevant weight for a single-target core.

What it got right: codegen is a library with a stable-enough crate split
(codegen, frontend, module, native, object). Compile speed is the product
goal, which matches PLAN.md section 2 (no LLVM in the dev loop). Host-only
ISA features keep unused architectures out of the binary.

What it got wrong: Cranelift does not do function inlining or broad
load/store optimization. bjorn3, on rust-lang/rust#123345 (2024-04-02),
states that this makes Cranelift binaries larger than LLVM's. A 2024-12-12
Wasmtime measurement (Linux x86_64, documented in "Building a Minimal
Embedding") put release `libwasmtime.so` at 19 MB with default features and
2.1 MB with `--no-default-features`, which removes the compiler. That 2.1 MB
figure is a runtime without Cranelift, not a compiler. Windows COFF unwind
via `ObjectBuilder::unwind_info` is documented as a silent no-op; Mach-O
eh_frame emission panics. Inko 0.11.0 (2023-05-19) prototyped a Cranelift
backend and rejected it for maturity; that rejection is historical, and
Wasmtime has shipped Cranelift as its production backend since.

Verdict: **Bind** for codegen. The mechanism is large and ISA-specific.
Reimplementing an x86_64 backend to save a dependency fails the "better
than the 400 lines" test by a wide margin.

### 2. Wasmtime CLI (bytecodealliance/wasmtime)

Licence: Apache-2.0 WITH LLVM-exception (`LICENSE`, and `wasmtime-cli`
`Cargo.toml` on tag v51.0.2). Same study-and-link rule as Cranelift. The
CLI is a WebAssembly runtime, not a language compiler. It is the production
artifact that actually ships Cranelift.

Dependency weight: Cranelift plus Wasm parsing, a runtime, and (in the
default CLI) WASI. No bundled LLVM in the published CLI zip.

Published size, GitHub release v51.0.2 (2026-12-17):

| Artifact | Published size |
|---|---|
| `wasmtime-v51.0.2-x86_64-windows.zip` | 12.0 MB |
| `wasmtime-v51.0.2-x86_64-windows-c-api.zip` | 25.9 MB |
| `wasmtime-v51.0.2-x86_64-linux.tar.xz` | 11.3 MB |
| `wasmtime-v51.0.2-x86_64-mingw.zip` | 19.9 MB |

Measured on this machine, 2026-12-21, by downloading that Windows zip:

| File | Bytes |
|---|---:|
| `wasmtime-v51.0.2-x86_64-windows.zip` | 12,588,489 |
| unzipped `wasmtime.exe` | 40,321,024 |
| unzipped `LICENSE` | 12,243 |
| unzipped `README.md` | 7,674 |

The zip is under 25 MB. The executable is 40.32 MB (38.45 MiB), over
25 MB. The 2024-12-12 Wasmtime doc measurement of 19 MB for
`libwasmtime.so` is a Linux shared library, not this Windows CLI.

What it got right: a real Cranelift-based tool ships as a 12.0 MB
compressed Windows zip.

What it got wrong: the zip is not the on-disk size. `wasmtime.exe` from
that zip is 40,321,024 bytes, which is over 25 MB, and it still has no
language frontend, formatter, or diagnostics for a source language. The C
API zip (25.9 MB compressed) already crosses 25 MB before unpacking.
Minimal builds that drop Cranelift shrink a lot and also stop being
compilers. A Cranelift tool can miss a 25 MB on-disk budget even when its
download archive looks small.

Verdict: **Ignore** as a dependency. Study the size and the feature flags.
Sting does not embed a Wasm runtime to get codegen.

### 3. rustc_codegen_cranelift (`cg_clif`, rust-lang/rustc_codegen_cranelift)

Licence: MIT and Apache-2.0, both present as `LICENSE-MIT` and
`LICENSE-APACHE` on the default branch (fetched 2026-12-21). Safe to study
and reimplement. The crate links Cranelift 0.138.0 with
`all-native-arch`.

Dependency weight: this is a rustc codegen backend, not a standalone
compiler. It needs a nightly rustc. Cranelift is the codegen; LLVM is not
linked into the backend itself. rustc's driver still exists beside it.

Published size: bjorn3, rust-lang/rust#151061 (2026-01-13), measured the
cg_clif dylib built from the cg_clif repo at about 15 MB, of which almost
1 MB was the `.rmeta` section. The rustc dist component
`rustc-codegen-cranelift-nightly-x86_64-unknown-linux-gnu.tar.xz` was 2.5 MB
before that change and 2.3 MB after (compressed). A 2022 cargo-binstall
experiment (passcod) built one project with cg_clif release at 30 MB versus
4.7 MB with LLVM release; that is the *user program*, and it shows
Cranelift's weaker optimization, not the compiler's size.

What it got right: Cranelift can replace LLVM inside a real compiler
backend, and the backend dylib alone has been measured near 15 MB.

What it got wrong: 15 MB is the backend, measured once, on one build. It
does not include rustc's frontend. cg_clif enables every native ISA
(`all-native-arch`), so it is an upper-ish reference for Cranelift itself,
not a host-only stub. Debug-info and unwind support are incomplete relative
to LLVM.

Verdict: **Borrow the idea** of a host codegen backend with an explicit ISA
feature set. **Do not bind** cg_clif. It is rustc-shaped.

### 4. Wasmer (wasmerio/wasmer)

Licence: MIT (`LICENSE`, copyright Wasmer, Inc.). Safe to study and
reimplement. Wasmer can select Cranelift, a single-pass compiler, or LLVM.

Dependency weight: a Wasm runtime. The LLVM backend is exactly the weight
PLAN.md section 11 forbids. Cranelift is optional, not a reason to depend
on Wasmer.

What it got right: backends are selectable, so LLVM is not mandatory.

What it got wrong: the project is a Wasm runtime with a larger surface than
codegen. Binding it would import that surface.

Verdict: **Ignore**.

### 5. Zig distribution (ziglang/zig) — size reference, not a Cranelift candidate

Licence: MIT (`LICENSE`, "The MIT License (Expat)", copyright Zig
contributors). Safe to study and reimplement. Zig's compiler is not
Cranelift-based. Its self-hosted backend is the relevant comparison: a
systems-language compiler distributed without a bundled LLVM.

Dependency weight of the official distribution: one executable plus `lib/`.
`lib/` contains the standard library in source form and the libc, libc++,
and other headers used for cross compilation. Andrew Kelley, ziglang/zig
#7872 (2021-03-31), kept that layout on purpose. The download page
describes an install as the executable plus `lib/`.

Published size, ziglang.org download index (`index.json`, version 0.17.1,
date 2026-11-02):

| Artifact | Bytes | MiB |
|---|---:|---:|
| `zig-x86_64-windows-0.17.1.zip` | 100,343,666 | 95.69 |
| `zig-x86_64-linux-0.17.1.tar.xz` | 57,411,036 | 54.75 |
| source `zig-0.17.1.tar.xz` | 23,183,076 | 22.11 |

The download page lists the Windows x86_64 zip as 96 MiB, matching the
byte count. The unzipped tree is larger. A third-party file listing
(addremoveprograms.com, fetched 2026-12-21) reports `zig.exe` at 181.3 MB
for 0.17.1; that page is not Zig's own index, so the zip byte count above
is the primary figure and the 181.3 MB exe is secondary.

What it got right: no bundled LLVM, std shipped as source, one archive
that runs without an installer.

What it got wrong for this budget: the Windows compiler distribution is
about 96 MiB compressed, several times 25 MB. Much of that is cross-libc
headers and the standard library, which Tier 0 also has to carry in some
form (`std.core`, `std.sys`). Zig is evidence that a real compiler *distro*
overshoots 25 MB even without LLVM. It is not evidence that a host-only
codegen stub overshoots 25 MB.

Verdict: **Ignore** as code. Use as the size reference.

### 6. QBE (c9x.me/compile, mirror 8l/qbe) — small non-LLVM backend

Licence: MIT (`LICENSE`, copyright 2015-2017 Quentin Carbonneaux). Safe to
study and reimplement.

Dependency weight: a C backend that emits assembly. No LLVM, no Rust.

Published size: Arch Linux package `qbe` 1.3-1 (built 2026-06-01) is
113.3 KB packaged and 327.7 KB installed. That is the whole backend.

What it got right: a machine-code backend can be a few hundred KB when it
emits assembly and leaves assembling and linking to the system toolchain.

What it got wrong: small ISA coverage, no object-file emitter comparable
to Cranelift's, and no production language frontend. Size this small means
the system assembler and linker are not counted.

Verdict: **Borrow the idea** that emitting a lower-level form keeps the
compiler small. **Do not bind.** PLAN.md section 12 already picks Cranelift
ahead of a C backend as the reversible default.

### 7. chibicc (rui314/chibicc) — C compiler that emits assembly

Licence: MIT (`LICENSE`, copyright 2019 Rui Ueyama). Safe to study and
reimplement. Debian's packaging adds GPL-2+ only for `debian/*`; upstream
is MIT.

Dependency weight: a single C program. It shells out to an assembler and
linker. No LLVM.

What it got right: a real (if small) C compiler, including one that can
compile itself, stays in the toy-compiler size class by emitting assembly
instead of linking a codegen library.

What it got wrong: it is a C compiler, not a systems-language backend, and
it is a teaching/book compiler. Maintenance is the author's side project.
Generated code quality is not the goal.

Verdict: **Borrow the idea** of textual emission as a size contrast.
**Do not bind.**

### 8. TinyCC (TinyCC/tinycc) — C compiler size contrast, copyleft

Licence: GNU LGPL-2.1. Confirmed from `COPYING` on branch `dev`, and from
the Windows notes in `win32/tcc-win32.txt`. Safe to study. Not safe to copy
into a permissively licensed tree. PLAN.md section 19.4: LGPL may be bound
by dynamic linking or shipped as a separate binary, never copied in.

Dependency weight: the compiler is the distribution. Official Windows
binary zips on download.savannah.nongnu.org (2017-12-17):

| File | Size |
|---|---|
| `tcc-0.9.27-win64-bin.zip` | 478 KB |
| `tcc-0.9.27-win32-bin.zip` | 472 KB |

A 2017 tinycc-devel note from a reproducible Windows build put `tcc.exe`
at about 250 KB. Wikipedia's "about 100 KB" figure is older and is not the
0.9.27 binary.

What it got right: a C compiler that emits machine code can fit in a few
hundred KB, which is the floor this experiment is contrasting with
Cranelift.

What it got wrong: last stable release is 0.9.27 (2017-12-17). Optimization
is intentionally weak. Windows support is a secondary target. LGPL makes it
a read-and-bind reference, not a source donor.

Verdict: **Ignore** as a dependency. Cite as the C-compiler size floor.
Do not copy sources.

## Local LLVM anchor

On this machine, rustc 1.98.1 (`x86_64-pc-windows-msvc`, commit
`48a229cea`, 2026-09-01) ships:

| File | Bytes |
|---|---:|
| `rustc.exe` | 110,592 |
| `rustc_driver-573e106f78c6e3e0.dll` | 192,110,592 |

The driver DLL is 183.2 MiB and contains the compiler plus LLVM. PLAN.md
section 11's "libLLVM.so alone is about 198 MB" matches this order of
magnitude. That DLL is the thing the 25 MB budget exists to avoid.

## What the survey does not show

No published number is the Sting Tier 0 core. Wasmtime's 12 MB zip and
cg_clif's ~15 MB dylib suggest a Cranelift codegen library can fit under
25 MB. Zig's 96 MiB Windows zip shows a full compiler distribution does
not. QBE and TinyCC show that emitting assembly or C is a much smaller
compiler and a different product. The stub in `experiments/d11/` is the
measurement that distinguishes those.

## Borrow, bind, or build

| Piece | Verdict | Why |
|---|---|---|
| Machine-code backend | Bind Cranelift, host ISA only | Large, correct, already the reversible default in section 12. Apache-2.0 WITH LLVM-exception. |
| Language frontend, formatter, diagnostics, `std.core`, `std.sys` | Build | Nothing above is that compiler. |
| C or assembly emission | Borrow the idea as a fallback | Smaller, but PLAN.md already prefers Cranelift, and it pushes the toolchain onto the user. |
| LLVM, cg_clif, Wasmer, Wasmtime, Zig, TinyCC | Do not depend | Wrong product, wrong licence to copy, or too heavy. |

## Test plan

1. Build a host-only Cranelift stub that emits one COFF object containing a
   hello string and a function. Measure the release executable. This is
   `experiments/d11/`. It is not Phase 1.
2. Compare that size with a no-dependency Rust baseline and a C-emitting
   stub built the same way, so Cranelift's contribution is a difference
   rather than a guess.
3. Pass condition for D11's cheapest test: the Cranelift stub's release
   binary is under 25 MB on this machine, with rustc version, flags, and
   the date recorded. Failure, or a failure to build, leaves the 25 MB
   budget unsupported.
4. A later Phase 1 measurement has to add the frontend, diagnostics,
   formatter, and `std.core` / `std.sys`. This survey does not pretend the
   stub is that measurement. Enabling `all-native-arch` is a separate,
   larger build and is not part of the cheapest test.
