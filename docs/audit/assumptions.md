# Architectural assumptions audit

Date: 2026-12-21

Scope: assumptions that agents or later documents introduced on top of PLAN.md, plus original plan items that later work treated as limits. This file is an audit. It does not implement code and does not revise PLAN.md.

Status language used here:

- **Temporary engineering choice:** a working default that can be replaced. Keep it until a measured reason exists to change it.
- **Unsupported prohibition:** a path treated as closed, forbidden, or already decided without the evidence the plan or the user required. Do not keep it as a limit.
- **Target, not measurement:** a number that remains a hypothesis until a named experiment records data. Do not treat it as closed. Do not treat it as achieved.

Evidence that would reopen an item is listed even when the item should stay temporary. Reopening is not the same as rejecting the current default.

Sources read (not edited): PLAN.md (including the 2026-12-21 amendment); `docs/audit/stage-0.md`; `docs/prior-art/phase-1-compiler-skeleton.md` verdict; `docs/prior-art/d11-core-size.md` verdict; `ARCHITECTURE.md`; `compiler/src/codegen.rs`; `compiler/src/link.rs` (and adjacent `compiler/src/lib.rs`, `compiler/src/main.rs`, `compiler/src/check.rs` for pipeline claims). No web research. No `experiments/d11` tree.

---

## Required items

### 1. C emission plus `cl.exe` as the first backend, versus Cranelift-first

**Assumption.** The seed compiler’s production path is: lower to C11 text, then invoke MSVC `cl.exe` after `vcvars64.bat`. Cranelift is absent from the crate and is something to consider later.

**Who introduced it.**

- **Plan:** section 12 default is “Backend: Cranelift versus C — Cranelift first.” C is the reversible alternative, not the first implementation. Section 16’s “smallest version” also names a Cranelift backend. The 2026-12-21 **user** amendment says earlier backend defaults are working defaults, not permanent prohibitions, and forbids permanently prohibiting backends without architectural evidence.
- **Survey:** `docs/prior-art/phase-1-compiler-skeleton.md` verdict: bind Cranelift; emit C and call `cl.exe` only after a Cranelift object fails to link once and that failure is recorded. “It is not the path to implement first.” The C/mrustc section: “Do not build the skeleton on it.”
- **Survey:** `docs/prior-art/d11-core-size.md` verdict: bind Cranelift, host ISA only; C or assembly emission is a fallback idea, smaller, and pushes the toolchain onto the user.
- **Stage-0 audit:** same Cranelift-first order; C fallback after one recorded Cranelift link failure. Finding 8: linking a Cranelift COFF object on this host is unproven; that is the Phase 1 risk.
- **Compiler agent:** implemented C + `cl.exe` as the only pipeline (`codegen.rs` `emit_c`, `link.rs` `compile_c_to_exe`, `lib.rs` “source -> … -> C -> cl.exe -> exe”). `ARCHITECTURE.md` describes that pipeline and states there is no Cranelift, LLVM, or JIT in this crate.

**Classification.** **Temporary engineering choice** for the current crate. **Unsupported prohibition** if read as “Cranelift is not the backend” or as having completed the survey’s fallback trigger without a recorded Cranelift link failure.

The C path is a valid stand-in. It is not a Cranelift-first implementation. `ARCHITECTURE.md` correctly says the C backend is a reversible stand-in and that replacing it should not require changing lexer, parser, or checker. That reversibility is the constraint worth keeping. The survey’s “do not implement C first” is a sequencing recommendation, not a proof that C cannot compile hello world. Hello world via `cl.exe` does not close the backend decision.

**Evidence that would reopen it.** A recorded attempt to emit a host-ISA Cranelift COFF object and link it with `link.exe` or `lld-link.exe` on this machine: success makes Cranelift available as a second (or primary) backend; a specific link or object-format failure documents why C remains the stand-in. A later size or compile-time measurement of both backends on the same frontend (D11, D5, Phase 0 harness) can change the default. Absence of Cranelift in the crate today is not that evidence.

---

### 2. Treating Phase 0 as a gate on the compiler

**Assumption.** Section 14’s “Nothing later starts before the earlier test passes” means the compiler skeleton cannot start until the C/Rust/Go native-timing harness is green.

**Who introduced it.**

- **Plan:** section 14 table orders Phase 0 (harness) before Phase 1 (`sting hello.sting`). The sequential sentence is in the plan. Section 19 also requires a prior-art survey before implementation; that survey for Phase 1 already exists.
- **Survey:** Phase 1 skeleton survey: Phase 0 owns the timing harness; a skeleton slower than rustc that still prints `hello` meets the phase test. Timing is not a Phase 1 pass/fail.
- **Stage-0 audit:** names this a false dependency. Hello world does not need the harness.
- **User:** Track B must not block Track A. Do not let previous planning decisions artificially limit Sting.
- **Compiler agent:** shipped a compiler without waiting on Phase 0 numbers. That is consistent with the audit and the user, not with a strict reading of section 14.

**Classification.** Sequential Phase 0 → Phase 1 in the table is a **temporary engineering order**. Treating it as a stop on the working compiler is an **unsupported prohibition**. The harness remains required for published compile-time and startup claims (section 15). It is not required for `sting` to emit a binary.

**Evidence that would reopen it.** None needed to keep compiling. Re-coupling Phase 0 to compiler *correctness* would require a demonstration that hello-world pass/fail depends on the 21-run harness. Re-coupling it to *published speed claims* is already the plan: those claims stay unmeasured until the harness and a compiler exist together.

---

### 3. Treating the 25 MB core budget as a reason to reject a backend before measurement

**Assumption.** If a backend might make the core larger than 25 MB, do not use it; prefer C emission because it keeps the `sting` binary small and leaves codegen in `cl.exe`.

**Who introduced it.**

- **Plan:** section 11 Tier 0 budget “Under 25 MB”; status in section 1 is “Budget provisional (D11)”; section 18 lists it as **Target (D11)**; D11’s cheapest test is “Build a stub compiler with Cranelift and measure.” The budget is a hypothesis with a test, not a veto. “No bundled LLVM” is a separate distribution rule, not a Cranelift prohibition.
- **Survey:** D11: Wasmtime ~12 MB zip and cg_clif ~15 MB dylib *suggest* a Cranelift codegen library can fit under 25 MB; they are not a Sting measurement. Failure of the stub, or failure to build it, leaves the 25 MB budget **unsupported**. It does not say “therefore do not bind Cranelift.” C emission is listed as smaller and as a fallback.
- **Stage-0 audit:** same: survey figures are not a Sting measurement.
- **Compiler agent:** C backend avoids linking Cranelift into `sting`. Nothing in `codegen.rs` or `link.rs` cites 25 MB. The size argument, if used to skip Cranelift, would be an agent inference, not a measurement.

**Classification.** The 25 MB figure is a **target, not a measurement**. Using it to reject Cranelift (or any other non-LLVM backend) before D11’s stub (and a later full-core measurement) is an **unsupported prohibition**. Choosing C for a small seed compiler without Cranelift in the binary is a **temporary engineering choice**.

**Evidence that would reopen it.** D11 stub: release size of a host-only Cranelift hello object emitter on this machine, rustc version, flags, date, compared to a no-codegen baseline and a C-emitting stub. Later: `sting` plus `std.core` / `std.sys` / formatter / diagnostics on the same terms. Overshoot does not by itself forbid the backend; it either revises the budget, splits optional ISAs (`all-native-arch` is a larger build per the survey), or keeps C as one distribution profile. LLVM-in-loop remains a separate “no bundled LLVM” distribution rule until someone measures a build that includes it and records the size.

---

### 4. Treating 10–100x as already closed, or as already achieved

**Assumption (two errors, both disallowed).** (a) The 10–100x compile-time (or parallel / algorithmic) thesis is settled. (b) The current compiler, or any existing language, has already delivered it for Sting.

**Who introduced it.**

- **Plan:** section 2 states the 10–100x goal and prints High/Certain confidence on several multiples. Section 18 marks 10–100x parallel, 10–100x bignum/crypto, 10–100x large-project compile, 2–3x hello-world compile as **Target**. D5 is “Is 10–100x compile real?” Section 2’s compile-time table uses ~505 ms / ~200 ms / 10x / 50x as *targets with mechanisms named*, not as Sting runs. The only **closed by measurement** row in section 2 is the negative bound on process startup (about 68 µs OS floor; 100x startup is not a Sting claim). The 2026-12-21 **user** amendment: do not fabricate breakthroughs; do not treat estimates as measurements.
- **Survey:** Phase 1: one rustc hello on this host was 726 ms / 134,656-byte exe, one run; PLAN.md’s ~505 ms was not a 21-run median here; Phase 1 does not pass or fail on 2–3x.
- **Stage-0 audit:** section 2 “Certain/High” rows are still section 18 Targets. Compile-time 10–100x also assumes dictionary-passing generics (D6), which is not decided.
- **Compiler agent:** no compile-time or speedup numbers in `codegen.rs` / `link.rs`. C + `cl.exe` cannot be cited as achieving 10–100x or 2–3x versus rustc.

**Classification.** All 10–100x (and 2–3x hello-world compile) figures remain **targets, not measurements**. Treating them as closed is an **unsupported prohibition** on further compile-strategy work. Treating them as achieved is a fabricated result. Neither is allowed.

Zig’s published backend delta (plan ledger: 3.3x from backend; Phase 1 survey: one non-Windows timing pair) is precedent for *a* backend effect. It is not Sting’s 10–100x, and it is not a reason to freeze or abandon other strategies.

**Evidence that would reopen (i.e. turn a target into data).** Section 15 harness: named workload, named baseline, native timing, median of 21+ runs, variance, machine, date, versions, flags. D5 for large-project compile (parse / check / codegen split on a 100k-line synthetic). D4 for automatic parallelism. A C-backend `sting` timed against rustc is a measurement of *this* pipeline, not of the Cranelift-first default and not of 10–100x. Until those runs exist, the claim is open in both directions.

---

### 5. Freezing D3 memory, D4 parallelism, D6 generics, or the ABI because a hello-world compiler exists

**Assumption.** A working `sting` that compiles a subset of programs has chosen the memory model, automatic parallelism, generics strategy, or calling convention.

**Who introduced it.**

- **Plan:** section 12 marks memory (D3), automatic parallelism (D4), generics (D6), and ABI/calling convention (after D3) as irreversible and blocked on experiments. Hello world is Phase 1; D3 is Phase 3; D4 is Phase 5; “generics per D6” is Phase 2 language work, not a completed experiment.
- **Survey:** Phase 1 must not add a borrow checker or a generic in order to make hello compile; host C ABI for `main`/`puts` only; no Sting-stable ABI.
- **Stage-0 audit:** irreversible decisions are one “helpful” typechecker away from being frozen. User-facing `let mut` / references are syntax until D3. Type parameters may parse without picking dictionary vs monomorphize.
- **User:** do not permanently prohibit language constructs or execution strategies without evidence. Rust-inspired syntax is the preferred start, not a completed D3/D6.
- **Compiler agent:** `check.rs` accepts `i32` only, tracks `let` vs `let mut`, requires `fn main() -> i32` with no parameters. `codegen.rs` lowers that subset to C `int` / `int32_t` and `main`. That is a **subset**, not D3/D4/D6/ABI closure. No comment in the read compiler files claims those experiments are done.

**Classification.** i32-only checking, C `main` ABI, and no generics lowering are **temporary engineering choices**. Treating them as the language’s memory model, parallelism, generics, or stable ABI is an **unsupported prohibition** on later constructs. `let mut` in the checker is mutability of locals in this subset, not ownership, regions, or GC.

**Evidence that would reopen each.**

- **D3:** the plan’s cheapest test (representative program in each candidate; compile time, error quality, human interventions), plus a written choice among the section 3.2 candidates. Syntax for references can exist before that. Section 1 “GC: None / Fixed” versus D3-C “optional GC” stays unresolved until D3 runs; neither cell is a compiler freeze.
- **D4:** five benchmark shapes vs hand-written Rayon (plan). Shipping `while`/`if` is not a parallelism design.
- **D6:** both dictionary passing and monomorphization for one generic container; measure compile time and runtime. Section 2’s “no monomorphization” compile story is a **mechanism hypothesis**, not a D6 result. Do not implement-only-monomorphize (or implement-only-dictionaries) in the seed compiler and call the experiment done.
- **ABI:** after D3, with a recorded calling convention for Sting-to-Sting and Sting-to-C. Host C ABI for `main` today is the stand-in.

A hello-world compiler is not that evidence.

---

### 6. Claims that a path is impossible rather than not implemented

**Assumption to catch.** Wording in architecture or compiler comments that a backend, optimization, construct, or execution strategy cannot exist.

**Findings.**

| Location | Wording | Reading | Classification |
|---|---|---|---|
| `ARCHITECTURE.md` | “There is no Cranelift, no LLVM, and no JIT in this crate.” | True of the current tree. False if read as “Sting cannot have Cranelift, LLVM, or a JIT.” | **Temporary engineering choice** as crate inventory. **Unsupported prohibition** if used as a language limit. LLVM-in-distribution is still a plan *budget* rule, not a proof of impossibility. JIT is not implemented; the Phase 1 survey said do not call `cranelift-jit` for hello world, which is sequencing, not impossibility. |
| `ARCHITECTURE.md` | “The C backend is a reversible stand-in… Replacing it with Cranelift later should not require changing the lexer, parser, or checker.” | Correct constraint on the frontend. Does not forbid other backends or require that only Cranelift replace C. | Temporary. Reopen with a backend that needs new IR between checker and emit. |
| `compiler/src/codegen.rs` | “Lower a checked program to C11. The result is an intermediate, not the source language.” | Correct. Does not claim C is the only possible intermediate. | Temporary. |
| `compiler/src/link.rs` | Documents `cl.exe` after vcvars. Errors if vcvars is missing. | Host-tool dependency of *this* link path. Not “native compile is impossible without MSVC.” | Temporary. Reopen with another assembler/linker or a Cranelift object path. |
| PLAN.md §2 | “Closed by measurement: process startup cannot improve 100x” given ~68 µs OS process creation. | A bound on *that* 100x-startup claim, from an OS cost. It is not a bound on compile time, parallelism, codegen, or other speedups. This audit does not upgrade that sentence into a general impossibility. | Leave as the plan’s measured negative on 100x *startup*. Do not extend it. |
| PLAN.md §11 | “Reversing a hardened binary is harder, never impossible.” | About reverse engineering of output binaries, not about compiler optimizations. | Not an optimization prohibition. |
| Compiler comments | No statement that an optimization, backend, or construct is impossible was found in the files this audit read. | Not implemented ≠ impossible. | — |

No optimization is declared impossible here. None is declared achieved.

---

## Further assumptions agents introduced

### 7. D7 still gates which tokens to parse

**Assumption.** Surface syntax waits for Candidate A vs B (D7).

**Who.** **Plan:** D7 and section 12 “Syntax candidate A or B.” **User:** Rust-inspired syntax is the preferred start (`fn`, `let mut`, structs, enums, `match`, modules, generics, traits, `?`, ownership, references). **Stage-0 audit:** records a user override of D7; a parser that waits for D7 is out of date. **Survey:** fixture spelling was disposable so D7 could delete the parser.

**Classification.** Waiting on D7 after the user override is an **unsupported prohibition** on Track A syntax work. Keeping the grammar unfinished (not a complete language, not LL(1) as a theorem) is a **temporary engineering choice**.

**Evidence to reopen the surface.** A later D7-style agent-error experiment could still compare spellings. It does not block the working compiler. Track B research on syntax must not block Track A.

### 8. “Must wait” lists as bans on constructs

**Assumption.** Because D3/D4/D6/ABI are open, the compiler must not parse or lower structs, generics syntax, references, or parallelism-related keywords at all.

**Who.** **Stage-0 audit** “Must wait (do not implement as if closed)” and “Phase 1: no type parameters.” **Survey:** “An implementation that adds a second syntax, a borrow check, or a generic in order to make hello world compile has left Phase 1.”

**Classification.** Implementing a construct *as if the irreversible decision were closed* is the error. Refusing to parse user-required Rust-inspired surface because an experiment is open is an **unsupported prohibition**. Parsing `T` without choosing dictionary vs monomorphize remains **temporary**.

**Evidence to reopen.** Same as item 5: the named experiments. Syntax can land first.

### 9. Track B must wait for Track A, or Track A must wait for Track B

**Assumption (either direction).** Research work blocks the compiler, or the compiler’s existence closes research.

**Who.** **User:** two tracks; Track B must not block Track A; experiments graduate only after correctness and performance validation. **Plan amendment** records this. **Stage-0** already said Phase 0 and D5 must not judge the skeleton on 10–100x.

**Classification.** Track A continuing with a C stand-in is **temporary**. Blocking Cranelift, D5 prototypes, alternative execution strategies, or other Track B work until hello world is “done enough” is an **unsupported prohibition**. Shipping a Track B idea into `sting` without validation would skip the user’s graduation rule, which is a process constraint, not a claim that the idea is impossible.

**Evidence to reopen a Track B idea into production.** Correctness tests plus section 15-style measurement against a named baseline. Failure of one experiment is not a permanent ban on the approach.

### 10. Frontend shape frozen by the C lowering

**Assumption.** Checker types, C `int32_t` locals, `sting_` name mangling, and statement-shaped C are the IR.

**Who.** **Compiler agent** (`codegen.rs`). **Architecture** says lexer/parser/checker should survive a Cranelift swap.

**Classification.** **Temporary engineering choice.** C lowering will drag semantics toward C if it becomes the only backend (Phase 1 survey warning). That risk is why the stand-in must stay replaceable, not why C lowering is forbidden.

**Evidence to reopen.** A non-C backend sharing the same AST/checker, or a new IR between checker and emit if C’s type/control-flow subset is shown to block a required construct. Showing that is a measurement of this frontend, not a proof that the construct cannot exist.

### 11. Windows MSVC as the only execution strategy

**Assumption.** Native compile means `cl.exe` on this host.

**Who.** **Compiler agent** (`link.rs` vswhere / vcvars / `cl.exe`). **Survey** used absolute VS `link.exe` for Cranelift objects. **Plan:** native machine code, bootstrap in Rust.

**Classification.** Host toolchain for Track A on this machine is **temporary**. Treating other OSes, `clang`/`gcc`, lld, or a self-contained assembler as prohibited is **unsupported**. Rust-first bootstrap (plan, fixed) is a bootstrap default, not a ban on later self-hosting (Phase 18).

**Evidence to reopen.** A second documented link path that produces a running binary; or Stage 3 self-host when that phase is actually in work.

---

## What should stay temporary

These defaults are reasonable for Track A right now. They must not harden into architecture:

1. **C11 + `cl.exe` as the current codegen/link path** — stand-in until a Cranelift (or other) path is measured on this host.
2. **No Cranelift/LLVM/JIT in `compiler/` today** — inventory, not a ban.
3. **i32-only checker, C `main` ABI, `let`/`let mut` without D3** — hello-world subset.
4. **No D6 lowering** — do not pick dictionary vs monomorphize to make a demo.
5. **No D4 runtime** — sequential `if`/`while` is not a parallelism design.
6. **Phase 0 harness as the publisher of timings, not as a compiler gate.**
7. **25 MB as a D11 target** — budget to measure, not a backend veto.
8. **Rust-inspired surface as the start** — preferred syntax, open grammar completeness.
9. **Rust seed compiler** — bootstrap default; self-host remains a later phase.
10. **Track A / Track B split** — research does not block the compiler; the compiler does not close research.

## What must not stay (unsupported as limits)

- Cranelift (or other backends) forbidden because C already works, because 25 MB is unmeasured, or because `ARCHITECTURE.md` says they are absent from this crate.
- Phase 0, D7, D5, or Track B as stop-ships on `sting`.
- 10–100x (or 2–3x hello compile) treated as closed *or* as achieved.
- D3, D4, D6, or ABI treated as decided because hello world compiles.
- Any optimization, construct, or execution strategy labeled impossible rather than unimplemented.

---

## Sources

- PLAN.md §§1–2, 11–16, 18, and Amendment 2026-12-21
- `docs/audit/stage-0.md`
- `docs/prior-art/phase-1-compiler-skeleton.md` (verdict and fallback order)
- `docs/prior-art/d11-core-size.md` (verdict and test plan)
- `ARCHITECTURE.md`
- `compiler/src/codegen.rs`, `compiler/src/link.rs`, `compiler/src/lib.rs`, `compiler/src/main.rs`, `compiler/src/check.rs`
