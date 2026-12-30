# Stage 0 audit

Date: 2026-12-21

Scope: PLAN.md §§1, 3, 12, 13, 14, 16, 18; `docs/experiments/d1-feature-leverage.md`; `docs/prior-art/phase-1-compiler-skeleton.md` (first 80 lines + verdicts); `docs/prior-art/d2-packet.md` verdict; `docs/prior-art/d11-core-size.md` verdict. Workspace at this pass: plan, prior-art, D1 writeup, `experiments/d11` stubs. No `compiler/` tree was inspected. This file records conflicts and gaps. It does not implement a compiler and does not revise PLAN.md.

## 1. Contradictions

**User syntax override vs D7.** PLAN.md §3.1 leaves surface syntax provisional: Candidate A (Go-like, types after names) vs Candidate B (declaration-first). §12 lists “Syntax candidate A or B” as reversible and blocked on D7. §13’s D7 is a week of agent tasks on both candidates; “the winner ships.” The user has now required Rust-familiar syntax: `fn`, `let mut`, structs, enums, `match`, modules, generics, traits, `?`, ownership, references. That is neither Candidate A as written nor Candidate B. **Record as a user override of D7.** PLAN.md is not rewritten here. A Phase 1 parser that waits for D7, or that only implements the disposable hello fixture in the Phase 1 survey, is out of date relative to the user.

**“No decision is final until its experiment runs” vs the override.** The plan’s reading rules (above §1) say provisional sections wait for tests. The override is an external freeze of the *surface*, not of D3/D4/D2/D6/ABI.

**Fixed “no GC” vs D3-C.** §1 table: garbage collection “None / Fixed.” §3.2 candidate C is “Regions + optional GC” and is still in the D3 matrix.

**Compile-time mechanism vs open D6.** §2’s compile-time story (and §18’s large-project compile row) assumes “no monomorphization” / dictionary passing. §12 and §13 mark the generics model irreversible and blocked on D6.

**Count mismatches (already measured in D1).** §3.4 says twenty features; the table has 21. §4 says twelve modules; the table has 14. D1 ranked all 21 and used 14 modules. Not a compiler blocker.

**Leverage vs calendar.** D1 decides `packet` first among *feature-order* work. §14 still puts `packet` at phase 8, after `std.net` v1. D1 already says HTTP/1.1 need not wait on the generator. Not a contradiction if those two orders stay distinct; it is a contradiction if phase 8 is read as “do not implement `packet` until after mapping tools.”

**Phase 1 survey vs user syntax.** `docs/prior-art/phase-1-compiler-skeleton.md` keeps a disposable `fn main` fixture and says D7 can delete the parser. That survey’s “do not freeze D7” is now superseded for *which tokens to parse*, not for treating the grammar as a finished language.

## 2. Performance claims that are targets, not measurements

§18 ledger: 10–100x parallel, 100x GPU, 10–100x bignum/crypto, 5–16x crypto aggregate, 10–100x large-project compile, 2–3x hello-world compile, under-25 MB core are all **Target**. Serial scalar and remote HTTP are **Expected**. Hard-to-reverse and “everything in `.sting`” are **Feasible**. Lean-class proof is **Decade-scale**. Own engine at Chrome parity is **Not supported**. Platform scope APIs and weakness taxonomies are **Verified** (existence of APIs/taxonomies, not a Sting implementation).

§2 prints High/Certain confidence on the same multiples. “Certain” on ~2–3x hello-world compile and ~1–2x startup is still a target: there is no Sting compiler and Phase 0’s 21-run harness does not exist. The only closed measurement in §2 is the negative: process startup cannot improve 100x (~68 µs OS floor).

§15 benchmark table is a target list (10x/12x/5x/50x/…), not data. Phase 1 survey: one rustc hello on this host was 726 ms / 134,656-byte exe; PLAN.md’s ~505 ms / ~200 ms figures are not a 21-run median here.

D11 size: survey verdict is bind Cranelift (host ISA), build the frontend; Wasmtime ~12 MB zip and similar figures **suggest** a Cranelift core can fit under 25 MB. They are not a Sting measurement. `experiments/d11/` is the stub that is supposed to measure it; this audit does not read that tree.

D1 scores are inspection estimates, not line counts from a compiler.

## 3. Missing compiler pieces and tests

Phase 1 done-when (§14): `sting hello.sting` produces a working native binary.

PLAN.md header: “No compiler exists yet.” At this audit, there is no Sting driver, lexer, parser, checker, object emission, or linker invocation under a `compiler/` crate that this pass is allowed to treat as present. `experiments/d11` is a size stub, not Phase 1 (`docs/prior-art/d11-core-size.md` test plan).

Relative to the Phase 1 survey pipeline, still missing:

- `sting` CLI that takes a `.sting` path and writes an exe
- Lexer → recursive-descent parser → tiny AST → check → Cranelift `ObjectModule` COFF → `link.exe` (absolute VS path; not `PATH` `link`)
- Fixture `hello.sting` and a test that runs the exe (`hello` on stdout, exit 0)
- Diagnostics on missing file, bad token, failed link (non-zero, not reported as success)
- Cranelift verifier in the compile path; pin of an exact `cranelift-*` version

Tests that do not exist and are required before claiming the phase:

- Functional: compile + execute hello
- Negative: missing source, bad token, failed link
- ABI smoke: exit 0 (not print-then-fault)
- Timing: optional for pass/fail; §15 median-of-21 is Phase 0, not a Phase 1 gate

User-required syntax (`match`, traits, `?`, ownership, references, modules, generics) is **not** required for the §14 Phase 1 sentence. It is required for the language the user asked for. Phase 2 (§14) is “functions, structs, enums, modules, generics per D6” and still omits traits, `?`, match, and ownership until D3. That gap is a product-plan issue, not a missing hello-world file.

No test harness for §15, no `tests/` for `.sting` programs, no conformance grammar.

## 4. Phase-order problems

§14: “Nothing later starts before the earlier test passes.” Read strictly, Phase 1 cannot start until Phase 0 (C/Rust/Go baseline harness with native timing) is green. Hello world does not need that harness. The Phase 1 survey already says Phase 0 owns timing and a slower-than-rustc skeleton that prints `hello` still passes. **Phase 0 was blocking the compiler unnecessarily.**

§14 also requires a prior-art survey before implementation. Phase 1’s survey exists (`docs/prior-art/phase-1-compiler-skeleton.md`). That gate is met. D11’s survey exists; D2’s survey exists; D1’s inspection exists.

Must wait (do not implement as if closed):

- D3 memory model (§3.2, §12, phase 3)
- D4 automatic parallelism (§3.3, §12, phase 5)
- D6 generics model (§12, phase 2’s “generics per D6”)
- D2 whether `packet` is v0 and what the grammar is (phase 8; D2 verdict is “build” as a feature, not a frozen grammar)
- ABI / calling convention (§12: after D3)
- D5 compile-time multiples (phase 0/1 must not be judged on 10–100x)
- D8/D10/D11/D15 as product claims

Must not wait:

- Phase 1 driver + Cranelift + link (reversible backend default, §12)
- A Rust-familiar lexer/parser for the user-required surface **subset needed for hello** (`fn`, literals, call, return). Broader surface can land without D7.
- Formatter, JSON diagnostics schema, module graph: reversible (§12)

D1 vs §14: do not delay the compiler for `packet`. D1 orders library features, not the skeleton. D2’s hand parsers are a baseline, not a compiler.

§16 “smallest version that proves the thesis” is ~1 year and includes D3, auto-parallelism, `std.net`, `sting map`, sandbox, and `bench`. That is not Phase 1. Treating it as the first compiler milestone recreates the same over-blocking.

## 5. Decisions the compiler must not freeze

From §12 irreversible table, plus the Phase 1 survey “stay open” list:

| Decision | ID | Why the skeleton must not close it |
|---|---|---|
| Memory model | D3 | Every library depends on it. No regions, borrow stack, or GC in hello. User “ownership/references” in the *syntax* is not an adopted checker. |
| Automatic parallelism | D4 | Shapes runtime and type system. No `parallel` lowering, no work-stealing. |
| `packet` grammar | D2 | Generated parsers embed it. Survey: build later; do not bind Kaitai/deku/etc.; grammar still open. |
| Generics model | D6 | Dictionary vs monomorphize changes the backend. Phase 1: no type parameters. User-required `T` in signatures can parse and still not pick an implementation strategy. |
| ABI / calling convention | — | Foreign code depends on it; blocked on D3. Host C ABI for `main`/`puts` only. No Sting-stable ABI. |
| Bootstrap / self-host | — | After v1. Rust compiler first (§1). |

Also do not freeze: formatter as the language, diagnostic JSON field names, module layout, Cranelift vs C as the *only* backend (C remains the documented fallback).

Do freeze for implementation, as already marked Fixed in §1: `.sting` extension, `sting` driver name, native compile, no default runtime, bootstrap in Rust, ASCII identifiers, errors as values (no exceptions) from §3.1’s “fixed regardless of winner.”

## 6. Highest-severity findings

Max 8.

1. **User syntax override is unrecorded in PLAN.md §3.1/§12/D7.** Compiler work that still treats Go-like vs declaration-first as the live choice will parse the wrong language. Override stands; plan file unchanged.

2. **§14’s sequential gate makes Phase 0 a false dependency of `sting hello.sting`.** The Phase 1 survey already contradicts that gate for timing. The compiler agent should not wait on the harness.

3. **Irreversible decisions (D3, D4, D2 grammar, D6, ABI) are one “helpful” typechecker away from being frozen.** Hello world needs none of them. User-facing `let mut` / references must remain syntax until D3.

4. **§2 “Certain/High” performance rows are still §18 Targets.** Shipping them as properties of Sting is false until Phase 0 + a compiler exist. Compile-time 10–100x additionally assumes D6 = dictionary passing, which is not decided.

5. **Phase 1 “done when” is a native hello binary; the user-required language is Phase 2+ and then some.** Traits, `?`, match, modules, and ownership checking are absent from the Phase 1 completion test. If the compiler agent implements all of that to satisfy the user while §14 still says hello-only, the two specs will diverge without a written split.

6. **No compiler, no `.sting` fixture, no compile-and-run test** relative to the only early empirical bar in §14. D11 stubs do not substitute.

7. **§1 “GC: None / Fixed” vs D3-C optional GC, and §2 no-monomorphization vs open D6.** Either the “fixed” cells are overstated or the experiments are theater. The compiler must not pick C or monomorphize-everything to make a demo look fast.

8. **Linking a Cranelift COFF object on this Windows host is unproven** (Phase 1 survey blocker 1). That is the real Phase 1 risk, not syntax A vs B and not the benchmark harness. Fallback is emit-C + `cl.exe`/`clang.exe` by absolute path after one recorded Cranelift link failure.

## Sources

- PLAN.md §§1, 3, 12, 13, 14, 16, 18 (and §2 only where §18 points at the same targets)
- `docs/experiments/d1-feature-leverage.md` (decision: `packet` first among D1-ordered features)
- `docs/prior-art/phase-1-compiler-skeleton.md` (verdict: Rust frontend, bind Cranelift, C fallback)
- `docs/prior-art/d2-packet.md` (verdict: build `packet`; do not bind surveyed libraries; grammar not decided)
- `docs/prior-art/d11-core-size.md` (verdict: bind Cranelift host-ISA; build frontend; stub measures size, not Phase 1)
