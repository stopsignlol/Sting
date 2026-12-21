pub mod ast;
pub mod check;
pub mod codegen;
pub mod cranelift;
pub mod diag;
pub mod fmt;
pub mod inc;
pub mod lex;
pub mod link;
pub mod parse;
pub mod span;

use std::fs;
use std::path::Path;

use diag::CompileError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileStatus {
    Built,
    Reused,
}

/// Code generation backend. `C` is the default and the complete path.
/// `Cranelift` is optional and incomplete; it never silently falls back to C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    C,
    Cranelift,
}

impl Backend {
    pub fn as_str(self) -> &'static str {
        match self {
            Backend::C => "c",
            Backend::Cranelift => "cranelift",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "c" | "C" => Some(Backend::C),
            "cranelift" => Some(Backend::Cranelift),
            _ => None,
        }
    }
}

/// Full pipeline: source -> tokens -> AST -> check -> C -> cl.exe -> exe.
/// Reuses `out_exe` when the whole-source fingerprint in the sidecar still matches.
pub fn compile_file(src_path: &Path, out_exe: &Path) -> Result<CompileStatus, CompileError> {
    compile_file_with(src_path, out_exe, Backend::C)
}

pub fn compile_file_with(
    src_path: &Path,
    out_exe: &Path,
    backend: Backend,
) -> Result<CompileStatus, CompileError> {
    if inc::try_reuse(src_path, out_exe, backend.as_str())? {
        return Ok(CompileStatus::Reused);
    }
    let src = fs::read_to_string(src_path).map_err(|e| diag::io_error(src_path, e))?;
    let file = src_path.display().to_string();
    let dir = src_path.parent();
    compile_source_in(&file, &src, out_exe, dir, Some(src_path), backend)?;
    Ok(CompileStatus::Built)
}

pub fn compile_source(file: &str, src: &str, out_exe: &Path) -> Result<(), CompileError> {
    compile_source_in(file, src, out_exe, None, None, Backend::C)
}

pub fn compile_source_in(
    file: &str,
    src: &str,
    out_exe: &Path,
    dir: Option<&Path>,
    root: Option<&Path>,
    backend: Backend,
) -> Result<(), CompileError> {
    let program = check_source_in(file, src, dir)?;
    match backend {
        Backend::C => {
            let c = codegen::emit_c(&program);
            link::compile_c_to_exe(&c, out_exe)?;
        }
        Backend::Cranelift => {
            cranelift::compile_to_exe(&program, file, src, out_exe)?;
        }
    }
    if let Some(root) = root {
        let mut files = vec![root.to_path_buf()];
        files.extend(program.loaded_mods.iter().cloned());
        inc::store(root, out_exe, &files, backend.as_str())?;
    }
    Ok(())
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
