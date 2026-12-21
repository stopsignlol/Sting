# Architecture

The seed compiler lives in `compiler/` and produces the `sting` binary. It is a
short pipeline. There is no Cranelift, no LLVM, and no JIT in this crate.

```
.sting source
    -> lexer     (tokens + byte spans)
    -> parser    (AST; `mod name;` loads `name.sting`)
    -> checker   (types, moves, `&T`, extern "C", visibility, exhaustiveness, generic inst)
    -> codegen   (C11 text, intermediate only)
    -> cl.exe    (after vcvars64.bat)
    -> .exe
```

Invalid programs stop at the first diagnostic, print `error:` plus `file:line:col`
(or one JSON object with `--error-format=json`), exit non-zero, and do not invoke
`cl.exe`. `sting fmt` pretty-prints a parsed AST. A `.sting-inc` sidecar next to
the exe is a whole-source fingerprint so an unchanged compile can skip `cl.exe`.

Generated C is written to a process-private temp directory and deleted after a
successful link. It is not the language.

The C backend is a reversible stand-in (PLAN.md section 12). Replacing it with
Cranelift later should not require changing the lexer, parser, or checker.
