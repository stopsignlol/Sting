//! Local file write: create/truncate, then read back with `file_byte`.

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
        "sting-m17-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn compile(src: &Path, out: &Path) -> std::process::Output {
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
fn enum_payload_still_exits_11() {
    assert_eq!(compile_and_run("examples/enum_payload.sting"), 11);
}

#[test]
fn file_write_then_read_exits_88() {
    let data = tmp_name("data", "rw").with_extension("bin");
    if data.exists() {
        let _ = std::fs::remove_file(&data);
    }
    let path = sting_path(&data);
    let src = write_src(
        "file_rw",
        &format!(
            "fn main() -> i32 {{\n    file_write(\"{path}\", \"X\");\n    return file_byte(\"{path}\", 0);\n}}\n"
        ),
    );
    let out = tmp_name("exe", "file_rw").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on file_write:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap()
        .code()
        .expect("exit code");
    let written = std::fs::read(&data).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&data);
    assert_eq!(written, b"X", "file_write must create/truncate with the given bytes");
    assert_eq!(code, 88);
}

#[test]
fn file_write_invalid_path_exits_nonzero() {
    let missing_dir = tmp_name("missing-dir", "nope");
    let data = missing_dir.join("file.bin");
    let path = sting_path(&data);
    let src = write_src(
        "file_bad",
        &format!(
            "fn main() -> i32 {{ return file_write(\"{path}\", \"X\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "file_bad").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed to compile invalid-path program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "invalid path must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("cannot open file") || stderr.contains("cannot write file"),
        "expected open/write error, got:\n{stderr}"
    );
}

#[test]
fn file_write_empty_path_exits_nonzero() {
    let src = write_src(
        "file_empty",
        "fn main() -> i32 { return file_write(\"\", \"X\"); }\n",
    );
    let out = tmp_name("exe", "file_empty").with_extension("exe");
    let compiled = compile(&src, &out);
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
