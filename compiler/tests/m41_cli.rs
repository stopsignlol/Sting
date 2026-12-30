//! M1 CLI operations: `check`, `run`, and `test` subcommands.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn tmp_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "sting-m41-{}-{}-{tag}",
        std::process::id(),
        n
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

#[test]
fn check_is_parse_and_type_only_and_writes_no_exe() {
    let dir = tmp_dir("check");
    let good = dir.join("good.sting");
    std::fs::write(&good, "fn main() -> i32 { return 7; }\n").unwrap();
    let out = dir.join("good.exe");

    let res = Command::new(sting_bin())
        .arg("check")
        .arg(&good)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(res.status.success(), "{}", String::from_utf8_lossy(&res.stderr));
    assert!(!out.exists(), "check must not write an executable");
    assert!(
        !PathBuf::from(format!("{}.sting-inc", out.display())).exists(),
        "check must not write a sidecar"
    );

    // Type error: precise human diagnostic, nonzero, no exe.
    let bad = dir.join("bad.sting");
    std::fs::write(&bad, "fn main() -> i32 { let x: i32 = \"no\"; return 0; }\n").unwrap();
    let res = Command::new(sting_bin()).arg("check").arg(&bad).output().unwrap();
    let err = String::from_utf8_lossy(&res.stderr);
    assert!(!res.status.success(), "{err}");
    assert!(err.contains("error:"), "{err}");
    assert!(err.contains("bad.sting:1:"), "{err}");
    assert!(!dir.join("bad.exe").exists());

    // JSON diagnostic stream works with check too.
    let res = Command::new(sting_bin())
        .arg("check")
        .arg("--error-format=json")
        .arg(&bad)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&res.stderr);
    assert!(!res.status.success());
    assert!(err.trim_start().starts_with('{'), "{err}");
    assert!(err.contains("\"severity\":\"error\""), "{err}");
    assert!(err.contains("\"file\":"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_resolves_file_modules_and_reports_their_diagnostics() {
    let dir = tmp_dir("check-mod");
    std::fs::write(dir.join("util.sting"), "pub fn value() -> i32 { return 9; }\n").unwrap();
    let root = dir.join("main.sting");
    std::fs::write(&root, "mod util;\nfn main() -> i32 { return util::value(); }\n").unwrap();
    let res = Command::new(sting_bin()).arg("check").arg(&root).output().unwrap();
    assert!(res.status.success(), "{}", String::from_utf8_lossy(&res.stderr));

    std::fs::write(dir.join("util.sting"), "pub fn value() -> i32 { return \"x\"; }\n").unwrap();
    let res = Command::new(sting_bin()).arg("check").arg(&root).output().unwrap();
    let err = String::from_utf8_lossy(&res.stderr);
    assert!(!res.status.success(), "{err}");
    assert!(err.contains("error:"), "{err}");
    assert!(err.contains("expected `i32`, found `str`"), "{err}");
    assert!(
        err.contains("util.sting:1:"),
        "module-body diagnostic must point at the module file: {err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_and_test_propagate_program_exit_codes() {
    let dir = tmp_dir("run");
    let zero = dir.join("zero.sting");
    std::fs::write(&zero, "fn main() -> i32 { return 0; }\n").unwrap();
    let out = dir.join("zero.exe");

    let res = Command::new(sting_bin())
        .arg("run")
        .arg(&zero)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(res.status.success(), "{}", String::from_utf8_lossy(&res.stderr));
    assert!(out.exists(), "run builds the executable at -o");

    let seven = dir.join("seven.sting");
    std::fs::write(&seven, "fn main() -> i32 { return 7; }\n").unwrap();
    let res = Command::new(sting_bin()).arg("run").arg(&seven).output().unwrap();
    assert_eq!(res.status.code(), Some(7), "run must propagate exit code");

    // `test` succeeds only for exit 0 and reports the nonzero code.
    let res = Command::new(sting_bin()).arg("test").arg(&zero).output().unwrap();
    assert_eq!(res.status.code(), Some(0), "test of zero exits 0");
    let res = Command::new(sting_bin()).arg("test").arg(&seven).output().unwrap();
    assert_eq!(res.status.code(), Some(7), "test of nonzero returns code");
    let err = String::from_utf8_lossy(&res.stderr);
    assert!(err.contains("exited with 7"), "{err}");

    // Build failure in run mode exits 1 before any process is launched.
    let bad = dir.join("bad.sting");
    std::fs::write(&bad, "fn main() -> i32 { return missing; }\n").unwrap();
    let res = Command::new(sting_bin()).arg("run").arg(&bad).output().unwrap();
    assert_eq!(res.status.code(), Some(1));
    let err = String::from_utf8_lossy(&res.stderr);
    assert!(err.contains("undefined variable"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
