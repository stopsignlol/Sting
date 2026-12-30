//! M86: `if let` and `while let` desugared in `parse.rs` onto existing `match`
//! and `while true { match ... { pat => { ... }, _ => { break; } } }`:
//! - Zero token-tag, AST, checker, codegen, or Cranelift changes.
//! - Reuses `match` pattern semantics (`Some`/`None`, `Ok`/`Err`, enum variants,
//!   integer literals, `_`, single-eval scrutinee, borrow/move checks, auto-Drop).
//! - Irrefutable / duplicate-covering patterns (e.g. `if let _ = ...`) are
//!   rejected via `match`'s unreachable-pattern diagnostic.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::{check_source, fmt};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

struct WorkDir(PathBuf);

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn compile_and_run(tag: &str, src: &str, extra_args: &[&str]) -> std::process::Output {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m86-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let work = WorkDir(d);
    let input = work.0.join("main.sting");
    let exe = work.0.join(if cfg!(windows) { "main.exe" } else { "main" });
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .args(extra_args)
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

fn assert_run_ok(tag: &str, src: &str) {
    let out = compile_and_run(tag, src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: wrong exit\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn if_let_while_let_all_forms_and_control_flow() {
    let src = r#"
enum Msg {
    Num(i32),
    Pair { a: i32, b: i32 },
    Stop,
}

struct Counter { n: i32 }

fn next_opt(c: &mut Counter, v: i32) -> Option<i32> {
    c.n += 1;
    if v >= 0 { Some(v) } else { None }
}

fn pick_expr(r: Result<i32, i32>, o: Option<i32>, flag: bool) -> i32 {
    if let Ok(x) = r {
        x + 10
    } else if let Some(y) = o {
        y * 2
    } else if flag {
        99
    } else {
        -1
    }
}

fn main() -> i32 {
    let mut c = Counter { n: 0 };
    let mut acc = 0;
    if let Some(x) = next_opt(&mut c, 5) {
        acc += x;
    }
    assert(c.n == 1);
    assert(acc == 5);

    if let Some(x) = next_opt(&mut c, -1) {
        acc += x;
    } else {
        acc += 100;
    }
    assert(c.n == 2);
    assert(acc == 105);

    let r1: Result<i32, i32> = Ok(7);
    let r2: Result<i32, i32> = Err(1);
    let o1: Option<i32> = Some(4);
    let o2: Option<i32> = None;
    assert(pick_expr(r1, o2, false) == 17);
    assert(pick_expr(r2, o1, false) == 8);
    assert(pick_expr(r2, o2, true) == 99);
    assert(pick_expr(r2, o2, false) == -1);

    let chosen = if let Ok(v) = r1 { let t = v * 3; t } else { 0 };
    assert(chosen == 21);

    let m = Msg::Pair { a: 3, b: 9 };
    let mut psum = 0;
    if let Msg::Pair { a, b } = m {
        psum = a + b;
    }
    assert(psum == 12);

    let mut is_seven = 0;
    if let 7 = 7 {
        is_seven = 1;
    }
    assert(is_seven == 1);

    let mut v = Vec::new::<i32>();
    v.push(1);
    v.push(2);
    v.push(3);
    v.push(4);
    v.push(5);
    let mut sum = 0;
    while let Some(x) = v.pop() {
        if x == 4 {
            continue;
        }
        sum += x;
        if x == 2 {
            break;
        }
    }
    assert(sum == 10);
    assert(v.len() == 1);

    let mut i = 0;
    while i < 100 {
        let mut s_opt: Option<String> = Some(String::from("ok"));
        if let Some(s) = s_opt {
            assert(str_eq(s.as_str(), "ok"));
        }
        i += 1;
    }

    let mut dcount = 0;
    let mut v2 = Vec::new::<i32>();
    v2.push(10);
    v2.push(20);
    while let Some(x) = v2.pop() {
        defer { dcount += 1; }
        assert(x > 0);
        if x == 10 {
            break;
        }
    }
    assert(dcount == 2);
    0
}
"#;
    assert_run_ok("if_while_let_ok", src);
    let f1 = fmt::format_source("m86.sting", src, None).expect("fmt1");
    let f2 = fmt::format_source("m86.sting", &f1, None).expect("fmt2");
    assert_eq!(f1, f2);
}

#[test]
fn if_let_else_if_return_and_while_let_try_drop() {
    let src = r#"
fn early_ret1(o: Option<i32>, b: bool) -> i32 {
    let x = if let Some(v) = o {
        v
    } else if b {
        return 99;
    } else {
        42
    };
    x + 1
}

fn early_ret2(o: Option<i32>, b1: bool, b2: bool) -> i32 {
    let x = if let Some(v) = o {
        v
    } else if b1 {
        10
    } else if b2 {
        return 77;
    } else {
        42
    };
    x + 1
}

fn pop_one(v: &mut Vec<String>) -> Result<Option<String>, i32> {
    Ok(v.pop())
}

fn drain_try() -> Result<i32, i32> {
    let mut v = Vec::new::<String>();
    v.push(String::from("aa"));
    v.push(String::from("bbb"));
    let mut total = 0;
    while let Some(s) = pop_one(&mut v)? {
        total += s.len();
    }
    Ok(total)
}

fn main() -> i32 {
    assert(early_ret1(None, true) == 99);
    assert(early_ret1(None, false) == 43);
    assert(early_ret1(Some(5), true) == 6);
    assert(early_ret2(None, false, true) == 77);
    assert(early_ret2(None, true, true) == 11);
    assert(early_ret2(None, false, false) == 43);
    assert(drain_try().unwrap() == 5);
    0
}
"#;
    assert_run_ok("if_let_ret_try", src);
}

#[test]
fn if_let_while_let_rejections() {
    let e_no_else_chain = check_source(
        "m86_expr_no_else_chain.sting",
        "fn main() -> i32 { let o: Option<i32> = Some(1); let b = true; let _x = if let Some(v) = o { print_i32(v); } else if b { print_i32(1); }; 0 }",
    )
    .expect_err("if let ... else if expr without final else must fail");
    assert!(e_no_else_chain.message.contains("else"), "{}", e_no_else_chain.message);
    let e_no_else_expr = check_source(
        "m86_expr_no_else.sting",
        "fn main() -> i32 { let o: Option<i32> = Some(1); let _x = if let Some(v) = o { v }; 0 }",
    )
    .expect_err("if let expr without else must fail");
    assert!(e_no_else_expr.message.contains("else"), "{}", e_no_else_expr.message);

    let e_tail_no_else = check_source(
        "m86_tail_no_else.sting",
        "fn f(o: Option<i32>) -> i32 { if let Some(v) = o { v } } fn main() -> i32 { f(Some(1)) }",
    )
    .expect_err("tail if let without else must fail");
    assert!(e_tail_no_else.message.contains("else"), "{}", e_tail_no_else.message);

    let e_wild = check_source(
        "m86_wild.sting",
        "fn main() -> i32 { if let _ = 1 { return 0; } 1 }",
    )
    .expect_err("irrefutable if let _ must fail");
    assert!(e_wild.message.contains("unreachable"), "{}", e_wild.message);

    let e_mismatch = check_source(
        "m86_mismatch.sting",
        "fn main() -> i32 { let o: Option<i32> = Some(1); if let Ok(v) = o { return v; } 0 }",
    )
    .expect_err("mismatched pattern must fail");
    assert!(!e_mismatch.message.is_empty());

    let e_arm_ty = check_source(
        "m86_arm_ty.sting",
        "fn main() -> i32 { let o: Option<i32> = Some(1); let _x = if let Some(v) = o { v } else { \"bad\" }; 0 }",
    )
    .expect_err("mismatched else type must fail");
    assert!(e_arm_ty.message.contains("expected"), "{}", e_arm_ty.message);
}

#[test]
fn if_while_let_backend_rejections() {
    let work = std::env::temp_dir().join(format!("sting-m86-be-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let src_p = work.join("main.sting");
    let exe_p = work.join("main.exe");
    let obj_p = work.join("lib.obj");
    std::fs::write(
        &src_p,
        "fn main() -> i32 { let o: Option<i32> = Some(1); if let Some(v) = o { return v; } 0 }\n",
    )
    .unwrap();
    if cfg!(feature = "cranelift") {
        let cl = Command::new(sting_bin())
            .args(["--backend=cranelift"])
            .arg(&src_p)
            .arg("-o")
            .arg(&exe_p)
            .output()
            .expect("run cl");
        assert!(!cl.status.success());
        assert!(String::from_utf8_lossy(&cl.stderr).contains("cranelift backend does not yet support"));
    }

    std::fs::write(
        &src_p,
        "pub fn f(x: i32) -> i32 { if let 1 = x { return 1; } return 0; }\n",
    )
    .unwrap();
    let fs = Command::new(sting_bin())
        .args(["obj", "--freestanding"])
        .arg(&src_p)
        .arg("-o")
        .arg(&obj_p)
        .output()
        .expect("run fs");
    assert!(!fs.status.success());
    assert!(String::from_utf8_lossy(&fs.stderr).contains("freestanding object"));
    let _ = std::fs::remove_dir_all(&work);
}
