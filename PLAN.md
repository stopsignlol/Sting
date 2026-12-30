# Sting · Engineering plan

**Revision 3 · 21 December 2026 · Secure internet infrastructure**

Sting aims to make secure internet services inexpensive to write, run, audit and maintain. It is a native general-purpose language with Rust-familiar syntax. It should be possible for an unfamiliar model to implement a service in 100–250 short lines where idiomatic Rust takes about 500, with the same behavior and safety checks. This is a testable goal.

**First public case study.** Build the same small, multi-tenant file metadata service in Sting and Rust. Show a successful request, a denied cross-tenant read, recovery after overload, a proof with a narrowly stated scope, and an unfamiliar model changing the service. Publish both codebases, failed cases, resource use and all measured losses.

**First engineering priority.** Protect the path from untrusted bytes to an authorized result. The language covers memory and type rules. Libraries enforce protocol and resource rules. Applications own identity and authorization decisions. Release engineering keeps deployed services patchable. Test each boundary independently.

Keep working code, tests and evidence from previous revisions. This is a specification of intended work. The live checkout establishes what exists.

## 1. Start here on every handoff

1. Read repository instructions and inspect the current branch, working tree, latest commits, manifests, actual compiler help, CI and test directories. Identify other agents' active files. Preserve unfinished changes.
2. Run the repository's documented build and tests. For a Cargo workspace with a checked-in lockfile, a starting point is `cargo build --workspace --locked` and `cargo test --workspace --locked`. Record the actual commands. Use the project's own bootstrap command if different.
3. Compile and run one existing positive example and one deliberately invalid example. Change a runtime input and verify the output changes. Confirm which artifact actually ran. A Rust executable that interprets Sting source is a useful reference but does not satisfy native code generation.
4. Mark each milestone below **verified**, **partial**, **missing** or **blocked**. Link each verified claim to a test, command and revision. Repair the earliest failing dependency on the path to the first demonstration. Skip work already proven.
5. Start implementation in the same session. If a toolchain is unavailable, isolate the blocker, keep its failed command and continue independent tests or implementation. Never replace a working backend just to match this document.

Keep a single short progress record in the existing tracker or `PROGRESS.md`. Do not generate a suite of empty planning files.

| Revision | Milestone | Evidence | Failure or missing behavior | Next runnable action | Owner |
|---|---|---|---|---|---|
| Fill from checkout | M0 | Actual commands and results | First reproducible gap | Smallest fix and retest | Integrator |

## 2. Decisions that govern the design

| Commitment | Engineering consequence |
|---|---|
| Correctness comes first | Wrong results, accepted invalid code, stale cached results and unsound proofs block release. |
| Optimize total work for the model | Count context, source, diagnostics, retries and tool output. A shorter program that needs more repair can lose. |
| Familiar grammar, dense operations | Start with Rust-shaped declarations and expressions. Change syntax only when a measured advantage pays for the extra rule. |
| One canonical way to express each operation | No synonyms for the same behavior. Distinct failure, allocation, borrowing or ordering guarantees may justify distinct operations. |
| Small core, rich first-party libraries | Ship optional modules with the toolchain. Importing a module must not initialize unrelated services. |
| Native and freestanding | No mandatory VM, GC, model, network, browser, compiler daemon or thread pool. Programs may opt into hosted facilities. |
| Stable meaning across builds | Checked arithmetic, evaluation order, error behavior and resource cleanup agree across optimization profiles. |
| Self-hosting is a deliverable | Track every missing feature encountered while writing small compiler components in Sting. Keep the Rust seed reproducible. |

**Comments stay exactly as the current implementation handles them.** D31 is parked. Do not add a comment ban, remove existing comments or run the comparison during this cycle.

### What changes from the original plan

- End the single 21-phase queue. Independent work starts when its specific inputs exist. HTTP, proofs and binary tools do not wait for a parallel scheduler or browser.
- Move the binary layout experiment and proof semantics forward. Move speculative language keywords behind executable examples.
- Drop unsupported predictions, including guaranteed parity and fixed development timelines. Keep ambitious numerical goals as hypotheses.
- Use one backend until a measured limitation warrants a second. Generic semantics are independent of specialization strategy.
- Replace mandatory surveys for every task with a short decision note for costly commitments. Record alternatives, dependency footprint, maintenance, applicable licenses and the test that decided the choice.
- Build a first-party lightweight browser as a separate Sting project under §6. It shares HTTP and data types. Installing the compiler never installs the browser. Keep engagement management and agent orchestration external.

## 3. First language specification

These are proposed defaults for missing behavior. If an implemented rule differs, preserve working programs, write a comparison test and decide explicitly before changing it. Record accepted behavior in the existing specification and executable examples.

### Surface language

Use `fn`, `let`, `let mut`, `struct`, `enum`, `match`, `use`, `&T`, `&mut T`, `Result<T,E>`, `Option<T>` and `?`. Use lexical scope, exhaustive matching and expression-valued blocks. Infer local types. Keep public function boundaries explicit for separate compilation. Choose one import separator, one function form and one canonical formatter output. Do not support parallel dialects.

A proposed three-line function, including braces, for a task that benefits from native collection operations:

```sting
fn active_names(users: &[User]) -> Vec<Str> {
    users.filter(|u| u.active).map(|u| u.name.copy()).collect()
}
```

Here `Str` means owned text, `copy()` requests an owned copy and `collect()` materializes the result. Resolve these names against the actual library before adoption. Prefer lazy intermediate operations with one traversal. Test empty input, retained order and allocation count. This is a design sketch, not a measured Rust comparison.

**Density challenge.** Collect real 40–60 line idiomatic Rust functions. Attempt equivalent Sting functions in three lines, each at most 80 columns after formatting. Count all novel helper code, types, configuration and dependencies separately. Reject semicolon packing, hidden task-specific helpers and baselines padded with work Sting omits. Keep the best correct version even if it takes five lines.

### Transfer from familiar languages

Start with one Rust-shaped grammar. Keep Rust names and behavior for familiar operations where possible. Borrow Go’s straightforward package organization and C’s explicit layout controls without introducing multiple syntaxes. For every familiar spelling with different semantics, add a short migration example and a compiler test. Include integer conversions, borrowing, error propagation, async cancellation and cleanup order. Measure how often fresh agents accidentally emit another language’s valid syntax. Prioritize eliminating the most expensive misunderstanding before adding shorthand.

### Semantic floor

- Specify literal typing, left-to-right operand evaluation, short-circuiting and exactly when destructors run. Reject unintended narrowing and use explicit checked conversions.
- Begin with fixed-width integers, booleans, arrays, slices and UTF-8 text distinct from bytes. Trap overflow consistently in ordinary arithmetic. Offer explicitly checked and wrapping operations. Specify division by zero, signed minimum divided by minus one, shift bounds and out-of-range indexing before optimizing them.
- Model errors as values. Give invalid input a typed error and source position where applicable. Define abnormal termination separately. Specify the allocation failure policy before shipping a hosted collection library.
- Start with moves for owned values, shared immutable borrows and exclusive mutable borrows. Reject escaping locals, mutation through shared references, overlapping mutable access, double destruction and borrowed data outliving its owner. Add lifetime inference incrementally. Reject cases the checker cannot establish.
- Keep raw pointers, unchecked memory operations and foreign calls inside explicit unsafe boundaries with documented obligations. Define alignment, validity, aliasing, provenance and layout for supported operations. Do not expose a safe wrapper until its invariants have tests and review.
- Use serial semantics by default. Introduce explicit concurrency first. Automatic parallel execution requires demonstrated independence, preserved ordering and failure semantics, and a profitable measured threshold. Floating-point reassociation needs explicit permission.
- Separate the mathematical integers used by proofs from machine integers. An equality over unbounded integers cannot silently justify a fixed-width transformation.

### Feature admission

Before adding syntax, show two independent use cases, the shortest equivalent using existing primitives, the generated work and one failure example. Try a library implementation first. Add compiler support only where typing, layout, verification or measured code generation requires it. Use one implementation behind all equivalent call paths. Remove the losing prototype once its evidence is recorded.

## 4. Compiler shape

Keep the existing implementation language and working backend. For an empty backend slot, first try Cranelift on the primary host. If that blocks a working executable, lower the same small typed representation to C using explicit arithmetic and evaluation semantics. Choose one maintained path after comparing build time, correctness and distribution size.

| Boundary | Output and invariants |
|---|---|
| Source → syntax | Tokens, byte ranges and recoverable syntax errors. Formatting twice produces identical text. Parsing formatted valid code preserves structure. |
| Syntax → typed program | Resolved symbols, explicit types, effects needed for checking and precise diagnostics. Unresolved or unsupported constructs fail before code generation. |
| Typed program → control flow | Explicit branches, moves, borrowing, cleanup, checked operations and source locations. Verify block arguments, types and terminators. |
| Control flow → native artifact | Target layout, object emission and linking. No host interpreter required for a native executable. Preserve debug information in development builds. |
| Optional proof checks | Generate obligations from the same typed operations. Only independently checked facts can justify removing a runtime check. |

Use ordinary Rust data structures first. A boundary does not require its own crate, serialized format or service. Keep a small reference evaluator only if it already exists or materially improves differential testing.

**Incremental compilation.** Start with whole-program correctness. Then cache by content and dependencies. Include compiler version, target, build flags, public interfaces, relevant bodies, generic instantiations, generated inputs and proof assumptions. Invalidate only after demonstrating correctness against a clean rebuild. Exercise changes to implementation, public signature, imported constant, layout, compiler flag, deleted file and failed edit followed by repair. A corrupt cache must be discardable. Measure a persistent process separately from a cold CLI.

**Build modes.** Use `check`, development build and optimized release. Keep the same language semantics. Preserve debugging and source mapping. Measure stripped distribution size separately from debug size. No mandatory second compiler, optimization engine or resident service.

**Small initial CLI.** Reuse existing spellings where possible. The required operations are check, build, run, test and format. Provide an optional JSON diagnostic stream with stable code, severity, path, byte range, expected and actual type when relevant, and related locations. Ordinary CI and editors should consume it directly. No MCP server or agent framework is required.

## 5. Delivery order and acceptance tests

Read the dependency column as the minimum needed to integrate. Fixtures and independent reference outputs can be prepared sooner. A partial milestone remains partial until its acceptance tests pass. An experimental compiler may ship with a clearly documented subset.

| ID | Needs | Build | Exit test |
|---|---|---|---|
| M0 · Baseline | Current checkout | Reproduce, inventory and pin one host target and toolchain. Favor the existing working host. Use Linux x86-64 if starting fresh. | Re-run build and tests from a clean temporary checkout or snapshot. Record failures and missing tools. Preserve the user's working tree. |
| M1 · Native path | M0 | Integer and boolean expressions, typed functions, branches, calls, local bindings, runtime input and one output channel. | A native program computes a result from two different inputs. A type error and undefined symbol each produce a precise diagnostic and no new executable. |
| M2 · Useful core | M1 | Loops, structs, enums, matching, arrays, slices, modules, errors, text, basic generics and ownership checks for supported operations. | A multi-file program reads bytes and returns a typed result. Negative tests reject invalid borrows, use after move, out-of-bounds constant access and non-exhaustive matches. Runtime bounds errors follow the specification. |
| M3 · Binary layouts | M2 | One bounded binary reader, writer and declarative fixed-layout prototype. | Parse a real file format from independent fixtures. Compare field values and emitted bytes with an independent reference. Truncation produces a typed error at every boundary. |
| M4 · Exact checks | M2 | Checked arithmetic, contracts and a minimal independently checked proof fragment. | Accept a valid identity, reject a false claim, reject a tampered certificate and report timeout as unknown. Preserve runtime checks on unknown obligations. |
| M5 · Hosted HTTP | M2 | Small client over a maintained transport, typed responses, body limits, cancellation and deadlines. | Local fixture tests cover success, redirects, malformed responses, short reads, timeout, oversized body and certificate failure. No public endpoint required. |
| M5S · Backend | M2, shared M5 transport interfaces | Bounded server, validated input, request cancellation, typed identity, policy checks, scoped data access and graceful shutdown. | Pass the service tests in §5 on loopback. Verify all resources are released on disconnect and denied access. |
| M6 · Fast edits | M2 | Stable diagnostics, canonical formatting, dependency tracking and selective rebuilds. | Clean and incremental results agree on valid and invalid edit sequences. Record cold and warm edit-to-verification latency. |
| M7 · Integrated demonstration | M3, M4, M5, M5S | Serve the metadata application and exercise it with the local client. | Both implementations agree on all fixture outputs and failure categories. Publish complete source, reproduction commands, raw measurements and limitations. |
| M8 · Systems independence | M2 | Separate core, allocation and hosted facilities. Add explicit C layout, calling convention, allocator interface and a freestanding target. | Link a C caller with Sting and the reverse. Build an object without hosted dependencies, inspect imports and run a freestanding smoke test in an emulator before claiming target support. |
| M9 · Compiler in Sting | M2 to start, M8 for required backend interfaces | Port one component at a time, beginning with a lexer or diagnostic renderer. | Pass the staged bootstrap gates in §9. Keep the seed until a clean independent rebuild works. |

**First checkpoint** is M1 plus a reproducible command. **First developer preview** is M2 plus working diagnostics, formatting and examples. **First public performance demonstration** is M7 with the M6 measurement report. M8 and M9 can advance independently of networking. Do not wait for the entire table to release a useful subset.

### M5S · Backend acceptance contract

Choose a maintained HTTP implementation behind a narrow interface initially. The server owns connection and request lifetimes. Avoid requiring an async runtime for programs that never use it.

| Boundary | Required behavior | Evidence for the local fixture |
|---|---|---|
| Admission | Bound open connections, queue depth, header size, body size and time. Charge decoded bytes as well as received bytes. | Configure a 1 MiB body limit, 16 running handlers and 32 queued requests for the test. Oversize input returns 413. A full queue produces a documented overload outcome. Export peak counters. |
| Identity | Derive a principal from a test identity provider. Missing or invalid identity fails closed. | Two independent fixture principals. An unauthenticated request returns 401. No request body or path value can choose the authenticated tenant. |
| Access | Check operation and ownership at the repository boundary. Carry the decision through async work. | Owner reads succeed. Other tenants and missing records return equivalent public errors. Denied writes leave storage unchanged. |
| Input and storage | Parse once into validated types. Enforce field and collection bounds. Use parameter binding for SQL adapters. | Malformed requests never create partial records. Retry behavior is specified and duplicate writes are tested. |
| Lifetime | Propagate disconnects and deadlines to downstream work. Drain active work on shutdown within a configured limit. | Repeat cancellation during read, parse and storage. Assert handlers, permits, file handles and connections return to baseline. |
| Disclosure | Separate internal diagnostic data from public errors. Redact credentials and personal data before formatting and tracing. | Insert synthetic canaries and verify absence from responses, logs, traces and error reports. |
| Recovery | Bound memory when work is rejected. Confirm healthy service after load subsides. | Record baseline, peak and post-run RSS over repeated cycles. Fail on unbounded retained work or broken health checks. Report allocator retention separately. |

Use the same declared limits in both implementations. These fixture settings are reproducibility choices, not deployment recommendations. A local test identity provider cannot qualify production authentication. Before external deployment require an actual identity integration, certificate validation, safe configuration defaults and independent review of the deployment boundary.

### First integrated application

Use a small, uncompressed 24-bit BMP fixture served by a local test server. Support one documented subset first. No browser, account, public service, external dataset or AI subscription is required.

1. Receive a bounded byte stream. Return a distinct transport error for incomplete or oversized input.
2. Parse the file and supported DIB headers as little-endian values. Require the expected signature, header kind, plane count, color depth, compression mode and positive dimensions. Reject unsupported variants explicitly.
3. Calculate row stride with four-byte padding using checked wide arithmetic. Verify the pixel start lies past the headers and the declared and actual buffers contain the entire pixel range. Never allocate from unvalidated dimensions.
4. Return width, height, row stride and required pixel bytes. Test a 3 × 2 image with a 12-byte stride and 24 pixel bytes. Include a one-byte-short body, bad offset, overflow boundary, unsupported format and invalid dimensions.
5. Prove a small, relevant statement independently. Write the unpadded row length as n = 4q + r. For r in {0, 1, 2, 3}, use padding {0, 3, 2, 1} respectively. Check four polynomial identities showing that the padded length equals 4q or 4(q + 1). Keep the quotient/remainder relation, checked machine arithmetic and buffer checks separate. Do not label the decoder verified on the strength of this lemma.
6. Give a fresh agent an unseen change request, such as supporting a second valid dimension case or adding a typed error for a mismatched declared length. Score the complete change against held-out tests.
7. Serve the decoder behind `POST /images` and `GET /images/{id}`. Store metadata only. Return an owner-scoped ID and use the M5S authorization tests. The server accepts bytes directly and never fetches a user-supplied URL. The first implementation may use bounded in-memory storage. Specify persistence, migration and recovery separately before advertising durable storage.

If HTTP work is delayed, ship the same decoder from a file first. If the proof fragment is delayed, keep the runtime checks and label the proof milestone incomplete.

## 6. First-party capabilities

Treat these as library boundaries, not mandatory new package names. Preserve existing paths unless migration has a clear benefit. Build a module when a real program needs it. Optional libraries should be easily available in the same distribution without entering the minimal executable.

| Domain | First usable capability | Subsequent work and evidence |
|---|---|---|
| Core and data | Slices, UTF-8, byte buffers, errors, iterators, vectors and deterministic cleanup | Maps, streaming JSON, schema-driven records and serialization. Count copies, allocations and generated code. |
| Binary and reverse engineering | Checked cursors, typed offsets, endian-aware fields, bounded byte views and layouts | Offline ELF and PE inspection, sections, symbols, debug records, binary version diffs and disassembly through an optional maintained library. Compare against reference tools on locally built samples. |
| HTTP automation | Pooled requests, explicit methods, typed status, headers, byte streams and deadlines | JSON, bounded pagination, cookies, cancellation, backpressure, retries with explicit idempotency rules, WebSockets and HTTP/2 as applications require. Test on deterministic local servers. |
| Defensive security | Secret-aware formatting, explicit trust boundaries and redacted diagnostic fixtures | Typed policy checks, auth regression fixtures, configuration auditing, evidence export and offline event correlation. Test both accepted and rejected inputs. |
| Mathematical computing | Checked machine arithmetic, exact integer and rational interfaces, explicit conversions | Symbolic simplification, vectors, matrix operations and automatic differentiation. Compare exact outputs or publish tolerances and error bounds. |
| Proofs | Contracts, replayable evidence and precise outcomes | Extend one fragment at a time. Add bounded inequalities, inductive data and proof terms before considering dependent types. Keep search separate from checking. |
| Standard cryptography | Optional established provider and published AES-256-GCM known-answer tests | Verify round trips, rejection of altered tags and interoperability. Benchmark standard encryption and decryption separately from setup with identical provider settings. |
| Systems | Files, time, environment, allocator and C boundary | Atomics, volatile I/O, memory mapping, cross-compilation, embedded targets and kernel interfaces follow target-specific tests. |
| Compute | Serial loops, explicit workers and reduction semantics | Vectorization, parallel collections and optional accelerators after profiling. Retain a scalar reference. |

### Independent browser and automation track

Build an original, headless-first browser in Sting, independently packaged and versioned. The default build contains no Chromium, WebView or external browser process. Reuse reviewed components for transport, fonts or script execution where justified. List every dependency and identify exactly which components Sting implements.

| Step | Deliverable | Exit evidence |
|---|---|---|
| B0 · HTTP | Typed sessions, bounded concurrency, redirects, retries, streaming, cookie storage and cancellation over M5. | Local fixtures prove cookie separation, deadlines, retry accounting and cancellation. |
| B1 · Documents | HTML parsing, DOM, selectors, links, form submission, accessibility names and deterministic snapshots. | Resolve forms and navigation on local pages. Compare DOM results with fixed expected outputs. Label this a document client. |
| B2 · Rendering | Sting-owned style resolution, a documented layout subset, text and offscreen paint. | Compare fixed-viewport reference images and layout boxes. Publish unsupported CSS and font cases. |
| B3 · Interaction | Isolated script execution, events, tasks, timers, navigation and per-origin storage. | Test cross-origin isolation, permission defaults, resource ceilings and teardown before permitting arbitrary pages. Run only controlled fixtures until isolation is reviewed. |
| B4 · Automation | First-party library for roles, selectors, interactions, explicit waits, downloads, screenshots and network timing. | Reproduce a full form workflow and a cancelled download. Publish cold start, idle and peak RAM, CPU, installed size and compatibility by feature. |

Start with a pinned [Web Platform Tests](https://web-platform-tests.org/) subset per implemented feature. Count passed, failed, skipped and unsupported tests against the full declared subset. Compare resource use only on workflows completed correctly by both browsers. A document-only run cannot substantiate a full-browser comparison.

**Operator diagnostics.** Correlate request IDs with exported WAF decisions, rule IDs and timing for an operator’s own deployments. Support read-only [Cloudflare Security Events](https://developers.cloudflare.com/waf/analytics/security-events/) imports and synthetic fixtures. Separate observed facts from missing or sampled data. Show privacy-relevant browser properties exposed to a local test page and compare them across builds. Provide DNS record and subdomain lookup within the owner’s zone export, with record type, TTL and snapshot changes. Keep this work focused on compatibility, privacy and false-positive debugging. Exclude challenge bypass, identity spoofing and third-party reconnaissance.

### Binary analysis and distribution

Give developers a first-party offline inspector built on the same bounded readers as M3. Start with Sting-generated ELF and PE artifacts. Report section sizes, dependencies, exports, source mappings when available, and changes between builds. Add optional disassembly and source-to-instruction navigation. Use debug, optimized and stripped versions of the same program as the reference corpus. Verify each reported offset and size against independent tools and handle unsupported records explicitly.

For owners protecting distributed code, measure unwanted disclosure. Keep private debug symbols indexed by build ID, minimize public exports, remove development paths and reject embedded secret fixtures. Verify that a production crash can still be symbolized privately. A stripped binary remains analyzable. Do not claim Rust or Sting guarantees secrecy. Keep sensitive server logic and keys on infrastructure controlled by the operator.

### Beyond the first proof and kernel demonstrations

- **Proof track.** After M4, add typed proof terms, replayable equality and induction rules, a termination discipline and independently versioned theorem libraries. Compare identical statements with Lean on exact arithmetic, lists and small program invariants. Publish assumptions, trusted code size, replay time, peak memory and proof tokens. Reject undeclared axioms. Treat Lean-class coverage as a long-term goal.
- **Kernel track.** After M8, start a minimal kernel in an emulator without a host runtime. Exercise stack setup, interrupt handling, a timer, an allocator and a typed device interface. Test layout and target alignment with a C harness. Review every unsafe boundary before claiming kernel readiness.
- **Generality track.** Maintain one application per distinct execution model, including a CLI, a concurrent server, a numerical library callable from C, a freestanding object and the self-hosted compiler. Ensure each builds without bringing in unused networking, UI or proof dependencies.

### Binary layout decision

Implement one reader and writer before adding a keyword. Compare a normal library, a compile-time schema and a dedicated declaration on a BMP header, a small ELF header and a length-prefixed local record. Count complete source tokens and compiler changes. If a declaration wins, derive reading, writing and field offsets from one layout definition. Use a checked cursor for variable lengths. Never treat on-disk bytes as a native struct merely because field widths match.

### Proof decision

Start with a tiny checker over exact integer expressions. Permit normalization of addition, subtraction and multiplication, then a separate rule for inequalities with explicit assumptions. Bind certificates to the original proposition, types and assumptions. Reject malformed steps, undeclared assumptions and unsupported rules. Cap search and replay work. A proof obligation can be proved, disproved by a checked counterexample, or unresolved. A rejected certificate alone does not disprove a proposition.

Require explicit proof declarations to fail verification if unresolved. Ordinary executable contracts retain a runtime check unless proven. No silent conversion of a timeout into success. Report the trusted components and assumptions with proof results. A second engineer should be able to read the checker without understanding the search engine.

### Isolation and capability decisions

Keep effect declarations distinct from OS enforcement. Static checks describe code under the compiler's model. Foreign calls and external processes require separate handling. Use an existing isolated test runner for untrusted fixtures. If an explicitly requested isolation level is unavailable, report that fact and stop that run. Do not add a language-level sandbox until its guarantees, costs and exceptions are specified and tested.

## 7. Benchmarks that decide what ships

Keep a normal working reference in idiomatic Rust. Use C for small native or ABI baselines and specialist libraries where useful. Make both sides handle identical errors, input sizes, I/O, precision and output. Permit each side's normal production libraries. Record dependency and generated-code sizes separately.

### Measurement protocol

- Verify outputs before timing. Use runtime inputs and consume results. Include small, typical and large cases, plus a held-out input. Keep raw samples and failed runs.
- Record revision, OS, CPU, memory, target, compiler versions, flags, linking, dependency versions, active cores, cache state and commands. Avoid concurrent builds on the measurement machine.
- Interleave runs. For short measurements use at least 21 samples per configuration after warm-up and batch operations below timer resolution. Report median, spread and sample count. Use at least 100 observations for a p95 claim. For expensive builds show the actual sample count and label sparse results exploratory.
- Separate clean build, dependency build, warm unchanged build, incremental edit, process startup, parsing, checking, code generation and linking. Measure both command-to-result and internal phase times.
- Compare serial with serial and equal workers with equal workers. Report GPU versus CPU, naive versus optimized algorithms and warm daemon versus cold process as separate comparisons. None establishes a language-wide speedup.
- For HTTP, hold server, protocol, payload, error handling, TLS, connection reuse, concurrency and request count constant. Measure client CPU, peak memory, throughput, failures and latency. Check whether the server is the bottleneck.
- Report compiler download, installed toolchain, stripped executable, linked libraries, peak build memory and peak runtime memory separately. Check a minimal executable with optional modules present but unused. Explain unexpected symbols or size changes.

### Ambition and release criteria

| Metric | Research target | Release requirement |
|---|---|---|
| Source density | 100–250 formatted Sting lines per roughly 500 idiomatic Rust lines, plus the three-line function challenge | Complete equivalent work, report all tasks including losses |
| Agent efficiency | 50% fewer total tokens per successful task | Held-out tests, equal budgets, failures counted |
| Incremental verification | Under 10 ms for a local edit, explore under 1 ms for syntax alone | Same result as clean verification, end-to-end time disclosed |
| Compilation | Pursue 10–100× on named clean or incremental workloads | Pin project size, edit type, build state and baseline |
| Native execution | Competitive serial performance, pursue 10–100× where a mechanism exists | Equal semantics and resources, mechanism identified |
| Lightweight distribution | Explore under 25 MB for the core and under 10 KB for a minimal freestanding example | Actual sizes by target and linking mode, no unreported runtime |
| Verification | No runtime work for erased successful proofs | No check removed on untrusted or incomplete evidence |

No target above is an achieved result or a reason to weaken semantics. A release may miss a research target. A headline may claim only what the published benchmark establishes.

### Rust comparison scorecard

Predeclare the eight categories and input sets before optimizing. Measure clean release build, incremental check, startup to first useful result, peak runtime RSS, stripped size, serial compute, successful HTTP requests per second under a common p99 latency ceiling, and p99 latency at matched offered load. Measure from process launch for startup and include the same work on each side. Use repeated service runs and enough completed requests to characterize the tail. Publish failures and uncertainty.

The goal is to win a majority of the eight categories on matched hardware. Use one category vote regardless of the number of variants. Fix the representative workload per category before timing. Count a win only if the confidence interval for the paired comparison clears a predeclared practical margin. Count noisy results as inconclusive. Publish all eight including missing data. A correctness or security regression invalidates that comparison.

## 8. Test whether agents actually work better

Use a small initial suite. Freeze requirements and independent tests before seeing model output. Include application code, a change to an unfamiliar project and a debugging task.

| Task | Hidden check |
|---|---|
| Filter and aggregate typed records | Empty input, stable order, overflow |
| Decode a binary header | Mixed field widths, truncation, invalid length |
| Modify an existing binary reader | Preserve previously accepted formats and error locations |
| Fetch paginated JSON from a local server | Repeated cursor, deadline, missing field |
| Redact an event stream | Nested sensitive values and diagnostic output |
| Simplify an exact expression | Equivalent results on negative and large inputs |
| Repair an ownership defect | No leaks, extra copies or unsafe escape |
| Change a public type across modules | Rebuild dependent callers and preserve unrelated behavior |

1. Start with one model that fits Trace-node and one stronger available model. Record model version, quantization, tokenizer, context, sampling settings, tool budget and hardware. If only one runs, publish that limitation.
2. Compare idiomatic Rust with current Sting. Change only one new syntax or library rule at a time. Use fresh sessions, matched task descriptions and equal access to a reference. Measure unaided and reference-assisted runs separately.
3. Begin with three attempts per task and model for screening. Rotate task order. Expand promising results on unseen tasks before claiming a general advantage. Keep graders independent of generated solutions.
4. Record first-pass success, verified completion, input and output tokens, retrieved documentation, diagnostics, tool output, repair iterations, elapsed time and peak memory. Count each token once and disclose cache accounting. If token usage is unavailable, label estimates.
5. Compute **tokens per verified success** as total model tokens across all attempts, including failures, divided by successful attempts. Zero successes means failure. Also publish completion rate, per-task results and the number of distinct tasks solved.
6. Keep a denser form only if it preserves semantics, passes the independent tests and improves the total cost without lowering completion on the held-out set. If the result is noisy, keep the simpler existing rule.

**Application-scale density.** Freeze the metadata service, a local HTTP workflow and an offline binary report as three complete tasks. Have an independent reviewer approve idiomatic Rust implementations before measuring. Count formatter-normalized nonblank source lines, actual model tokens, configuration, generated code, shared dependencies and tests in separate columns. Report the actual Rust baseline even if it falls outside 500 lines. Reject any savings from omitted authorization, error handling, cleanup or validation. Compare the 100–250 line goal independently of total agent tokens.

**First comparison.** Test explicit closures against one candidate shorthand for collection transforms. Check nested scopes, name collisions and diagnostics. Ship one spelling. Do not change comments during this experiment.

## 9. Self-hosting without a rewrite

Start with the smallest compiler component that exercises real language features. Keep the Rust implementation as a comparison oracle, with independent golden tests to catch shared mistakes.

| Stage | Deliverable | Promotion test |
|---|---|---|
| Seed | Pinned, reproducible Rust compiler for the subset used by the port | Fresh build, positive and negative conformance suite |
| Component | Lexer or diagnostic renderer in Sting | Match token kinds, ranges and error locations on valid, malformed and Unicode inputs |
| Frontend | Parser, module resolver and type checker in Sting | Equivalent canonical trees, accepted programs and diagnostic categories |
| Full source | Compiler driver, intermediate representation and backend interfaces in Sting | Build ordinary applications and pass cross-backend behavior tests |
| Stage 1 | Seed compiles the Sting compiler source | Result compiles the same source without invoking the seed |
| Stage 2 | Stage 1 rebuilds that source | Full conformance and regression suite passes |
| Stage 3 | Stage 2 rebuilds identical source with pinned inputs | Compare Stage 2 and 3 artifacts byte for byte. Investigate every difference before claiming reproducibility. |

A self-hosted frontend that still calls an external backend must disclose it. Track what requires Rust to build, install and run separately. The final distribution goal is normal Sting development without a Rust installation. Preserve the seed source and bootstrap instructions. Matching stages demonstrate reproducibility under those inputs, not correctness by themselves.

## 10. Engineering workflow for parallel agents

One integrator owns shared interfaces, merges and the current status record. Additional agents take independent changes only when the interfaces and tests are clear. Use isolated worktrees when available. Set concurrency by available memory, actual independent files and build capacity. One benchmark process owns the machine during measurement.

| Workstream | First assignment | Boundary |
|---|---|---|
| Integrator | M0, resolve first build or native-path failure | Own shared type definitions, build configuration and merge order |
| Compiler | Smallest missing M1 or M2 behavior | One executable example, one rejection test, one compiler change |
| Reference and tests | Rust reference, binary fixtures, expected outputs | Do not change expected results to accommodate the implementation |
| Library | Bounded byte reader or local HTTP fixture after interfaces settle | Reuse the established error and ownership model |
| Verification | Specify checked arithmetic and independent proof fixtures | Do not change production optimization rules in the same patch |
| Reviewer | Reproduce failures from a clean snapshot and inspect diffs | Reject unsupported claims, skipped tests and accidental new dependencies |

Run only the roles with ready work. One person or agent may cover several roles. An author should not be the only reviewer of a memory-safety or proof-checking change.

### Work record and recovery

Every assignment needs a path owner, input revision, one behavior change, acceptance command and expected outcome. A handoff can be as short as this:

```text
Milestone M3 | owner binary | base <revision> | files <paths>
Change Reject a header shorter than its declared layout
Evidence <exact test command> | <observed result> | <revision>
Remaining <first failure or none>
Next <one runnable action>
```

- At each green checkpoint update the progress record and preserve a local revision if the repository workflow allows. Keep failing experiments isolated from the shared build.
- On interruption inspect the working tree and rerun the last recorded command. Reuse valid work. After two failed attempts with the same cause, reduce to a minimal reproducer or switch to a different independent task. Record the blocker.
- On a conflict, stop writes to the affected files and have the integrator reconcile the interface. Never reset another agent's changes.
- Use one small experiment at a time per uncertain decision. State the hypothesis, baseline, time budget and adoption test. An inconclusive result preserves the existing implementation. Reopen when new evidence appears.
- Avoid broad refactors while recovering a failing build. Do not publish, deploy or install unrelated services as part of a compiler milestone.

### Release checks

Every merged change builds on the supported host and runs the affected positive, negative and regression tests. Before a preview, run the complete suite from a fresh checkout, build examples, verify documented commands, compare development and release behavior and inspect distribution contents. Include representative resource measurements. Unsupported syntax must fail explicitly. Cache corruption, compiler crashes on ordinary invalid input, incorrect code generation and unsound proofs are release blockers.

### Internet service release gate

Before labeling a release suitable for internet-facing use, publish the supported subset, trust boundaries, known limitations and security contact. Map applicable service checks to a pinned [OWASP ASVS](https://asvs.owasp.org/) revision with evidence or an explicit applicability decision. Keep application checks separate from compiler soundness tests.

- Maintain the unsafe code inventory, dependency lockfiles, origin and version records for build inputs, and a machine-readable component list. Review changes to native dependencies and generated code.
- For every confirmed defect, retain a reduced regression case and record the affected versions, fixed revision and whether downstream binaries require rebuilding. Test both clean builds and updates from the last supported version.
- Rebuild artifacts in an independent environment, verify release provenance and exercise rollback in staging. Keep a private reporting route, assigned maintainer and published support window.
- Run a release rehearsal from a prior build to a patched dependency and back. Verify service continuity, data compatibility, old-client behavior and private crash symbolization. Record time to deploy and recover.
- Keep stable interfaces small. Version library behavior, wire formats and compiler diagnostics. Require compatibility tests or a documented migration before breaking an established contract.

## 11. Research queue and stop rules

Keep production moving while a candidate is tested. Run a candidate only when a working baseline exists.

| Question | Cheapest decisive experiment | Fallback |
|---|---|---|
| Does dense syntax help? | Run §8 on one collection rule with real tokenizers | Existing Rust-shaped syntax |
| Do layouts warrant syntax? | Compare the three §6 formats and generated work | Ordinary checked reader |
| Does the ownership model block normal programs? | Port a reader, iterator and compiler lexer. Track rejected valid patterns and copies. | Tighten or extend the smallest rule, keep unsafe escapes explicit |
| Which generic implementation wins? | Compare shared code and specialization on a vector and iterator pipeline. Measure build time, bytes and CPU. | Existing implementation, no global ban on either |
| Where is edit time spent? | Trace parse, check, lowering, linking and startup on a real module graph plus synthetic scaling cases | Optimize only the dominant measured cost |
| Is another backend justified? | Compare one hot routine and one representative project under identical semantics | One maintained backend |
| Does parallel execution help? | Compare serial baselines and matched worker counts across input sizes, including scheduler overhead | Explicit serial execution below the measured crossover |
| Does a proof save work? | Compare a checked loop with a certificate-backed version and a deliberately invalid certificate | Keep runtime checks |

**Later, after evidence.** Explore data-layout specialization, vectorization, GPU kernels, optimizer verification, wider integers, advanced proof systems and further target architectures. Require a motivating workload and a maintenance owner. The separate browser track can proceed without delaying native compilation, the service demo or self-hosting. Agent orchestration stays outside the language.

**Next action for Grok.** Run M0 against the existing checkout. Report the earliest missing behavior with its command. Fix it, add the regression, integrate and take the next unblocked task. Do not spend the next session rewriting this plan.
