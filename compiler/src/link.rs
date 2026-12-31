use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fs};

use crate::diag::{io_error, CompileError};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
use std::ffi::OsString;
#[cfg(windows)]
use std::sync::OnceLock;

#[cfg(windows)]
const VSWHERE: &str = r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe";
#[cfg(windows)]
const VCVARS_FALLBACK: &str =
    r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat";

#[cfg(windows)]
static MSVC: OnceLock<Result<Msvc, String>> = OnceLock::new();

#[cfg(windows)]
struct Msvc {
    cl: PathBuf,
    include: OsString,
    lib: OsString,
    path: OsString,
}

/// Optimization level for C backend compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptLevel {
    /// No optimization (`-O0` / `/Od`) for debugging.
    Debug,
    /// Default balanced optimization (`-O2` / `/O2`).
    #[default]
    Default,
    /// Aggressive optimization (`-O3` / `/O2`).
    Release,
}

impl OptLevel {
    #[cfg(not(windows))]
    pub fn cc_flag(self) -> &'static str {
        match self {
            OptLevel::Debug => "-O0",
            OptLevel::Default => "-O2",
            OptLevel::Release => "-O3",
        }
    }

    #[cfg(windows)]
    pub fn cl_flag(self) -> &'static str {
        match self {
            OptLevel::Debug => "/Od",
            OptLevel::Default => "/O2",
            OptLevel::Release => "/O2",
        }
    }

    pub fn cache_suffix(self) -> &'static str {
        match self {
            OptLevel::Debug => ":o0",
            OptLevel::Default => "",
            OptLevel::Release => ":o3",
        }
    }
}

/// Compile generated C with MSVC `cl.exe` (or `cc`/`gcc`/`clang` on Unix).
///
/// The MSVC toolchain (cl.exe, INCLUDE, LIB, PATH) is resolved **once per
/// process**. `vcvars64.bat` is not run on the compile path when the Visual
/// Studio / Windows SDK layout can be found on disk. Each compile invokes
/// `cl.exe` directly:
/// `cl.exe /nologo /std:c11 /TC /O2 /Fe<exe> /Fo<obj> <c> /link ws2_32.lib`
pub fn compile_c_to_exe(c_src: &str, out_exe: &Path) -> Result<(), CompileError> {
    compile_c_to_exe_with_objs_opt(c_src, out_exe, &[], OptLevel::Default)
}

/// Compile generated C to an executable and link additional COFF objects
/// (for example a C helper object that Sting calls through `extern "C"`).
pub fn compile_c_to_exe_with_objs(
    c_src: &str,
    out_exe: &Path,
    extra_objs: &[PathBuf],
) -> Result<(), CompileError> {
    compile_c_to_exe_with_objs_opt(c_src, out_exe, extra_objs, OptLevel::Default)
}

/// Compile generated C to an executable with the requested optimization level
/// and link additional object files.
pub fn compile_c_to_exe_with_objs_opt(
    c_src: &str,
    out_exe: &Path,
    extra_objs: &[PathBuf],
    opt: OptLevel,
) -> Result<(), CompileError> {
    #[cfg(not(windows))]
    {
        let cc = find_unix_cc()?;
        let out_exe = absolute(out_exe)?;
        if let Some(parent) = out_exe.parent() {
            fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
        }
        let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("sting-{}-{}", std::process::id(), stamp));
        fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
        let stem = out_exe.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
        let c_path = dir.join(format!("{stem}.c"));
        fs::write(&c_path, c_src).map_err(|e| io_error(&c_path, e))?;
        let mut cmd = Command::new(&cc);
        cmd.arg("-std=c11").arg(opt.cc_flag());
        if c_src.lines().any(|line| line == "#include <pthread.h>") {
            cmd.arg("-pthread");
        }
        cmd.arg("-o").arg(&out_exe).arg(&c_path);
        for obj in extra_objs {
            cmd.arg(absolute(obj)?);
        }
        if c_src.lines().any(|line| line == "#include <openssl/ssl.h>") {
            cmd.args(["-lssl", "-lcrypto"]);
        }
        if c_src.lines().any(|line| line == "#include <math.h>") {
            cmd.arg("-lm");
        }
        let output = cmd
            .output()
            .map_err(|e| CompileError::message(format!("failed to invoke {cc}: {e}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = fs::remove_dir_all(&dir);
        if !output.status.success() {
            return Err(CompileError::message(format!(
                "{cc} failed (status {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
                output.status.code()
            )));
        }
        if !out_exe.exists() {
            return Err(CompileError::message(format!(
                "{cc} reported success but {} was not created\nstdout:\n{stdout}\nstderr:\n{stderr}",
                out_exe.display()
            )));
        }
        return Ok(());
    }
    #[cfg(windows)]
    {
    let msvc = msvc()?;
    let out_exe = absolute(out_exe)?;
    if let Some(parent) = out_exe.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
    }

    let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("sting-{}-{}", std::process::id(), stamp));
    fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;

    let stem = out_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("out");
    let c_path = dir.join(format!("{stem}.c"));
    let obj_path = dir.join(format!("{stem}.obj"));
    fs::write(&c_path, c_src).map_err(|e| io_error(&c_path, e))?;

    let mut cl = Command::new(&msvc.cl);
    cl.arg("/nologo")
        .arg("/std:c11")
        .arg("/utf-8")
        .arg("/TC")
        .arg(opt.cl_flag())
        .arg(format!("/Fe{}", out_exe.display()))
        .arg(format!("/Fo{}", obj_path.display()))
        .arg(&c_path);
    let mut extra_abs = Vec::new();
    for obj in extra_objs {
        extra_abs.push(absolute(obj)?);
    }
    let mut include = msvc.include.clone();
    let mut lib = msvc.lib.clone();
    if c_src.lines().any(|line| line == "#include <openssl/ssl.h>") {
        if let Some(root) = env::var_os("OPENSSL_DIR").map(PathBuf::from) {
            include.push(";");
            include.push(root.join("include"));
            lib.push(";");
            lib.push(root.join("lib"));
        }
    }
    // Extra objects go after `/link`: with `/TC` in effect cl.exe would
    // otherwise try to compile a `.obj` argument as C source.
    let output = cl
        .arg("/link")
        .args(&extra_abs)
        .arg("ws2_32.lib")
        .env("INCLUDE", &include)
        .env("LIB", &lib)
        .env("LIBPATH", &lib)
        .env("PATH", &msvc.path)
        .output()
        .map_err(|e| CompileError::message(format!("failed to invoke cl.exe: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let _ = fs::remove_dir_all(&dir);
        return Err(CompileError::message(format!(
            "cl.exe failed (status {:?})\ncommand:\n  {} /nologo /std:c11 /TC /Fe{} /Fo{} {}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status.code(),
            msvc.cl.display(),
            out_exe.display(),
            obj_path.display(),
            c_path.display()
        )));
    }

    if !out_exe.exists() {
        let _ = fs::remove_dir_all(&dir);
        return Err(CompileError::message(format!(
            "cl.exe reported success but {} was not created\nstdout:\n{stdout}\nstderr:\n{stderr}",
            out_exe.display()
        )));
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
    }
}

/// Compile a C translation unit to a COFF/ELF object at a chosen path.
/// Used for Sting/C interop objects and freestanding objects.
pub fn compile_c_to_obj_file(c_src: &str, out_obj: &Path) -> Result<(), CompileError> {
    #[cfg(not(windows))]
    {
        let cc = find_unix_cc()?;
        let out_obj = absolute(out_obj)?;
        if let Some(parent) = out_obj.parent() {
            fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
        }
        let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("sting-objfile-{}-{}", std::process::id(), stamp));
        fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
        let c_path = dir.join("unit.c");
        fs::write(&c_path, c_src).map_err(|e| io_error(&c_path, e))?;
        let output = Command::new(&cc)
            .arg("-std=c11")
            .arg("-c")
            .arg("-o")
            .arg(&out_obj)
            .arg(&c_path)
            .output()
            .map_err(|e| CompileError::message(format!("failed to invoke {cc}: {e}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = fs::remove_dir_all(&dir);
        if !output.status.success() {
            return Err(CompileError::message(format!(
                "{cc} -c failed (status {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
                output.status.code()
            )));
        }
        if !out_obj.exists() {
            return Err(CompileError::message(format!(
                "{cc} -c reported success but {} was not created\nstdout:\n{stdout}\nstderr:\n{stderr}",
                out_obj.display()
            )));
        }
        return Ok(());
    }
    #[cfg(windows)]
    {
    let msvc = msvc()?;
    let out_obj = absolute(out_obj)?;
    if let Some(parent) = out_obj.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
    }
    let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("sting-objfile-{}-{}", std::process::id(), stamp));
    fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
    let c_path = dir.join("unit.c");
    fs::write(&c_path, c_src).map_err(|e| io_error(&c_path, e))?;
    let output = Command::new(&msvc.cl)
        .arg("/nologo")
        .arg("/std:c11")
        .arg("/utf-8")
        .arg("/TC")
        .arg("/c")
        .arg(format!("/Fo{}", out_obj.display()))
        .arg(&c_path)
        .env("INCLUDE", &msvc.include)
        .env("LIB", &msvc.lib)
        .env("LIBPATH", &msvc.lib)
        .env("PATH", &msvc.path)
        .output()
        .map_err(|e| CompileError::message(format!("failed to invoke cl.exe: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = fs::remove_dir_all(&dir);
    if !output.status.success() {
        return Err(CompileError::message(format!(
            "cl.exe /c failed (status {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status.code()
        )));
    }
    if !out_obj.exists() {
        return Err(CompileError::message(format!(
            "cl.exe /c reported success but {} was not created\nstdout:\n{stdout}\nstderr:\n{stderr}",
            out_obj.display()
        )));
    }
    Ok(())
    }
}

/// Compile a C translation unit to an object file and return its bytes.
pub fn compile_c_to_obj(c_src: &str) -> Result<Vec<u8>, CompileError> {
    #[cfg(not(windows))]
    {
        let cc = find_unix_cc()?;
        let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("sting-cobj-{}-{}", std::process::id(), stamp));
        fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
        let c_path = dir.join("rt.c");
        let obj_path = dir.join("rt.o");
        fs::write(&c_path, c_src).map_err(|e| io_error(&c_path, e))?;
        let output = Command::new(&cc)
            .arg("-std=c11")
            .arg("-c")
            .arg("-o")
            .arg(&obj_path)
            .arg(&c_path)
            .output()
            .map_err(|e| CompileError::message(format!("failed to invoke {cc}: {e}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            let _ = fs::remove_dir_all(&dir);
            return Err(CompileError::message(format!(
                "{cc} -c failed (status {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
                output.status.code()
            )));
        }
        let bytes = fs::read(&obj_path).map_err(|e| io_error(&obj_path, e))?;
        let _ = fs::remove_dir_all(&dir);
        return Ok(bytes);
    }
    #[cfg(windows)]
    {
    let msvc = msvc()?;
    let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("sting-cobj-{}-{}", std::process::id(), stamp));
    fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
    let c_path = dir.join("rt.c");
    let obj_path = dir.join("rt.obj");
    fs::write(&c_path, c_src).map_err(|e| io_error(&c_path, e))?;

    let output = Command::new(&msvc.cl)
        .arg("/nologo")
        .arg("/std:c11")
        .arg("/utf-8")
        .arg("/TC")
        .arg("/c")
        .arg(format!("/Fo{}", obj_path.display()))
        .arg(&c_path)
        .env("INCLUDE", &msvc.include)
        .env("LIB", &msvc.lib)
        .env("LIBPATH", &msvc.lib)
        .env("PATH", &msvc.path)
        .output()
        .map_err(|e| CompileError::message(format!("failed to invoke cl.exe: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let _ = fs::remove_dir_all(&dir);
        return Err(CompileError::message(format!(
            "cl.exe /c failed (status {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status.code()
        )));
    }
    let bytes = fs::read(&obj_path).map_err(|e| io_error(&obj_path, e))?;
    let _ = fs::remove_dir_all(&dir);
    Ok(bytes)
    }
}

/// Link a Cranelift-emitted object (COFF on Windows, ELF on Linux). No LLVM.
pub fn link_obj_to_exe(obj_bytes: &[u8], out_exe: &Path) -> Result<(), CompileError> {
    link_objs_to_exe(&[obj_bytes], out_exe, false)
}

pub fn link_objs_to_exe(
    objs: &[&[u8]],
    out_exe: &Path,
    winsock: bool,
) -> Result<(), CompileError> {
    #[cfg(not(windows))]
    {
        let _ = winsock;
        let cc = find_unix_cc()?;
        let out_exe = absolute(out_exe)?;
        if let Some(parent) = out_exe.parent() {
            fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
        }
        let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("sting-obj-{}-{}", std::process::id(), stamp));
        fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
        let stem = out_exe.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
        let mut obj_paths = Vec::new();
        for (i, bytes) in objs.iter().enumerate() {
            let obj_path = dir.join(format!("{stem}{i}.o"));
            fs::write(&obj_path, bytes).map_err(|e| io_error(&obj_path, e))?;
            obj_paths.push(obj_path);
        }
        let mut cmd = Command::new(&cc);
        cmd.arg("-no-pie").arg("-pthread").arg("-o").arg(&out_exe);
        for p in &obj_paths {
            cmd.arg(p);
        }
        let output = cmd
            .output()
            .map_err(|e| CompileError::message(format!("failed to invoke {cc}: {e}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = fs::remove_dir_all(&dir);
        if !output.status.success() {
            return Err(CompileError::message(format!(
                "{cc} link failed (status {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
                output.status.code()
            )));
        }
        if !out_exe.exists() {
            return Err(CompileError::message(format!(
                "{cc} reported success but {} was not created\nstdout:\n{stdout}\nstderr:\n{stderr}",
                out_exe.display()
            )));
        }
        return Ok(());
    }
    #[cfg(windows)]
    {
    let msvc = msvc()?;
    let link = msvc.cl.with_file_name("link.exe");
    if !link.is_file() {
        return Err(CompileError::message(format!(
            "could not find link.exe next to {}",
            msvc.cl.display()
        )));
    }

    let out_exe = absolute(out_exe)?;
    if let Some(parent) = out_exe.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
    }

    let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("sting-obj-{}-{}", std::process::id(), stamp));
    fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;

    let stem = out_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("out");
    let mut obj_paths = Vec::new();
    for (i, bytes) in objs.iter().enumerate() {
        let obj_path = dir.join(format!("{stem}{i}.obj"));
        fs::write(&obj_path, bytes).map_err(|e| io_error(&obj_path, e))?;
        obj_paths.push(obj_path);
    }

    let mut cmd = Command::new(&link);
    cmd.arg("/nologo")
        .arg("/SUBSYSTEM:CONSOLE")
        .arg(format!("/OUT:{}", out_exe.display()));
    for p in &obj_paths {
        cmd.arg(p);
    }
    cmd.arg("libcmt.lib")
        .arg("libucrt.lib")
        .arg("libvcruntime.lib")
        .arg("kernel32.lib");
    if winsock {
        cmd.arg("ws2_32.lib");
    }
    let output = cmd
        .env("LIB", &msvc.lib)
        .env("LIBPATH", &msvc.lib)
        .env("PATH", &msvc.path)
        .output()
        .map_err(|e| CompileError::message(format!("failed to invoke link.exe: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let _ = fs::remove_dir_all(&dir);
        return Err(CompileError::message(format!(
            "link.exe failed (status {:?})\ncommand:\n  {} /nologo /SUBSYSTEM:CONSOLE /OUT:{}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status.code(),
            link.display(),
            out_exe.display()
        )));
    }

    if !out_exe.exists() {
        let _ = fs::remove_dir_all(&dir);
        return Err(CompileError::message(format!(
            "link.exe reported success but {} was not created\nstdout:\n{stdout}\nstderr:\n{stderr}",
            out_exe.display()
        )));
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
    }
}

/// Kind of WebAssembly artifact produced by `compile_c_to_wasm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WasmKind {
    Module,
    Object,
}

/// Compile freestanding C11 source to WebAssembly using `clang --target=wasm32`.
/// Attempts a full `-nostdlib` linked `.wasm` module first; if `wasm-ld`/`lld`
/// is unavailable on the host, falls back cleanly to a `.wasm` object (`-c`).
pub fn compile_c_to_wasm(
    c_src: &str,
    out_wasm: &Path,
    opt: OptLevel,
) -> Result<WasmKind, CompileError> {
    let clang_ok = Command::new("clang")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !clang_ok {
        return Err(CompileError::message(
            "`--target=wasm32` requires `clang` with a WebAssembly backend on PATH",
        ));
    }
    let out_wasm = absolute(out_wasm)?;
    if let Some(parent) = out_wasm.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
    }
    let stamp = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("sting-wasm-{}-{}", std::process::id(), stamp));
    fs::create_dir_all(&dir).map_err(|e| io_error(&dir, e))?;
    let c_path = dir.join("unit.c");
    fs::write(&c_path, c_src).map_err(|e| io_error(&c_path, e))?;

    #[cfg(not(windows))]
    let opt_flag = opt.cc_flag();
    #[cfg(windows)]
    let opt_flag = match opt {
        OptLevel::Debug => "-O0",
        OptLevel::Default => "-O2",
        OptLevel::Release => "-O3",
    };

    let link_out = Command::new("clang")
        .args([
            "--target=wasm32",
            "-std=c11",
            opt_flag,
            "-nostdlib",
            "-Wl,--no-entry",
            "-Wl,--export-all",
            "-o",
        ])
        .arg(&out_wasm)
        .arg(&c_path)
        .output()
        .map_err(|e| CompileError::message(format!("failed to invoke clang: {e}")))?;

    if link_out.status.success() && out_wasm.exists() {
        let _ = fs::remove_dir_all(&dir);
        return Ok(WasmKind::Module);
    }

    let link_stderr = String::from_utf8_lossy(&link_out.stderr);
    let missing_ld = link_stderr.contains("wasm-ld")
        || link_stderr.contains("unable to execute command")
        || link_stderr.contains("lld");
    if missing_ld {
        let obj_out = Command::new("clang")
            .args(["--target=wasm32", "-std=c11", opt_flag, "-c", "-o"])
            .arg(&out_wasm)
            .arg(&c_path)
            .output()
            .map_err(|e| CompileError::message(format!("failed to invoke clang -c: {e}")))?;
        let obj_stderr = String::from_utf8_lossy(&obj_out.stderr);
        let _ = fs::remove_dir_all(&dir);
        if obj_out.status.success() && out_wasm.exists() {
            return Ok(WasmKind::Object);
        }
        return Err(CompileError::message(format!(
            "clang --target=wasm32 -c failed (status {:?})\nstderr:\n{obj_stderr}",
            obj_out.status.code()
        )));
    }

    let _ = fs::remove_dir_all(&dir);
    Err(CompileError::message(format!(
        "clang --target=wasm32 failed (status {:?})\nstderr:\n{link_stderr}",
        link_out.status.code()
    )))
}

#[cfg(not(windows))]
pub(crate) fn find_unix_cc() -> Result<&'static str, CompileError> {
    for candidate in ["cc", "gcc", "clang"] {
        if let Ok(out) = Command::new(candidate).arg("--version").output() {
            if out.status.success() {
                return Ok(candidate);
            }
        }
    }
    Err(CompileError::message(
        "could not find a C compiler (`cc`, `gcc`, or `clang`) on PATH",
    ))
}

#[cfg(windows)]
fn msvc() -> Result<&'static Msvc, CompileError> {
    match MSVC.get_or_init(discover_msvc) {
        Ok(t) => Ok(t),
        Err(e) => Err(CompileError::message(e.clone())),
    }
}

#[cfg(windows)]
fn discover_msvc() -> Result<Msvc, String> {
    match discover_msvc_layout() {
        Ok(t) => Ok(t),
        Err(layout_err) => match capture_vcvars_once() {
            Ok(t) => Ok(t),
            Err(vcvars_err) => Err(format!(
                "could not resolve MSVC toolchain ({layout_err}; vcvars fallback: {vcvars_err})"
            )),
        },
    }
}

/// Fast path: locate cl.exe and the INCLUDE/LIB directories on disk.
/// Does not run vcvars64.bat.
#[cfg(windows)]
fn discover_msvc_layout() -> Result<Msvc, String> {
    let cl = find_cl()?;
    // cl.exe is .../MSVC/<ver>/bin/Hostx64/x64/cl.exe
    let msvc_root = cl
        .parent() // x64
        .and_then(|p| p.parent()) // Hostx64
        .and_then(|p| p.parent()) // bin
        .and_then(|p| p.parent()) // <ver>
        .ok_or_else(|| format!("unexpected cl.exe path {}", cl.display()))?;
    let include_msvc = msvc_root.join("include");
    let lib_msvc = msvc_root.join("lib").join("x64");
    if !include_msvc.join("stdint.h").is_file() {
        return Err(format!(
            "missing stdint.h under {}",
            include_msvc.display()
        ));
    }
    if !lib_msvc.join("libcmt.lib").is_file() {
        return Err(format!("missing libcmt.lib under {}", lib_msvc.display()));
    }

    let (kits, ver) = find_windows_kits()?;
    let inc_ucrt = kits.join("Include").join(&ver).join("ucrt");
    let inc_um = kits.join("Include").join(&ver).join("um");
    let inc_shared = kits.join("Include").join(&ver).join("shared");
    let lib_ucrt = kits.join("Lib").join(&ver).join("ucrt").join("x64");
    let lib_um = kits.join("Lib").join(&ver).join("um").join("x64");
    for p in [&inc_ucrt, &inc_um, &inc_shared, &lib_ucrt, &lib_um] {
        if !p.is_dir() {
            return Err(format!("missing Windows SDK directory {}", p.display()));
        }
    }
    if !lib_um.join("kernel32.lib").is_file() {
        return Err(format!("missing kernel32.lib under {}", lib_um.display()));
    }

    let include = join_dirs(&[
        include_msvc.as_path(),
        inc_ucrt.as_path(),
        inc_um.as_path(),
        inc_shared.as_path(),
    ]);
    let lib = join_dirs(&[lib_msvc.as_path(), lib_ucrt.as_path(), lib_um.as_path()]);

    let cl_dir = cl.parent().unwrap();
    let mut path = OsString::from(cl_dir.as_os_str());
    path.push(";");
    if let Some(existing) = env::var_os("PATH") {
        path.push(existing);
    }

    Ok(Msvc {
        cl,
        include,
        lib,
        path,
    })
}

#[cfg(windows)]
fn find_cl() -> Result<PathBuf, String> {
    let mut found = glob_cl();
    if found.is_empty() {
        if let Some(cl) = vswhere_find_cl() {
            found.push(cl);
        }
    }
    found.retain(|p| p.is_file());
    found.sort();
    found
        .pop()
        .ok_or_else(|| "could not find Hostx64 cl.exe".into())
}

#[cfg(windows)]
fn glob_cl() -> Vec<PathBuf> {
    let roots = [
        r"C:\Program Files (x86)\Microsoft Visual Studio\2022",
        r"C:\Program Files\Microsoft Visual Studio\2022",
        r"C:\Program Files (x86)\Microsoft Visual Studio\2019",
        r"C:\Program Files\Microsoft Visual Studio\2019",
    ];
    let editions = ["BuildTools", "Community", "Professional", "Enterprise"];
    let mut out = Vec::new();
    for root in roots {
        for ed in editions {
            let msvc = PathBuf::from(root).join(ed).join(r"VC\Tools\MSVC");
            let Ok(vers) = fs::read_dir(&msvc) else {
                continue;
            };
            for ent in vers.flatten() {
                let cl = ent.path().join(r"bin\Hostx64\x64\cl.exe");
                if cl.is_file() {
                    out.push(cl);
                }
            }
        }
    }
    out
}

#[cfg(windows)]
fn vswhere_find_cl() -> Option<PathBuf> {
    if !Path::new(VSWHERE).exists() {
        return None;
    }
    let output = Command::new(VSWHERE)
        .args([
            "-latest",
            "-products",
            "*",
            "-find",
            r"VC\Tools\MSVC\**\bin\Hostx64\x64\cl.exe",
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

#[cfg(windows)]
fn find_windows_kits() -> Result<(PathBuf, String), String> {
    let roots = [
        PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10"),
        PathBuf::from(r"C:\Program Files\Windows Kits\10"),
    ];
    let mut best: Option<(PathBuf, String)> = None;
    for root in roots {
        let include = root.join("Include");
        let Ok(vers) = fs::read_dir(&include) else {
            continue;
        };
        for ent in vers.flatten() {
            let ver = ent.file_name().to_string_lossy().into_owned();
            let ucrt = ent.path().join("ucrt");
            let lib_ucrt = root.join("Lib").join(&ver).join("ucrt").join("x64");
            if ucrt.is_dir() && lib_ucrt.is_dir() {
                match &best {
                    Some((_, b)) if *b >= ver => {}
                    _ => best = Some((root.clone(), ver)),
                }
            }
        }
    }
    best.ok_or_else(|| "could not find Windows 10 SDK (ucrt)".into())
}

#[cfg(windows)]
fn join_dirs(dirs: &[&Path]) -> OsString {
    let mut out = OsString::new();
    for (i, d) in dirs.iter().enumerate() {
        if i > 0 {
            out.push(";");
        }
        out.push(d.as_os_str());
    }
    out
}

/// Last-resort: run vcvars64.bat **once** and keep INCLUDE/LIB/PATH.
#[cfg(windows)]
fn capture_vcvars_once() -> Result<Msvc, String> {
    let vcvars = find_vcvars().map_err(|e| e.message.clone())?;
    let dir = env::temp_dir().join(format!("sting-vcvars-{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let helper = dir.join("vcvars-capture.bat");
    let body = format!(
        "@echo off\r\ncall \"{}\" >nul\r\nif errorlevel 1 exit /b 1\r\nset\r\n",
        vcvars.display()
    );
    fs::write(&helper, body).map_err(|e| format!("write {}: {e}", helper.display()))?;
    let output = Command::new("cmd")
        .arg("/d")
        .arg("/c")
        .arg(&helper)
        .output()
        .map_err(|e| format!("run cmd.exe for vcvars: {e}"))?;
    let _ = fs::remove_dir_all(&dir);
    if !output.status.success() {
        return Err(format!(
            "vcvars64.bat failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let mut include = None;
    let mut lib = None;
    let mut path = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.eq_ignore_ascii_case("INCLUDE") {
            include = Some(OsString::from(value));
        } else if key.eq_ignore_ascii_case("LIB") {
            lib = Some(OsString::from(value));
        } else if key.eq_ignore_ascii_case("Path") || key.eq_ignore_ascii_case("PATH") {
            path = Some(OsString::from(value));
        }
    }
    let include = include.ok_or_else(|| "vcvars environment has no INCLUDE".to_string())?;
    let lib = lib.ok_or_else(|| "vcvars environment has no LIB".to_string())?;
    let path = path.ok_or_else(|| "vcvars environment has no PATH".to_string())?;
    let cl = path_search("cl.exe", &path).ok_or_else(|| "vcvars PATH has no cl.exe".to_string())?;
    Ok(Msvc {
        cl,
        include,
        lib,
        path,
    })
}

#[cfg(windows)]
fn path_search(exe: &str, path: &OsString) -> Option<PathBuf> {
    for dir in env::split_paths(path) {
        let p = dir.join(exe);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(windows)]
fn find_vcvars() -> Result<PathBuf, CompileError> {
    if Path::new(VSWHERE).exists() {
        let output = Command::new(VSWHERE)
            .args([
                "-latest",
                "-products",
                "*",
                "-find",
                r"VC\Auxiliary\Build\vcvars64.bat",
            ])
            .output()
            .map_err(|e| CompileError::message(format!("failed to run vswhere.exe: {e}")))?;
        let path = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(PathBuf::from);
        if let Some(path) = path {
            if path.exists() {
                return Ok(path);
            }
        }
    }

    let fallback = PathBuf::from(VCVARS_FALLBACK);
    if fallback.exists() {
        return Ok(fallback);
    }

    Err(CompileError::message(
        "could not find vcvars64.bat; install Visual Studio Build Tools with the MSVC x64 toolset, or add vswhere.exe",
    ))
}

fn absolute(path: &Path) -> Result<PathBuf, CompileError> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        env::current_dir()
            .map(|cwd| cwd.join(path))
            .map_err(|e| CompileError::message(format!("cannot read current directory: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn layout_discovers_cl_and_stdint() {
        let msvc = discover_msvc_layout().expect("MSVC layout on this host");
        assert!(msvc.cl.is_file(), "{}", msvc.cl.display());
        let inc = msvc.include.to_string_lossy();
        assert!(inc.contains("MSVC"), "{inc}");
        assert!(inc.to_ascii_lowercase().contains("ucrt"), "{inc}");
        let lib = msvc.lib.to_string_lossy();
        assert!(lib.contains("x64"), "{lib}");
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_unix_c_compiler() {
        let cc = find_unix_cc().expect("cc/gcc/clang on PATH");
        assert!(!cc.is_empty());
    }
}
