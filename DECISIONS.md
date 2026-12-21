# Decisions

Only decisions this compiler slice actually made. PLAN.md remains the source of
open hypotheses.

## C backend (reversible)

**Choice:** the seed compiler emits C11 and compiles it with MSVC `cl.exe`.

**Why now:** PLAN.md section 12 lists Cranelift vs C as reversible. A Cranelift
size experiment already occupies `experiments/d11/`. This machine has `cl.exe`
via vswhere and does not have `cl`/`gcc` on PATH. Emitting C is the smallest
path to a real Windows exe tonight. Cranelift crates are **not** dependencies of
`compiler/`. LLVM is not downloaded.

**This is not the permanent backend.** M12 is the swap-or-keep point after D11.

**Exact host command** (2026-12-21):

1. Locate vcvars:
   `C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe -latest -products * -find VC\Auxiliary\Build\vcvars64.bat`
2. Result:
   `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat`
3. `cl.exe` (off PATH):
   `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\cl.exe`
4. Driver writes a temp `build.bat` (cmd nested-quote rules break `cmd /C call "..."` from CreateProcess):

```
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
cl.exe /nologo /std:c11 /TC /Fe"<out.exe>" /Fo"<out.obj>" "<file.c>"
```

## Syntax (user override, D7 still open)

**Choice:** Rust-familiar syntax for the implemented subset (`fn`, `let`/`let mut`,
`return`, braces, `->`, required semicolons). Not Go-like.

**Not frozen:** generics, traits, the rest of the surface, and the memory model.
Unsupported syntax is a hard error.

## Ownership (M6 foundation; D3 still open)

**Choice:** a Rust-like move/`&T` checker for this slice. `i32` and unit enums
are Copy. Structs, arrays, and slices move. Shared `&T` to locals and
parameters is checked with function-scope lifetimes (scope depth). `&mut T` is
rejected until it can be implemented correctly.

**This is not D3.** The memory model is still an open PLAN.md hypothesis. This
checker is allowed to change when D3 is decided. It does not introduce a GC,
does not freeze aliasing rules, and does not claim a final safety proof.

## Diagnostics

Stop at the first error. Print to stderr. Exit 1. Do not call `cl.exe`.
