# `tools/bin_inspect` -- Pure-Sting Offline Binary Analysis Toolkit

Read-only offline binary inspection and comparison tools written entirely in
pure Sting (zero C/Python helpers, zero edits to `compiler/`). Advances
`PLAN.md` §6 ("Binary analysis and distribution").

## Safety Scope

- Offline file inspection and comparison only (ELF64, ELF32 header summary,
  PE32+/PE32/COFF, and raw byte streams).
- Never executes inspected bytes, makes no network calls, performs no
  exploitation, fuzzing, stealth/evasion, or credential operations.
- All multi-byte reads go through checked `Buf` bounds helpers; arithmetic uses
  16-bit limbs (`U32`, `U64`) and overflow-safe long division / binary
  multiplication so Sting's trapping `i32` arithmetic cannot overflow even on
  corrupt headers or multi-megabyte inputs.
- All allocated `Buf` handles are freed cleanly via `buf_free`.

## Files

| File | Purpose | Buffer Limit |
|---|---|---|
| `elf_pe.sting` | Offline ELF64 & PE32+/COFF inspector with section table, `.symtab`/`.dynsym` counts, `W+X` anomaly alerts, truncation checks, and zero-float integer byte-distribution / Shannon entropy summary. | 16 MB (`16777216` B) |
| `bin_diff.sting` | Offline binary diff comparing file size delta, format/machine/type/entry-point/section-count headers, named section offset/size deltas (ELF64 & PE32+/PE32), and the first `N` differing bytes (default `32`, max `256`). | 128 MB (`134217728` B) |
| `x86_dec.sting` | Offline x86-64 instruction length & mnemonic decoder with ModR/M+SIB+disp+imm decoding, legacy/REX prefixes, 1-byte/`0F`/`0F 38`/`0F 3A` opcodes, basic-block terminator flags, ELF64 `.text` auto-locator, and `--self-test` bounds corpus. | 64 MB (`67108864` B) |
| `audit.sting` | Offline ELF64 security hardening & integrity auditor using first-class `u32`/`u64` (M58/M57) for streaming FIPS 180-4 SHA-256, NX/RELRO/PIE/W+X/canary/fortify/TEXTREL/RPATH/RUNPATH/GNU_PROPERTY/build-id/strip checks, and bounded ASCII string extraction. | 128 MB (`134217728` B) |

## Build

Compile with the Sting compiler (default C backend, links libc `putchar`):

```sh
sting tools/bin_inspect/elf_pe.sting -o elf_pe
sting tools/bin_inspect/bin_diff.sting -o bin_diff
sting tools/bin_inspect/x86_dec.sting -o x86_dec
sting tools/bin_inspect/audit.sting -o audit
```

## Usage

### `elf_pe`

```sh
./elf_pe <file>
```

Outputs:
- Format detection (`\x7fELF`, `MZ` + `PE\0\0`, truncated/invalid `DOS MZ`, or
  `Raw / Unknown`).
- **ELF64:** class, endianness (supports both LE and BE reads), OS/ABI,
  `e_type`, `e_machine`, `e_entry` (hex), program/section header tables with
  bounds validation, extended section numbering (`e_shnum == 0` /
  `SHN_XINDEX`), `.shstrtab` names, section types/offsets/sizes/flags,
  `[ALERT: W+X]` flags, per-section `[HIGH-ENTROPY]` flags (`>= 7.000`
  bits/byte), and `.symtab`/`.dynsym` counts (total, local, global, weak,
  undefined/imports).
- **PE32+/PE32/COFF:** `e_lfanew` bounds check, `PE\0\0` signature, COFF
  machine/section count/timestamp/characteristics, optional header magic
  (`PE32`/`PE32+`/`ROM`), entry point RVA, image base, subsystem,
  `DllCharacteristics` (`ASLR`/`NX`/`CFG`), section table
  names/virtual/raw sizes/offsets/flags, `[ALERT: W+X]`, truncation alerts, and
  per-section `[HIGH-ENTROPY]` flags.
- **Byte distribution (all files):** size, distinct byte count (`0..256`),
  printable ASCII (`0x20..0x7e`) ratio, zero-byte ratio, high-bit (`>= 0x80`)
  ratio, and integer Shannon entropy in millibits (`LOW` `<4.0`, `NORMAL`
  `4.0-6.5`, `ELEVATED` `6.5-7.0`, `HIGH/PACKED` `>=7.0`).

Exit codes: `0` success, `1` CLI usage error or truncated/malformed header,
`2` file open/size/I/O error.

### `bin_diff`

```sh
./bin_diff <file_a> <file_b> [max_diffs]
```

Outputs:
- File sizes and signed delta (`B - A`).
- Format, machine, type, entry point, and section count comparison
  (`[SAME]` / `[DIFF]`).
- Name-matched section comparison (unchanged count, changed offset/size deltas,
  sections only in `A`, sections only in `B`).
- First `max_diffs` (default `32`, capped at `256`) differing byte offsets in
  the overlapping prefix, total differing byte count in overlap, and trailing
  byte count.

Exit codes: `0` identical, `1` different, `2` CLI usage or file error.

### `x86_dec`

```sh
./x86_dec --self-test
./x86_dec <file> <hex_offset> <hex_len>
./x86_dec <elf64_file>
```

Outputs:
- `--self-test`: validates 69 cases covering 1-byte opcodes, prefixes
  (`66`/`67`/`F2`/`F3`/`F0`/segment overrides), `REX` (`40..4F`, including
  `REX.W` `imm64` for `B8..BF`), ModR/M + SIB + `disp8`/`disp32` + RIP-relative
  addressing, `0F` 2-byte opcodes (`syscall`, `cpuid`, `ud2`, `endbr64`,
  multi-byte `nop`, `jcc rel32`, `movzx`/`movsx`, `setcc`, `cmovcc`, `imul`,
  `bswap`, `bt`), invalid `0x82`, overlong `>15` bytes, empty input, and
  truncated-stream safety at every strict prefix `0..len-1`.
- `<file> <hex_offset> <hex_len>`: linear-sweep decode of the requested byte
  range with offset, raw bytes, mnemonic, basic immediate/register/branch-target
  operands, byte length, and basic-block terminator tag (`[TERM:RET]`, `JMP`,
  `JCC`, `CALL`, `SYSCALL`, `INT3`, `UD2`, `HLT`).
- `<elf64_file>`: locates `.text` in an x86-64 ELF64 binary and decodes the
  first 256 bytes.

Exit codes: `0` success (or all self-tests pass), `1` usage/invalid args/non-ELF64/self-test failure, `2` file I/O error.

### `audit`

```sh
./audit <elf64_file> [--strings [min_len]]
```

Outputs:
- File size and streaming **FIPS 180-4 SHA-256** digest (computed in pure Sting
  using `u32` (M58) with overflow-safe wrapping addition and `u64` (M57) bit
  length; also printed for non-ELF files before exiting `1`).
- ELF64 header summary (endianness, machine, `e_type`, `e_entry`).
- Security mitigations from program headers, `.dynamic`, `.dynsym`, and
  `.symtab`:
  - **NX (`PT_GNU_STACK`)**: `PASS` / `FAIL` (`PF_X`) / `WARN` (missing).
  - **RELRO (`PT_GNU_RELRO` + `DT_BIND_NOW`/`DF_BIND_NOW`/`DF_1_NOW`)**: `FULL`
    / `PARTIAL` / `NONE`.
  - **PIE (`e_type == ET_DYN` + `DF_1_PIE`/`PT_INTERP`)**: `PASS` (PIE) /
    `INFO` (`ET_DYN` DSO or `ET_REL`) / `FAIL` (`ET_EXEC`).
  - **W+X segments (`PT_LOAD` with `PF_W|PF_X`)** and **W+X sections
    (`SHF_WRITE|SHF_EXECINSTR`)**.
  - **Stack canary** (`__stack_chk_fail`, `__stack_chk_guard` in `.dynsym`/`.symtab`).
  - **Fortify** (`__*_chk` count and up to 8 sample names from `.dynsym`).
  - **TEXTREL**, **RPATH / RUNPATH** (resolved via `.dynstr`),
    **`PT_GNU_PROPERTY`**, **`PT_INTERP`**.
  - **Symbols / Debug info**: stripped vs not stripped, `.debug_*` count and
    total `u64` bytes, `.eh_frame`, and **GNU build-id** hex.
- Optional `--strings [min_len]` (default `6`, clamped `3..128`): bounded
  printable ASCII string extractor (prints first 64 strings capped at 96 chars
  each, plus total count).

Exit codes: `0` clean report, `1` usage/non-ELF/malformed header, `2` file I/O error.

## Verified Commands (remote Linux `x86-64`)

Compiled with `/home/trace/sting/compiler/target/release/sting` in
`/tmp/sting-s3/` (`elf_pe` = 80 KB, `bin_diff` = 76 KB):

```sh
./elf_pe /home/trace/sting/compiler/target/release/sting
./elf_pe /tmp/sting-s3/elf_pe
./elf_pe fixture_a.pe
./elf_pe empty.bin / short_elf3.bin / short_elf10.bin / trunc_elf64.bin /
         corrupt_elf64.bin / bad_mz_oob.bin / bad_mz_nope.bin / trunc_pe.bin /
         raw_hello.txt
./bin_diff /home/trace/sting/compiler/target/debug/sting \
           /home/trace/sting/compiler/target/release/sting 16
./bin_diff fixture_a.pe fixture_b.pe 16
./bin_diff fixture_a.pe fixture_a.pe
```

Cross-check results:
- `elf_pe` vs `readelf -h -S -sW` on release `sting` (8,408,192 B): exact match
  on `e_entry` (`0x148970`), `e_phoff`/`phnum` (`0x40`/`12`),
  `e_shoff`/`shnum`/`shstrndx` (`0x8043c0`/`35`/`33`), all 35 sections,
  `.dynsym` (`total=121 local=1 global=108 weak=12 undef=120`), and `.symtab`
  (`total=12577 local=10543 global=2022 weak=12 undef=120`).
- `elf_pe` byte distribution vs Python `math.log2`: exact counts
  (`distinct=256`, `printable=3843793`, `zeros=1311316`, `high=2126070`),
  integer Shannon entropy `6.536` vs Python `6.538` bits/byte (0.002 delta,
  zero floats).
- `elf_pe` on synthetic PE32+ fixture: detected `PE32+`, `x86-64/AMD64`,
  `image base=0x0000000140000000`, `ASLR NX CFG`, `.rwx` `[ALERT: W+X]`, and
  `.packed` `[HIGH-ENTROPY 7.553]`.
- `bin_diff` on debug (84,101,664 B) vs release (8,408,192 B) `sting`:
  reported `-75693472` byte delta, 8 removed `.debug_*` sections, 26 changed
  sections (including `.text` `-6,080,880` B), and first 16 differing header
  offsets.

Compiled with `/home/trace/sting/compiler/target/release/sting` in
`/tmp/sting-sec/` (`x86_dec` = 51,248 B / 51 KB, `audit` = 34,528 B / 34 KB):

- `x86_dec --self-test`: `69 passed, 0 failed` (exit `0`).
- `x86_dec` vs `objdump -d -M intel --insn-width=15` (instruction lengths &
  mnemonics, normalizing Intel aliases such as `jz`/`je`, `movabs`/`mov`,
  `stosq`/`stos`, `66 90` `nop`/`xchg`):
  - `sample_hardened` (entire `.text`, 361 B): `86/86` len OK, `86/86` mn OK (`0` miss).
  - `sample_execstack` (entire `.text`, 338 B): `85/85` len OK, `85/85` mn OK (`0` miss).
  - `audit` (entire `.text`, 15,717 B): `3,715/3,715` len OK, `3,715/3,715` mn OK (`0` miss).
  - release `sting` (first 65,536 B of `.text`): `15,887/15,887` len OK, `15,887/15,887` mn OK (`0` miss).
- `audit` SHA-256 vs `sha256sum`: 10/10 exact matches, including padding
  boundary fixtures (`empty.bin`, `abc.txt`, `len55.bin`, `len56.bin`,
  `len64.bin`, `len120.bin`), `sample_hardened`, `sample_execstack`, self-audit
  (`/tmp/sting-sec/audit`), and release `sting` (8,607,552 B,
  `3569f301dc1e55349a56246686e3ed2b1b8f5bd6e215013e99bffe5381ab591d`).
- `audit` vs `readelf -h -lW -d -sW`:
  - release `sting`: `ELF64 LE x86-64/AMD64`, `ET_DYN`, `e_entry=0x146820`,
    `NX=PASS`, `RELRO=FULL`, `PIE=PASS`, `W+X=0/0`, `canary=NO`, `fortify=NO`,
    `not stripped`, `build-id=667eab63b35be48b9e1ae3e4ccde65ddb0004a4a`.
  - `sample_hardened` (`gcc -O2 -fstack-protector-strong -D_FORTIFY_SOURCE=2 -Wl,-z,relro,-z,now -fPIE -pie`):
    `NX=PASS`, `RELRO=FULL`, `PIE=PASS`, `canary=YES (__stack_chk_fail)`,
    `fortify=YES (1: __printf_chk)`, `PT_GNU_PROPERTY=YES`, `--strings 12`
    found 34 strings.
  - `sample_execstack` (`gcc -O0 -fno-stack-protector -z execstack -no-pie -Wl,-z,norelro`):
    `NX=FAIL (PF_X set)`, `RELRO=NONE`, `PIE=FAIL (ET_EXEC)`, `canary=NO`,
    `fortify=NO`.
  - Self-audit (`/tmp/sting-sec/audit`, 34,528 B): `NX=PASS`, `RELRO=FULL`,
    `PIE=PASS`, `canary=YES`, `fortify=YES (2: __snprintf_chk, __fprintf_chk)`.
- Exit codes verified: missing file = `2`, usage = `1`, non-ELF = `1` for both
  `audit` and `x86_dec`.

## Limitations

- Single-file `Buf` loads are bounded (`16 MB` in `elf_pe`, `128 MB` in
  `bin_diff`); files larger than the limit return exit code `2` with `-2`.
- Full section and symbol inspection is ELF64-only (ELF32 prints header fields
  only).
- PE import/export directory tables and COFF string tables (long section names
  `/N`) are not expanded.
- Section display/matching is capped at 4096 sections per binary.
- Percentages truncate to one decimal place (e.g., `15.5%` rather than rounded
  `15.6%`).
- Note on `bin_diff` runtime: byte-by-byte overlap scanning on multi-megabyte
  files uses `buf_get` per byte and stays fast for binaries in the tens of MB.
- `x86_dec` does not decode VEX/EVEX/XOP encodings, x87 (`D8..DF`), or full
  operand disassembly (ModR/M memory/register operands are summarized as `...`
  for `r/m, imm` forms); `0F 38`/`0F 3A` and some SSE opcodes are decoded for
  accurate length/boundary tracking with generic mnemonics (`0f38`, `0f3a`,
  `sse`).
- `x86_dec` ELF64 auto-mode caps output at the first 256 bytes of `.text` (use
  explicit `<hex_offset> <hex_len>` for larger slices).
- `audit` checks ELF64 only (no PE/Mach-O hardening report, though SHA-256 is
  still printed for non-ELF files); fortify detection inspects `.dynsym` only
  (matching standard `checksec`).
- `audit` loads the target file into a `Buf` (capped at 128 MB), and `--strings`
  prints at most 64 entries capped at 96 characters each.
- `sting` rejects non-ASCII characters in source files; all code and comments
  use pure ASCII.
