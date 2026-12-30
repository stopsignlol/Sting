//! M84: zero-token-change ergonomics:
//! - `Option::unwrap()` and `Result::unwrap()` (single-eval hoisted ISO C11,
//!   trapping `error: called unwrap on None` / `error: called unwrap on Err`)
//! - Mutable parameters `fn f(mut x: T)` (reusing `TokenKind::Mut`; rejects
//!   `mut self` and `extern "C"` `mut` params; works across C11/Cranelift/freestanding)

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::check_source;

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

fn work_dir(tag: &str) -> WorkDir {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m84-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    WorkDir(d)
}

fn compile_and_run(tag: &str, src: &str, extra_args: &[&str]) -> std::process::Output {
    let work = work_dir(tag);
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

fn assert_runtime_trap(tag: &str, src: &str, needle: &str) {
    let out = compile_and_run(tag, src, &[]);
    assert!(!out.status.success(), "{tag}: expected runtime trap");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(needle),
        "{tag}: expected `{needle}` in stderr, got: {stderr}"
    );
}

#[test]
fn option_and_result_unwrap_ok_and_single_eval() {
    let src = r#"
struct Counter { n: i32 }

fn make_opt(c: &mut Counter, v: i32) -> Option<i32> {
    c.n = c.n + 1;
    Some(v)
}

fn make_res(c: &mut Counter, v: i64) -> Result<i64, i32> {
    c.n = c.n + 1;
    Ok(v)
}

fn unwrap_ref(o: &Option<i32>, r: &Result<i32, i32>) -> i32 {
    o.unwrap() + r.unwrap()
}

fn main() -> i32 {
    let mut c = Counter { n: 0 };
    assert(make_opt(&mut c, 19).unwrap() == 19);
    assert(c.n == 1);
    assert(make_res(&mut c, 10000000000).unwrap() == 10000000000);
    assert(c.n == 2);

    let o: Option<i32> = Some(4);
    let r: Result<i32, i32> = Ok(38);
    assert(unwrap_ref(&o, &r) == 42);

    let none_o: Option<i32> = None;
    let none_sc: bool = none_o.is_none() || (if none_o.unwrap() == 0 { true } else { false });
    assert(none_sc);
    let err_r: Result<i32, i32> = Err(9);
    let err_sc: bool = err_r.is_err() || (if err_r.unwrap() == 0 { true } else { false });
    assert(err_sc);

    let os: Option<String> = Some(String::from("ok"));
    assert(str_eq(os.unwrap().as_str(), "ok"));

    let nested: Option<Result<i32, i32>> = Some(Ok(7));
    assert(nested.unwrap().unwrap() == 7);
    0
}
"#;
    assert_run_ok("unwrap_ok", src);
}

#[test]
fn option_and_result_unwrap_traps() {
    assert_runtime_trap(
        "unwrap_none",
        "fn main() -> i32 { let o: Option<i32> = None; let _x = o.unwrap(); 0 }",
        "error: called unwrap on None",
    );
    assert_runtime_trap(
        "unwrap_err",
        "fn main() -> i32 { let r: Result<i32, i32> = Err(7); let _x = r.unwrap(); 0 }",
        "error: called unwrap on Err",
    );
    assert_runtime_trap(
        "unwrap_none_only",
        "fn main() -> i32 { let o: Option<i32> = None; o.unwrap() }",
        "error: called unwrap on None",
    );
    assert_run_ok(
        "unwrap_only_ok",
        "fn main() -> i32 { let r: Result<i32, i32> = Ok(42); r.unwrap() - 42 }",
    );
}

#[test]
fn mut_params_ok_and_rejections() {
    let src = r#"
copy struct Acc { n: i32 }

impl Acc {
    fn add_twice(&mut self, mut delta: i32) -> i32 {
        delta = delta * 2;
        self.n += delta;
        self.n
    }
}

fn countdown(mut n: i32) -> i32 {
    let mut sum = 0;
    while n > 0 {
        sum += n;
        n -= 1;
    }
    sum
}

fn append_hi(mut s: String) -> String {
    s.push_str("!");
    s
}

fn main() -> i32 {
    assert(countdown(5) == 15);
    let mut a = Acc { n: 10 };
    assert(a.add_twice(3) == 16);
    assert(str_eq(append_hi(String::from("hi")).as_str(), "hi!"));
    let t = String::from("a");
    let u = append_hi(t);
    assert(str_eq(u.as_str(), "a!"));
    0
}
"#;
    assert_run_ok("mut_params_ok", src);
    let f1 = sting::fmt::format_source("m84.sting", src, None).expect("fmt1");
    assert!(f1.contains("mut delta: i32") && f1.contains("mut n: i32") && f1.contains("mut s: String"), "{f1}");
    let f2 = sting::fmt::format_source("m84.sting", &f1, None).expect("fmt2");
    assert_eq!(f1, f2);

    if cfg!(feature = "cranelift") {
        let cr_src = "fn countdown(mut n: i32) -> i32 { let mut s = 0; while n > 0 { s = s + n; n = n - 1; } return s; }\nfn main() -> i32 { return countdown(5) - 15; }\n";
        let cr_out = compile_and_run("mut_params_cranelift", cr_src, &["--backend=cranelift"]);
        assert_eq!(cr_out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&cr_out.stderr));
    }

    let e_immut = check_source(
        "m84_immut_param.sting",
        "fn f(x: i32) -> i32 { x = x + 1; x } fn main() -> i32 { f(1) }",
    )
    .expect_err("immutable param must fail");
    assert!(e_immut.message.contains("immutable"), "{}", e_immut.message);

    let e_mut_self = check_source(
        "m84_mut_self.sting",
        "struct S { x: i32 } impl S { fn f(mut self) -> i32 { self.x } } fn main() -> i32 { 0 }",
    )
    .expect_err("mut self must fail");
    assert!(e_mut_self.message.contains("`mut self`"), "{}", e_mut_self.message);

    let e_extern = check_source(
        "m84_extern_mut.sting",
        "extern \"C\" fn c_fn(mut x: i32) -> i32; fn main() -> i32 { 0 }",
    )
    .expect_err("extern mut param must fail");
    assert!(e_extern.message.contains("`mut` parameters"), "{}", e_extern.message);

    let e_arg = check_source(
        "m84_unwrap_arg.sting",
        "fn main() -> i32 { let o: Option<i32> = Some(1); o.unwrap(0) }",
    )
    .expect_err("unwrap with arg must fail");
    assert!(e_arg.message.contains("no arguments"), "{}", e_arg.message);

    let e_rarg = check_source(
        "m84_res_unwrap_arg.sting",
        "fn main() -> i32 { let r: Result<i32, i32> = Ok(1); r.unwrap(0) }",
    )
    .expect_err("Result::unwrap with arg must fail");
    assert!(e_rarg.message.contains("no arguments"), "{}", e_rarg.message);

    let work = work_dir("fs_mut_param");
    let src_p = work.0.join("lib.sting");
    let obj_p = work.0.join("lib.obj");
    std::fs::write(&src_p, "pub fn inc(mut x: i32) -> i32 { x = x + 1; return x; }\n").unwrap();
    let fs = Command::new(sting_bin())
        .args(["obj", "--freestanding"])
        .arg(&src_p)
        .arg("-o")
        .arg(&obj_p)
        .output()
        .expect("run sting obj");
    assert!(fs.status.success(), "stderr: {}", String::from_utf8_lossy(&fs.stderr));
}

#[test]
fn submodule_local_assoc_fn_resolves_and_keeps_privacy() {
    let ok_src = r#"
mod inner {
    struct State { n: i32 }
    impl State {
        fn new(n: i32) -> State { State { n } }
        fn get(&self) -> i32 { self.n }
    }
    pub fn run(x: i32) -> i32 {
        let s = State::new(x);
        s.get()
    }
}
fn main() -> i32 {
    inner::run(42) - 42
}
"#;
    assert_run_ok("submod_assoc_ok", ok_src);

    let priv_src = r#"
mod inner {
    pub struct State { n: i32 }
    impl State {
        fn new(n: i32) -> State { State { n } }
    }
}
fn main() -> i32 {
    let _s = inner::State::new(1);
    0
}
"#;
    let err = check_source("m84_submod_priv.sting", priv_src).expect_err("private assoc fn must fail");
    assert!(err.message.contains("private"), "{}", err.message);
}
