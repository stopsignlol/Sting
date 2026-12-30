//! M90: `let ... else` desugaring, `sting doc`, and `sting pkg {build,run,test}`.

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m90_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run(tag: &str, src: &str) -> (i32, String) {
    let dir = temp_dir(tag);
    let prog = sting::check_source_in("test.sting", src, Some(&dir)).expect("check failed");
    let c_src = sting::codegen::emit_c(&prog);
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, &c_src).expect("write prog.c");

    let gcc = Command::new("gcc")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function"])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("run gcc");
    assert!(
        gcc.status.success(),
        "gcc failed for {tag}:\n{}\n--- C ---\n{c_src}",
        String::from_utf8_lossy(&gcc.stderr)
    );

    let run = Command::new(&bin_path).output().expect("run binary");
    let code = run.status.code().unwrap_or(-1);
    let err = String::from_utf8_lossy(&run.stderr).to_string();
    let _ = fs::remove_dir_all(&dir);
    (code, err)
}

#[test]
fn let_else_option_result_enum_loop_and_drop() {
    let src = r#"
enum Token {
    Num(i32),
    Eof,
}

fn unwrap_opt(o: Option<i32>) -> i32 {
    let Option::Some(x) = o else {
        return -1;
    };
    return x + 10;
}

fn unwrap_res(r: Result<i32, i32>) -> i32 {
    let Result::Ok(v) = r else {
        return -99;
    };
    return v * 2;
}

fn read_tok(t: Token) -> i32 {
    let Token::Num(n) = t else {
        return 0;
    };
    return n;
}

fn loop_break_continue() -> i32 {
    let mut sum: i32 = 0;
    let mut i: i32 = 0;
    while i < 5 {
        i = i + 1;
        let o: Option<i32> = if i == 3 { Option::None } else { Option::Some(i) };
        let Option::Some(v) = o else {
            continue;
        };
        if v == 5 {
            let Option::None = o else {
                break;
            };
        }
        sum = sum + v;
    }
    return sum;
}

fn check_string_drop() -> i32 {
    let s: String = String::from("hello");
    let o: Option<i32> = Option::Some(s.len());
    let Option::Some(n) = o else {
        return -1;
    };
    return n;
}

fn check_int_pat(x: i32) -> i32 {
    let 7 = x else {
        return 0;
    };
    return 1;
}

fn main() -> i32 {
    if unwrap_opt(Option::Some(5)) != 15 { return 1; }
    if unwrap_opt(Option::None) != -1 { return 2; }
    let ok: Result<i32, i32> = Result::Ok(6);
    let err: Result<i32, i32> = Result::Err(1);
    if unwrap_res(ok) != 12 { return 3; }
    if unwrap_res(err) != -99 { return 4; }
    if read_tok(Token::Num(42)) != 42 { return 5; }
    if read_tok(Token::Eof) != 0 { return 6; }
    if loop_break_continue() != 7 { return 7; }
    if check_string_drop() != 5 { return 8; }
    if check_int_pat(7) != 1 { return 9; }
    if check_int_pat(8) != 0 { return 10; }
    return 0;
}
"#;
    let (code, err) = build_and_run("let_else", src);
    assert_eq!(code, 0, "stderr: {err}");

    // fmt round-trip idempotence (desugars cleanly to canonical match)
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2, "fmt must be idempotent on let ... else");

    // Non-diverging else block must be rejected.
    let non_div = r#"
fn main() -> i32 {
    let o: Option<i32> = Option::Some(1);
    let Option::Some(x) = o else {
        let _y: i32 = 2;
    };
    return x;
}
"#;
    assert!(
        sting::check_source_in("test.sting", non_div, None).is_err(),
        "non-diverging let ... else must fail"
    );
}

#[test]
fn sting_doc_stdout_file_and_error() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let dir = temp_dir("doc");
    let src_path = dir.join("api.sting");
    let out_md = dir.join("api.md");
    let src = r#"
pub copy struct Point {
    x: i32,
    y: i32,
}

pub enum State {
    Idle,
    Active(i32),
}

pub trait Score {
    fn score(self) -> i32;
}

impl Point {
    pub fn sum(self) -> i32 {
        return self.x + self.y;
    }
}

pub fn apply(x: i32, f: fn(i32) -> i32) -> i32 {
    return f(x);
}

pub mod helpers {
    pub fn id(n: i32) -> i32 { return n; }
}
"#;
    fs::write(&src_path, src).unwrap();

    // stdout mode
    let r1 = Command::new(bin)
        .args(["doc", src_path.to_str().unwrap()])
        .output()
        .expect("run sting doc");
    assert!(r1.status.success(), "stderr: {}", String::from_utf8_lossy(&r1.stderr));
    let md1 = String::from_utf8_lossy(&r1.stdout);
    assert!(md1.contains("# `api.sting`"), "{md1}");
    assert!(md1.contains("pub copy struct Point"), "{md1}");
    assert!(md1.contains("pub enum State"), "{md1}");
    assert!(md1.contains("Active(i32)"), "{md1}");
    assert!(md1.contains("pub trait Score"), "{md1}");
    assert!(md1.contains("impl Point"), "{md1}");
    assert!(md1.contains("pub fn sum(self) -> i32"), "{md1}");
    assert!(md1.contains("pub fn apply(x: i32, f: fn(i32) -> i32) -> i32"), "{md1}");
    assert!(md1.contains("pub mod helpers"), "{md1}");
    assert!(md1.contains("pub fn id(n: i32) -> i32"), "{md1}");

    // -o file mode produces byte-identical Markdown
    let r2 = Command::new(bin)
        .args(["doc", src_path.to_str().unwrap(), "-o", out_md.to_str().unwrap()])
        .output()
        .expect("run sting doc -o");
    assert!(r2.status.success());
    let md2 = fs::read_to_string(&out_md).unwrap();
    assert_eq!(md1.as_ref(), md2.as_str());

    // invalid syntax fails cleanly with rc != 0
    let bad_path = dir.join("bad.sting");
    fs::write(&bad_path, "fn broken( {\n").unwrap();
    let r3 = Command::new(bin)
        .args(["doc", bad_path.to_str().unwrap()])
        .output()
        .expect("run sting doc bad");
    assert!(!r3.status.success());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sting_pkg_end_to_end_build_run_test() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let dir = temp_dir("pkg_e2e");
    let d = dir.to_str().unwrap();

    for cmd in [["init", d], ["lock", d], ["verify", d], ["build", d], ["run", d], ["test", d]] {
        let out = Command::new(bin)
            .arg("pkg")
            .args(cmd)
            .output()
            .expect("run sting pkg");
        assert!(
            out.status.success(),
            "sting pkg {:?} failed:\nstdout: {}\nstderr: {}",
            cmd,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Confirm `sting pkg test` propagates non-zero exit code.
    fs::write(dir.join("src/main.sting"), "fn main() -> i32 { return 3; }\n").unwrap();
    let fail_out = Command::new(bin)
        .args(["pkg", "test", d])
        .output()
        .expect("run sting pkg test fail");
    assert_eq!(fail_out.status.code(), Some(3));

    let _ = fs::remove_dir_all(&dir);
}
