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

**Choice:** a Rust-like move/`&T`/`&mut T` checker for this slice. `i32`, unit
enums, `str`, and `&T` are Copy. Structs, arrays, slices, and `&mut T` move.
Shared `&T` and mutable `&mut T` to locals and parameters are checked with
function-scope lifetimes (scope depth) and whole-variable loans. Field
assignment is allowed on `let mut` structs and through `&mut T`. Overlapping
`&` and `&mut`, and use of a binding while it is mutably borrowed, are
rejected. Cases this checker cannot prove are rejected; it does not silently
accept aliasing.

**This is not D3.** The memory model is still an open PLAN.md hypothesis. This
checker is allowed to change when D3 is decided. It does not introduce a GC,
does not freeze aliasing rules, and does not claim a final safety proof. It
does not implement NLL, reborrows, or field-level loans.

## Diagnostics

Stop at the first error. Print to stderr. Exit 1. Do not call `cl.exe`.

## Generics (M9 foundation; D6 still open)

**Choice for this slice:** Rust-like type parameters on `fn` and `struct`,
explicit turbofish at use sites, and **monomorphization** (one C function /
struct per instantiation). One `trait` with one `self` method, one `impl` for
one type, and either a method call or a `T: Trait` bound. `comptime(expr)` is
folded by the checker to an `i32`; a non-constant expression is a Sting error.

**This is not D6.** Dictionary passing vs monomorphization vs a mixed model is
still an open PLAN.md hypothesis. The checker, C names for instantiations, and
this traits/comptime slice are allowed to change when D6 is decided. Do not
treat this as the final Sting generics or traits model.

## Incremental compiler identity

**Choice:** the `.sting-inc` sidecar records a fingerprint of the running
compiler executable (`std::env::current_exe` bytes) plus `CARGO_PKG_VERSION`
and cache format. A rebuilt `sting.exe` (or test binary that links the
compiler) must not reuse a previous artifact.
