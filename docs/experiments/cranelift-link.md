# Cranelift-link — Can a Cranelift COFF object exit 42 on this Windows host?

Date: 2026-12-21

This is Track B. It is not the Sting compiler and not a production backend
change. The emitter lives in `experiments/cranelift-link/`. D11 already
emitted a hello-world COFF object and, after an explicit CRT link, printed
hello and exited 0. This run asks a narrower question: a function that
returns 42, linked without using `compiler/`.

## Hypothesis

A host-ISA Cranelift object whose exported `main` returns 42 can be linked
on this machine with the installed MSVC `link.exe` (off `PATH`) into a
console exe that exits 42. Success is that measured exit code. Failure is
a recorded linker or runtime error. The production C backend is unchanged
either way.

## Method

Reuse Cranelift **0.138.2**, the same pin as D11 / Wasmtime 51.0.2. That
version was already in the local cargo registry cache
(`cranelift-codegen-0.138.2`). `Cargo.lock` has no `llvm` or `inkwell`
crate.

A tiny crate emits one COFF object: `int main(void) { return 42; }`. No
`puts`, no data section. The object is checked for AMD64 machine `0x8664`.
It is then linked with the CRT the same way D11 linked hello after `cl`
failed on unresolved `puts` / `mainCRTStartup`.

`link.exe` is not on `PATH`. It was found through vswhere
(`Microsoft.VisualStudio.Component.VC.Tools.x86.x64`) and the VS Build
Tools 2022 layout:

`C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\link.exe`

Microsoft Incremental Linker 14.44.35228.0. `LIB` was set to the MSVC
`lib\x64` directory plus Windows SDK `10.0.26100.0` `ucrt\x64` and `um\x64`.

Link command actually run (absolute paths):

```
"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\link.exe" /nologo /SUBSYSTEM:CONSOLE /OUT:C:\Users\Crusher\Desktop\Sting\experiments\cranelift-link\out\ret42.exe C:\Users\Crusher\Desktop\Sting\experiments\cranelift-link\out\ret42.obj libcmt.lib libucrt.lib libvcruntime.lib kernel32.lib
```

`LIB`:

```
C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\lib\x64;C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0\ucrt\x64;C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0\um\x64
```

The emitter was built with `CARGO_BUILD_JOBS=1`, `cargo build --release --jobs 1 --offline`, and `RUSTFLAGS=-C target-cpu=x86-64`. Cold compile of this crate finished in 12 minutes 10 seconds. One cargo test was already running; this build waited until that process exited, then started once.

Machine: HP Notebook, Windows 10 Home 10.0.18363, rustc 1.98.1 host `x86_64-pc-windows-msvc`. Host rustc uses LLVM; this crate does not link LLVM.

## Result

The link succeeded (`link.exe` exit 0, no reported errors). Running
`ret42.exe` exited **42**.

| Artifact | Bytes |
|---|---:|
| emitted `ret42.obj` | 132 |
| linked `ret42.exe` | 108,032 |

| Item | Value |
|---|---|
| Cranelift version | 0.138.2 |
| Linker | MSVC Incremental Linker 14.44.35228.0 |
| Link result | success |
| `ret42.exe` exit code | 42 |

D11's hello object was 288 bytes and the linked hello exe was 111,104
bytes. This object is smaller because it has no string and no `puts`
import. The linked exe is in the same CRT-size band.

This does not measure compile time of Sting, does not compare to the C
backend on the same frontend, and does not size a real compiler binary.

## Decision

On this Windows machine, a Cranelift-generated COFF object for a function
that returns 42 can be linked with the installed MSVC linker into an exe
that exits 42, without using the Sting compiler.

That is evidence for Track B feasibility of object emission plus CRT link.
It does not graduate Cranelift into `compiler/`. A production backend swap
still needs a separate validation against the existing C path.
