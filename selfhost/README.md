# Self-hosted Sting components

Developer tools and compiler stages written in the implemented Sting subset and
built with the seed `sting` compiler.

## Components

| Directory | Entry point | Purpose |
| --- | --- | --- |
| `selfhost/lexer/` | `cli.sting` (uses `lexer.sting`, `ops.sting`) | Tokenizes `.sting` source into the canonical `T`/`E` record stream |
| `selfhost/compiler/` | `driver.tmpl.sting` (uses `tok_reader.sting`, `codegen.sting`) | Stage-1 recursive-descent compiler emitting portable C11 (see [compiler/README.md](compiler/README.md)) |
| `selfhost/fmt/` | `fmt.sting` | Canonical formatter (4-space brace indentation, LF endings, trims trailing whitespace, preserves strings and comments) |
| `selfhost/diag/` | `diag.sting` | Renders `E ...` records from lexer token streams as human or JSON diagnostics |

## Building and running

Assuming `sting` is on `PATH` (for example `/home/trace/sting/compiler/target/release/sting`):

### Lexer (`sting-lex`)

```sh
sting selfhost/lexer/cli.sting -o sting-lex
./sting-lex input.sting output.toks
```

Exit codes: `0` complete token stream (ending in `Eof`), `1` lexical error
(stream plus `E` record written), `2` bad arguments, `3` I/O failure,
`4` output buffer overflow.

(For environments without `argv` support, `selfhost/lexer/driver.tmpl.sting`
remains available for compile-time path substitution.)

### Compiler (Stage 1)

See [compiler/README.md](compiler/README.md) for the full pipeline and
supported subset. Copy `selfhost/compiler/driver.tmpl.sting` next to
`tok_reader.sting` and `codegen.sting`, substitute `__SRC__`, `__TOKS__`, and
`__OUT_C__`, then build with:

```sh
sting driver.sting -o sting-stage1
```

### Formatter (`sting-fmt`)

```sh
sting selfhost/fmt/fmt.sting -o sting-fmt
./sting-fmt input.sting output.sting
./sting-fmt --check input.sting
```

Exit codes: `0` success (or already canonical under `--check`), `1` changes
needed (`--check`), `2` bad arguments, `3` I/O failure, `4` output buffer
overflow.

### Diagnostic renderer (`sting-diag`)

```sh
sting selfhost/diag/diag.sting -o sting-diag
./sting-diag output.toks
./sting-diag --json output.toks
./sting-diag output.toks --json
```

Human output: `error: <file>:<line>:<col>: <message>`

JSON output (matching `compiler/src/diag.rs`):
`{"file":"...","line":L,"column":C,"severity":"error","message":"..."}`

Exit codes: `0` no errors, `1` errors rendered, `2` bad arguments,
`3` I/O failure.
