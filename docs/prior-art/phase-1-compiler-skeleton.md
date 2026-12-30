# Phase 1 prior art: compiler skeleton

Survey date: 2026-12-21. This is the Phase 1 survey required by PLAN.md section 19. It is the phase deliverable. No compiler code is part of this document.

Phase 1 is done when `sting hello.sting` produces a working binary. The reversible default in PLAN.md section 12 is Cranelift first, with the compiler bootstrapped in Rust (section 1, section 10).

## Verdict

Build the driver, lexer, parser, checker, and link step in Rust. Bind Cranelift for instruction selection, register allocation, and COFF emission: `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, and `cranelift-object`, pinned to one exact version. Borrow the pipeline shape from rustc, Zig, and QBE. Ignore rustc, Zig, QBE, and inkwell/LLVM as dependencies.

Cranelift is the code generator because a Windows x64 calling convention, a register allocator, and a COFF writer are already a large, hardware-specific mechanism. The compiler around it is small for hello world and is the part Sting has to own. Emitting C and calling `cl.exe` stays the documented fallback if the first Cranelift object fails to link. It is not the path to implement first.

## Candidates

| Project | Version checked | Licence | Studying | Weight | Verdict |
|---|---|---|---|---|---|
| rustc | 1.98.1 on this host (commit `48a229cea`, 2026-09-01), LLVM 22.1.8 | MIT OR Apache-2.0, plus other BSD-like portions. See `LICENSE-MIT`, `LICENSE-APACHE`, and `COPYRIGHT` in `rust-lang/rust` | Safe to study and reimplement | The compiler. On this host `rustc.exe` is a 110,592-byte launcher and `rustc_driver-573e106f78c6e3e0.dll` is 192,110,592 bytes. `rust-lld.exe` in the same toolchain is 113,421,312 bytes | Borrow |
| Cranelift | crates.io `0.139.0`, published 2026-12-21, inside `bytecodealliance/wasmtime` | Apache-2.0 WITH LLVM-exception. Same identifier on `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object`, `regalloc2`, and `wasmtime-internal-core`. The LLVM exception is in the Wasmtime `LICENSE` and in `cranelift/codegen/LICENSE` | Safe to study and to link | Rust crates compiled into `sting`. No bundled LLVM. MSRV 1.98.0. This host's rustc 1.98.1 satisfies that. Compiled size of the crates was not measured here, because this survey does not create a Cargo project | Bind |
| Zig | stable 0.17.1 (2026-11-02). Canonical repo is `codeberg.org/ziglang/zig`. The GitHub repo has been read-only since the 2025-11-26 move | MIT (Expat), copyright Zig contributors. `LICENSE` read from Codeberg `master` | Safe to study and reimplement | Official Windows x64 zip is 96 MiB and includes LLVM. Zig is not installed on this host | Borrow |
| QBE | 1.3, 2026-06-01, git `c0818978acec60ebb6167fade60fb7012cbf20ca`. Archive `qbe-1.3.tar.xz` is 275 KiB; SHA256 `d587905d620dc5e1d2bfa7c2cc642b9b837aa89a3188c6e37b53d756cf66e320` matched the download made for this survey | MIT permission grant in the 1.3 `LICENSE`. Copyright 2015-2026 Quentin Carbonneaux. The file does not print an SPDX line. The grant text is the standard MIT grant | Safe to study and reimplement. Copying source requires keeping the copyright and permission notice | A C program, hobby-scale by the author's design. It emits AT&T assembly and then needs an assembler and a linker. It is not a Rust library | Ignore as a dependency |
| Emit C, studied through mrustc | `thepowersgang/mrustc`, README read 2026-12-21. No release version was pinned | MIT. `LICENCE-MIT`, copyright 2015 John Hodge | Safe to study and reimplement | A C++ compiler that prints C, plus a host C compiler to finish the job. On this host that C compiler is off `PATH` | Borrow as the fallback |
| inkwell + LLVM | inkwell 0.11.0. llvm-sys 231.0.6. LLVM itself is Apache-2.0 WITH LLVM-exception (`llvm.org/LICENSE.txt`, SPDX recorded by the LLVM Foundation) | inkwell: Apache-2.0. llvm-sys: MIT | Safe to study. Linking LLVM is also permitted | A system LLVM install. PLAN.md rejects a bundled LLVM. This host's rustc LLVM lives inside `rustc_driver.dll`, which inkwell does not link. A separate `LLVM-C.dll` next to VS clang is 52,224,600 bytes, plus `LTO.dll` at 50,511,440 bytes | Ignore |

`object` 0.41.1, which `cranelift-object` 0.139.0 pulls in as `^0.40.0`, is Apache-2.0 OR MIT. Safe to link. Its own README says it is for trusted toolchain inputs.

`rustc_codegen_cranelift` is a Cranelift backend for rustc, dual-licensed Apache-2.0 OR MIT (`LICENSE-APACHE` and the repository README). It is evidence that a Rust compiler can emit objects with Cranelift and hand them to the system linker. It is not a small compiler. It requires rustc. Ignore it as a dependency. Borrow only that split: Cranelift emits the object, something else links it.

## rustc

Licence and study. Dual MIT OR Apache-2.0 for the compiler and standard library unless a file says otherwise (`rustc-dev-guide` licences page, and `COPYRIGHT`). Safe to study. Binding rustc would pull the driver DLL measured above and would freeze Sting to Rust's language. That is the wrong dependency.

What it got right, precisely enough to implement.

- `rustc_lexer` is a separate lexer. `Cursor::advance_token` walks a `&str` and returns tokens as plain data. It has no diagnostic type and no span type. A later layer attaches spans and turns those tokens into errors. The Phase 1 lexer should be that shape: one function from source bytes to a token list, with byte offsets, and errors as data.
- The parser in `rustc_parse` is recursive descent. The operations the guide names are `bump`, `check`, `eat`, `expect`, and `look_ahead`, with one `parse_*` function per construct. Hello world needs four of those functions: function, block, call, return. Nothing else.
- The real pipeline after that is AST, then HIR, then THIR, then MIR, then monomorphization, then LLVM IR, then the linker (`rustc-dev-guide` overview). Phase 1 stops at a tiny AST and lowers that straight into Cranelift IR. HIR, THIR, MIR, and the query graph wait.

What it got wrong, for this phase.

- Codegen goes through LLVM. On this host the driver DLL that contains it is 192,110,592 bytes. PLAN.md's figure of about 198 MB is for Linux `libLLVM.so`. These are different files. Both are the size budget D11 is trying to miss.
- Incrementality still starts after a batch front end. The guide's overview still says lexing, parsing, name resolution, and macro expansion run for the whole crate, and the 2026 Rust project goal "Fast Builds" says the incremental system covers HIR and later phases and misses earlier work such as name resolution. A query system in the hello-world compiler would copy the expensive part and skip the part that makes it pay off.
- One hello-world compile on this host, one run, not a median: `rustc` 1.98.1 produced a 134,656-byte `hello.exe` in 726 ms, the process printed `hello`, and the exit code was 0. PLAN.md's ~505 ms figure was not remeasured as a 21-run median. The 726 ms number is a single observation and is not the Phase 0 baseline.

Verdict. Borrow the lexer split and the recursive-descent parser. Ignore rustc as a library.

## Cranelift

Licence and study. crates.io records `Apache-2.0 WITH LLVM-exception` for `cranelift-codegen` 0.139.0, `cranelift-frontend` 0.139.0, `cranelift-module` 0.139.0, and `cranelift-object` 0.139.0. The exception text is present at the end of `bytecodealliance/wasmtime` `LICENSE` and `cranelift/codegen/LICENSE`: object code that embeds the library may skip Apache sections 4(a), 4(b), and 4(d). Safe to study and safe to link. A source distribution that vendors the crates still carries the Apache obligations. Depending on crates.io and shipping the compiled `sting` binary is the case the exception covers.

What it got right, precisely enough to implement.

- `cranelift-frontend` builds a CLIF function from a non-SSA language. The crate README names the mechanism: `use_var` and `def_var` turn mutable locals into SSA values. Hello world may not need a local. The same builder emits the call and the return.
- `CallConv::triple_default` in `cranelift_codegen::isa::call_conv` maps `target_lexicon`'s `WindowsFastcall` to `CallConv::WindowsFastcall`, and maps `SystemV` to `CallConv::SystemV`. The target triple for this host is `x86_64-pc-windows-msvc`. The call convention comes from that triple. A hardcoded `SystemV` on Windows is a known way to clobber `rsi`, which is callee-saved under the Windows x64 ABI (Cranelift Zulip, 2023-09-19, Chris Fallin).
- `cranelift-module` defines a `Module`. `JITModule` in `cranelift-jit` executes in memory. `ObjectModule` in `cranelift-object` writes a native object file. Phase 1 needs a file, so it uses `ObjectModule`.
- `cranelift-object`'s `ObjectBuilder` maps `target_lexicon::BinaryFormat::Coff` to `object::BinaryFormat::Coff`. On Windows, unwind info is `.pdata` / `.xdata`. Enabling DWARF `.eh_frame` is a silent no-op there (`ObjectBuilder::unwind_info` docs). Hello world does not need unwind info.
- `cranelift_codegen::verifier` checks a function before emission. Run it. A verifier error is a compiler bug, and the driver should print it and exit non-zero.

What it got wrong.

- The crate is 0.x. `0.139.0` was published on the day of this survey (2026-12-21T01:37:19Z) and crates.io showed 0 downloads at the time it was read. MSRV moved to 1.98.0 in that release. Pin `=0.139.0` only after it compiles. If it does not, pin `=0.138.2` (published 2026-12-17) and write that down. A caret requirement will break the skeleton on the next minor.
- `cranelift-codegen` 0.139.0 depends on `wasmtime-internal-core` exactly `=52.0.0`. That crate's own docs say it is internal to Wasmtime and unsupported outside it. Sting will link it transitively and must not call it.
- Default features include `std`, `unwind`, `host-arch`, and `timing`. `unwind` pulls `gimli`. `disas` pulls `capstone` and stays off. `host-arch` on this machine is x86, which is the backend hello world needs.
- Cranelift does not link. `ObjectModule::finish` returns bytes. The PE entry point, the CRT, and `kernel32` are the linker's job.
- Windows linking has failed in the Rust Cranelift backend for reasons that can recur. `gimli-rs/object` issue 802 (2025-08): `object` 0.37 started writing COFF weak-external aux records, and MSVC `link.exe` reported `LNK1377` (`__udivti3` symbol not found). object PR 803 fixed that for the MSVC toolchain. `cranelift-object` 0.139.0 depends on `object` `^0.40.0`, so the fix is in range, and hello world should emit no weak symbols. This host has not yet linked a Cranelift object, so the fix is not confirmed here.
- `rustc_codegen_cranelift` issue 1610, still discussed on 2026-04-19: dynamic linking (`prefer-dynamic`) on `x86_64-pc-windows-msvc` is broken with both `link.exe` and `rust-lld`. Cranelift emits a reference to the bare DLL symbol. LLVM emits `__imp_SYMBOL`. Static hello world does not take that path. The skeleton must not add `-C prefer-dynamic` or a DLL import of its own making.
- `rustc_codegen_cranelift` issue 1480 (2024-04): an `lld-link.exe` undefined-symbol report on Windows did not reproduce when CI was switched to `lld-link.exe`. Treat `lld-link` as a fallback to test, not as the first linker.
- Optimization level is the point of the library and also its limit. Phase 1 does not compare code quality with LLVM.

Verdict. Bind the four crates. Build the front end and the linker invocation around them.

## Zig

Licence and study. MIT, from Codeberg `master` `LICENSE`. Safe to study. The GitHub `ziglang/zig` licence file matches and is no longer the canonical tree.

What it got right, precisely enough to implement.

- Codegen and linking are separate stages. The 2025-06-14 devlog (Matthew Lugg) describes the self-hosted pipeline after the parallel-codegen change: one thread does semantic analysis, any number of threads do machine-code generation, one thread links. Hello world is one thread, and it still keeps those as two steps. The linker is not inside the instruction selector.
- The self-hosted x86 backend is the measured reason to stay off LLVM in the dev loop. Official devlog, 2025-06-08, Andrew Kelley: `zig build-exe hello.zig -fllvm` was 918 ms ± 32.8 ms (6 runs), and `zig build-exe hello.zig` on the self-hosted backend was 275 ms ± 4.94 ms (19 runs), −70.1% ± 1.7%. The same entry says the default was not changed on Windows, because the COFF linker was not ready. Those timings are not Windows timings.
- `-ofmt=c` is a real C backend: AIR is printed as C, and a C compiler finishes the binary. That is the existence proof for the fallback in the next section.

What it got wrong, for this phase.

- Zig 0.17.0 release notes, roadmap item 2: "Complete Windows support in the x86_64 backend so that it can be enabled by default." Item 5 is still about removing the LLD dependency. `x86_64-windows` is Tier 2 in that table, with a linker marked supported, and the code generator is not the Linux self-hosted default. Depending on Zig to emit the Phase 1 binary would import an unfinished Windows backend and a 96 MiB toolchain.
- Incremental COFF linking has been buggy. GitHub issue 21165 records that the self-hosted COFF linker work in PR 25430 was still hitting a sporadic Windows kernel race, as reported by Jacob Young. The issue was still being updated in December 2026. Phase 1 does not need incremental linking.
- The language is pre-1.0 (0.17.1). Its pipeline is worth copying. Its compiler is not a library Sting can bind.

Verdict. Borrow the stage split and the decision to keep LLVM out of the hello-world compile. Ignore Zig as a dependency.

## QBE

Licence and study. The `LICENSE` inside the official 1.3 tarball, hash-checked for this survey, is the MIT permission grant, copyright 2015-2026 Quentin Carbonneaux. Safe to study. The public overview at `c9x.me/compile/` is behind the release notes: it still says amd64 targets Linux and macOS only.

What it got right, precisely enough to implement.

- One SSA IL is used for the whole backend, and the program that lowers it is separate from the assembler. The documented command is `qbe -o out.s file.ssa && cc out.s`. Sting's version of that split is: lower the AST to CLIF, ask Cranelift for a COFF object, ask `link.exe` for an exe. There is no second Sting IR in Phase 1.
- The IL is textual and small, the C ABI is the foreign-function boundary, and the register allocator is linear with hints. Those are reasons the backend can stay small. Cranelift already provides the SSA IR and the allocator, so Phase 1 does not reimplement them.
- QBE ships `minic`, a small C frontend in the 1.3 tree. The useful fact is the size of the frontend, not its language. A hello-world frontend is a few parse functions.

What it got wrong.

- 1.3 release notes (2026-06-01): Scott Graham's Windows ABI landed as `-t amd64_win`. The generated assembly is still AT&T syntax. The author writes that it is best compiled by the MinGW assembler, and that he had not tried it on Windows. This host has no `gcc` and no MinGW on `PATH`. `clang.exe` 19.1.5 can assemble that syntax and exists off `PATH` (below). QBE is therefore a second toolchain, and its Windows path is unverified by its author.
- The same notes: inlining was left out because it conflicts with per-function streaming. On unmodified Coremark the author measured a bit over 63% of commercial-compiler performance. The 70% figure is the project's goal, reached on that benchmark only after the benchmark sources were changed. It is not a Sting measurement.
- Maintenance is one primary author plus a mailing list (`~mpu/qbe@lists.sr.ht`) and an IRC channel. That is a fine hobby backend. It is a poor library to pin a language to.
- The GitHub mirror `8l/qbe` still carries a 2015-2017 copyright in its `LICENSE`. It is stale. The 1.3 tarball is the source of truth.

Verdict. Ignore as a dependency. The one-IL-then-external-link shape is already the Cranelift plan.

## Emit C

The concrete project is mrustc. The idea PLAN.md names as the alternative backend is "emit C, then compile it."

Licence and study. mrustc is MIT (`LICENCE-MIT`, copyright 2015 John Hodge). Safe to study. Its README says code generation emits ugly C and an external C compiler does optimization and machine code. It reports runnable executables for `x86-64 windows MSVC` and says the Windows bootstrap has never been fully tested. It also says it assumes the input is valid Rust and that its error messages are not good enough for daily use.

What it got right. The C compiler already knows `mainCRTStartup`, the CRT, and the Windows x64 ABI. A frontend that prints a `main` and a call to `puts` can reach a working exe without a register allocator. That is the entire advantage, and it is real.

What it got wrong. The hello-world compile then includes a second compiler. mrustc's own reason for existing is bootstrapping rustc, not fast compiles. Generated C also drags the language toward C's type system. PLAN.md section 12 lists the ABI as irreversible and blocked on D3, so a C backend that becomes the only backend would freeze that decision early. On this host `cl.exe` and `clang.exe` exist and are off `PATH`, and `gcc` is absent, so the fallback is available only if the driver uses absolute paths and a Visual Studio library path.

chibicc (`rui314/chibicc`, MIT, copyright 2019 Rui Ueyama) is the other small compiler worth naming so it is not confused with this path. It is a C compiler that emits assembly, not a compiler that emits C. Its README says there is no optimization pass and that the output is roughly twice as slow as GCC or worse. It targets the x86-64 System V ABI. It does not solve Windows linking. Borrow nothing from it for Phase 1 beyond the reminder that a toy compiler is a short pipeline.

Verdict. Borrow as the fallback described in the linker section. Do not build the skeleton on it.

## inkwell and LLVM

Licence and study. inkwell 0.11.0 is Apache-2.0 (crates.io and its `Cargo.toml`). llvm-sys 231.0.6 is MIT (crates.io; the licence text is copyright 2015 Peter Marheine). LLVM is Apache-2.0 WITH LLVM-exception. All three are safe to study and legal to link. PLAN.md still rejects a bundled LLVM, and this survey does not override that.

What it got right. inkwell wraps LLVM's C API in Rust types so some malformed IR fails in the Rust type system. Feature flags select one LLVM major (`llvm18-1`, `llvm23-1`, and the range the README states as LLVM 12 through 23). That is the correct way to bind LLVM if a project is going to bind LLVM.

What it got wrong. The README's example still shows inkwell `0.10.0` while the published crate is `0.11.0`. Each LLVM major is a different feature and a different `llvm-sys` crate (`links = "llvm-23"` on llvm-sys 231). This host's usable LLVM is inside `rustc_driver.dll` or in the VS `LLVM-C.dll` measured above. Neither is "LLVM as a normal library on `PATH`." Pulling that in reintroduces the size and the compile-time cost Phase 1 exists to avoid. rustc already is the LLVM path, and it was measured above.

Verdict. Ignore. It is the contrast case, not a candidate for implementation.

## Hello-world pipeline

Five steps, and then stop. The file the driver accepts is a fixture. It is not Candidate A and not Candidate B.

```
fn main() -> i32 {
  puts("hello")
  return 0
}
```

That spelling is disposable. D7 can delete the parser. The fixture is one function named `main`, one string literal, one call to one non-variadic function, and a return. `puts` takes one pointer and returns an `i32`. Variadic `printf` is out of the skeleton because the Windows x64 varargs ABI is a separate piece of work.

1. Lex. Hand-written scanner, rustc_lexer style. Output is a `Vec` of tokens with byte offsets. Comments and whitespace are skipped. An unknown byte is an error value, not a panic.
2. Parse. Recursive descent to a struct with four fields: the function name, the return type name, the callee name, and the string bytes. `bump` / `expect` are enough. No parser generator, no grammar file, no error recovery beyond "stop and report the byte offset."
3. Check. The function is named `main`. The callee is `puts`. The argument is a string. The return is an integer literal. Anything else is a diagnostic and a non-zero exit. There is no type variable, no trait, no region, and no inference loop.
4. Codegen. Look up the ISA for `x86_64-pc-windows-msvc`. Take `CallConv::triple_default`. Build one CLIF function with `FunctionBuilder`: a data object holding the string bytes and a trailing NUL, an external function `puts`, a call, `iconst 0`, `return`. Run the Cranelift verifier. Emit with `ObjectModule` to a `.obj`. Do not call `cranelift-jit`.
5. Link. Write the object next to the exe and invoke `link.exe` by the absolute path below, with `LIB` set to the MSVC and Windows SDK directories below. The CRT supplies `mainCRTStartup` and calls `main`. The skeleton does not invent an entry point. If a zero-argument `main` is rejected or crashes, the next change is to give `main` the two unused CRT arguments (`argc`, `argv`). That is a signature change in the fixture, not a new ABI.

The driver compiles. The test runs the exe. A successful compile with a missing exe is a failure.

## Decisions that stay open

The skeleton must not record these as settled.

- D7 syntax. The fixture uses braces and a type after a colon only so the file parses. Candidate A and Candidate B are both still open. There is no formatter, no second spelling, and no claim that the grammar is LL(1).
- D3 memory. No region, no owner, no borrow stack, no GC, no heap allocation in the generated program. The string is bytes in the object file.
- D6 generics. No type parameters, no dictionary, no monomorphization, no second copy of `main`.
- Automatic parallelism (D4), incremental caching and the rustc query system (D5), modules, a diagnostic schema, and a resident compiler. None of them are required to produce the hello binary.
- The Sting ABI and calling convention. PLAN.md section 12 blocks that on D3. The skeleton uses the host C ABI for `main` and `puts` only. Internal calls, once they exist, can use Cranelift's non-stable `CallConv::Fast` later. Phase 1 has no internal call.

## Windows 10 host

Observed on this machine, 2026-12-21. OS `Microsoft Windows NT 10.0.18363.0`.

On `PATH`:

- `rustc` 1.98.1, host `x86_64-pc-windows-msvc`, LLVM 22.1.8. `cargo` 1.98.1. Active toolchain `stable-x86_64-pc-windows-msvc`. Also installed: 1.93.0 and 1.99.1.
- `clang`, `gcc`, `zig`, `link`, and `cl` are not on `PATH`. `where link` and `where cl` found nothing. The driver still must not search `PATH` for the bare name `link`. A program named `link.exe` that is not the MSVC linker can appear on `PATH`.

Present off `PATH`:

- `vswhere.exe` at `C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe`.
- MSVC 14.44.35207 under Visual Studio 2022 Build Tools. `link.exe` reports `Microsoft (R) Incremental Linker Version 14.44.35228.0`. `cl.exe` is in the same `Hostx64\x64` directory.
- `lld-link.exe` at `...\VC\Tools\Llvm\x64\bin\lld-link.exe`. `clang.exe` there reports `clang version 19.1.5`, target `x86_64-pc-windows-msvc`.
- `rust-lld.exe` inside the rustup toolchain, 113,421,312 bytes, not on `PATH`.
- Windows SDK `10.0.26100.0`. `Lib\10.0.26100.0\um\x64\kernel32.lib` and `Lib\10.0.26100.0\ucrt\x64\ucrt.lib` exist. MSVC `lib\x64\libcmt.lib` and `lib\x64\vcruntime.lib` exist.

Linker order for the skeleton:

1. MSVC `link.exe` from the Build Tools path above, after setting `LIB` (and `PATH` if the CRT needs its DLLs at run time) to the three library directories named above. This matches the toolchain rustc already uses. The one-run rustc hello linked and ran, which shows that toolchain can produce a console exe. It does not show that a Cranelift COFF object links. That remains the first implementation risk.
2. If `link.exe` rejects the Cranelift object, try `lld-link.exe` from the VS LLVM directory with the same MSVC-style arguments. Issue 1480 did not reproduce in that project's CI. Issue 1610 says static linking is the mode that works.
3. If both reject the object, emit C for the same fixture and compile it with `cl.exe` or `clang.exe` by absolute path. That is the section 12 alternative, used only after the Cranelift link has failed once and the failure is recorded.

`cranelift-jit` is the wrong tool on this host even apart from the "produces a binary" requirement. The 2023 Windows JIT failure was an ABI mismatch, and a JIT function pointer is not an exe.

## Test plan

Compare the skeleton with rustc on this host, and with Cranelift's own verifier. Do not compare optimization quality. Do not treat PLAN.md's ~200 ms and ~505 ms figures as data from this machine.

1. Functional. `sting hello.sting` writes an exe. The test runs it. Stdout is `hello` and the exit code is 0. A missing source file, a bad token, and a failed link each exit non-zero and do not get reported as success.
2. Codegen. `cranelift_codegen::verifier` accepts the function. `llvm-objdump` from the VS LLVM bin shows the string bytes and a call in the object or the exe. That is the comparison against Cranelift: the library's own checker, plus a disassembly, not a benchmark.
3. Timing. One wall-clock measurement of `sting hello.sting` against `rustc` on a Rust hello, same machine, both versions printed. Record it as a single run until Phase 0's harness exists. The harness spec in PLAN.md section 15 is a median of 21 runs. Phase 1 does not pass or fail on the 2–3x compile target. A skeleton that is slower than rustc and still prints `hello` has met the phase test.
4. ABI smoke. The process must exit 0. A System V body linked as a Windows entry tends to survive long enough to print and then fault on the way out. Exit code 0 is the check that catches that class of bug.
5. Fallback, only if step 1 cannot link. The C rendering of the same fixture, compiled by the off-`PATH` `cl.exe` or `clang.exe`, must print the same bytes and exit 0. That comparison is the trigger for switching the section 12 default, not a second backend to maintain.
6. Size. Record the `sting` executable size and the hello exe size. D11's 25 MB core budget is a later experiment. A hello compiler that linked LLVM has already left the reversible default, and the size note should say so.

## Blockers for implementation

None of these block writing the skeleton. The first one blocks declaring Phase 1 done.

1. A Cranelift COFF object has not been linked on this host. `link.exe`, `kernel32.lib`, `ucrt.lib`, `libcmt.lib`, and `vcruntime.lib` are installed and off `PATH`. The implementation has to locate them the way rustc does, through vswhere and the Build Tools tree, and then prove the object links. Until that link succeeds, the backend choice is still the reversible default, not a measured result.
2. `cranelift-*` 0.139.0 was published during this survey and had not been downloaded from crates.io when the page was read. The host rustc satisfies the 1.98.0 MSRV. The implementation pins an exact version and records which pin compiled.
3. `clang` and `gcc` are not on `PATH`. The C and QBE fallbacks need absolute paths. `gcc` and MinGW, which QBE's author names for `-t amd64_win`, are absent. `clang.exe` 19.1.5 and `cl.exe` are the fallbacks that actually exist here.
4. Phase 0 owns the timing harness. This survey's 726 ms rustc run is one sample. It is not the baseline the 2–3x claim will be judged against.
5. D7, D3, and D6 are open. An implementation that adds a second syntax, a borrow check, or a generic in order to make hello world compile has left Phase 1.

## Sources

- PLAN.md sections 1, 10, 11, 12, 14, 15, and 19.
- rustc: `https://github.com/rust-lang/rust` `LICENSE-MIT`, `LICENSE-APACHE`, `COPYRIGHT`. `https://rustc-dev-guide.rust-lang.org/overview.html`. `https://rustc-dev-guide.rust-lang.org/licenses.html`. `https://goals.rust-lang.org/2026/roadmap-fast-builds.html`. Host `rustc -vV` and one `rustc hello.rs` run on 2026-12-21.
- Cranelift: crates.io pages for `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object`, `regalloc2`, `wasmtime-internal-core`, and `object`, all read 2026-12-21. `https://github.com/bytecodealliance/wasmtime/blob/main/LICENSE` and `cranelift/codegen/LICENSE`. `https://docs.wasmtime.dev/api/src/cranelift_codegen/isa/call_conv.rs.html`. `https://docs.rs/cranelift-object/latest/src/cranelift_object/backend.rs.html`. Cranelift Zulip, 2023-09-19, "Windows & JITs & ABIs, Oh My". `https://github.com/gimli-rs/object/issues/802`. `https://github.com/rust-lang/rustc_codegen_cranelift/issues/1480` and issue 1610.
- Zig: `https://codeberg.org/ziglang/zig` `LICENSE`. `https://ziglang.org/download/` (0.17.1, Windows x64 zip 96 MiB). `https://ziglang.org/devlog/2025/` entries of 2025-06-08 and 2025-06-14. `https://ziglang.org/download/0.17.0/release-notes.html` roadmap items 2 and 5. `https://ziglang.org/news/migrating-from-github-to-codeberg/`.
- QBE: `https://c9x.me/compile/`, `https://c9x.me/compile/releases.html`, `https://c9x.me/compile/release/qbe-1.3.html`. `qbe-1.3.tar.xz` downloaded for this survey, SHA256 matched, `LICENSE` and `README` read from the archive. The `8l/qbe` GitHub `LICENSE` is the stale 2015-2017 mirror.
- mrustc: `https://github.com/thepowersgang/mrustc` and `LICENCE-MIT`.
- chibicc: `https://github.com/rui314/chibicc` `LICENSE` and README.
- inkwell 0.11.0 and llvm-sys 231.0.6 on crates.io. `https://llvm.org/LICENSE.txt`. `https://foundation.llvm.org/community-health-infrastructure` for the SPDX identifier.
- Host layout: Visual Studio 2022 Build Tools, MSVC 14.44.35207, Windows SDK 10.0.26100.0, VS LLVM clang 19.1.5. Paths are in the Windows section above.
