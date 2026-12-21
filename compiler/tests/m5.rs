//! M5: type checking and diagnostics. Type errors must not leak to cl.exe.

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
        "sting-m5-{}-{}-{name}.exe",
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

fn assert_sting_type_error(src: &str, name: &str, needle: &str) {
    let out = tmp_exe(name);
    if out.exists() {
        let _ = std::fs::remove_file(&out);
    }
    let src_path = std::env::temp_dir().join(format!(
        "sting-m5-{}-{}-{name}.sting",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&src_path, src).unwrap();
    let output = compile(&src_path, &out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src_path);
    assert!(
        !output.status.success(),
        "expected sting type error for {name}, got success. stderr:\n{stderr}"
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
        "type error leaked to cl.exe for {name}:\n{stderr}"
    );
    assert!(
        !stderr.contains("C2440"),
        "MSVC C2440 leaked for {name}:\n{stderr}"
    );
    assert!(!out.exists(), "must not emit an exe for {name}");
}

#[test]
fn slice_return_is_sting_error_not_c2440() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/return_slice.sting");
    let out = tmp_exe("return_slice");
    if out.exists() {
        let _ = std::fs::remove_file(&out);
    }
    let output = compile(&src, &out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "slice return must be rejected:\n{stderr}");
    assert!(stderr.contains("error:"));
    assert!(stderr.contains("cannot return slice"), "{stderr}");
    assert!(has_line_col(&stderr), "{stderr}");
    assert!(
        stderr.contains("return_slice.sting:1:"),
        "must point at the slice return type, got:\n{stderr}"
    );
    assert!(!stderr.contains("cl.exe"), "leaked to cl.exe:\n{stderr}");
    assert!(!stderr.contains("C2440"), "leaked C2440:\n{stderr}");
    assert!(!out.exists());
}

#[test]
fn nonexhaustive_match_points_at_match() {
    let src = "enum C {\n    A,\n    B,\n}\nfn main() -> i32 {\n    return match C::A {\n        C::A => 1,\n    };\n}\n";
    let src_path = std::env::temp_dir().join(format!(
        "sting-m5-{}-match.sting",
        std::process::id()
    ));
    std::fs::write(&src_path, src).unwrap();
    let out = tmp_exe("match_span");
    let output = compile(&src_path, &out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src_path);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("non-exhaustive"));
    assert!(
        stderr.contains(":6:"),
        "must point at the match (line 6), got:\n{stderr}"
    );
    assert!(
        !stderr.contains(":2:"),
        "must not point at enum variant A (line 2), got:\n{stderr}"
    );
    assert!(!stderr.contains("cl.exe"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn type_mismatch_is_rejected() {
    assert_sting_type_error(
        "struct Point { x: i32 }\nfn main() -> i32 {\n    let p: Point = Point { x: 1 };\n    return p;\n}\n",
        "type_mismatch",
        "expected",
    );
}

#[test]
fn wrong_arity_is_rejected() {
    assert_sting_type_error(
        "fn add(a: i32, b: i32) -> i32 { return a + b; }\nfn main() -> i32 {\n    return add(1);\n}\n",
        "wrong_arity",
        "takes 2 argument",
    );
}

#[test]
fn unknown_name_is_rejected() {
    assert_sting_type_error(
        "fn main() -> i32 {\n    return missing;\n}\n",
        "unknown_name",
        "undefined variable",
    );
}

#[test]
fn bad_return_type_is_rejected() {
    assert_sting_type_error(
        "struct Point { x: i32 }\nfn make() -> i32 {\n    return Point { x: 1 };\n}\nfn main() -> i32 { return 0; }\n",
        "bad_return",
        "expected",
    );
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
