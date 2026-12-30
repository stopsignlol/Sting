//! M50: match arms whose body is a function call returning a struct, Result,
//! Option, or user enum. These must lower to typed statements (not C
//! ternaries against integer `0`/mismatched compound types) and evaluate the
//! call's runtime value in let/return/argument/nested positions.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m50-{}-{n}-{tag}", std::process::id()));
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

fn run_ok(tag: &str, src: &str) {
    let out = compile_and_run(tag, src);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: wrong exit code\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

// Repro A: `Err(c) => make(c)` returning a struct.
#[test]
fn struct_call_arm_in_let_return_and_argument_positions() {
    let src = r#"
struct Info {
    v: i32,
}

fn make(c: i32) -> Info {
    return Info { v: c };
}

fn make_pair(c: i32) -> Info {
    return Info { v: c * 2 + 1 };
}

fn get(flag: bool) -> Result<i32, i32> {
    if flag {
        return Result::Ok(5);
    }
    return Result::Err(7);
}

fn to_info(r: Result<i32, i32>) -> Info {
    return match r {
        Result::Ok(v) => make(v),
        Result::Err(c) => make(c),
    };
}

fn info_sum(info: Info) -> i32 {
    return info.v;
}

fn main() -> i32 {
    let info: Info = match get(false) {
        Result::Ok(v) => Info { v: v },
        Result::Err(c) => make(c),
    };
    if info.v != 7 { return 1; }

    let ok: Info = match get(true) {
        Result::Ok(v) => Info { v: v },
        Result::Err(c) => make(c),
    };
    if ok.v != 5 { return 2; }

    let both: Info = match get(false) {
        Result::Ok(v) => make(v + 100),
        Result::Err(c) => make(c + 100),
    };
    if both.v != 107 { return 3; }

    let ret: Info = to_info(get(true));
    if ret.v != 5 { return 4; }

    let ret2: Info = to_info(get(false));
    if ret2.v != 7 { return 5; }

    let alt: Info = match get(true) {
        Ok(v) => make_pair(v),
        Err(c) => make(c),
    };
    if alt.v != 11 { return 6; }

    let alt2: Info = match get(false) {
        Ok(v) => make_pair(v),
        Err(c) => make(c),
    };
    if alt2.v != 7 { return 7; }

    if info_sum(match get(false) {
        Result::Ok(v) => make(v),
        Result::Err(c) => make(c),
    }) != 7 { return 8; }

    let wild: Info = match get(false) {
        Result::Ok(v) => make(v),
        _ => make(99),
    };
    if wild.v != 99 { return 9; }

    return 0;
}
"#;
    run_ok("struct_call_arms", src);
}

// Repro B: `Err(e) => remap(e, overflow, other)` returning Result<i32, i32>.
#[test]
fn result_call_arm_and_nested_match() {
    let src = r#"
fn remap(e: i32, overflow: bool, other: i32) -> Result<i32, i32> {
    if overflow {
        return Result::Err(other);
    }
    return Result::Ok(e + other);
}

fn bump_ok(v: i32) -> Result<i32, i32> {
    return Result::Ok(v * 3);
}

fn unwrap_or(r: Result<i32, i32>, fallback: i32) -> i32 {
    return match r {
        Result::Ok(v) => v,
        Result::Err(_) => fallback,
    };
}

fn err_or(r: Result<i32, i32>, fallback: i32) -> i32 {
    return match r {
        Result::Ok(_) => fallback,
        Result::Err(e) => e,
    };
}

fn remap_src(r: Result<i32, i32>, overflow: bool, other: i32) -> Result<i32, i32> {
    return match r {
        Result::Ok(v) => bump_ok(v),
        Result::Err(e) => remap(e, overflow, other),
    };
}

fn main() -> i32 {
    let src_err: Result<i32, i32> = Result::Err(3);
    let src_ok: Result<i32, i32> = Result::Ok(4);

    let r: Result<i32, i32> = match src_err {
        Result::Ok(v) => bump_ok(v),
        Result::Err(e) => remap(e, false, 10),
    };
    if unwrap_or(r, -1) != 13 { return 1; }

    let r_ok: Result<i32, i32> = match src_ok {
        Result::Ok(v) => bump_ok(v),
        Result::Err(e) => remap(e, false, 10),
    };
    if unwrap_or(r_ok, -1) != 12 { return 2; }

    let r_err: Result<i32, i32> = match src_err {
        Result::Ok(v) => remap(v, false, 1),
        Result::Err(e) => remap(e, true, 99),
    };
    if err_or(r_err, -1) != 99 { return 3; }

    let nested: Result<i32, i32> = match src_err {
        Result::Ok(v) => match remap(v, true, 5) {
            Result::Ok(x) => bump_ok(x),
            Result::Err(e) => remap(e, false, 7),
        },
        Result::Err(e) => match remap(e, false, 2) {
            Result::Ok(x) => bump_ok(x),
            Result::Err(ee) => remap(ee, false, 4),
        },
    };
    if unwrap_or(nested, -1) != 15 { return 4; }

    if unwrap_or(remap_src(src_ok, false, 10), -1) != 12 { return 5; }
    if err_or(remap_src(src_err, true, 42), -1) != 42 { return 6; }

    if unwrap_or(match src_err {
        Result::Ok(v) => bump_ok(v),
        Result::Err(e) => remap(e, false, 20),
    }, -1) != 23 { return 7; }

    return 0;
}
"#;
    run_ok("result_call_arms", src);
}

#[test]
fn option_call_arm_returning_option_and_struct_payload() {
    let src = r#"
struct Pair {
    a: i32,
    b: i32,
}

fn some_pair(x: i32) -> Option<Pair> {
    return Some(Pair { a: x, b: x + 1 });
}

fn none_pair() -> Option<Pair> {
    return None;
}

fn bump(o: Option<i32>, k: i32) -> Option<i32> {
    return match o {
        Some(v) => Some(v + k),
        None => None,
    };
}

fn main() -> i32 {
    let s: Option<i32> = Some(4);
    let n: Option<i32> = None;

    let o1: Option<i32> = match s {
        Some(v) => bump(Some(v), 10),
        None => bump(n, 5),
    };
    let x: i32 = match o1 {
        Some(v) => v,
        None => -1,
    };
    if x != 14 { return 1; }

    let o2: Option<i32> = match n {
        Some(v) => bump(Some(v), 10),
        None => bump(n, 5),
    };
    let y: i32 = match o2 {
        Some(v) => v,
        None => -1,
    };
    if y != -1 { return 2; }

    let p: Option<Pair> = match s {
        Some(v) => some_pair(v),
        None => none_pair(),
    };
    let sum: i32 = match p {
        Some(pair) => pair.a + pair.b,
        None => -1,
    };
    if sum != 9 { return 3; }

    let p2: Option<Pair> = match n {
        Some(v) => some_pair(v),
        None => some_pair(10),
    };
    let sum2: i32 = match p2 {
        Some(pair) => pair.a + pair.b,
        None => -1,
    };
    if sum2 != 21 { return 4; }

    let p3: Option<Pair> = match n {
        Some(v) => some_pair(v),
        None => none_pair(),
    };
    let sum3: i32 = match p3 {
        Some(pair) => pair.a + pair.b,
        None => 100,
    };
    if sum3 != 100 { return 5; }

    return 0;
}
"#;
    run_ok("option_call_arms", src);
}

#[test]
fn user_enum_call_arm_in_return_statement_and_argument() {
    let src = r#"
enum Msg {
    Num(i32),
    Pair { x: i32 },
}

fn make_num(v: i32) -> Msg {
    return Msg::Num(v);
}

fn make_pair(x: i32) -> Msg {
    return Msg::Pair { x: x };
}

fn transform(m: Msg) -> Msg {
    return match m {
        Msg::Num(x) => make_pair(x + 1),
        Msg::Pair { x } => make_num(x * 2),
    };
}

fn msg_value(m: Msg) -> i32 {
    return match m {
        Msg::Num(n) => n,
        Msg::Pair { x } => x,
    };
}

fn main() -> i32 {
    let a: Msg = Msg::Num(4);
    let b: Msg = match a {
        Msg::Num(x) => make_pair(x + 1),
        Msg::Pair { x } => make_num(x * 2),
    };
    let v1: i32 = match b {
        Msg::Num(n) => n,
        Msg::Pair { x } => x * 100,
    };
    if v1 != 500 { return 1; }

    let c: Msg = transform(b);
    if msg_value(c) != 10 { return 2; }

    let d: Msg = transform(c);
    if msg_value(d) != 11 { return 3; }

    if msg_value(match a {
        Msg::Num(x) => make_pair(x),
        Msg::Pair { x } => make_num(x),
    }) != 4 { return 4; }

    match d {
        Msg::Num(n) => make_num(n),
        Msg::Pair { x } => make_pair(x),
    };

    return 0;
}
"#;
    run_ok("enum_call_arms", src);
}
