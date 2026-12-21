pub mod ast;
pub mod check;
pub mod codegen;
pub mod diag;
pub mod lex;
pub mod link;
pub mod parse;
pub mod span;

use std::fs;
use std::path::Path;

use diag::CompileError;

/// Full pipeline: source -> tokens -> AST -> check -> C -> cl.exe -> exe.
pub fn compile_file(src_path: &Path, out_exe: &Path) -> Result<(), CompileError> {
    let src = fs::read_to_string(src_path).map_err(|e| diag::io_error(src_path, e))?;
    let file = src_path.display().to_string();
    compile_source(&file, &src, out_exe)
}

pub fn compile_source(file: &str, src: &str, out_exe: &Path) -> Result<(), CompileError> {
    let program = check_source(file, src)?;
    let c = codegen::emit_c(&program);
    link::compile_c_to_exe(&c, out_exe)
}

/// Lex, parse, and type-check. Does not invoke cl.exe.
pub fn check_source(file: &str, src: &str) -> Result<ast::Program, CompileError> {
    let tokens = lex::tokenize(src).map_err(|e| lex::retarget(e, file, src))?;
    let program = parse::parse(file, src, &tokens)?;
    check::check(file, src, &program)?;
    Ok(program)
}

pub fn default_output_path(input: &Path) -> std::path::PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("out");
    Path::new(stem).with_extension("exe")
}
