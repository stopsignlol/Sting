//! Field assignment and `&mut T` (conservative borrow checker; D3 is open).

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
        "sting-m15-{}-{}-{kind}-{name}",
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

#[test]
fn return_42_still_exits_42() {
    assert_eq!(compile_and_run("examples/return_42.sting"), 42);
}

#[test]
fn field_assign_exits_7() {
    assert_eq!(compile_and_run("examples/field_assign.sting"), 7);
}

#[test]
fn mut_ref_field_exits_7() {
    assert_eq!(compile_and_run("examples/mut_ref_field.sting"), 7);
}

#[test]
fn assign_immutable_field_is_sting_error() {
    let src =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/assign_immutable_field.sting");
    assert_sting_error(&src, "assign_immutable_field", "immutable");
}

#[test]
fn overlapping_borrows_are_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/overlap_borrow.sting");
    assert_sting_error(&src, "overlap_borrow", "borrow");
}
