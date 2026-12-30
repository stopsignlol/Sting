# D2: Is `packet` worth building first?

Date: 2026-12-21.

`packet` stays in v0 for binary layouts. It is not the first thing to build, and it does not replace the HTTP/1.1 parser. The survey verdict is **Build**. Estimated author-line savings, not a measurement of generated code: 328 lines for the ELF header codec and 114 lines for the TLS extension block. The HTTP/1.1 request codec saves 0 lines under a binary-layout feature.

This experiment did not implement `packet`, and it did not modify the compiler. A phase 1 compiler skeleton is present in the tree and does not contain `packet`. The sketches below are line-count models. They do not run.

## Hypothesis

A `packet` declaration replaces enough of a hand-written parser, serializer, and bounds checks, on formats Sting needs, that `packet` belongs in v0 and should be the first non-trivial feature built.

This is falsified if the hand codecs are already small, if a format Sting needs cannot be expressed as a binary layout, or if the prior-art survey finds a permissive dependency that is better than writing the feature.

## Method

Prior art is `docs/prior-art/d2-packet.md`, written before these parsers and using the section 19 method. Licence files were checked. GPL trees were not copied.

Three hand codecs, in Rust, with no dependencies beyond the standard library:

| Format | Why this one | Bytes |
|---|---|---|
| ELF file header | `std.binary` v0 includes ELF headers. System V ABI, ELF32 and ELF64, both endians | `fixtures/elf64-ls-header.bin` is the first 64 bytes of `/bin/ls` on the WSL distro Paxel, captured 2026-12-21. `ls -l` showed that file as 142144 bytes, dated Sep 5 2019. `fixtures/elf64-be-header.bin` and `fixtures/elf32-be-header.bin` are gABI layouts packed with Python's `struct`, so the big-endian paths are checked against an encoder that is not the Rust writer. `fixtures/elf32-be-phdr.bin` appends 32 zero bytes so the program-header range fits |
| TLS extension block | A real type-length-value layout `std.net` will meet. RFC 8446 §4.2, with a `server_name` for `example.com` (RFC 6066) and `supported_versions` containing TLS 1.3 | `fixtures/tls-extensions.bin`, 29 bytes |
| HTTP/1.1 request | `std.net` v0 is HTTP/1.1. Strict RFC 9112 request-line and field lines. The bytes are the RFC 9110 §3.9 example with CRLF endings | `fixtures/http-request.bin`, 100 bytes |

Each codec parses, serializes, and checks bounds. Tests live in `experiments/d2/tests/codecs.rs` and are not part of the codec line count. `cargo test --offline` was run with rustc 1.98.1 and cargo 1.98.1. Python 3.12.10 built the fixtures and counted lines.

Line count: `experiments/d2/count_lines.py`. SLOC is physical lines minus blank lines minus comment-only lines. A trailing comment on a code line counts as code. The sources were passed through `rustfmt` before the count. `src/lib.rs` is the module list (4 SLOC) and is not charged to a format.

The declaration sizes are **estimates**. They assume a declaration can express magic constants, field-selected endian, a class-selected integer width, length-prefixed bytes and lists, equality constraints, a uniqueness constraint, and a file-range check. Sting has no such syntax yet. If the real syntax cannot express one of those, the corresponding check stays handwritten and the estimate is high.

Decision rule used on the numbers:

- Keep `packet` in v0 if the survey says Build and both binary declaration estimates are under half the measured codec SLOC.
- Count the "hundreds of lines" claim as supported for a format only when the estimated gap for that format is at least 200 SLOC.
- Do not schedule `packet` before the compiler can host a declaration, whatever the ratio is.
- A text format with no binary-layout saving does not, by itself, remove `packet` from v0.

## Result

9 tests passed.

Measured codec SLOC after `rustfmt`:

| File | Physical lines | SLOC | What it is |
|---|---:|---:|---|
| `src/elf.rs` | 390 | 359 | ELF32/ELF64 header parse, write, and table-range check |
| `src/tlv.rs` | 141 | 123 | TLS extension-block parse and write |
| `src/http.rs` | 318 | 280 | HTTP/1.1 request parse and write |
| `tests/codecs.rs` | 243 | 225 | Tests. Not part of the codec count |

Estimated declarations, counted as non-blank lines of the sketches below:

| Format | Measured codec SLOC | Estimated declaration lines | Estimated lines replaced |
|---|---:|---:|---:|
| ELF header | 359 | 31 | 328 |
| TLS extension block | 123 | 9 | 114 |
| HTTP/1.1 request | 280 | 0 | 0 |

Both binary declarations are under half the hand codec (31 < 180, 9 < 62). The ELF gap is 328 SLOC, which clears 200. The TLS block does not clear 200 on its own. The two binary gaps together are an estimated 442 SLOC. HTTP contributes none of that.

These are author-written lines. Generated code was not measured, because there is no generator. A generator would still emit something on the order of the hand codec. The saving is the source the author does not write.

The ELF codec does not decode program-header or section-header entries. It checks that the ranges named by `e_phoff` / `e_phnum` / `e_phentsize` and the section equivalents fit in the buffer. `PN_XNUM` and the `e_shnum == 0` escape are not implemented. The TLS codec is the extension block, not a ClientHello, and it does not enforce the per-message minimum sizes. The HTTP codec does not read a body, does not accept obs-text or obs-fold, and accepts any `HTTP/DIGIT.DIGIT` request line. A production parser of the same family would be larger. That would raise the hand count, and it would also raise the declaration count if the extra features have to be spelled out. Neither effect was measured.

### Estimated ELF declaration (31 non-blank lines)

```
packet ElfHeader {
  magic: [u8; 4] = [0x7F, 0x45, 0x4C, 0x46]
  class: u8
  data: u8
  ident_version: u8 = 1
  os_abi: u8
  abi_version: u8
  pad: [u8; 7]
  file_type: u16
  machine: u16
  version: u32 = 1
  entry: Addr
  phoff: Addr
  shoff: Addr
  flags: u32
  ehsize: u16
  phentsize: u16
  phnum: u16
  shentsize: u16
  shnum: u16
  shstrndx: u16
}
endian: switch data { 1 => little, 2 => big }
where Addr = switch class { 1 => u32, 2 => u64 }
requires class == 1 || class == 2
requires data == 1 || data == 2
requires ehsize == switch class { 1 => 52, 2 => 64 }
requires phnum == 0 || phentsize != 0
requires shnum == 0 || shentsize != 0
requires phnum == 0 || phoff + u64(phnum) * u64(phentsize) <= file_len
requires shnum == 0 || shoff + u64(shnum) * u64(shentsize) <= file_len
```

### Estimated TLS extension declaration (9 non-blank lines)

```
packet Extension {
  type_code: u16
  data: bytes[u16]
}
packet ExtensionBlock {
  extensions: Extension[u16]
}
endian: big
unique extensions.type_code
```

### HTTP/1.1

A binary layout has nowhere to put a token, optional whitespace, or CRLF framing. The 280 SLOC stay handwritten. A text grammar could be shorter than this codec, and that grammar would be a different feature. It is not counted here.

## Decision

`packet` is a v0 feature. The survey found nothing to bind, and the two binary codecs are large enough, relative to a declaration, that generating them is the cheaper long-term source. The ELF header alone is the case the "hundreds of lines" claim was about, on this implementation, as an estimate.

`packet` is not the first thing to build. The compiler skeleton does not yet host a declaration, and the ratio does not change that. The HTTP/1.1 parser does not wait on it either: phase 6 can keep a handwritten HTTP/1.1 codec. D1 set a gate: if three hand-written formats save less than about 600 lines across the five named modules, the first-place ranking has to be redone. This test measured three formats, not five modules. The estimated saving on the two binary formats is 442 lines, from an ELF header and one TLS extension block, not from the full header suites or protocol modules. That is not a measurement of D1's 4,400, and it is not the under-600 result that would force a rerank. HTTP/1.1 contributing nothing matches D1's own note that the text protocol is not the saving.

The binary work should not be handwritten twice. ELF and PE headers, and the TLS extension block inside a browser profile, are the consumers. If the phase 6 TLS profile is written before `packet`, that profile is a hand codec of the kind this experiment just measured. Prefer `packet` after the compiler can host a declaration and before those binary layouts are written by hand.

The grammar was not chosen. The sketches exist to be counted.

## What would change this

- A declaration that cannot express field-selected endian or class-selected width. The ELF estimate depends on both.
- A hand ELF header codec under about 62 SLOC that still parses, writes, and checks the same cases. That would miss the "under half" bar. This implementation is not that codec, and it was not golfed. It does include the error types and their `Display` impls, which a generator would also have to emit.
- Evidence that a permissive generator can emit Sting, or a language Sting can bind without pulling a JVM, an Ada toolchain, or a GPL compiler into the core. The survey did not find one.
