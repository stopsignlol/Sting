//! M2 acceptance: native exe for return_42 and add, plus negative diagnostics.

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
        "sting-m2-{}-{}-{name}.exe",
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

fn run_exe(exe: &Path) -> i32 {
    Command::new(exe)
        .status()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", exe.display()))
        .code()
        .expect("process terminated by signal")
}

fn has_line_col(stderr: &str) -> bool {
    stderr.lines().any(|line| {
        let line = line.trim();
        if !line.starts_with("-->") && !line.contains(" --> ") {
            if !line.starts_with("-->") {
                return line.contains("-->") && line.contains(':');
            }
        }
        let rest = line.trim_start_matches("-->").trim();
        rest.matches(':').count() >= 2
    })
}

#[test]
fn return_42_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_exe("return_42");
    let output = compile(&src, &out);
    assert!(
        output.status.success(),
        "sting failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(out.exists(), "exe was not created");
    assert_eq!(run_exe(&out), 42);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn add_exits_14_mul_before_add() {
    let src = repo_root().join("examples/add.sting");
    let out = tmp_exe("add");
    let output = compile(&src, &out);
    assert!(
        output.status.success(),
        "sting failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_exe(&out), 14);
    let _ = std::fs::remove_file(&out);
}

fn assert_negative(rel: &str) {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail").join(rel);
    let out = tmp_exe("should_not_exist");
    if out.exists() {
        let _ = std::fs::remove_file(&out);
    }
    let output = compile(&src, &out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "expected failure for {rel}, got success. stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("error:"),
        "diagnostic must contain `error:` for {rel}:\n{stderr}"
    );
    assert!(
        has_line_col(&stderr),
        "diagnostic must contain line and column for {rel}:\n{stderr}"
    );
    assert!(
        !out.exists(),
        "compiler must not emit an exe for invalid program {rel}"
    );
}

#[test]
fn missing_semicolon_is_rejected() {
    assert_negative("missing_semi.sting");
}

#[test]
fn unknown_type_is_rejected() {
    assert_negative("unknown_type.sting");
}

#[test]
fn missing_main_is_rejected() {
    assert_negative("missing_main.sting");
}

#[test]
fn unsupported_syntax_is_rejected() {
    assert_negative("unsupported_struct.sting");
}
