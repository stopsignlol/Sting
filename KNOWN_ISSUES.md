# Known issues

- `cl.exe` is not on PATH. The driver finds `vcvars64.bat` with vswhere (with a
  Build Tools 2022 fallback path) and runs a temp `.bat`. If vswhere and that
  fallback are both missing, linking fails with a diagnostic; it does not
  silently skip to “print C and stop.”
- Nested `cmd.exe /C call "path with spaces"` quoting is broken under
  CreateProcess. That is why linking goes through a generated `build.bat`.
- The host rustc/cargo link of `sting.exe` itself prints
  `LNK4044: unrecognized option '/fuse-ld=lld'`. That is the Rust toolchain on
  this machine, not the Sting driver.
- Generated C uses `int32_t` arithmetic. Signed overflow is not diagnosed.
  Falling off a function without `return` is not diagnosed.
- `i32::MIN` cannot be written as a decimal literal (`2147483648` does not fit;
  unary minus is applied after the literal is parsed).
- Negative `main` return values become unsigned Windows process exit codes.
- The C backend is intermediate and reversible. A Cranelift object has not been
  linked from this crate.
- Missing-semicolon diagnostics point at the following token (often `}`), not
  the end of the previous expression.
