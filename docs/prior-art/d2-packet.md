# Prior art: `packet` (D2)

Date: 2026-12-21. Method: PLAN.md section 19. No compiler work, and no source from these projects, was copied into the tree.

`packet`, in PLAN.md sections 3.4 and 4, is one declaration of a binary layout that produces a parser, a serializer, and the bounds checks. It is named as a dependency of `std.net`, `std.binary`, `std.protocol`, `std.forensics`, and `sting fuzz`. The survey question is whether an existing project already is that feature, or whether Sting has to build it.

Licence identifiers below were checked on 2026-12-21 against a `LICENSE` file, a compiler README grant, or the licence field of the published package. A project page was not used as the only source. GPL and LGPL trees were treated as read-only: safe to study, unsafe to copy.

## Candidates

| Project | Licence checked | Role relative to `packet` | Weight |
|---|---|---|---|
| Cap'n Proto | MIT | Schema compiler for Cap'n Proto's own encoding, plus RPC | C++ compiler, `libcapnp`, `libcapnpc`, `libkj` |
| Kaitai Struct | Compiler GPL-3.0-or-later. Python and Rust runtimes MIT. JavaScript runtime Apache-2.0 | Declarative description of an existing binary layout, compiled to parsers | JVM compiler, separate from a small per-language runtime |
| Construct | MIT | Python DSL: one definition parses and builds | One Python package, no required dependencies |
| nom | MIT | Rust parser combinators. The user still writes the parser | One Rust crate, no dependencies |
| binrw | MIT | Rust derive: one struct reads and writes bytes | Proc-macro plus `syn`/`quote` at compile time |
| deku | MIT OR Apache-2.0 | Rust derive: one struct reads and writes, including bit fields | Proc-macro, MSRV 1.88 on 0.21.0 |
| Nail | MIT | Grammar generates a parser and a generator, including dependent lengths and offsets | C++ generator linked with Boost. Generated C has no libc dependency |
| RecordFlux | Apache-2.0 since 0.22.0 (2024-07-17). Earlier releases were AGPL-3.0 | Formal message specs generate parsers and generators | Python tool. Generated code is SPARK/Ada, so an Ada toolchain sits behind it |
| Hammer | GPL-2.0 | Bit-oriented parser combinators in C | C library. Read-only |

Fewer than three candidates does not apply. The set above is the named starting point (Cap'n Proto, Kaitai Struct, Construct, nom, binrw) plus the nearest neighbours that change the verdict (deku, Nail, RecordFlux, Hammer).

## Cap'n Proto

Sources: `github.com/capnproto/capnproto` `LICENSE` (MIT, copyright 2013-2017 Sandstorm Development Group, Inc., Cloudflare, Inc., and contributors); install docs for the 1.6.1 tarball; encoding spec; CVE-2015-2312 advisory; GHSA-4595-5542-72c5, published 2026-12-08, patched in 1.6.0.

This is the project PLAN.md section 19.3 names as the closest analogue, and the analogy is the pipeline: a schema file is the source of truth, and a compiler emits the reader and the builder. It is a weak analogue for the bytes Sting has to accept. A `.capnp` file describes Cap'n Proto's word-and-pointer encoding (64-bit words, struct and list pointers, far pointers). It does not describe an ELF header, a TLS extension, or a DNS header.

What to borrow, precisely:

- Generate the field accessors from the schema. Application code should not contain the offsets.
- Validate a pointer lazily, at the getter, and require the target to lie inside the message segment.
- Keep a traversal counter. Each dereference adds the size of the target object and fails past a limit. The C++ runtime's default limit is 64 MiB. After CVE-2015-2312, a list of zero-sized elements counts as one word per element so a tiny message cannot demand a huge loop.
- Keep a nesting counter. The C++ default depth is 64, because a recursive type will overflow the stack otherwise.

What is wrong with it, for this feature:

- The encoding is the product. Binding `capnp` gives Sting a second serialization format, and `std.binary` still needs a hand-written ELF parser.
- The pointer encoding is why the limits exist. Cycles, overlapping objects, and zero-size lists are properties of that encoding. A length-prefixed layout has a simpler check: the declared length has to fit in the buffer that remains. Importing the pointer machine would import the limits, and the bugs that come with them.
- The install is a C++ toolchain even when the program being compiled is not C++. The 1.6.1 install builds `capnp`, `libcapnp`, `libcapnpc`, and `libkj`. That fails the "400 lines versus a dependency" test in section 19.2.
- Maintenance is active, and the security history is part of the design record. CVE-2015-2312 was CPU amplification via zero-size lists. GHSA-4595-5542-72c5 (1.6.0, 2026-12-08) covers three issues in one roll-up: a `SchemaLoader` group-scope check that allowed an out-of-bounds write from a malicious binary schema, a `ListBuilder`/`ListReader` offset mismatch that could read past a list, and a KJ-HTTP WebSocket bug that disclosed four uninitialized bytes per RSV1 frame. The WebSocket bug is outside the codec, which is itself evidence that the bundled runtime is larger than `packet`.

Safe to study and to reimplement. The idea worth reimplementing is "one schema, generated accessors, hard limits on work per input." The encoding and the C++ runtime stay where they are.

## Kaitai Struct

Sources: compiler `LICENSE` (GPL-3 text) and compiler `README` licensing section (GPL-3.0 "or any later version", copyright 2015-2026 Kaitai Project); `kaitai_struct_python_runtime` `LICENSE` (MIT); `kaitai_struct_rust_runtime` `LICENSE` (MIT); `kaitai_struct_javascript_runtime` `LICENSE` (Apache-2.0); release notes and serialization guide for 0.11 (2025-09-07).

This is the closest existing tool to "describe a format that already exists." A `.ksy` document sets `meta.endian` and a `seq` of fields. Field attributes express `size`, `if`, `repeat`, `repeat-expr`, `switch-on`, and `type`. `instances` compute a value or seek to a position instead of consuming the next bytes. The compiler emits a class per type. That is the mechanism: the layout is data, and the parser is generated.

Since 0.11, `--read-write` also emits `_check` and `_write`. The documented procedure is: set the sequential fields, call `_check` (repeat counts, lengths, and other consistency rules), then `_write`. That split is worth copying as a design: parsing accepts bytes, and serialization re-checks the constraints before emitting bytes. It is currently generated only for Java and Python. Other targets stay parse-only. `instances` are read-only, so a value computed from other fields has no setter (open issue 1242). Multibyte-terminated strings are not serializable yet.

What is wrong with it:

- The compiler is GPL-3.0-or-later. The README grant is explicit: version 3 or any later version. The compiler tree also contains an MIT-licensed FastParse derivative and a BSD-style Scala XML utility, but they are distributed inside the GPL program. Treat the compiler tree as read-only. Do not copy it, and do not link it into a Sting frontend.
- The compiler is a JVM/Scala program (`io.kaitai:kaitai-struct-compiler`). That is a separate toolchain, not a header.
- The runtimes are the part that is permissively licensed, and they are small on purpose. Python and Rust were checked as MIT. JavaScript was checked as Apache-2.0. The project site lists further runtimes as MIT; those `LICENSE` files were not opened one by one, so this survey does not rely on them.
- A `.ksy` file is YAML. Indentation and anchors are a poor fit for a canonical, byte-stable language syntax. Sting's own declaration should be the schema, not a second document format.
- Serialization is new and partial. A feature that claims parser, serializer, and bounds checks cannot depend on a generator that still withholds the serializer for most languages.

Study the compiler as a read-only reference. The permissive runtimes may be read for the generated-code shape. The idea to reimplement is the field vocabulary: endian, sized fields, repeat, switch, computed instances, and a check pass before write.

## Construct

Sources: `github.com/construct/construct` `LICENSE` (MIT, copyright 2006-2020 Arkadiusz Bulski, Tomer Filiba, Corbin Simpson); `setup.py` `license = "MIT"`; PyPI 2.10.70, uploaded 2023-11-29, `install_requires` empty.

Construct is a Python library, not a compiler. A `Struct` of named fields parses bytes into objects and builds bytes from objects. `this.field` lets a later size depend on an earlier field. `Prefixed` and `PrefixedArray` are the length-prefix pattern. `Bitwise` enters a bit stream. That symmetry is the property `packet` claims.

What is wrong with it:

- The bit model and the byte model are different modes. The project's own guide has a chapter, "The Bit/Byte Duality," for fields that work in one mode and fail in the other. Version 2.10 removed `Embedded` and `EmbeddedSwitch` because they had become a standing footgun. A Sting declaration should have one cursor that can consume either a bit width or a byte width.
- It interprets the definition at runtime, in CPython. There is a compile-to-Python path, and it has been a source of drift. Open pull requests from 2024 through 2026 were still unmerged at survey time. The last release is 2.10.70 on 2023-11-29. The library is usable and dormant.
- Binding it would put a Python interpreter under `std.binary`. That fails the core-size rule.

Safe to study and to reimplement. Borrow the symmetric definition and the length-prefix combinator. Leave the Python runtime alone.

## nom

Sources: `github.com/rust-bakery/nom` `LICENSE` (MIT, copyright 2014-2019 Geoffroy Couprie); `Cargo.toml` `license = "MIT"`; crates.io 8.0.0, updated 2025-01-26, MSRV 1.65.0.

nom is a byte-oriented, zero-copy combinator library. A parser is a function from an input slice to the remaining slice plus a value. Recognizers such as "take 5 bytes" or "tag these bytes" are composed in Rust. There is no schema file and no generated serializer. The lines `packet` is supposed to remove are exactly the lines the nom user writes.

What to borrow is the shape of the generated function, once Sting has something to generate: `(input) -> Result<(rest, value), error>`, with the error carrying the offset, and with the unconsumed tail returned to the caller. Streaming versus complete input should be a property of the call, decided once, rather than two APIs the author has to keep straight.

What is wrong with it, for this feature: it solves parser construction, and `packet` is a declaration. Adopting nom as the user syntax would keep every ELF field as handwritten Rust. Safe to study. It is not a dependency `packet` needs.

## binrw

Sources: `github.com/jam1garner/binrw` `LICENSE` (MIT, copyright jam1garner and contributors); workspace `Cargo.toml` `license = "MIT"`; crates.io 0.15.2, updated 2026-07-23, MSRV 1.70. The master branch at survey time was 0.16.0-pre.

`#[derive(BinRead, BinWrite)]` on one struct generates both directions. Directives cover magic bytes, padding, alignment, `assert`, and endian. The directive that matters for ELF is conditional endian: `is_big` / `is_little` may refer to an earlier field, which is how `e_ident[EI_DATA]` selects the endianness of the rest of the header. The crate reads and writes `std::io` streams, so the input does not have to be a single slice.

What is wrong with it:

- The documented primitive is the byte. Fields narrower than a byte are delegated to a second crate (`modular-bitfield` or `bilge`) via `map`, and that path is for a byte-aligned bitfield. Maintainer discussion #184 (2023, still the project's own comparison) says a fully bit-oriented binrw would be different traits. `bits<N>` in PLAN.md needs widths that are not a whole byte, including widths that do not sum to 8 at a field boundary. binrw does not do that natively.
- The feature is an attribute language on Rust types. Sting would be reimplementing the attributes and would still be tied to rustc for the derive. Compile-time dependencies include the usual proc-macro stack.
- Attribute order and "which endian wins" are already subtle enough that the binrw docs have a precedence list. A language feature should have one rule: the declaration's endian, overridden only by an explicit field clause.

Safe to study and to reimplement. Borrow conditional endian, magic, and `assert`. Do not bind the crate into the Sting compiler.

## deku

Sources: crates.io 0.21.0, licence field `MIT OR Apache-2.0`, updated 2026-12-07, MSRV 1.88; `LICENSE-APACHE` and `LICENSE-MIT` on `github.com/sharksforarms/deku`.

`#[derive(DekuRead, DekuWrite)]` with `#[deku(bits = N)]` and `#[deku(endian = "big")]` is the closest in-language shape to `packet`: the type is the layout, bit widths are first-class, and both directions come from the same definition. Version 0.21 documents byte slices and `Read`/`Write` streams, plus `no_std` and a fixed-size path.

What is wrong with it:

- It is a Rust proc-macro. The MSRV moved to 1.88 for 0.21.0. Binding it does not give `.sting` sources a `packet` syntax, and it pulls a second macro language into the bootstrap compiler.
- The attribute surface (context parameters, conditional fields, custom readers) is already a language. Reimplementing that language badly is the failure mode section 19 is meant to prevent. The borrow is the data model: width, endian, count, and a single derived pair of impls.

Safe to study and to reimplement. Of the Rust crates, this is the one whose user-facing model should be the reference when the `packet` grammar is designed. The grammar itself is blocked on D2 only for the go/no-go; the syntax is a later decision and was not chosen here.

## Nail

Sources: `github.com/jbangert/nail` `LICENSE` (MIT, copyright 2013-2015 Julian Bangert and the Massachusetts Institute of Technology); README; MIT thesis, 2015. Issues #6 (2015, supplied tests do not compile) and #9 (2020-07-22, integer underflow in a generated function) were still listed on the project's issues page.

Nail's grammar defines the external bytes and the internal object model together, and it has no semantic actions. The author argues that this bijection is what lets one grammar both parse and generate. Dependent fields cover the cases ordinary parser generators drop: a length that governs a later region, an offset that seeks, a checksum, a compressed region via a stream transform. `cnail` emits a two-pass C parser so those dependencies have a place to be resolved. The generated C does not link the C standard library; out-of-memory uses `setjmp`. The generator itself is C++ and depends on Boost.

The thesis reports an authoritative DNS server in under 300 lines of C plus grammar, against a much larger handwritten baseline. That number is their measurement, on their code, in 2015. It is not a Sting measurement. It is evidence that the ratio can be large on a whole protocol, which a 64-byte header will not show.

What is wrong with it:

- The tree looks unmaintained. The copyright line stops at 2015. Open issues include tests that did not compile and an underflow in generated code reported in 2020. Generated bounds checks are only as good as the tests that sit on top of them.
- Boost plus a C++ generator fails the small-core test. The generated freestanding C is the interesting artifact, and it is still C, not Sting.

Safe to study and to reimplement. Borrow the bijection (no semantic actions), dependent lengths and offsets, and the requirement that generated code be tested against hostile lengths. Do not bind the generator.

## RecordFlux

Sources: `github.com/AdaCore/RecordFlux` `LICENSE` (Apache-2.0 text); PyPI 0.26.0 licence field Apache-2.0; changelog entry 0.22.0 (2024-07-17) recording the change from AGPL-3.0 to Apache-2.0, with an LLVM exception added for generated code.

RecordFlux is a specification language for binary messages and protocol state machines. It generates a parser and a message generator, and it checks the specification. The output is SPARK/Ada, so the checks are in a language that can be proved rather than only executed.

What is wrong with it, as a dependency:

- The generated artifact needs an Ada toolchain. That is the opposite of a small Sting core.
- Releases before 0.22.0 were AGPL-3.0. An old checkout is read-only. The current tree is Apache-2.0 and may be studied and reimplemented. This survey used the current licence.
- The specification language is its own. Binding RecordFlux would mean `.sting` programs are not where the layout lives.

Safe to study and to reimplement. Borrow one requirement: the bounds checks are emitted with the parser, and they are part of what gets tested. A generator that emits the happy path and leaves the bounds to the caller has not implemented `packet`.

## Hammer

Source: `github.com/UpstandingHackers/hammer` `LICENSE` (GPL-2.0) and the header on `src/hammer.c` (GPL-2.0, copyright 2012 Meredith L. Patterson and Dan Hirsch).

Hammer is a C library of bit-oriented parser combinators, with more than one parsing backend. The README description is enough: a grammar can name a width in bits, and the backend is chosen separately. That idea is already represented, under permissive licences, by deku and by Construct's bit fields.

GPL-2.0. Read-only. Do not copy sources. Do not link the library. No mechanism was taken from its source for this survey.

## Verdict

**Build** `packet` in Sting. Borrow the mechanisms named above. Do not bind any of these projects, and do not vendor them.

Reasons:

1. No candidate both describes an existing layout (ELF, TLS extensions, DNS) and emits a Sting parser, serializer, and bounds checks.
2. Cap'n Proto, the project PLAN.md points at, generates a codec for a different encoding. Studying it is cheap and already done. Linking it does not parse ELF.
3. The Kaitai compiler is the right shape and the wrong licence. GPL-3.0-or-later stays out of the Sting toolchain.
4. deku and binrw are the right shape inside Rust. They are proc-macros, not a language feature, and `packet` has to exist for `.sting` sources.
5. Construct is permissive and symmetric, and it is a dormant Python interpreter.
6. Nail and RecordFlux are permissive evidence that a grammar can generate both directions and can carry the length and offset checks. Nail is unmaintained and depends on Boost. RecordFlux emits Ada. Both are references, not dependencies.
7. nom and Hammer solve combinator parsing. nom is permissive and useful as a model of the generated function's type. Hammer is GPL-2.0 and stays unread beyond its README and licence header.

Section 19.2's "build" row already lists `packet` generation as the example of a thing to build. This survey agrees with that row. It does not agree with a stronger claim that Cap'n Proto is a drop-in design. The design to borrow is Kaitai's field vocabulary and Nail's dependent fields, expressed as a Sting declaration, with deku's bit widths and binrw's field-selected endian, and with Cap'n Proto's hard limit on work per input.

## Test plan

The comparison set is the D2 hand parsers in `experiments/d2/`, written without these libraries:

- ELF header, System V ABI, including the endian and class switch.
- TLS 1.3 extension block, RFC 8446, a real type-length-value layout.
- HTTP/1.1 request, RFC 9112 grammar, using the RFC 9110 section 3.9 example. This one is text. It is in the set because `std.net` v0 is HTTP/1.1, and a binary-layout feature does not get credit for a text parser it cannot express.

When a Sting `packet` implementation exists, run it on the same fixture bytes and require the same field values, the same accept/reject results on truncated and oversize inputs, and the same round-trip bytes. Compare author-written declaration lines with the measured hand-codec line counts in `docs/experiments/d2-packet.md`.

Until that implementation exists, the hand parsers are the baseline. They are not a compiler, and they do not decide the `packet` grammar. D2's decision is only whether the feature earns its place in v0.

## What was not copied

No source from Cap'n Proto, Kaitai Struct, Construct, nom, binrw, deku, Nail, RecordFlux, or Hammer was copied into this repository. GPL and AGPL material was not copied. RecordFlux's pre-0.22 AGPL history is noted so a later checkout is not treated as Apache by accident.
