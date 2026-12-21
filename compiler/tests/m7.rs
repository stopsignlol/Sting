//! M7: extern "C" FFI and a tiny CRT foundation.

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
        "sting-m7-{}-{}-{name}.exe",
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
    assert!(
        stderr.contains("error:"),
        "must print `error:` for {name}:\n{stderr}"
    );
    assert!(
        has_line_col(&stderr),
        "must include file:line:col for {name}:\n{stderr}"
    );
    assert!(
        stderr.contains(needle),
        "expected `{needle}` in diagnostic for {name}:\n{stderr}"
    );
    assert!(
        !stderr.contains("cl.exe"),
        "error leaked to cl.exe for {name}:\n{stderr}"
    );
    assert!(!out.exists(), "must not emit an exe for {name}");
}

#[test]
fn ffi_putchar_prints_a_and_exits_65() {
    let src = repo_root().join("examples/ffi_putchar.sting");
    let out = tmp_exe("ffi_putchar");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on ffi_putchar:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let ran = Command::new(&out).output().expect("run ffi_putchar");
    let code = ran.status.code().expect("exit code");
    let stdout = ran.stdout;
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 65, "stdout={}", String::from_utf8_lossy(&stdout));
    assert!(
        stdout == b"A\n" || stdout == b"A\r\n",
        "expected A then newline, got {stdout:?}"
    );
}

#[test]
fn bad_abi_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/extern_bad_abi.sting");
    assert_sting_error(&src, "extern_bad_abi", "ABI");
}

#[test]
fn extern_non_i32_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/extern_non_i32.sting");
    assert_sting_error(&src, "extern_non_i32", "extern \"C\"");
}

#[test]
fn extern_with_body_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/extern_with_body.sting");
    assert_sting_error(&src, "extern_with_body", "body");
}

#[test]
fn existing_examples_still_run() {
    for (rel, want) in [
        ("examples/return_42.sting", 42),
        ("examples/borrow_point.sting", 8),
    ] {
        let src = repo_root().join(rel);
        let out = tmp_exe(Path::new(rel).file_stem().unwrap().to_str().unwrap());
        let compiled = compile(&src, &out);
        assert!(
            compiled.status.success(),
            "sting failed on {rel}:\n{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let code = Command::new(&out)
            .status()
            .unwrap()
            .code()
            .expect("exit code");
        let _ = std::fs::remove_file(&out);
        assert_eq!(code, want, "{rel}");
    }
}
