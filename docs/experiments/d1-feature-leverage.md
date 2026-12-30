# D1 — Feature leverage

Date: 2026-12-21

`packet` ranks first. Estimated score 4,400 versus 600 for `sandbox`, the next feature under the same rule. The plan's hypothesis holds. The gap is large enough that the line estimates would have to be wrong by several times, in a direction the text does not support, before another feature passes it.

The inspection ranked all 21 rows in the section 3.4 table. The prose says twenty. It used all 14 rows in the section 4 table. The prose says twelve.

## Hypothesis

`packet` is the highest-leverage feature in section 3.4, where leverage is (modules using it) × (estimated lines saved).

This is the claim in section 4 ("`packet` is the highest-leverage feature in the library") and the claim D1 exists to test. Section 17 repeats it as five modules and the highest leverage per compiler line. The per-compiler-line ratio is a different claim. No compiler exists, so this record does not estimate compiler size.

## Method

Inspection of `PLAN.md` only. No compiler, no standard-library code, no external sources. Sections used: 3.4 (the feature table), 4 (the module table and the `packet` paragraph), 5 (`std.lab` tools, including `sting fuzz` and load ceilings), 6 (scope and bounty), 7 (sandbox, capability, budget), 11 (a second module inventory, used only as a count check), 12 (what D1 is allowed to decide), 13 (the D1 question), 14 (phase 4 names `bits<128>`, `naked`, and `volatile`), 15 (`bench` and the benchmark list), and 17 (the five-module sentence). The section 3.1 `requires` snippet is marked illustrative and was not treated as a `std.net` commitment.

### Counts the table and the prose disagree on

Section 3.4 says "All twenty requested features." The D1 row says "Rank twenty features." The table has 21 rows:

`bits<N>`, `secret<T>`, `tainted<T>`, `verified<T>`, `packet`, `theorem`, `comptime`, `consteval`, `sandbox`, `requires`, `ensures`, `invariant`, `budget`, `capability`, `trace`, `bench`, `parallel`, `serial`, `region`, `naked`, `volatile`.

This record ranks all 21. The off-by-one is real. Folding `serial` into `parallel` would make 20 rows, and so would folding `requires` into `ensures`, or `consteval` into `comptime`. The plan does not say which pair it counted as one feature. `serial` is its own row, with its own meaning (opt out of parallelism), so it stays in the ranking.

Section 4 says "Twelve modules." The table lists 14:

`std.core`, `std.sys`, `std.net`, `std.binary`, `std.crypto`, `std.math`, `std.proof`, `std.protocol`, `std.security`, `std.forensics`, `std.lab`, `std.agent`, `std.scope`, `std.bounty`.

The two rows past a count of twelve are `std.scope` and `std.bounty`. This record uses 14, because that is what the table lists. Section 17's "five of twelve" uses the prose denominator. The five `packet` users all sit inside those twelve, so the numerator is the same either way: 5 of 12 in the prose, 5 of 14 in the table.

Section 11's size tiers name a different dozen. They include `std.bounty` and omit `std.agent` and `std.scope`. That inventory was not used as the module universe.

### Scoring rule

- **M** is the number of section 4 modules that use the feature.
- **L** is the estimated lines of module source that a typical using module does not have to write because the feature exists. Every L below is an estimate. Uncertainty is about a factor of two. These are not measurements.
- **Score** is M × L. That is the rank key.
- Where a per-module breakdown is given, L is the mean of those estimates, so the score equals the sum. "Lines saved" in the formula is the per-module figure, not the total. Multiplying the total by M again would count breadth twice.

A module counts when the plan gives it work that this feature removes or generates. Named evidence outranks inference. A module that only hosts a mechanism, and still has to contain that mechanism, is listed and left out of M. The illustrative syntax in section 3.1 does not assign a feature to a module. A feature that any module could theoretically call does not get M = 14; `packet` is held to the modules the plan actually names, and the other features are held to the same standard.

Line estimates are judgments about the v0 plus full target in the module row, scaled by what section 3.4 says the feature replaces. They are rounded to tens. They count library source avoided. They do not count compiler source, and they do not count runtime cycles.

### Tie-break

Higher score ranks first. Equal scores break to higher M, then to a feature the section 4 table names in a module cell, then to earlier order in the section 3.4 table. Ties are still ties; the tie-break only produces a display order.

## Result

| Order | Feature | M | L (estimate) | Score (estimate) | Evidence | Modules |
|---|---|---:|---:|---:|---|---|
| 1 | `packet` | 5 | 880 | 4400 | Named | net, binary, protocol, forensics, lab |
| 2 | `sandbox` | 4 | 150 | 600 | Inferred | lab, net, agent, bounty |
| 3 | `comptime` | 2 | 250 | 500 | Inferred | math, crypto |
| 4 | `requires` | 2 | 250 | 500 | Inferred | core, proof |
| 5 | `ensures` | 2 | 250 | 500 | Inferred | core, proof |
| 6 | `tainted<T>` | 3 | 150 | 450 | Mixed | security, net, lab |
| 7 | `bench` | 5 | 80 | 400 | Mixed | agent, math, crypto, net, core |
| 8 | `bits<N>` | 5 | 80 | 400 | Mixed | binary, crypto, protocol, net, math |
| 9 | `capability` | 5 | 80 | 400 | Inferred | sys, security, lab, net, agent |
| 10 | `budget` | 3 | 110 | 330 | Inferred | lab, net, agent |
| 11 | `parallel` | 4 | 80 | 320 | Inferred | lab, math, crypto, core |
| 12 | `secret<T>` | 3 | 100 | 300 | Inferred | crypto, net, lab |
| 13 | `trace` | 2 | 140 | 280 | Inferred | agent, bounty |
| 14 | `region` | 2 | 125 | 250 | Mixed | core, sys |
| 15 | `invariant` | 2 | 100 | 200 | Inferred | core, proof |
| 16 | `verified<T>` | 3 | 60 | 180 | Inferred | proof, security, net |
| 17 | `serial` | 4 | 30 | 120 | Inferred | lab, math, crypto, core |
| 18 | `naked` | 1 | 100 | 100 | Inferred | sys |
| 19 | `consteval` | 2 | 20 | 40 | Inferred | math, crypto |
| 20 | `volatile` | 1 | 40 | 40 | Inferred | sys |
| 21 | `theorem` | 1 | 0 | 0 | Inferred | proof |

Shared scores: `comptime`, `requires`, and `ensures` at 500; `bench`, `bits<N>`, and `capability` at 400; `consteval` and `volatile` at 40. Display order inside each tie follows the tie-break above.

`packet` is first. The second-place score is 600. First place needs M = 5 and a typical module saving more than about 120 lines. The plan's own description, "one declaration replaces hundreds of lines," already sits above that bar, and the five modules are named in the plan rather than inferred.

### Estimate detail

Every figure in this section is an estimate of library lines avoided.

**`packet` (sum 4,400).** The plan names `std.net`, `std.binary`, `std.protocol`, `std.forensics`, and `sting fuzz`. Section 4 puts fuzz in `std.lab`, so M = 5. Per module:

- `std.net`, 600. HTTP/2, WebSocket, and gRPC framing. Section 19 says to bind the TLS record layer, so those lines stay. HTTP/1.1 is text and contributes little.
- `std.binary`, 1,200. PE, ELF, and Mach-O header codecs. Capstone is a bind. DWARF and PDB are not flat layouts; most of that code stays.
- `std.protocol`, 1,500. Mechanical Protobuf, CBOR, ASN.1, and PCAP message codecs. A shared runtime stays. The module row names `packet`.
- `std.forensics`, 800. EXIF, archives, and similar declarative structures. Disk images, registry, and carving stay.
- `std.lab`, 300. Per-format fuzz grammars derived from declarations. The fuzz loop stays.

Mean L = 880. The estimates are deliberately tight: TLS, Capstone, DWARF, PDB, and the fuzz loop are excluded even though a looser reading would have added them to `packet`.

**`sandbox` (sum 600).** Section 7's targets are workspaces, HTTP, code execution, and processes. `std.sys` still has to contain the Process-level OS backend (namespaces, seccomp, AppContainer, Seatbelt), so sys is the mechanism home and is not in M.

- `std.lab`, 250. Scattered allowlists and ceilings across map, load, brute, fuzz, and proxy.
- `std.net`, 150. Host, rate, and byte policy on requests.
- `std.agent`, 120. Wrapping agent-executed code.
- `std.bounty`, 80. Confinement of the engagement workspace in section 6.

**`comptime` (sum 500).** The feature's stated payoff is tables, constants, and unrolled kernels.

- `std.math`, 400. One size-selected kernel description in place of separate hand-specialized multiplies. The algorithms themselves stay.
- `std.crypto`, 100. Round constants and unrolled rounds. The primitives stay.

**`requires` (sum 500).** `std.proof`'s v0 cell is contracts, bounds, and overflow. Those checks attach to core operations.

- `std.core`, 400. Bounds and overflow tests the contract replaces.
- `std.proof`, 100. A small harness. The checker itself stays; proof is the home of the mechanism.

**`ensures` (sum 500).** Section 3.4 says the payoff is the same as `requires`. The estimate is postcondition tests of the same size on the same two modules: core 400, proof 100. The two scores describe one contract layer. Adding 500 and 500 counts that layer twice.

**`tainted<T>` (sum 450).** The security row says "Taint via types."

- `std.security`, 250. A smaller analyzer because taint is already a type. The full static analysis in the module's full target still has to be written.
- `std.net`, 100. Marking untrusted HTTP input.
- `std.lab`, 100. Marking untrusted target data in map, proxy, and fuzz.

Protocol parsing and forensics handle untrusted bytes too. Their payoff in the plan is bounds and layout (`packet`), not injection, so they are not counted here.

**`bench` (sum 400).** The agent row says "bench output." Section 15 assigns the first benchmarks to math (matrix, bignum, modexp), crypto (AES-GCM), net (HTTP), and core (the integer sum). Compile benchmarks belong to the compiler, which is not a section 4 module.

- `std.agent` 100, `std.math` 80, `std.net` 80, `std.core` 80, `std.crypto` 60.

The workload body stays. L is harness boilerplate avoided.

**`bits<N>` (sum 400).** Exact widths for protocol and crypto fields, which is the payoff named in section 3.4. Phase 4 lists `bits<128>` on the systems surface. The binary row's word "bits" is the same word and is treated as supporting evidence, not as a formal name of the type.

- `std.binary` 120, `std.crypto` 80, `std.protocol` 80, `std.net` 60, `std.math` 60.

Masking helpers shrink. The algorithms stay. `std.core` provides integers and is not given a separate saving.

**`capability` (sum 400).** Section 7 defines Policy sandboxing as capability checks plus budget checks. Section 17's purity and dead-code claims are a different payoff and are not converted into lines.

- `std.sys` 120, `std.security` 100, `std.lab` 80, `std.net` 60, `std.agent` 40.

**`budget` (sum 330).** Section 5 gives `sting load` ramps, ceilings, and error thresholds. Section 7 puts cpu and memory ceilings on the sandbox.

- `std.lab` 150, `std.net` 110, `std.agent` 70.

`std.sys` still implements the OS ceilings and is left out of M. The "Budget" column in section 11 is a distribution size, and `std.scope`'s `max_rate` is engagement data. Neither is this feature.

**`parallel` (sum 320).** This row is the explicit parallel region, the override for when inference is wrong. Automatic parallelism is D4, a separate decision, and is not scored here.

- `std.lab` 100, `std.math` 80, `std.crypto` 80, `std.core` 60.

**`secret<T>` (sum 300).** The payoff is keys that cannot be printed, logged, or compared in variable time.

- `std.crypto` 150, `std.net` 80, `std.lab` 70.

`std.security`'s "secret detection" is a scanner for leaked material. PLAN.md section 19 lists that scanner job separately from the type. Security is left out of M for `secret<T>`. The bounty sample reads a token from the environment, which does not establish that `std.bounty` uses the type.

**`trace` (sum 280).** Section 17 pairs `trace` with deterministic replay of an agent run. The agent row's full target includes replay.

- `std.agent` 180, `std.bounty` 100 (the engagement `log.jsonl` is an execution record of what ran).

`sting replay` in `std.lab` is HAR and browser-capture replay. That is a different mechanism, so lab is not counted.

**`region` (sum 250).** The core row names regions. Section 12 says every library depends on the memory model; that is dependence on D3's outcome, not a large per-module line saving.

- `std.core` 200. A library arena the language feature replaces.
- `std.sys` 50. Lifetimes around mmap. The mapping code stays.

**`invariant` (sum 200).** Same homes as the other contract keywords.

- `std.core` 120, `std.proof` 80.

**`verified<T>` (sum 180).** A value carrying a proof, so later checks can disappear. `packet` already accounts for generated bounds checks, and those lines are not counted again.

- `std.proof` 80, `std.security` 60, `std.net` 40.

**`serial` (sum 120).** The opt-out, on the same four modules as `parallel`, at about 30 lines each. The word `serial` in section 15 is a benchmark class. That class is evidence the distinction exists; it is not four extra modules.

**`naked` (sum 100).** Syscall stubs and interrupt handlers, which phase 4 places on the systems surface next to syscalls. One module, `std.sys`. The stub stays; the hand-written prologue and epilogue are the estimate.

**`consteval` (sum 40).** A requirement that evaluation happen at compile time, on the same two modules as `comptime`, at about 20 lines each. The fallback path is what disappears. The computation itself is the `comptime` estimate.

**`volatile` (sum 40).** MMIO and hardware registers in `std.sys`. About 40 lines of explicit barriers avoided.

**`theorem` (sum 0).** `std.proof`'s full target is dependent types, totality, and a math library. Proof terms are additional source. Estimated net lines saved: 0. Gross replacement of a few informal tests is possible and is smaller than the proofs, which is why the net estimate stays at zero. Section 18 calls Lean-class proof decade-scale. That is scope, and it does not raise the line-saving score.

### Sensitivity

The rank key is an estimate. These are the checks that would move first place, and the ones that do not.

- **First place is stable under the stated uncertainty.** Halving every `packet` line estimate yields 2,200, still ahead of 600. Dropping forensics and lab, the two softest named users, leaves net + binary + protocol = 3,300. Dropping TLS, DWARF, Capstone, and the fuzz loop is already reflected in the 4,400; putting them back would widen the lead, not shrink it.
- **First place fails if the five named modules together save under about 600 lines**, or if a typical one of them saves under about 120. That would also mean the plan's "hundreds of lines" sentence is high. D2 is the measurement that can show that: hand-write parsers for three real formats and compare.
- **`requires` does not pass `packet` under the counting rule used here.** It would pass if all 14 modules were credited at about 315 lines each (score about 4,410). The plan names contracts as `std.proof`'s job and does not assign `requires` to the other twelve. Giving `requires` a module count the plan does not support, while holding `packet` to the five it names, would be a looser rule for the challenger than for the leader.
- **`region` does not pass `packet` if all 14 modules are counted as users.** At the per-module estimate used for the two real homes, 14 × 125 = 1,750. Beating 4,400 would take about 315 lines deleted in every module. Call sites do not contain that much allocator code.
- **`sandbox` does not pass `packet` if every module is counted.** 14 × 150 = 2,100. The OS backend is written once.
- **Second place is not stable.** From `verified<T>` at 180 through `sandbox` at 600, a factor-of-two error on L reorders the list. On a coarser three-band scale (about 50, about 200, about 1,000 lines per module), `packet` is still 5 × 1,000 and alone at the top; the feature immediately behind it changes with the banding. This record does not treat the order from rank 2 through rank 16 as a measurement.
- **Scores inside a fused group are not additive.** `requires` and `ensures` estimate one contract layer. `comptime` and `consteval` estimate one evaluation feature. `parallel` and `serial` estimate one override pair. `sandbox`, `capability`, and `budget` overlap because section 7 defines Policy as capability checks plus budget ceilings.

### Features considered and rejected for a module

- `packet` in `std.crypto`. Crypto primitives are bound (section 19), and the plan does not name crypto as a `packet` user.
- `secret<T>` in `std.security`. "Secret detection" is a scanner.
- `trace` in `std.lab`. HAR replay is not a typed execution record.
- `budget` in `std.scope`. `max_rate` is data on the engagement.
- `requires` on the `fetch` example. The plan marks that snippet illustrative.

## Decision

Implement `packet` first among the features whose order D1 is supposed to set.

D2 stays the gate on the size of the saving. If three hand-written formats show less than about 600 lines saved across the five named modules, the first-place result is no longer supported and this ranking has to be redone with the measured L. Until that measurement, the inspection result stands: `packet` is first, and the lead is not an artifact of counting `serial` separately or of using 14 modules instead of 12.

The rest of the order is a schedule, not a second measured ranking. Scores from 180 to 600 overlap under the uncertainty above. Features the plan already defines as one mechanism ship together, so a low-scoring keyword is not deferred for years after its pair.

After the substrate that section 12 and section 14 already place outside this ranking:

1. `packet`
2. Sandbox slice: `sandbox`, `capability`, `budget`. Section 7 defines Policy as the latter two, so they ship with `sandbox` even though their solo scores are 400 and 330.
3. `comptime`, with `consteval`. Tied on the central estimate with contracts; the section 3.4 table order is the tie-break. The evidence does not separate them.
4. Contract slice: `requires`, `ensures`, `invariant`.
5. `tainted<T>`
6. `bench`
7. `parallel`, with `serial`
8. `secret<T>`
9. `trace`
10. `verified<T>`
11. `theorem`

`region`, `bits<N>`, `naked`, and `volatile` keep the earlier slots the plan already gives them. `region` is D3, because the memory model is irreversible and every library depends on it; a leverage score of 250 does not move that decision. `bits<N>`, `naked`, and `volatile` are part of the phase 4 systems surface. Their scores (400, 100, and 40) say they are small, which is consistent with doing them inside that surface rather than as standalone projects. `bits<N>` in particular is middle of the leverage list and early on the calendar. Both can be true: it is a prerequisite for systems code, and it is not the highest-leverage feature.

`theorem` stays with the late proof work. A score of 0 on net lines saved matches a proof assistant that adds proof terms instead of deleting library code.

Section 14 can keep `std.net` v1 (HTTP/1.1, pooling, TLS, profiles) ahead of `packet`. Most of the `packet` estimate for net is HTTP/2, WebSocket, and gRPC, and the TLS record layer is a bind. D1 does not require blocking that phase on the generator. It requires building the generator before the other leverage-driven features, and before the binary protocols and header suites that account for most of the 4,400.
