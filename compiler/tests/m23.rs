//! Minimal `spawn f()` / `join(handle)` for no-arg `i32` functions.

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
        "sting-m23-{}-{}-{kind}-{name}",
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
fn thread_val_still_exits_9() {
    assert_eq!(compile_and_run("examples/thread_val.sting"), 9);
}

#[test]
fn spawn_join_nine_exits_9() {
    assert_eq!(compile_and_run("examples/spawn_join.sting"), 9);
}

#[test]
fn second_join_exits_nonzero() {
    let src = write_src(
        "join2",
        "fn nine() -> i32 {\n    return 9;\n}\nfn main() -> i32 {\n    let h: i32 = spawn nine();\n    join(h);\n    return join(h);\n}\n",
    );
    let out = tmp_name("exe", "join2").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "double-join program must compile:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "second join must not succeed; stderr:\n{stderr}");
    assert_ne!(code, 9, "must not return the first join value again; stderr:\n{stderr}");
    assert!(
        stderr.contains("invalid thread handle"),
        "expected invalid thread handle, got:\n{stderr}"
    );
}

#[test]
fn join_invalid_handle_exits_nonzero() {
    let src = write_src("join0", "fn main() -> i32 {\n    return join(0);\n}\n");
    let out = tmp_name("exe", "join0").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "invalid-handle program must compile:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "invalid handle must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("invalid thread handle"),
        "expected invalid thread handle, got:\n{stderr}"
    );
}
