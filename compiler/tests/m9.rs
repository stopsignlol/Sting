//! M9: provisional generics, one trait, comptime integer (D6 still open).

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
        "sting-m9-{}-{}-{name}.exe",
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
    assert!(stderr.contains("error:"), "{stderr}");
    assert!(has_line_col(&stderr), "{stderr}");
    assert!(
        stderr.contains(needle),
        "expected `{needle}` in {name}:\n{stderr}"
    );
    assert!(!stderr.contains("cl.exe"), "leaked to cl.exe:\n{stderr}");
    assert!(!out.exists(), "must not emit an exe for {name}");
}

#[test]
fn generic_id_exits_10() {
    let src = repo_root().join("examples/generic_id.sting");
    let out = tmp_exe("generic_id");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on generic_id:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap()
        .code()
        .expect("exit code");
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 10);
}

#[test]
fn missing_type_arg_is_sting_error() {
    // M100 added turbofish-free generic inference; verify uninferred type params still fail.
    let src = tmp_exe("missing_type_arg_uninferred").with_extension("sting");
    std::fs::write(
        &src,
        "fn make<T>() -> i32 {\n    return 0;\n}\n\nfn main() -> i32 {\n    return make();\n}\n",
    )
    .unwrap();
    assert_sting_error(&src, "missing_type_arg", "missing type argument");
    let _ = std::fs::remove_file(&src);
}

#[test]
fn wrong_type_arg_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/wrong_type_arg.sting");
    assert_sting_error(&src, "wrong_type_arg", "unknown type");
}

#[test]
fn trait_answer_exits_11() {
    let src = repo_root().join("examples/trait_answer.sting");
    let out = tmp_exe("trait_answer");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on trait_answer:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap()
        .code()
        .expect("exit code");
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 11);
}

#[test]
fn comptime_int_exits_14() {
    let src = repo_root().join("examples/comptime_int.sting");
    let out = tmp_exe("comptime_int");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on comptime_int:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap()
        .code()
        .expect("exit code");
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 14);
}

#[test]
fn wrong_trait_type_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/wrong_trait_type.sting");
    assert_sting_error(&src, "wrong_trait_type", "no method");
}

#[test]
fn comptime_non_const_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/comptime_not_const.sting");
    assert_sting_error(&src, "comptime_not_const", "compile-time integer");
}

#[test]
fn existing_examples_still_run() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_exe("return_42");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out).status().unwrap().code().unwrap();
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 42);
}
