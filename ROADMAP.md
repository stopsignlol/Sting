# Roadmap

Compiler-slice milestones. M0–M8 passed. M9 is a **partial** generics slice
(D6 still open). Later rows are not a commitment to implement next without the
owner.

| ID | Deliverable | Status |
|---|---|---|
| M0 | Cargo project at `compiler/` building the `sting` binary | **passed** |
| M1 | Lexer, parser, AST, spans, diagnostics | **passed** |
| M2 | Native Windows exe: `return_42` exits 42, `add` (`2+3*4`) exits 14; invalid programs rejected with line/col | **passed** |
| M3 | Variables, functions besides `main`, `if`/`else`, `while`, multiple returns | **passed** |
| M4 | Structs, enums, `match`, arrays, slices, modules | **passed** |
| M5 | Type checking, semantic analysis, error handling | **passed** |
| M6 | Ownership and borrowing (foundation; D3 still open) | **passed** |
| M7 | `extern "C"` FFI and a tiny CRT `std` module | **passed** |
| M8 | JSON diagnostics, `sting fmt`, whole-source incremental | **passed** |
| M9 | Provisional generics (`fn id<T>`, `struct Wrapper<T>`); traits/comptime rejected | **partial** |
| M10 | `std.core` / `std.sys` | not started |
| M11 | Contracts (`requires` / `ensures`) | not started |
| M12 | Replace or keep the C backend after D11 (Cranelift vs C, PLAN.md §12) | not started |

Do not implement traits, comptime, std.net, proof, or a larger stdlib unless
the owner asks. The C backend stays until an explicit backend swap. D3 and D6
are still open.
