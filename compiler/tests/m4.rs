//! M4: structs, enums, match, arrays, slices, modules.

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
        "sting-m4-{}-{}-{name}.exe",
        std::process::id(),
        n
    ))
}

fn compile_and_run(rel: &str) -> i32 {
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
    let _ = std::fs::remove_file(&out);
    code
}

fn has_line_col(stderr: &str) -> bool {
    stderr.lines().any(|line| {
        let line = line.trim();
        line.contains("-->") && line.matches(':').count() >= 2
    })
}

#[test]
fn struct_field_exit_7() {
    assert_eq!(compile_and_run("examples/struct_point.sting"), 7);
}

#[test]
fn enum_match_green_exit_2() {
    assert_eq!(compile_and_run("examples/enum_match.sting"), 2);
}

#[test]
fn array_index_exit_20() {
    assert_eq!(compile_and_run("examples/array_index.sting"), 20);
}

#[test]
fn slice_index_exit_6() {
    assert_eq!(compile_and_run("examples/slice_index.sting"), 6);
}

#[test]
fn two_module_exit_11() {
    assert_eq!(compile_and_run("examples/modules.sting"), 11);
}

#[test]
fn unknown_field_is_rejected() {
    let src = "struct Point { x: i32 } fn main() -> i32 { let p: Point = Point { x: 1 }; return p.y; }";
    let err = sting::check_source("t.sting", src).unwrap_err();
    assert!(err.message.contains("no field `y`"));
    assert!(err.render().contains("t.sting:"));
    assert!(has_line_col(&err.render()));
}

#[test]
fn nonexhaustive_match_is_rejected() {
    let src = "enum C { A, B } fn main() -> i32 { return match C::A { C::A => 1, }; }";
    let err = sting::check_source("t.sting", src).unwrap_err();
    assert!(err.message.contains("non-exhaustive"));
    assert!(has_line_col(&err.render()));
}

#[test]
fn private_module_fn_is_rejected() {
    let src = "mod util { fn hidden() -> i32 { return 1; } } fn main() -> i32 { return util::hidden(); }";
    let err = sting::check_source("t.sting", src).unwrap_err();
    assert!(err.message.contains("private"));
    assert!(has_line_col(&err.render()));
}

#[test]
fn generics_are_rejected() {
    // Unknown generic type is still a Sting error (M9 implements declared generics only).
    let src = "fn main() -> i32 { let x: NoSuchGeneric<i32> = 1; return 0; }";
    let err = sting::check_source("t.sting", src).unwrap_err();
    assert!(
        err.message.contains("unknown type")
            || err.message.contains("type argument")
            || err.message.contains("generics"),
        "{}",
        err.message
    );
    assert!(has_line_col(&err.render()));
}

#[test]
fn reference_is_rejected() {
    // `&T` is valid in M6, but `1` is not a `&i32`. This program remains invalid.
    let src = "fn main() -> i32 { let x: &i32 = 1; return 0; }";
    let err = sting::check_source("t.sting", src).unwrap_err();
    assert!(
        err.message.contains("expected") && err.message.contains("&i32"),
        "{}",
        err.message
    );
    assert!(has_line_col(&err.render()));
}
