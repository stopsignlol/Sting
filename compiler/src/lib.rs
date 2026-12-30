pub mod ast;
pub mod check;
pub mod codegen;
#[cfg(feature = "cranelift")]
pub mod cranelift;
pub mod diag;
pub mod doc;
pub mod fmt;
pub mod inc;
pub mod lex;
pub mod link;
mod load;
pub mod lsp;
pub mod parse;
pub mod pco;
pub mod pkg;
pub mod proof;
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

pub use link::OptLevel;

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
    compile_file_with_opt(src_path, out_exe, backend, OptLevel::Default)
}

pub fn cache_key(backend: Backend, opt: OptLevel, pco_enabled: bool) -> String {
    cache_backend_key_pco(backend, opt, pco_enabled)
}

fn cache_backend_key_pco(backend: Backend, opt: OptLevel, pco_enabled: bool) -> String {
    match backend {
        Backend::C => {
            if pco_enabled {
                format!("c{}-pco", opt.cache_suffix())
            } else if cfg!(unix) && std::env::var_os("STING_FUNC_CACHE").is_some() {
                format!("c{}-objects-v1", opt.cache_suffix())
            } else {
                format!("c{}", opt.cache_suffix())
            }
        }
        Backend::Cranelift => "cranelift".to_string(),
    }
}

pub fn compile_file_with_opt(
    src_path: &Path,
    out_exe: &Path,
    backend: Backend,
    opt: OptLevel,
) -> Result<CompileStatus, CompileError> {
    compile_file_with_opt_pco(src_path, out_exe, backend, opt, false)
}

pub fn compile_file_with_opt_pco(
    src_path: &Path,
    out_exe: &Path,
    backend: Backend,
    opt: OptLevel,
    pco_enabled: bool,
) -> Result<CompileStatus, CompileError> {
    let key = cache_backend_key_pco(backend, opt, pco_enabled);
    if !pco_enabled && inc::try_reuse(src_path, out_exe, &key)? {
        return Ok(CompileStatus::Reused);
    }
    let src = fs::read_to_string(src_path).map_err(|e| diag::io_error(src_path, e))?;
    let file = src_path.display().to_string();
    let dir = src_path.parent();
    compile_source_in_opt_pco(&file, &src, out_exe, dir, Some(src_path), backend, opt, pco_enabled)?;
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
    compile_source_in_opt(file, src, out_exe, dir, root, backend, OptLevel::Default)
}

pub fn compile_source_in_opt(
    file: &str,
    src: &str,
    out_exe: &Path,
    dir: Option<&Path>,
    root: Option<&Path>,
    backend: Backend,
    opt: OptLevel,
) -> Result<(), CompileError> {
    compile_source_in_opt_pco(file, src, out_exe, dir, root, backend, opt, false)
}

#[allow(clippy::too_many_arguments)]
pub fn compile_source_in_opt_pco(
    file: &str,
    src: &str,
    out_exe: &Path,
    dir: Option<&Path>,
    root: Option<&Path>,
    backend: Backend,
    opt: OptLevel,
    pco_enabled: bool,
) -> Result<(), CompileError> {
    let program = check_source_in(file, src, dir)?;
    match backend {
        Backend::C => {
            let c = if pco_enabled {
                let rep = pco::analyze_program(&program, proof::Limits::default());
                codegen::emit_c_with_pco(&program, Some(&rep))
            } else {
                codegen::emit_c(&program)
            };
            #[cfg(unix)]
            let linked = !pco_enabled && inc::functions::try_build(&program, &c, out_exe, opt).is_some();
            #[cfg(not(unix))]
            let linked = false;
            if !linked {
                link::compile_c_to_exe_with_objs_opt(&c, out_exe, &[], opt)?;
            }
        }
        Backend::Cranelift => {
            #[cfg(feature = "cranelift")]
            {
                cranelift::compile_to_exe(&program, file, src, out_exe)?;
            }
            #[cfg(not(feature = "cranelift"))]
            {
                return Err(CompileError::message(
                    "cranelift backend not enabled in this build",
                ));
            }
        }
    }
    if let Some(root) = root {
        let mut files = vec![root.to_path_buf()];
        files.extend(program.loaded_mods.iter().cloned());
        let key = cache_backend_key_pco(backend, opt, pco_enabled);
        inc::store(root, out_exe, &files, &key)?;
    }
    Ok(())
}

/// Lex, parse, and type-check. Does not invoke cl.exe.
pub fn check_source(file: &str, src: &str) -> Result<ast::Program, CompileError> {
    check_source_in(file, src, None)
}

/// Check a file on disk (lex, parse, type-check, resolve `mod name;` files)
/// without invoking the code generator or linker and without writing an exe.
pub fn check_file(path: &Path) -> Result<ast::Program, CompileError> {
    let src = fs::read_to_string(path).map_err(|e| diag::io_error(path, e))?;
    let file = path.display().to_string();
    check_source_in(&file, &src, path.parent())
}

/// Compile a pure-compute Sting library/program to WebAssembly (`--target=wasm32`).
/// Reuses `check_freestanding` so hosted I/O, fs, net, threads, and `extern "C"`
/// are rejected cleanly before invoking `clang --target=wasm32`.
pub fn compile_wasm_file(
    src_path: &Path,
    out_wasm: &Path,
    opt: OptLevel,
) -> Result<link::WasmKind, CompileError> {
    let src = fs::read_to_string(src_path).map_err(|e| diag::io_error(src_path, e))?;
    let file = src_path.display().to_string();
    let (_, mut program) = parse_source_in(&file, &src, src_path.parent())?;
    check::check_library(&file, &src, &mut program)?;
    check::check_freestanding(&file, &src, &program)?;
    let c = codegen::emit_c_freestanding(&program);
    link::compile_c_to_wasm(&c, out_wasm, opt)
}

/// Build a C-callable COFF object from a Sting library translation unit.
/// `main` is optional. Hosted objects export every Sting function under its
/// `sting_<qual>` C name; freestanding objects accept only the pure `i32`
/// subset checked by `check::check_freestanding` and emit no hosted runtime.
pub fn compile_object_file(
    src_path: &Path,
    out_obj: &Path,
    freestanding: bool,
) -> Result<(), CompileError> {
    let src = fs::read_to_string(src_path).map_err(|e| diag::io_error(src_path, e))?;
    let file = src_path.display().to_string();
    let (_, mut program) = parse_source_in(&file, &src, src_path.parent())?;
    check::check_library(&file, &src, &mut program)?;
    let c = if freestanding {
        check::check_freestanding(&file, &src, &program)?;
        codegen::emit_c_freestanding(&program)
    } else {
        codegen::emit_c_object(&program)
    };
    link::compile_c_to_obj_file(&c, out_obj)
}

/// Build an executable and link extra COFF objects (C helper code called by
/// Sting through `extern "C"`). Extra objects are C-backend only. Caching is
/// bypassed so a changed helper object is never hidden behind a stale exe.
pub fn compile_file_with_objs(
    src_path: &Path,
    out_exe: &Path,
    backend: Backend,
    extra_objs: &[std::path::PathBuf],
) -> Result<(), CompileError> {
    compile_file_with_objs_opt(src_path, out_exe, backend, extra_objs, OptLevel::Default)
}

pub fn compile_file_with_objs_opt(
    src_path: &Path,
    out_exe: &Path,
    backend: Backend,
    extra_objs: &[std::path::PathBuf],
    opt: OptLevel,
) -> Result<(), CompileError> {
    if backend == Backend::Cranelift && !extra_objs.is_empty() {
        return Err(diag::CompileError::message(
            "`--link-obj` is supported only with the C backend",
        ));
    }
    let src = fs::read_to_string(src_path).map_err(|e| diag::io_error(src_path, e))?;
    let file = src_path.display().to_string();
    let program = check_source_in(&file, &src, src_path.parent())?;
    match backend {
        Backend::C => {
            let c = codegen::emit_c(&program);
            link::compile_c_to_exe_with_objs_opt(&c, out_exe, extra_objs, opt)
        }
        Backend::Cranelift => {
            #[cfg(feature = "cranelift")]
            {
                cranelift::compile_to_exe(&program, &file, &src, out_exe)
            }
            #[cfg(not(feature = "cranelift"))]
            {
                Err(CompileError::message(
                    "cranelift backend not enabled in this build",
                ))
            }
        }
    }
}

pub fn check_source_in(
    file: &str,
    src: &str,
    dir: Option<&Path>,
) -> Result<ast::Program, CompileError> {
    let (_, mut program) = parse_source_in(file, src, dir)?;
    check::check(file, src, &mut program)?;
    Ok(program)
}

/// Lex and parse only. Used by `sting fmt`, which must not type-check.
pub fn parse_source_in(
    file: &str,
    src: &str,
    dir: Option<&Path>,
) -> Result<(Vec<lex::Token>, ast::Program), CompileError> {
    let tokens = lex::tokenize_u64(src).map_err(|e| lex::retarget(e, file, src))?;
    let program = parse::parse_in(file, src, &tokens, dir)?;
    Ok((tokens, program))
}

pub fn default_output_path(input: &Path) -> std::path::PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("out");
    Path::new(stem).with_extension("exe")
}
