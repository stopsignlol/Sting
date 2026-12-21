//! M11: function contracts (`requires` / `ensures`). Not a prover.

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

fn tmp_exe(name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m11-{}-{}-{name}.exe",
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
    let out = tmp_exe(name);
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

#[test]
fn contract_abs_exits_7() {
    let src = repo_root().join("examples/contract_abs.sting");
    let out = tmp_exe("contract_abs");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on contract_abs:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap()
        .code()
        .expect("exit code");
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 7);
}

#[test]
fn constant_contract_violation_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/contract_const.sting");
    assert_sting_error(&src, "contract_const", "requires");
}

#[test]
fn runtime_contract_violation_aborts() {
    let src = repo_root().join("examples/contract_runtime_fail.sting");
    let out = tmp_exe("contract_runtime_fail");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on contract_runtime_fail:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "runtime contract must abort non-zero");
    assert!(
        stderr.contains("contract violation"),
        "expected contract message, got:\n{stderr}"
    );
}

#[test]
fn existing_examples_still_run() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_exe("return_42");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out).status().unwrap().code().unwrap();
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 42);
}
