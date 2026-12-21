//! M8: JSON diagnostics, formatter, whole-source incremental compile.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::{CompileStatus, compile_file};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn tmp(name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m8-{}-{}-{name}",
        std::process::id(),
        n
    ))
}

#[test]
fn json_error_has_line_and_column() {
    let src = repo_root().join("compiler/tests/fail/use_after_move.sting");
    let out = tmp("json.exe");
    let output = Command::new(sting_bin())
        .arg("--error-format=json")
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("sting");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "expected failure:\n{stderr}");
    let line = stderr.lines().next().unwrap_or("");
    assert!(line.starts_with('{'), "expected JSON object, got {stderr}");
    assert!(line.contains("\"line\":9"), "{stderr}");
    assert!(line.contains("\"column\":12"), "{stderr}");
    assert!(line.contains("\"severity\":\"error\""), "{stderr}");
    assert!(line.contains("\"message\":"), "{stderr}");
    assert!(line.contains("\"file\":"), "{stderr}");
    assert!(!out.exists(), "must not emit exe");
}

#[test]
fn fmt_messy_canonical_and_idempotent() {
    let src = repo_root().join("examples/fmt_messy.sting");
    let work = tmp("fmt_messy.sting");
    fs::copy(&src, &work).unwrap();
    let first = Command::new(sting_bin())
        .arg("fmt")
        .arg(&work)
        .output()
        .expect("sting fmt");
    assert!(
        first.status.success(),
        "fmt failed:\n{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let once = fs::read_to_string(&work).unwrap();
    assert_eq!(
        once, "fn main() -> i32 {\n    return 2 + 3 * 4;\n}\n",
        "canonical form"
    );
    let second = Command::new(sting_bin())
        .arg("fmt")
        .arg(&work)
        .output()
        .expect("sting fmt 2");
    assert!(second.status.success());
    let twice = fs::read_to_string(&work).unwrap();
    assert_eq!(once, twice, "second fmt must be a no-op");
    let _ = fs::remove_file(&work);
}

#[test]
fn fmt_invalid_is_not_rewritten() {
    let work = tmp("fmt_bad.sting");
    let original = "fn main() -> i32 { return 1 }";
    fs::write(&work, original).unwrap();
    let output = Command::new(sting_bin())
        .arg("fmt")
        .arg(&work)
        .output()
        .expect("sting fmt");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "fmt must fail on invalid:\n{stderr}");
    assert!(stderr.contains("error:"), "{stderr}");
    assert!(stderr.contains("-->"), "{stderr}");
    let after = fs::read_to_string(&work).unwrap();
    assert_eq!(after, original, "must not rewrite invalid source");
    let _ = fs::remove_file(&work);
}

#[test]
fn incremental_reuses_unchanged_source() {
    let dir = tmp("inc-hit");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    fs::write(&src, "fn main() -> i32 {\n    return 42;\n}\n").unwrap();
    let first = compile_file(&src, &exe).expect("first compile");
    assert_eq!(first, CompileStatus::Built);
    assert!(exe.exists());
    let second = compile_file(&src, &exe).expect("second compile");
    assert_eq!(second, CompileStatus::Reused, "unchanged source must reuse exe");
    let code = Command::new(&exe).status().unwrap().code().unwrap();
    assert_eq!(code, 42);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn incremental_misses_when_compiler_identity_changes() {
    let dir = tmp("inc-compiler");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    fs::write(&src, "fn main() -> i32 {\n    return 42;\n}\n").unwrap();
    assert_eq!(compile_file(&src, &exe).unwrap(), CompileStatus::Built);
    assert_eq!(compile_file(&src, &exe).unwrap(), CompileStatus::Reused);
    let mut side = exe.as_os_str().to_os_string();
    side.push(".sting-inc");
    let side = PathBuf::from(side);
    let text = fs::read_to_string(&side).unwrap();
    assert!(
        text.contains(&sting::inc::compiler_identity()),
        "sidecar must record running compiler fingerprint:\n{text}"
    );
    let tampered = text.replace(
        &sting::inc::compiler_identity(),
        "tampered-compiler-identity",
    );
    assert_ne!(text, tampered, "must be able to change the compiler id");
    fs::write(&side, tampered).unwrap();
    assert_eq!(
        compile_file(&src, &exe).unwrap(),
        CompileStatus::Built,
        "a different compiler binary identity must not reuse the exe"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn incremental_rebuilds_when_source_changes() {
    let dir = tmp("inc-miss");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    fs::write(&src, "fn main() -> i32 {\n    return 1;\n}\n").unwrap();
    let first = compile_file(&src, &exe).expect("first compile");
    assert_eq!(first, CompileStatus::Built);
    fs::write(&src, "fn main() -> i32 {\n    return 17;\n}\n").unwrap();
    let second = compile_file(&src, &exe).expect("second compile");
    assert_eq!(
        second,
        CompileStatus::Built,
        "changed source must not reuse the previous exe"
    );
    let code = Command::new(&exe).status().unwrap().code().unwrap();
    assert_eq!(code, 17);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn existing_examples_still_run() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp("return_42.exe");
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
    let code = Command::new(&out).status().unwrap().code().unwrap();
    assert_eq!(code, 42);
    let _ = fs::remove_file(&out);
}
