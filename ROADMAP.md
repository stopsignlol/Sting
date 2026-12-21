# Roadmap

Compiler-slice milestones. M0–M3 are the seed compiler. M4–M12 are later
PLAN.md language work, not started. Do not treat later rows as a commitment to
implement them next without the owner.

| ID | Deliverable | Status |
|---|---|---|
| M0 | Cargo project at `compiler/` building the `sting` binary | **passed** |
| M1 | Lexer, parser, AST, spans, diagnostics | **passed** |
| M2 | Native Windows exe: `return_42` exits 42, `add` (`2+3*4`) exits 14; invalid programs rejected with line/col | **passed** |
| M3 | Variables, functions besides `main`, `if`/`else`, `while`, multiple returns | **passed** |
| M4 | Structs, enums, `match`, arrays, slices, modules | **passed** |
| M5 | Enum payloads / methods (not requested) | not started |
| M6 | Ownership and borrowing | not started |
| M7 | (old label; modules landed in M4) | — |
| M8 | Memory model (blocked on D3) | not started |
| M9 | Generics (blocked on D6) | not started |
| M10 | `std.core` / `std.sys` | not started |
| M11 | Contracts (`requires` / `ensures`) | not started |
| M12 | Replace or keep the C backend after D11 (Cranelift vs C, PLAN.md §12) | not started |

Do not implement ownership, generics, net, proof, or a stdlib unless the owner
asks. The C backend stays until an explicit backend swap.
