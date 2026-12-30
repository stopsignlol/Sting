//! Cranelift i32 locals, assignment, and checked overflow. C remains default.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m25-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

#[cfg(feature = "cranelift")]
fn compile_backend(src: &Path, out: &Path, backend: &str) -> std::process::Output {
    Command::new(sting_bin())
        .arg(format!("--backend={backend}"))
        .arg(src)
        .arg("-o")
        .arg(out)
        .output()
        .expect("failed to run sting")
}

#[cfg(feature = "cranelift")]
fn write_src(name: &str, src: &str) -> PathBuf {
    let p = tmp_name("src", name).with_extension("sting");
    std::fs::write(&p, src).unwrap();
    p
}

fn run_exe(exe: &Path) -> i32 {
    Command::new(exe).status().unwrap().code().unwrap()
}

#[cfg(feature = "cranelift")]
fn compile_and_capture(src: &Path) -> (i32, String) {
    let out = tmp_name("exe", "cap").with_extension("exe");
    let compiled = compile_backend(src, &out, "cranelift");
    assert!(
        compiled.status.success(),
        "sting --backend=cranelift failed:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    (code, stderr)
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_let_7_times_7_exits_49() {
    let src = write_src(
        "x49",
        "fn main() -> i32 {\n    let x: i32 = 7 * 7;\n    return x;\n}\n",
    );
    let out = tmp_name("exe", "x49").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_exe(&out), 49);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_let_mut_assign_exits_14() {
    let src = repo_root().join("examples/vars.sting");
    let out = tmp_name("exe", "vars").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_exe(&out), 14);
    let _ = std::fs::remove_file(&out);
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_runtime_overflow_aborts() {
    let src = repo_root().join("examples/overflow_add.sting");
    let (code, stderr) = compile_and_capture(&src);
    assert_eq!(code, 1, "overflow must exit 1, not wrap; stderr:\n{stderr}");
    assert!(
        stderr.contains("arithmetic overflow"),
        "expected overflow message, got:\n{stderr}"
    );
    assert!(
        !stderr.contains("error: arithmetic overflowed"),
        "must be the runtime message, got:\n{stderr}"
    );
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_runtime_div_zero_aborts() {
    let src = repo_root().join("examples/div_zero.sting");
    let (code, stderr) = compile_and_capture(&src);
    assert_eq!(code, 1, "division by zero must exit 1; stderr:\n{stderr}");
    assert!(
        stderr.contains("division by zero"),
        "expected division-by-zero message, got:\n{stderr}"
    );
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_return_42_still_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_name("exe", "return_42_clif").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_exe(&out), 42);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn default_c_return_42_still_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_name("exe", "return_42_c").with_extension("exe");
    let output = Command::new(sting_bin())
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("sting");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_exe(&out), 42);
    let _ = std::fs::remove_file(&out);
}
