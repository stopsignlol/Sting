//! Optional Cranelift backend. C remains the default. Cranelift is incomplete.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::{compile_file, compile_file_with, Backend, CompileStatus};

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
        "sting-m24-{}-{}-{kind}-{name}",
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

fn write_src(name: &str, src: &str) -> PathBuf {
    let p = tmp_name("src", name).with_extension("sting");
    std::fs::write(&p, src).unwrap();
    p
}

fn run_exe(exe: &Path) -> i32 {
    Command::new(exe).status().unwrap().code().unwrap()
}

#[test]
fn cranelift_return_42_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_name("exe", "return_42_clif").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(out.exists(), "cranelift must write an exe");
    assert_eq!(run_exe(&out), 42);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn cranelift_add_exits_14() {
    let src = repo_root().join("examples/add.sting");
    let out = tmp_name("exe", "add_clif").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_exe(&out), 14);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn cranelift_let_mul_exits_49() {
    let src = write_src(
        "let49",
        "fn main() -> i32 {\n    let x: i32 = 7 * 7;\n    return x;\n}\n",
    );
    let out = tmp_name("exe", "let49_clif").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_exe(&out), 49);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
}

#[test]
fn cranelift_rejects_if_with_diagnostic_and_no_exe() {
    let src = write_src(
        "if",
        "fn main() -> i32 {\n    if 1 {\n        return 1;\n    } else {\n        return 0;\n    }\n}\n",
    );
    let out = tmp_name("exe", "if_clif").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "unsupported cranelift program must fail: {stderr}"
    );
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "expected cranelift diagnostic, got: {stderr}"
    );
    assert!(
        stderr.contains("`if`"),
        "expected `if` in diagnostic, got: {stderr}"
    );
    assert!(!out.exists(), "must not write an exe for unsupported cranelift");
    let _ = std::fs::remove_file(&src);
}

#[test]
fn default_compile_still_uses_c() {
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

#[test]
fn cranelift_does_not_reuse_c_artifact() {
    let dir = tmp_name("inc", "backend");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&src, "fn main() -> i32 {\n    return 42;\n}\n").unwrap();
    assert_eq!(compile_file(&src, &exe).unwrap(), CompileStatus::Built);
    assert_eq!(
        compile_file_with(&src, &exe, Backend::Cranelift).unwrap(),
        CompileStatus::Built,
        "a C-built exe must not be reused as a Cranelift compile"
    );
    assert_eq!(run_exe(&exe), 42);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_backend_is_rejected() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_name("exe", "llvm").with_extension("exe");
    let output = compile_backend(&src, &out, "llvm");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "unknown backend must fail: {stderr}");
    assert!(
        stderr.contains("unknown backend"),
        "expected unknown backend diagnostic, got: {stderr}"
    );
    assert!(!out.exists());
}
