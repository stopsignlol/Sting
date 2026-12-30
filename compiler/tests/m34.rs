//! Logical `&&` / `||` / `!` with short-circuit semantics, plus cache identity.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m34-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn write_src(name: &str, src: &str) -> PathBuf {
    let p = tmp_name("src", name).with_extension("sting");
    std::fs::write(&p, src).unwrap();
    p
}

fn compile_backend(src: &Path, out: &Path, backend: Option<&str>) -> std::process::Output {
    let mut cmd = Command::new(sting_bin());
    if let Some(b) = backend {
        cmd.arg(format!("--backend={b}"));
    }
    cmd.arg(src).arg("-o").arg(out).output().expect("run sting")
}

fn compile_ok(src: &Path, out: &Path) {
    let output = compile_backend(src, out, None);
    assert!(
        output.status.success(),
        "sting failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn run_exe(out: &Path) -> std::process::Output {
    Command::new(out).output().expect("run compiled exe")
}

#[test]
fn logical_ops_short_circuit_and_yield_zero_or_one() {
    let src = write_src(
        "logic",
        r#"fn main() -> i32 {
    let zero: i32 = 0;
    let one: i32 = 1;
    if zero && (one / zero) { return 90; }
    if !(one || (one / zero)) { return 91; }
    if (one && 2) != 1 { return 92; }
    if (zero || 7) != 1 { return 93; }
    if !(!zero) { return 94; }
    if !(!one == 0) { return 95; }
    if !(one || zero && zero) { return 96; }
    if !((one || zero) && !zero) { return 97; }
    if zero && one { return 98; }
    if (!zero && one || zero) != 1 { return 99; }
    return 42;
}
"#,
    );
    let out = tmp_name("exe", "logic").with_extension("exe");
    compile_ok(&src, &out);
    let run = run_exe(&out);
    let stderr = String::from_utf8_lossy(&run.stderr);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    assert_eq!(run.status.code(), Some(42), "stderr:\n{stderr}");
    assert!(stderr.is_empty(), "short-circuit must not trap or print:\n{stderr}");
}

#[test]
fn logical_ops_work_in_comptime_and_contracts() {
    let src = write_src(
        "contract_logic",
        r#"fn bounded(x: i32) -> i32 requires x >= 0 && x <= 10 ensures result >= 0 && result <= 10 {
    return x;
}
fn main() -> i32 {
    if comptime(1 && 2) != 1 { return 90; }
    if comptime(0 || 7) != 1 { return 91; }
    if comptime(1 && 0) != 0 { return 92; }
    if comptime(0 || 0) != 0 { return 93; }
    if comptime(!5) != 0 { return 94; }
    return bounded(7);
}
"#,
    );
    let out = tmp_name("exe", "contract_logic").with_extension("exe");
    compile_ok(&src, &out);
    let run = run_exe(&out);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    assert_eq!(
        run.status.code(),
        Some(7),
        "stderr:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn failed_compound_requires_is_a_compile_error_for_constants() {
    let src = write_src(
        "const_contract_fail",
        r#"fn bounded(x: i32) -> i32 requires x >= 0 && x <= 10 {
    return x;
}
fn main() -> i32 {
    return bounded(11);
}
"#,
    );
    let out = tmp_name("exe", "const_contract_fail").with_extension("exe");
    let output = compile_backend(&src, &out, None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src);
    assert!(!output.status.success(), "constant contract violation must fail");
    assert!(stderr.contains("contract violation"), "{stderr}");
    assert!(stderr.contains("`requires`"), "{stderr}");
    assert!(!out.exists(), "no exe on contract failure");
}

#[test]
fn failed_compound_requires_is_checked_at_runtime() {
    let data = tmp_name("data", "contract").with_extension("bin");
    std::fs::write(&data, b"K").unwrap();
    let src = write_src(
        "runtime_contract_fail",
        &format!(
            r#"fn bounded(x: i32) -> i32 requires x >= 0 && x <= 10 {{
    return x;
}}
fn main() -> i32 {{
    let x: i32 = file_byte("{}", 0);
    return bounded(x);
}}
"#,
            sting_path(&data)
        ),
    );
    let out = tmp_name("exe", "runtime_contract_fail").with_extension("exe");
    compile_ok(&src, &out);
    let run = run_exe(&out);
    let stderr = String::from_utf8_lossy(&run.stderr);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&data);
    assert_eq!(run.status.code(), Some(1), "stderr:\n{stderr}");
    assert!(stderr.contains("contract violation: requires"), "{stderr}");
}

#[test]
fn logical_operands_must_be_i32() {
    let src = write_src(
        "bad_logic_type",
        "fn main() -> i32 { return 1 && \"x\"; }\n",
    );
    let out = tmp_name("exe", "bad_logic_type").with_extension("exe");
    let output = compile_backend(&src, &out, None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("error:"), "{stderr}");
    assert!(stderr.contains("expected `i32`"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn formatter_preserves_logical_precedence_and_is_idempotent() {
    let src = "fn main() -> i32 { return !(a || b) && c; }\n";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice, "formatter must be idempotent");
    assert!(once.contains("!(a || b) && c"), "{once}");
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_rejects_logical_ops_without_writing_an_exe() {
    let src = write_src(
        "clif_logic",
        "fn main() -> i32 { return 1 && 0 || !0; }\n",
    );
    let out = tmp_name("exe", "clif_logic").with_extension("exe");
    let output = compile_backend(&src, &out, Some("cranelift"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src);
    assert!(!output.status.success(), "cranelift must reject logical ops");
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "{stderr}"
    );
    assert!(stderr.contains("logical"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn cache_identity_covers_runtime_source_and_format_v3() {
    assert_eq!(sting::inc::FORMAT, "whole-source-v3");
    let id = sting::inc::compiler_identity();
    assert!(id.contains("rt:"), "{id}");
    assert!(
        id.contains(&format!("{:016x}", sting::codegen::runtime_source_hash())),
        "{id}"
    );
}
