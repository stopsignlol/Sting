use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fs};

use crate::diag::{io_error, CompileError};

const VSWHERE: &str = r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe";
const VCVARS_FALLBACK: &str =
    r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Compile generated C with MSVC `cl.exe` after loading vcvars64.bat.
///
/// Exact command (after vcvars):
/// `cl.exe /nologo /std:c11 /TC /Fe:"<exe>" /Fo:"<obj>" "<c>"`
pub fn compile_c_to_exe(c_src: &str, out_exe: &Path) -> Result<(), CompileError> {
    let vcvars = find_vcvars()?;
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

    // cmd.exe /C quoting of nested quotes is unreliable from CreateProcess.
    // A small .bat lets vcvars64.bat set PATH/INCLUDE/LIB, then cl.exe runs
    // with those variables. Recorded command:
    //   call "<vcvars64.bat>"
    //   cl.exe /nologo /std:c11 /TC /Fe"<exe>" /Fo"<obj>" "<c>"
    let bat_path = dir.join("build.bat");
    let bat = format!(
        "@echo off\r\ncall \"{}\"\r\ncl.exe /nologo /std:c11 /TC /Fe\"{}\" /Fo\"{}\" \"{}\"\r\n",
        vcvars.display(),
        out_exe.display(),
        obj_path.display(),
        c_path.display()
    );
    fs::write(&bat_path, &bat).map_err(|e| io_error(&bat_path, e))?;

    let output = Command::new("cmd")
        .arg("/C")
        .arg(&bat_path)
        .output()
        .map_err(|e| {
            CompileError::message(format!("failed to invoke cmd.exe to run cl.exe: {e}"))
        })?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(CompileError::message(format!(
            "cl.exe failed (status {:?})\ncommand:\n  call \"{}\"\n  cl.exe /nologo /std:c11 /TC /Fe\"{}\" /Fo\"{}\" \"{}\"\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status.code(),
            vcvars.display(),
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

pub fn find_vcvars() -> Result<PathBuf, CompileError> {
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
