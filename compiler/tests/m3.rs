//! M3: variables, extra functions, if/else, while, multiple returns.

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
        "sting-m3-{}-{}-{name}.exe",
        std::process::id(),
        n
    ))
}

fn compile_and_run(rel: &str) -> (i32, PathBuf) {
    let src = repo_root().join(rel);
    let out = tmp_exe(Path::new(rel).file_stem().unwrap().to_str().unwrap());
    let output = Command::new(sting_bin())
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("failed to run sting");
    assert!(
        output.status.success(),
        "sting failed on {rel}:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", out.display()))
        .code()
        .expect("process terminated by signal");
    (code, out)
}

#[test]
fn vars_and_assignment_exit_14() {
    let (code, out) = compile_and_run("examples/vars.sting");
    assert_eq!(code, 14);
    let _ = std::fs::remove_file(out);
}

#[test]
fn function_besides_main_exit_14() {
    let (code, out) = compile_and_run("examples/fn_add.sting");
    assert_eq!(code, 14);
    let _ = std::fs::remove_file(out);
}

#[test]
fn if_else_multiple_returns_abs_exit_5() {
    let (code, out) = compile_and_run("examples/if_else.sting");
    assert_eq!(code, 5);
    let _ = std::fs::remove_file(out);
}

#[test]
fn while_loop_sums_to_6() {
    let (code, out) = compile_and_run("examples/while_countdown.sting");
    assert_eq!(code, 6);
    let _ = std::fs::remove_file(out);
}

#[test]
fn multiple_returns_in_one_fn_exit_10() {
    let (code, out) = compile_and_run("examples/multi_return.sting");
    assert_eq!(code, 10);
    let _ = std::fs::remove_file(out);
}

#[test]
fn assign_to_immutable_is_rejected() {
    let src = "fn main() -> i32 { let x: i32 = 1; x = 2; return x; }";
    let err = sting::check_source("t.sting", src).unwrap_err();
    assert!(err.message.contains("immutable"));
    assert!(err.render().contains("t.sting:"));
}
