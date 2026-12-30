// Standalone benchmark driver calling the seed compiler's actual `lex::tokenize`
// without modifying `compiler/`. Compiled with `rustc --edition 2021 -C opt-level=3`
// alongside `span.rs`, `diag.rs`, and `lex.rs` from `compiler/src/`.
//
// Usage:
//   lex_rs <input.sting> [output.toks]
//
// If output.toks is omitted: counts tokens in memory and prints count to stdout.
// If output.toks is given: formats and writes one canonical line per token
// (matching sting-lex's T-record file I/O footprint) and prints count to stdout.

mod diag;
mod lex;
mod span;

use std::env;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 && args.len() != 3 {
        eprintln!("usage: lex_rs <input.sting> [output.toks]");
        process::exit(2);
    }
    let src = match fs::read_to_string(&args[1]) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: read {}: {e}", args[1]);
            process::exit(3);
        }
    };
    let tokens = match lex::tokenize(&src) {
        Ok(t) => t,
        Err(e) => {
            e.emit();
            process::exit(1);
        }
    };
    let count = tokens.len();
    if args.len() == 3 {
        let bytes = src.as_bytes();
        let mut cursor = 0usize;
        let mut lc_line = 1u32;
        let mut lc_col = 1u32;
        let mut out = String::with_capacity(count * 36);
        for tok in &tokens {
            let start = (tok.span.start as usize).min(bytes.len());
            while cursor < start {
                if bytes[cursor] == b'\n' {
                    lc_line += 1;
                    lc_col = 1;
                } else {
                    lc_col += 1;
                }
                cursor += 1;
            }
            let _ = writeln!(
                out,
                "T {:?} {:x} {:x} {} {} {} {}",
                tok.kind,
                tok.span.start,
                tok.span.end,
                lc_line,
                lc_col,
                "-",
                tok.span.end.saturating_sub(tok.span.start)
            );
        }
        if let Err(e) = fs::write(&args[2], out.as_bytes()) {
            eprintln!("error: write {}: {e}", args[2]);
            process::exit(3);
        }
    }
    println!("{count}");
}
