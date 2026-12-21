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
    let dir = src_path.parent();
    compile_source_in(&file, &src, out_exe, dir)
}

pub fn compile_source(file: &str, src: &str, out_exe: &Path) -> Result<(), CompileError> {
    compile_source_in(file, src, out_exe, None)
}

pub fn compile_source_in(
    file: &str,
    src: &str,
    out_exe: &Path,
    dir: Option<&Path>,
) -> Result<(), CompileError> {
    let program = check_source_in(file, src, dir)?;
    let c = codegen::emit_c(&program);
    link::compile_c_to_exe(&c, out_exe)
}

/// Lex, parse, and type-check. Does not invoke cl.exe.
pub fn check_source(file: &str, src: &str) -> Result<ast::Program, CompileError> {
    check_source_in(file, src, None)
}

pub fn check_source_in(
    file: &str,
    src: &str,
    dir: Option<&Path>,
) -> Result<ast::Program, CompileError> {
    let tokens = lex::tokenize(src).map_err(|e| lex::retarget(e, file, src))?;
    let mut program = parse::parse_in(file, src, &tokens, dir)?;
    check::check(file, src, &mut program)?;
    Ok(program)
}

pub fn default_output_path(input: &Path) -> std::path::PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("out");
    Path::new(stem).with_extension("exe")
}
