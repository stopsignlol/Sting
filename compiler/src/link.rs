use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::{env, fs};

use crate::diag::{io_error, CompileError};

const VSWHERE: &str = r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe";
const VCVARS_FALLBACK: &str =
    r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);
static MSVC: OnceLock<Result<Msvc, String>> = OnceLock::new();

struct Msvc {
    cl: PathBuf,
    include: OsString,
    lib: OsString,
    path: OsString,
}

/// Compile generated C with MSVC `cl.exe`.
///
/// The MSVC toolchain (cl.exe, INCLUDE, LIB, PATH) is resolved **once per
/// process**. `vcvars64.bat` is not run on the compile path when the Visual
/// Studio / Windows SDK layout can be found on disk. Each compile invokes
/// `cl.exe` directly:
/// `cl.exe /nologo /std:c11 /TC /Fe<exe> /Fo<obj> <c> /link ws2_32.lib`
pub fn compile_c_to_exe(c_src: &str, out_exe: &Path) -> Result<(), CompileError> {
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

    let output = Command::new(&msvc.cl)
        .arg("/nologo")
        .arg("/std:c11")
        .arg("/TC")
        .arg(format!("/Fe{}", out_exe.display()))
        .arg(format!("/Fo{}", obj_path.display()))
        .arg(&c_path)
        .arg("/link")
        .arg("ws2_32.lib")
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

/// Compile a C translation unit to a COFF object with `cl.exe /c`.
pub fn compile_c_to_obj(c_src: &str) -> Result<Vec<u8>, CompileError> {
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

/// Link a Cranelift-emitted COFF object with the same MSVC `link.exe` the C
/// path uses (`cl.exe`'s directory, plus that process's LIB/PATH). No LLVM.
pub fn link_obj_to_exe(obj_bytes: &[u8], out_exe: &Path) -> Result<(), CompileError> {
    link_objs_to_exe(&[obj_bytes], out_exe, false)
}

pub fn link_objs_to_exe(
    objs: &[&[u8]],
    out_exe: &Path,
    winsock: bool,
) -> Result<(), CompileError> {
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

fn msvc() -> Result<&'static Msvc, CompileError> {
    match MSVC.get_or_init(discover_msvc) {
        Ok(t) => Ok(t),
        Err(e) => Err(CompileError::message(e.clone())),
    }
}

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

fn path_search(exe: &str, path: &OsString) -> Option<PathBuf> {
    for dir in env::split_paths(path) {
        let p = dir.join(exe);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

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
}
