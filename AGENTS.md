# Agent notes (this repository)

Sting is a systems language. The design plan is `PLAN.md`. The seed compiler
is `compiler/`. Do not treat this file as a personal-assistant policy.

## Ownership

- Compiler implementation: `compiler/**`, `examples/**`, and the root docs
  listed in HANDOFF.md.
- Do not edit `PLAN.md` unless the owner asks.
- Do not edit `experiments/d11/**`. Another agent owns the Cranelift size stub.
- Do not edit `docs/audit/**`, `harness/**`, or the prior-art / experiment
  packets named in HANDOFF.md as owned elsewhere.

## Build

- Host is Windows. Use PowerShell. Set `CARGO_BUILD_JOBS=1` so this crate does
  not starve other Cargo builds on the machine.
- Package name is `sting`. There is no workspace at the repo root. Run Cargo
  from `compiler/`.
- Do not add `cranelift-*` crates to `compiler/`. Do not download LLVM.
- Do not build fuzzers, scanners, or stealth browsers in this crate.

## Language

The implemented subset is Rust-familiar. Reject unsupported syntax. Do not
silently ignore tokens. Do not freeze generics, traits, ownership, or memory.
