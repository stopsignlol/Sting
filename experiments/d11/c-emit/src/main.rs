//! D11 size contrast: emit a C hello-world and stop.
//! This is not a compiler and not Phase 1. It exists so the Cranelift
//! stub's size can be compared with a program that does no codegen.

use std::env;
use std::fs;
use std::process;

const HELLO_C: &str = "\
#include <stdio.h>\n\
\n\
int main(void) {\n\
    puts(\"hello, world\");\n\
    return 0;\n\
}\n\
";

fn main() {
    let out = env::args().nth(1).unwrap_or_else(|| "hello.c".to_string());
    if let Err(err) = fs::write(&out, HELLO_C) {
        eprintln!("d11-c-emit: failed to write {out}: {err}");
        process::exit(1);
    }
    println!("wrote {out} ({} bytes)", HELLO_C.len());
}
