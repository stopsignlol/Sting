//! Missing return, runtime overflow, runtime division by zero.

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
        "sting-m14-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn compile(src: &Path, out: &Path) -> std::process::Output {
    Command::new(sting_bin())
        .arg(src)
        .arg("-o")
        .arg(out)
        .output()
        .expect("failed to run sting")
}

fn has_line_col(stderr: &str) -> bool {
    stderr.lines().any(|line| {
        let line = line.trim();
        line.contains("-->") && line.matches(':').count() >= 2
    })
}

fn assert_sting_error(src: &Path, name: &str, needle: &str) {
    let out = tmp_name("exe", name).with_extension("exe");
    if out.exists() {
        let _ = std::fs::remove_file(&out);
    }
    let output = compile(src, &out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "expected sting error for {name}, got success. stderr:\n{stderr}"
    );
    assert!(stderr.contains("error:"), "{stderr}");
    assert!(has_line_col(&stderr), "{stderr}");
    assert!(
        stderr.contains(needle),
        "expected `{needle}` in {name}:\n{stderr}"
    );
    assert!(!stderr.contains("cl.exe"), "leaked to cl.exe:\n{stderr}");
    assert!(!out.exists(), "must not emit an exe for {name}");
}

fn compile_and_run(rel: &str) -> i32 {
    let src = repo_root().join(rel);
    let out = tmp_name("exe", "run").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on {rel}:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out).status().unwrap().code().unwrap();
    let _ = std::fs::remove_file(&out);
    code
}

fn compile_and_capture(rel: &str) -> (i32, String) {
    let src = repo_root().join(rel);
    let out = tmp_name("exe", "cap").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on {rel}:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    (code, stderr)
}

#[test]
fn return_42_still_exits_42() {
    assert_eq!(compile_and_run("examples/return_42.sting"), 42);
}

#[test]
fn str_hi_still_exits_11() {
    assert_eq!(compile_and_run("examples/str_hi.sting"), 11);
}

#[test]
fn missing_return_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/missing_return.sting");
    assert_sting_error(&src, "missing_return", "without `return`");
}

#[test]
fn constant_div_zero_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/const_div_zero.sting");
    assert_sting_error(&src, "const_div_zero", "division by zero");
}

#[test]
fn constant_overflow_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/const_overflow.sting");
    assert_sting_error(&src, "const_overflow", "overflow");
}

#[test]
fn runtime_add_overflow_aborts() {
    let (code, stderr) = compile_and_capture("examples/overflow_add.sting");
    assert_ne!(code, 0, "overflow must abort; stderr:\n{stderr}");
    assert!(
        stderr.contains("arithmetic overflow"),
        "expected overflow message, got:\n{stderr}"
    );
}

#[test]
fn runtime_div_zero_aborts() {
    let (code, stderr) = compile_and_capture("examples/div_zero.sting");
    assert_ne!(code, 0, "division by zero must abort; stderr:\n{stderr}");
    assert!(
        stderr.contains("division by zero"),
        "expected division-by-zero message, got:\n{stderr}"
    );
}
