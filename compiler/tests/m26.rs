//! Cranelift `if` / `else` / `while`. C remains the default.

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
        "sting-m26-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn compile_backend(src: &Path, out: &Path, backend: &str) -> std::process::Output {
    Command::new(sting_bin())
        .arg(format!("--backend={backend}"))
        .arg(src)
        .arg("-o")
        .arg(out)
        .output()
        .expect("failed to run sting")
}

fn compile_default(src: &Path, out: &Path) -> std::process::Output {
    Command::new(sting_bin())
        .arg(src)
        .arg("-o")
        .arg(out)
        .output()
        .expect("failed to run sting")
}

fn run_exe(exe: &Path) -> i32 {
    Command::new(exe).status().unwrap().code().unwrap()
}

fn compile_run(src: &Path, backend: Option<&str>) -> i32 {
    let out = tmp_name("exe", src.file_stem().unwrap().to_str().unwrap()).with_extension("exe");
    let output = match backend {
        Some(b) => compile_backend(src, &out, b),
        None => compile_default(src, &out),
    };
    assert!(
        output.status.success(),
        "backend {backend:?} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let code = run_exe(&out);
    let _ = std::fs::remove_file(&out);
    code
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_if_else_matches_c() {
    let src = repo_root().join("examples/if_else.sting");
    let c = compile_run(&src, None);
    let clif = compile_run(&src, Some("cranelift"));
    assert_eq!(c, clif, "C {c} vs cranelift {clif}");
    assert_eq!(c, 5);
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_while_matches_c() {
    let src = repo_root().join("examples/while_countdown.sting");
    let c = compile_run(&src, None);
    let clif = compile_run(&src, Some("cranelift"));
    assert_eq!(c, clif, "C {c} vs cranelift {clif}");
    assert_eq!(c, 6);
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_return_42_still_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    assert_eq!(compile_run(&src, Some("cranelift")), 42);
}

#[test]
fn default_c_return_42_still_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    assert_eq!(compile_run(&src, None), 42);
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_rejects_traits_no_exe() {
    let src = repo_root().join("examples/trait_answer.sting");
    let out = tmp_name("exe", "io").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "I/O must fail: {stderr}");
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "{stderr}"
    );
    assert!(!out.exists(), "must not write an exe");
}
