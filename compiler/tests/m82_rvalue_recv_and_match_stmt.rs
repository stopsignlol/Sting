//! Regression tests for bugs discovered during the 2026-12-24 autonomous GPU sprint:
//! 1. Calling `&self` / `&mut self` methods directly on non-lvalue receivers
//!    (function returns, struct literals, etc.) previously emitted `&(rvalue)`
//!    in C11, failing GCC with `lvalue required as unary '&' operand`.
//! 2. Statement-position `match` expressions inside blocks/loops previously
//!    required a trailing semicolon (`};`).

use std::process::Command;

fn compile_and_run(name: &str, src: &str) -> (i32, String, String) {
    let dir = std::env::temp_dir().join(format!("sting-m82-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src_path = dir.join(format!("{name}.sting"));
    let exe_path = dir.join(if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    });
    std::fs::write(&src_path, src).unwrap();
    let sting_bin = env!("CARGO_BIN_EXE_sting");
    let build = Command::new(sting_bin)
        .args([src_path.to_str().unwrap(), "-o", exe_path.to_str().unwrap()])
        .output()
        .expect("run sting");
    if !build.status.success() {
        let stderr = String::from_utf8_lossy(&build.stderr).to_string();
        let stdout = String::from_utf8_lossy(&build.stdout).to_string();
        let _ = std::fs::remove_dir_all(&dir);
        return (build.status.code().unwrap_or(1), stdout, stderr);
    }
    let run = Command::new(&exe_path).output().expect("run binary");
    let code = run.status.code().unwrap_or(1);
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    (code, stdout, stderr)
}

#[test]
fn rvalue_borrow_self_receiver_hoists_cleanly() {
    let src = r#"
copy struct Pair { a: i64, b: i64 }

impl Pair {
    fn new(a: i64, b: i64) -> Self { Self { a, b } }
    fn add(&self, o: Pair) -> Pair { Pair { a: self.a + o.a, b: self.b + o.b } }
    fn sum(&self) -> i64 { self.a + self.b }
}

fn make_pair(x: i64) -> Pair { Pair::new(x, x * 2) }
fn make_str() -> String { String::from("ok") }
fn make_vec() -> Vec<i32> {
    let mut v: Vec<i32> = Vec::new();
    v.push(10);
    v.push(20);
    v
}

fn main() -> i32 {
    assert(Pair::new(3, 4).sum() == 7);
    assert(make_pair(5).add(Pair::new(1, 2)).sum() == 18);
    assert(str_eq(make_str().as_str(), "ok"));
    assert(make_vec().len() == 2);
    print_str("M82_RVALUE_OK\n");
    0
}
"#;
    let (code, stdout, stderr) = compile_and_run("rvalue_recv", src);
    assert_eq!(code, 0, "stderr:\n{stderr}");
    assert!(stdout.contains("M82_RVALUE_OK"), "stdout:\n{stdout}");
}

#[test]
fn match_stmt_allows_omitted_semicolon() {
    let src = r#"
enum Op { Inc, Dec, AddTwo }

fn eval_all() -> i32 {
    let mut acc = 0;
    let mut i = 0;
    while i < 3 {
        let op = if i == 0 { Op::Inc } else if i == 1 { Op::AddTwo } else { Op::Dec };
        match op {
            Op::Inc => { acc += 1; }
            Op::AddTwo => { acc += 2; }
            Op::Dec => { acc -= 1; }
        }
        i += 1;
    }
    match Op::AddTwo {
        Op::Inc => acc + 1,
        Op::AddTwo => acc + 10,
        Op::Dec => acc - 1,
    }
}

fn main() -> i32 {
    assert(eval_all() == 12);
    print_str("M82_MATCH_STMT_OK\n");
    0
}
"#;
    let (code, stdout, stderr) = compile_and_run("match_stmt", src);
    assert_eq!(code, 0, "stderr:\n{stderr}");
    assert!(stdout.contains("M82_MATCH_STMT_OK"), "stdout:\n{stdout}");
}

#[test]
fn indexed_mut_self_receiver_mutates_in_place() {
    let src = r#"
copy struct Counter { n: i32 }

impl Counter {
    fn new(n: i32) -> Self { Self { n } }
    fn inc(&mut self) -> () { self.n += 1; }
    fn get(&self) -> i32 { self.n }
}

fn make_pair(x: i64) -> Counter { Counter::new(x as i32) }

fn main() -> i32 {
    let mut v: Vec<String> = Vec::new();
    v.push(String::from("ab"));
    v[0].push_str("cd");
    assert(str_eq(v[0].as_str(), "abcd"));

    let mut arr: [Counter; 2] = [Counter::new(10), Counter::new(20)];
    arr[0].inc();
    arr[0].inc();
    assert(arr[0].get() == 12);
    assert(arr[1].get() == 20);

    let mut hits = 0;
    while make_pair(3).get() == 3 && hits < 2 {
        hits += 1;
    }
    assert(hits == 2);
    if make_pair(7).get() == 7 {
        print_str("M82_INDEX_MUT_OK\n");
    }
    0
}
"#;
    let (code, stdout, stderr) = compile_and_run("index_mut_recv", src);
    assert_eq!(code, 0, "stderr:\n{stderr}");
    assert!(stdout.contains("M82_INDEX_MUT_OK"), "stdout:\n{stdout}");
}

#[test]
fn match_stmt_fmt_roundtrip() {
    let src = r#"
enum Op { A, B }
fn main() -> i32 {
    let mut x = 0;
    match Op::A {
        Op::A => { x = 1; }
        Op::B => { x = 2; }
    }
    x - 1
}
"#;
    let f1 = sting::fmt::format_source("m82_fmt.sting", src, None).expect("fmt1");
    let f2 = sting::fmt::format_source("m82_fmt.sting", &f1, None).expect("fmt2");
    assert_eq!(f1, f2);
}
