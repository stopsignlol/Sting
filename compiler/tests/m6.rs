//! M6: ownership, borrowing, memory-safety foundations.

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
        "sting-m6-{}-{}-{name}.exe",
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

fn compile_and_run(rel: &str) -> i32 {
    let src = repo_root().join(rel);
    let out = tmp_exe(Path::new(rel).file_stem().unwrap().to_str().unwrap());
    let output = compile(&src, &out);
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
    let _ = std::fs::remove_file(&out);
    code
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
    assert!(
        !stderr.contains("C2440"),
        "MSVC C2440 leaked for {name}:\n{stderr}"
    );
    assert!(!out.exists(), "must not emit an exe for {name}");
}

#[test]
fn borrow_point_exits_8() {
    assert_eq!(compile_and_run("examples/borrow_point.sting"), 8);
}

#[test]
fn use_after_move_is_sting_error_not_cl() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/use_after_move.sting");
    assert_sting_error(&src, "use_after_move", "moved");
}

#[test]
fn double_move_is_rejected() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/double_move.sting");
    assert_sting_error(&src, "double_move", "use of moved value");
}

#[test]
fn moved_field_is_rejected() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/moved_field.sting");
    assert_sting_error(&src, "moved_field", "moved field");
}

#[test]
fn mut_ref_is_rejected() {
    let src = "fn main() -> i32 {\n    let x: i32 = 1;\n    let r: &mut i32 = &mut x;\n    return 0;\n}\n";
    let src_path = std::env::temp_dir().join(format!(
        "sting-m6-{}-mutref.sting",
        std::process::id()
    ));
    std::fs::write(&src_path, src).unwrap();
    assert_sting_error(&src_path, "mut_ref", "&mut");
    let _ = std::fs::remove_file(&src_path);
}

#[test]
fn existing_examples_still_run() {
    assert_eq!(compile_and_run("examples/return_42.sting"), 42);
    assert_eq!(compile_and_run("examples/add.sting"), 14);
    assert_eq!(compile_and_run("examples/struct_point.sting"), 7);
    assert_eq!(compile_and_run("examples/enum_match.sting"), 2);
    assert_eq!(compile_and_run("examples/array_index.sting"), 20);
    assert_eq!(compile_and_run("examples/slice_index.sting"), 6);
    assert_eq!(compile_and_run("examples/modules.sting"), 11);
}
