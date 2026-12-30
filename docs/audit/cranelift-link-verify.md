# Cranelift-link independent verification

Date: 2026-12-21. Host: Windows 10 (NT 10.0.18363). This pass did not commit.
Owned file: this document only. Not edited: `compiler/`, `experiments/cranelift-link/`, `PLAN.md`, `harness/`.
Cargo was not running (`Get-Process cargo,rustc` empty). The experiment exe already existed, so the experiment crate was **not** rebuilt.

**Verdict: verified.** `ret42.exe` exits **42**. Object is **132** bytes. Exe is **108032** bytes. Cranelift pin is **0.138.2**. `compiler/` has no Cranelift and no dirty tracked files. The exe is linked from the Cranelift COFF object, not a handwritten C `return 42` that bypasses that object.

---

## Claims vs this pass

| Claim | Result |
|---|---|
| `experiments/cranelift-link/out/ret42.exe` exits 42 | **exit 42** (this process; no stdout) |
| object is 132 bytes | **132** (`ret42.obj`, LastWriteTime 2026-12-21 10:51:44) |
| exe is 108032 bytes | **108032** (`ret42.exe`, LastWriteTime 2026-12-21 10:51:45) |
| Cranelift 0.138.2 | **Confirmed** in `Cargo.toml` (`=0.138.2` on codegen/frontend/module/native/object) and `Cargo.lock` (`cranelift-codegen` 0.138.2) |
| production `compiler/` was not changed by this experiment | **Confirmed for current tree:** `git status --porcelain -- compiler/` empty; no `cranelift` in `compiler/` sources or manifests |

Artifacts exist:

| Path | Bytes |
|---|---:|
| `experiments/cranelift-link/out/ret42.obj` | 132 |
| `experiments/cranelift-link/out/ret42.exe` | 108032 |

---

## 1. Run

```
& C:\Users\Crusher\Desktop\Sting\experiments\cranelift-link\out\ret42.exe
# EXITCODE=42
```

---

## 2. The exe comes from the Cranelift object

Experiment sources (read, not edited): `experiments/cranelift-link/src/main.rs`, `Cargo.toml`, `Cargo.lock`, plus `docs/experiments/cranelift-link.md`. There is **no** `.c` / `.h` in that crate. The only program source is the Rust emitter.

`main.rs` builds a host-ISA `ObjectModule`, declares exported `main` with `I32` return, emits `iconst 42` / `return`, writes COFF, and rejects a machine word other than `0x8664`. That is Cranelift object emission, not a C translation unit.

`dumpbin` (MSVC 14.44.35228.0) on the on-disk object:

- File type: **COFF OBJECT**, machine **8664 (x64)**
- One `.text` section, raw size **0xE** (14 bytes)
- Symbols: `.file` / `ret42`, external **`main`**
- Disassembly of `main`:

```
push        rbp
mov         rbp,rsp
mov         eax,2Ah
mov         rsp,rbp
pop         rbp
ret
```

Those 14 bytes (`55 48 89 E5 B8 2A 00 00 00 48 89 EC 5D C3`) occur **once** in `ret42.exe`, at file offset **1024 (0x400)**. That is the start of the PE `.text` raw data (`dumpbin /HEADERS` file pointer 0x400). The documented link line puts `ret42.obj` first, then CRT libs, which matches user `main` landing at the front of `.text`. PE entry point is RVA `0x1270` (CRT startup), not that 14-byte `main`. Subsystem is Windows CUI. Linker version on the PE optional header is **14.44**.

This is not MSVC `/O2` `mov eax,42; ret` (`B8 2A 00 00 00 C3`), which is absent from both files. A handwritten C file is not present and was not the link input named in the experiment write-up.

Limitation: this pass did **not** re-run `cranelift-link.exe` or `link.exe` (would write under `experiments/cranelift-link/`). Identity is from existing object + exe bytes, dumpbin, timestamps one second apart, and the emitter source.

---

## 3. Cranelift version

`experiments/cranelift-link/Cargo.toml` pins `cranelift-codegen` / `frontend` / `module` / `native` / `object` to **`=0.138.2`**. Lockfile `cranelift-codegen` is **0.138.2** from crates.io. No `llvm` or `inkwell` crate in that lockfile. Transitive `wasmtime-internal-core` **51.0.2** is a Cranelift 0.138.2 dependency, not LLVM and not `compiler/`.

---

## 4. Production compiler untouched

HEAD: `480b582` (`Add runtime index checks, a str type, and hostname DNS for TCP/HTTP.`).

`git status --porcelain -- compiler/` is empty. Repo porcelain lists `M BENCHMARKS.md` and untracked `PLAN.md`, `docs/`, `experiments/`, `harness/`, etc. — not `compiler/` sources. `compiler/Cargo.toml` describes the seed C backend. Ripgrep `cranelift` under `compiler/` returned no matches.

The experiment crate is untracked (`?? experiments/cranelift-link/`). There is no experiment commit that could have mixed `compiler/` changes. Current tree is the evidence: production compiler was not modified by this experiment.

---

## Defects

None that falsify the claims. Scope notes only:

- Did not re-emit or re-link; verified the artifacts already on disk.
- Did not execute `compiler/` cargo (and must not start cargo while `compiler/` is building; it was idle).
- Exe size is CRT-dominated (~105 KiB for 14 bytes of user code). That matches the claim; it is not a sized Sting compiler.
