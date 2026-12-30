//! M48: Core Language v2 — `bool` (`true`/`false`), `Option<T>`, `Result<T, E>`, and `?`.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m48-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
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
    Command::new(&exe).output().expect("run compiled exe")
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
// 1. First-class `bool`
// ---------------------------------------------------------------------------

#[test]
fn bool_literals_params_returns_control_flow_and_ops() {
    let src = r#"
fn neg(b: bool) -> bool {
    return !b;
}

fn both(a: bool, b: bool) -> bool {
    return a && b;
}

fn either(a: bool, b: bool) -> bool {
    return a || b;
}

fn boom() -> bool {
    let z: i32 = 0;
    let x: i32 = 1 / z;
    if x == 0 {
        return false;
    }
    return true;
}

fn main() -> i32 {
    let t: bool = true;
    let f: bool = false;
    if !t { return 1; }
    if f { return 2; }
    if neg(t) { return 3; }
    if !neg(f) { return 4; }
    if !both(t, t) { return 5; }
    if both(t, f) { return 6; }
    if !either(f, t) { return 7; }
    if either(f, f) { return 8; }
    if !(t == true) { return 9; }
    if t != true { return 10; }
    if !(t != f) { return 11; }
    if f && boom() { return 12; }
    if !(t || boom()) { return 13; }

    let mut run: bool = true;
    let mut count: i32 = 0;
    while run {
        count = count + 1;
        if count == 4 {
            run = false;
        }
    }
    if count != 4 { return 14; }
    return 0;
}
"#;
    let out = compile_and_run("bool_ok", src);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn bool_type_safety_errors() {
    let err1 = compile_expect_err(
        "bool_to_i32",
        "fn main() -> i32 { let x: i32 = true; return x; }",
        &[],
    );
    assert!(err1.contains("expected `i32`, found `bool`"), "{err1}");

    let err2 = compile_expect_err(
        "i32_to_bool",
        "fn main() -> i32 { let b: bool = 0; if b { return 1; } return 0; }",
        &[],
    );
    assert!(err2.contains("expected `bool`, found `i32`"), "{err2}");

    let err3 = compile_expect_err(
        "bool_plus_i32",
        "fn main() -> i32 { let x: i32 = true + 1; return x; }",
        &[],
    );
    assert!(err3.contains("operator `+` requires `i32`"), "{err3}");

    let err4 = compile_expect_err(
        "bool_lt_bool",
        "fn main() -> i32 { let x: i32 = true < false; return x; }",
        &[],
    );
    assert!(err4.contains("operator `<` requires `i32`"), "{err4}");

    let err5 = compile_expect_err(
        "bool_eq_i32",
        "fn main() -> i32 { if true == 1 { return 1; } return 0; }",
        &[],
    );
    assert!(err5.contains("expected `bool`, found `i32`"), "{err5}");
}

#[test]
fn bool_fmt_roundtrip_and_cranelift_reject() {
    let src = "fn flag(x: bool) -> bool {\n    let y: bool = !x && true || false;\n    return y;\n}\n\nfn main() -> i32 {\n    if flag(false) {\n        return 1;\n    }\n    return 0;\n}\n";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice);
    assert_eq!(once, src);

    if cfg!(feature = "cranelift") {
        let err = compile_expect_err("bool_clif", src, &["--backend=cranelift"]);
        assert!(err.contains("cranelift") && err.contains("bool"), "{err}");
    }
}

// ---------------------------------------------------------------------------
// 2. Option<T> + `?`
// ---------------------------------------------------------------------------

#[test]
fn option_match_and_try_propagation() {
    let src = r#"
struct Pair {
    a: i32,
    b: i32,
}

fn find_pos(x: i32) -> Option<i32> {
    if x > 0 {
        return Option::Some(x);
    }
    return Option::None;
}

fn add_pos(a: i32, b: i32) -> Option<i32> {
    let x: i32 = find_pos(a)?;
    let y: i32 = find_pos(b)?;
    return Some(x + y);
}

fn chain(a: i32, b: i32) -> Option<i32> {
    return Some(find_pos(a)? + find_pos(b)?);
}

fn make_pair(x: i32) -> Option<Pair> {
    if x > 0 {
        return Some(Pair { a: x, b: x * 2 });
    }
    return None;
}

fn pair_sum(x: i32) -> Option<i32> {
    let p: Pair = make_pair(x)?;
    return Some(p.a + p.b);
}

fn pair_first_plus_one(x: i32) -> Option<i32> {
    return Some(make_pair(x)?.a + 1);
}

fn unwrap_or(o: Option<i32>, fallback: i32) -> i32 {
    return match o {
        Option::Some(v) => v,
        Option::None => fallback,
    };
}

fn main() -> i32 {
    if unwrap_or(add_pos(3, 4), -1) != 7 { return 1; }
    if unwrap_or(add_pos(-1, 4), -1) != -1 { return 2; }
    if unwrap_or(add_pos(3, 0), -1) != -1 { return 3; }
    if unwrap_or(chain(10, 20), -1) != 30 { return 4; }
    if unwrap_or(chain(10, -5), -1) != -1 { return 5; }
    if unwrap_or(pair_sum(5), -1) != 15 { return 6; }
    if unwrap_or(pair_sum(0), -1) != -1 { return 7; }
    if unwrap_or(pair_first_plus_one(9), -1) != 10 { return 8; }
    if unwrap_or(pair_first_plus_one(-2), -1) != -1 { return 9; }

    let ob: Option<bool> = Some(true);
    let ok: bool = match ob {
        Some(v) => v,
        None => false,
    };
    if !ok { return 10; }
    return 0;
}
"#;
    let out = compile_and_run("option_ok", src);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn option_negative_tests() {
    let err1 = compile_expect_err(
        "opt_non_exhaustive",
        r#"
fn f(x: Option<i32>) -> i32 {
    return match x {
        Option::Some(v) => v,
    };
}
fn main() -> i32 { return f(Some(1)); }
"#,
        &[],
    );
    assert!(err1.contains("non-exhaustive"), "{err1}");
    assert!(err1.contains("None"), "{err1}");

    let err2 = compile_expect_err(
        "opt_try_in_i32_fn",
        r#"
fn f(x: Option<i32>) -> i32 {
    return x?;
}
fn main() -> i32 { return f(Some(1)); }
"#,
        &[],
    );
    assert!(err2.contains("cannot use `?` on `Option`"), "{err2}");

    let err3 = compile_expect_err(
        "opt_none_untyped",
        "fn main() -> i32 { return match None { Some(v) => v, None => 0 }; }",
        &[],
    );
    assert!(err3.contains("cannot infer type of `Option::None`"), "{err3}");

    let err4 = compile_expect_err(
        "opt_missing_arg",
        "fn f(x: Option) -> i32 { return 0; } fn main() -> i32 { return 0; }",
        &[],
    );
    assert!(err4.contains("missing type argument"), "{err4}");
}

#[test]
fn option_fmt_roundtrip_and_cranelift_reject() {
    let src = "fn inc(o: Option<i32>) -> Option<i32> {\n    let v: i32 = o?;\n    return Option::Some(v + 1);\n}\n\nfn main() -> i32 {\n    return match inc(Option::Some(4)) {\n        Option::Some(v) => v,\n        Option::None => 0,\n    };\n}\n";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice);
    assert_eq!(once, src);

    if cfg!(feature = "cranelift") {
        let err = compile_expect_err("opt_clif", src, &["--backend=cranelift"]);
        assert!(err.contains("cranelift") && err.contains("Option"), "{err}");
    }
}

// ---------------------------------------------------------------------------
// 3. Result<T, E> + `?`
// ---------------------------------------------------------------------------

#[test]
fn result_match_try_and_buf_str_payloads() {
    let src = r#"
fn safe_div(a: i32, b: i32) -> Result<i32, str> {
    if b == 0 {
        return Result::Err("div_by_zero");
    }
    return Result::Ok(a / b);
}

fn compute(a: i32, b: i32, c: i32) -> Result<i32, str> {
    let x: i32 = safe_div(a, b)?;
    let y: i32 = safe_div(x, c)?;
    return Ok(y + 1);
}

fn make_buf(n: i32) -> Result<Buf, i32> {
    if n <= 0 {
        return Err(-1);
    }
    let b: Buf = buf_new(n);
    buf_push(b, 65);
    return Ok(b);
}

fn read_first(n: i32) -> Result<i32, i32> {
    let b: Buf = make_buf(n)?;
    let ch: i32 = buf_get(b, 0);
    buf_free(b);
    return Ok(ch);
}

fn main() -> i32 {
    let r1: i32 = match compute(20, 2, 5) {
        Result::Ok(v) => v,
        Result::Err(_) => -1,
    };
    if r1 != 3 { return 1; }

    let e1: str = match compute(20, 0, 5) {
        Ok(_) => "",
        Err(msg) => msg,
    };
    if str_eq(e1, "div_by_zero") != 1 { return 2; }

    let e2: str = match compute(20, 2, 0) {
        Ok(_) => "",
        Err(msg) => msg,
    };
    if str_eq(e2, "div_by_zero") != 1 { return 3; }

    let c1: i32 = match read_first(8) {
        Ok(ch) => ch,
        Err(code) => code,
    };
    if c1 != 65 { return 4; }

    let c2: i32 = match read_first(0) {
        Ok(ch) => ch,
        Err(code) => code,
    };
    if c2 != -1 { return 5; }
    return 0;
}
"#;
    let out = compile_and_run("result_ok", src);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn result_try_inside_short_circuit_and_nested_match() {
    let src = r#"
fn check_pos(x: i32) -> Result<bool, i32> {
    if x < 0 {
        return Err(x);
    }
    if x > 0 {
        return Ok(true);
    }
    return Ok(false);
}

fn both_pos(a: i32, b: i32) -> Result<bool, i32> {
    return Ok(check_pos(a)? && check_pos(b)?);
}

fn main() -> i32 {
    let b1: bool = match both_pos(1, 2) { Ok(v) => v, Err(_) => false };
    if !b1 { return 1; }
    let e1: i32 = match both_pos(-3, 2) { Ok(_) => 0, Err(e) => e };
    if e1 != -3 { return 2; }
    let e2: i32 = match both_pos(0, -9) { Ok(_) => 0, Err(e) => e };
    // short-circuit: check_pos(0) is Ok(false), so check_pos(-9)? must NOT run
    if e2 != 0 { return 3; }
    return 0;
}
"#;
    let out = compile_and_run("result_sc", src);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn result_negative_tests() {
    let err1 = compile_expect_err(
        "res_err_mismatch",
        r#"
fn a() -> Result<i32, str> { return Err("bad"); }
fn b() -> Result<i32, i32> { let x: i32 = a()?; return Ok(x); }
fn main() -> i32 { return 0; }
"#,
        &[],
    );
    assert!(
        err1.contains("cannot use `?` to propagate error type `str` in function returning error type `i32`"),
        "{err1}"
    );

    let err2 = compile_expect_err(
        "res_non_exhaustive",
        r#"
fn f(r: Result<i32, str>) -> i32 {
    return match r {
        Ok(v) => v,
    };
}
fn main() -> i32 { return 0; }
"#,
        &[],
    );
    assert!(err2.contains("non-exhaustive") && err2.contains("Err"), "{err2}");

    let err3 = compile_expect_err(
        "try_on_i32",
        "fn main() -> i32 { let x: i32 = 5; return x?; }",
        &[],
    );
    assert!(err3.contains("cannot apply `?` to `i32`"), "{err3}");

    let err4 = compile_expect_err(
        "res_in_opt_fn",
        r#"
fn a() -> Result<i32, i32> { return Ok(1); }
fn b() -> Option<i32> { let x: i32 = a()?; return Some(x); }
fn main() -> i32 { return 0; }
"#,
        &[],
    );
    assert!(err4.contains("cannot use `?` on `Result`"), "{err4}");
}

#[test]
fn result_fmt_roundtrip_and_cranelift_reject() {
    let src = "fn f(r: Result<i32, str>) -> Result<i32, str> {\n    let v: i32 = r?;\n    return Result::Ok(v + 1);\n}\n\nfn main() -> i32 {\n    return match f(Result::Ok(1)) {\n        Result::Ok(v) => v,\n        Result::Err(_) => 0,\n    };\n}\n";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice);
    assert_eq!(once, src);

    if cfg!(feature = "cranelift") {
        let err = compile_expect_err("res_clif", src, &["--backend=cranelift"]);
        assert!(err.contains("cranelift") && err.contains("Result"), "{err}");
    }
}
