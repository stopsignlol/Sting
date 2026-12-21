//! Cranelift `file_byte` / `file_write`. C remains the default.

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
        "sting-m30-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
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

fn write_src(name: &str, src: &str) -> PathBuf {
    let p = tmp_name("src", name).with_extension("sting");
    std::fs::write(&p, src).unwrap();
    p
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

#[test]
fn cranelift_write_then_read_matches_c() {
    let data = tmp_name("data", "rw").with_extension("bin");
    if data.exists() {
        let _ = std::fs::remove_file(&data);
    }
    let path = sting_path(&data);
    let src = write_src(
        "file_rw",
        &format!(
            "fn main() -> i32 {{\n    file_write(\"{path}\", \"W\");\n    return file_byte(\"{path}\", 0);\n}}\n"
        ),
    );
    let c = compile_run(&src, None);
    let clif = compile_run(&src, Some("cranelift"));
    let written = std::fs::read(&data).unwrap_or_default();
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&data);
    assert_eq!(written, b"W");
    assert_eq!(c, clif, "C {c} vs cranelift {clif}");
    assert_eq!(c, 87);
}

#[test]
fn cranelift_failed_open_exits_nonzero() {
    let src = write_src(
        "file_empty",
        "fn main() -> i32 { return file_write(\"\", \"X\"); }\n",
    );
    let out = tmp_name("exe", "file_empty").with_extension("exe");
    let compiled = compile_backend(&src, &out, "cranelift");
    assert!(
        compiled.status.success(),
        "sting failed to compile empty-path program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "empty path must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("cannot open file"),
        "expected cannot open file, got:\n{stderr}"
    );
}

#[test]
fn cranelift_return_42_still_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    assert_eq!(compile_run(&src, Some("cranelift")), 42);
}

#[test]
fn cranelift_rejects_http_header_no_exe() {
    let src = write_src(
        "http_hdr",
        "fn main() -> i32 { return http_get_header(\"127.0.0.1\", 1, \"/\", \"X-Sting\", \"yes\"); }\n",
    );
    let out = tmp_name("exe", "http_hdr").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src);
    assert!(!output.status.success(), "HTTP header must fail: {stderr}");
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "{stderr}"
    );
    assert!(!out.exists(), "must not write an exe");
}

#[test]
fn cranelift_rejects_traits_no_exe() {
    let src = repo_root().join("examples/trait_answer.sting");
    let out = tmp_name("exe", "trait").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "traits must fail: {stderr}");
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "{stderr}"
    );
    assert!(!out.exists(), "must not write an exe");
}
