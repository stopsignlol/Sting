//! M46: core v1 language features and CLI polish.
//! - Checked `%` remainder operator (`BinOp::Rem`, `TokenKind::Percent`)
//! - `break;` and `continue;` inside `while` loops
//! - CLI argument builtins (`arg_count() -> i32`, `arg_get(index: i32) -> str`)
//! - `sting --version` / `sting -V`

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m46-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn compile_and_run(tag: &str, src: &str, args: &[&str]) -> std::process::Output {
    let dir = work_dir(tag);
    let input = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(
        built.status.success(),
        "{tag}: compile failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    Command::new(&exe).args(args).output().expect("run compiled exe")
}

fn compile_expect_err(tag: &str, src: &str, extra_args: &[&str]) -> String {
    let dir = work_dir(tag);
    let input = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .args(extra_args)
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(!built.status.success(), "{tag}: expected compile failure");
    assert!(
        !exe.exists(),
        "{tag}: compiler must not leave an output artifact on failure"
    );
    String::from_utf8_lossy(&built.stderr).into_owned()
}

// ---------------------------------------------------------------------------
// 1. Checked `%` remainder operator
// ---------------------------------------------------------------------------

#[test]
fn rem_basic_precedence_and_negative_operands() {
    let src = r#"
fn main() -> i32 {
    if 17 % 5 != 2 { return 1; }
    if 2 + 10 % 4 != 4 { return 2; }
    if (2 + 10) % 4 != 0 { return 3; }
    if 10 % 3 * 2 != 2 { return 4; }
    if 12 / 3 % 2 != 0 { return 5; }
    if 0 % 7 != 0 { return 6; }
    if (-7) % 3 != -1 { return 7; }
    if 7 % (-3) != 1 { return 8; }
    if (-7) % (-3) != -1 { return 9; }
    if comptime(17 % 5) != 2 { return 10; }
    if comptime((-7) % 3) != -1 { return 11; }
    return 0;
}
"#;
    let out = compile_and_run("rem_ok", src, &[]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn rem_compile_time_errors() {
    let err1 = compile_expect_err(
        "rem_const_div0",
        "fn main() -> i32 { return 10 % 0; }",
        &[],
    );
    assert!(err1.contains("division by zero"), "{err1}");

    let err2 = compile_expect_err(
        "rem_comptime_div0",
        "fn main() -> i32 { return comptime(10 % 0); }",
        &[],
    );
    assert!(err2.contains("division by zero"), "{err2}");

    let err3 = compile_expect_err(
        "rem_comptime_ovf",
        "fn main() -> i32 { return comptime((-2147483647 - 1) % -1); }",
        &[],
    );
    assert!(err3.contains("overflow"), "{err3}");
}

#[test]
fn rem_runtime_errors() {
    let div0 = compile_and_run(
        "rem_rt_div0",
        "fn rem_it(a: i32, b: i32) -> i32 { return a % b; }\nfn main() -> i32 { return rem_it(10, 0); }",
        &[],
    );
    assert!(!div0.status.success());
    let stderr = String::from_utf8_lossy(&div0.stderr);
    assert!(stderr.contains("error: division by zero"), "{stderr}");

    let ovf = compile_and_run(
        "rem_rt_ovf",
        "fn rem_it(a: i32, b: i32) -> i32 { return a % b; }\nfn main() -> i32 { let m: i32 = -2147483647 - 1; return rem_it(m, -1); }",
        &[],
    );
    assert!(!ovf.status.success());
    let stderr2 = String::from_utf8_lossy(&ovf.stderr);
    assert!(stderr2.contains("error: arithmetic overflow"), "{stderr2}");
}

#[cfg(feature = "cranelift")]
#[test]
fn rem_cranelift_rejected() {
    let err = compile_expect_err(
        "rem_cl",
        "fn main() -> i32 { return 7 % 3; }",
        &["--backend=cranelift"],
    );
    assert!(err.contains("cranelift") && err.contains("%"), "{err}");
}

#[test]
fn rem_fmt_roundtrip() {
    let src = "fn main()->i32{return (2+10)%4+10%3*2;}";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice);
    assert_eq!(
        once,
        "fn main() -> i32 {\n    return (2 + 10) % 4 + 10 % 3 * 2;\n}\n"
    );
}

// ---------------------------------------------------------------------------
// 2. `break;` and `continue;` inside `while` loops
// ---------------------------------------------------------------------------

#[test]
fn break_and_continue_runtime() {
    let src = r#"
fn test_break() -> i32 {
    let mut i: i32 = 0;
    while i < 10 {
        if i == 5 {
            break;
        }
        i = i + 1;
    }
    return i;
}

fn test_continue() -> i32 {
    let mut i: i32 = 0;
    let mut sum: i32 = 0;
    while i < 10 {
        i = i + 1;
        if i % 2 == 0 {
            continue;
        }
        sum = sum + i;
    }
    return sum;
}

fn test_nested() -> i32 {
    let mut outer: i32 = 0;
    let mut total: i32 = 0;
    while outer < 4 {
        outer = outer + 1;
        let mut inner: i32 = 0;
        while inner < 10 {
            inner = inner + 1;
            if inner == 2 {
                continue;
            }
            if inner == 5 {
                break;
            }
            total = total + inner;
        }
    }
    // Each outer iteration adds 1 + 3 + 4 = 8; 4 * 8 = 32.
    return total;
}

fn main() -> i32 {
    if test_break() != 5 { return 1; }
    if test_continue() != 25 { return 2; }
    if test_nested() != 32 { return 3; }
    return 0;
}
"#;
    let out = compile_and_run("break_continue_ok", src, &[]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn break_and_continue_negative() {
    let err_b = compile_expect_err("break_outside", "fn main() -> i32 { break; return 0; }", &[]);
    assert!(err_b.contains("break"), "{err_b}");

    let err_c = compile_expect_err("cont_outside", "fn main() -> i32 { continue; return 0; }", &[]);
    assert!(err_c.contains("continue"), "{err_c}");

    let err_b_semi = compile_expect_err(
        "break_semi",
        "fn main() -> i32 { while 1 { break } return 0; }",
        &[],
    );
    assert!(err_b_semi.contains("`;`"), "{err_b_semi}");

    let err_c_semi = compile_expect_err(
        "cont_semi",
        "fn main() -> i32 { while 1 { continue } return 0; }",
        &[],
    );
    assert!(err_c_semi.contains("`;`"), "{err_c_semi}");
}

#[cfg(feature = "cranelift")]
#[test]
fn break_and_continue_cranelift_rejected() {
    let err_b = compile_expect_err(
        "break_cl",
        "fn main() -> i32 { while 0 { break; } return 0; }",
        &["--backend=cranelift"],
    );
    assert!(err_b.contains("cranelift") && err_b.contains("break"), "{err_b}");

    let err_c = compile_expect_err(
        "cont_cl",
        "fn main() -> i32 { while 0 { continue; } return 0; }",
        &["--backend=cranelift"],
    );
    assert!(err_c.contains("cranelift") && err_c.contains("continue"), "{err_c}");
}

#[test]
fn break_and_continue_fmt_roundtrip() {
    let src = "fn main()->i32{let mut i:i32=0;while i<5{i=i+1;if i==2{continue;}if i==4{break;}}return i;}";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice);
    assert!(once.contains("continue;\n"), "{once}");
    assert!(once.contains("break;\n"), "{once}");
}

// ---------------------------------------------------------------------------
// 3. CLI argument builtins (`arg_count`, `arg_get`)
// ---------------------------------------------------------------------------

#[test]
fn cli_args_builtins_runtime() {
    let src = r#"
fn main() -> i32 {
    if arg_count() != 4 { return 1; }
    if str_len(arg_get(0)) <= 0 { return 2; }
    if str_eq(arg_get(1), "alpha") != 1 { return 3; }
    if str_eq(arg_get(2), "--flag=1") != 1 { return 4; }
    if str_eq(arg_get(3), "omega") != 1 { return 5; }
    if str_eq(arg_get(-1), "") != 1 { return 6; }
    if str_eq(arg_get(4), "") != 1 { return 7; }
    if str_eq(arg_get(99), "") != 1 { return 8; }
    return 0;
}
"#;
    let out = compile_and_run("cli_args", src, &["alpha", "--flag=1", "omega"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn cli_args_rejected_by_cranelift_and_freestanding() {
    if cfg!(feature = "cranelift") {
        let err_cl_count = compile_expect_err(
            "arg_count_cl",
            "fn main() -> i32 { return arg_count(); }",
            &["--backend=cranelift"],
        );
        assert!(err_cl_count.contains("cranelift"), "{err_cl_count}");

        let err_cl_get = compile_expect_err(
            "arg_get_cl",
            "fn main() -> i32 { return str_len(arg_get(0)); }",
            &["--backend=cranelift"],
        );
        assert!(err_cl_get.contains("cranelift"), "{err_cl_get}");
    }

    let dir = work_dir("arg_fs");
    let input = dir.join("lib.sting");
    let obj = dir.join("lib.obj");
    std::fs::write(&input, "pub fn n() -> i32 { return arg_count(); }\n").unwrap();
    let built = Command::new(sting_bin())
        .arg("obj")
        .arg("--freestanding")
        .arg(&input)
        .arg("-o")
        .arg(&obj)
        .output()
        .expect("run sting obj");
    assert!(!built.status.success(), "freestanding must reject arg_count()");
    assert!(!obj.exists(), "freestanding must not leave an object file");
}

// ---------------------------------------------------------------------------
// 4. `sting --version` / `sting -V`
// ---------------------------------------------------------------------------

#[test]
fn version_flag_prints_version_and_exits_zero() {
    for flag in ["--version", "-V"] {
        let out = Command::new(sting_bin())
            .arg(flag)
            .output()
            .expect("run sting --version");
        assert!(out.status.success(), "{flag} failed");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(stdout.trim(), "sting 1.0.0", "{flag}: {stdout:?}");
    }
}
