//! M83: high-leverage stdlib builtins and `Vec::remove`:
//! - `str_slice(s: str, start: i32, len: i32) -> String` (checked, overflow-free bounds)
//! - `buf_to_str(b: Buf, start: i32, len: i32) -> String` (checked handle & bounds, NUL-terminated)
//! - `i64_abs(x: i64) -> i64` (single-eval, traps `error: arithmetic overflow` on `INT64_MIN`)
//! - `Vec::remove(i: i32) -> T` (mutable receiver, checked bounds, shifts left, preserves cap)
//! - Explicit Cranelift & `--freestanding` rejection, type checks, and `fmt` round-trip.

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

fn work_dir(tag: &str) -> WorkDir {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m83-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    WorkDir(d)
}

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
    let work = work_dir(tag);
    let input = work.0.join("main.sting");
    let exe = work.0.join(if cfg!(windows) { "main.exe" } else { "main" });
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
    let work = work_dir(tag);
    let input = work.0.join("main.sting");
    let out = work.0.join(if extra_args.iter().any(|a| *a == "obj") {
        "lib.obj"
    } else if cfg!(windows) {
        "main.exe"
    } else {
        "main"
    });
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .args(extra_args)
        .arg(&input)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("run sting");
    assert!(!built.status.success(), "{tag}: expected compile failure");
    assert!(!out.exists(), "{tag}: must not emit output on failure");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

fn assert_run_ok(tag: &str, src: &str) {
    let out = compile_and_run(tag, src);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: wrong exit\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn assert_runtime_trap(tag: &str, src: &str, needle: &str) {
    let out = compile_and_run(tag, src);
    assert!(!out.status.success(), "{tag}: expected runtime trap");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(needle),
        "{tag}: expected `{needle}` in stderr, got: {stderr}"
    );
}

#[test]
fn str_slice_and_buf_to_str_ok() {
    let src = r#"
fn main() -> i32 {
    let s1 = str_slice("hello world", 0, 5);
    assert(str_eq(s1.as_str(), "hello"));
    assert(s1.len() == 5);

    let s2 = str_slice("hello world", 6, 5);
    assert(str_eq(s2.as_str(), "world"));

    let empty_mid = str_slice("abc", 3, 0);
    assert(empty_mid.len() == 0);
    assert(str_eq(empty_mid.as_str(), ""));

    let empty_src = str_slice("", 0, 0);
    assert(empty_src.is_empty());
    assert(str_eq(empty_src.as_str(), ""));

    assert(str_eq(str_slice("abcdef", 2, 3).as_str(), "cde"));

    let b = buf_new(16);
    assert(b.push(65) == 0);
    assert(b.push(0) == 0);
    assert(b.push(66) == 0);
    assert(b.push(67) == 0);
    let bs = buf_to_str(b, 0, 4);
    assert(bs.len() == 4);
    assert(str_eq(buf_to_str(b, 2, 2).as_str(), "BC"));
    assert(str_eq(buf_to_str(b, 4, 0).as_str(), ""));
    assert(b.len() == 4);
    assert(b.free() == 0);

    let z = buf_new(0);
    assert(str_eq(buf_to_str(z, 0, 0).as_str(), ""));
    assert(z.free() == 0);

    let mut i = 0;
    while i < 100 {
        let tmp = str_slice("repeat-slice-check", 7, 5);
        assert(str_eq(tmp.as_str(), "slice"));
        i += 1;
    }
    0
}
"#;
    assert_run_ok("str_buf_slice_ok", src);
    let f1 = fmt::format_source("m83.sting", src, None).expect("fmt1");
    let f2 = fmt::format_source("m83.sting", &f1, None).expect("fmt2");
    assert_eq!(f1, f2);
}

#[test]
fn str_slice_only_program_links_cleanly() {
    assert_run_ok(
        "str_slice_only",
        "fn main() -> i32 { let s = str_slice(\"xyz\", 1, 1); if s.len() == 1 { return 0; } return 1; }",
    );
}

#[test]
fn buf_to_str_only_program_links_cleanly() {
    assert_run_ok(
        "buf_to_str_only",
        "fn main() -> i32 { let b = buf_new(4); buf_to_str(b, 0, 0); 0 }",
    );
}

#[test]
fn str_slice_and_buf_to_str_traps() {
    assert_runtime_trap(
        "str_neg_start",
        "fn main() -> i32 { let _s = str_slice(\"abc\", -1, 1); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "str_neg_len",
        "fn main() -> i32 { let _s = str_slice(\"abc\", 0, -1); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "str_oob_end",
        "fn main() -> i32 { let _s = str_slice(\"abc\", 2, 2); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "str_overflow_add",
        "fn main() -> i32 { let _s = str_slice(\"abc\", 2, 2147483647); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "str_min_start",
        "fn main() -> i32 { let m: i32 = -2147483647 - 1; let _s = str_slice(\"abc\", m, 0); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "buf_oob",
        "fn main() -> i32 { let b = buf_new(4); buf_push(b, 65); let _s = buf_to_str(b, 0, 2); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "buf_overflow_add",
        "fn main() -> i32 { let b = buf_new(4); buf_push(b, 65); let _s = buf_to_str(b, 1, 2147483647); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "buf_freed_handle",
        "fn main() -> i32 { let b = buf_new(4); buf_free(b); let _s = buf_to_str(b, 0, 0); 0 }",
        "error: invalid buffer handle",
    );
}

#[test]
fn i64_abs_ok_single_eval_and_min_trap() {
    let src = r#"
struct Counter { n: i32 }

fn bump(c: &mut Counter, x: i64) -> i64 {
    c.n = c.n + 1;
    x
}

fn main() -> i32 {
    let mut calls = Counter { n: 0 };
    assert(i64_abs(bump(&mut calls, -77)) == 77);
    assert(calls.n == 1);
    assert(i64_abs(0 as i64) == 0);
    assert(i64_abs(42 as i64) == 42);
    assert(i64_abs(-42 as i64) == 42);
    let max_v: i64 = 9223372036854775807;
    assert(i64_abs(max_v) == max_v);
    assert(i64_abs(-max_v) == max_v);
    0
}
"#;
    assert_run_ok("i64_abs_ok", src);
    assert_runtime_trap(
        "i64_abs_min",
        "fn main() -> i32 { let m: i64 = -9223372036854775808; let _a = i64_abs(m); 0 }",
        "error: arithmetic overflow",
    );
}

#[test]
fn vec_remove_ok_and_traps() {
    let src = r#"
struct Counter { n: i32 }

fn bump_idx(c: &mut Counter, i: i32) -> i32 {
    c.n = c.n + 1;
    i
}

fn main() -> i32 {
    let mut v = Vec::new::<i32>();
    v.push(10);
    v.push(20);
    v.push(30);
    v.push(40);
    let mut calls = Counter { n: 0 };
    assert(v.remove(bump_idx(&mut calls, 1)) == 20);
    assert(calls.n == 1);
    assert(v.len() == 3);
    assert(v[0] == 10);
    assert(v[1] == 30);
    assert(v[2] == 40);
    assert(v.remove(2) == 40);
    assert(v.remove(0) == 10);
    assert(v.remove(0) == 30);
    assert(v.is_empty());

    let mut vs = Vec::new::<String>();
    vs.push(String::from("one"));
    vs.push(String::from("two"));
    let got = vs.remove(0);
    assert(str_eq(got.as_str(), "one"));
    assert(vs.len() == 1);
    assert(str_eq(vs[0].as_str(), "two"));
    0
}
"#;
    assert_run_ok("vec_remove_ok", src);
    let f1 = fmt::format_source("m83_vr.sting", src, None).expect("fmt1");
    let f2 = fmt::format_source("m83_vr.sting", &f1, None).expect("fmt2");
    assert_eq!(f1, f2);

    assert_runtime_trap(
        "vec_remove_empty",
        "fn main() -> i32 { let mut v = Vec::new::<i32>(); let _x = v.remove(0); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "vec_remove_neg",
        "fn main() -> i32 { let mut v = Vec::new::<i32>(); v.push(1); let _x = v.remove(-1); 0 }",
        "error: index out of bounds",
    );
    assert_runtime_trap(
        "vec_remove_oob",
        "fn main() -> i32 { let mut v = Vec::new::<i32>(); v.push(1); let _x = v.remove(1); 0 }",
        "error: index out of bounds",
    );
}

#[test]
fn m83_checker_cranelift_and_freestanding_rejections() {
    let immut_v = "fn main() -> i32 { let v = Vec::new::<i32>(); let _x = v.remove(0); 0 }";
    let e1 = check_source("m83_immut.sting", immut_v).expect_err("must reject");
    assert!(e1.message.contains("immutable"), "{}", e1.message);

    let shared_v = "fn f(v: &Vec<i32>) -> i32 { v.remove(0) } fn main() -> i32 { 0 }";
    let e2 = check_source("m83_shared.sting", shared_v).expect_err("must reject");
    assert!(e2.message.contains("shared reference"), "{}", e2.message);

    let bad_arg = "fn main() -> i32 { let mut v = Vec::new::<i32>(); v.push(1); let _x = v.remove(0 as i64); 0 }";
    let e3 = check_source("m83_bad_arg.sting", bad_arg).expect_err("must reject");
    assert!(e3.message.contains("expected `i32`"), "{}", e3.message);

    if cfg!(feature = "cranelift") {
        let cl_cases: &[(&str, &str)] = &[
            ("cl_str_slice", "fn main() -> i32 { let _s = str_slice(\"ab\", 0, 1); 0 }"),
            ("cl_buf_to_str", "fn main() -> i32 { let b = buf_new(4); let _s = buf_to_str(b, 0, 0); 0 }"),
            ("cl_i64_abs", "fn main() -> i32 { let _x = i64_abs(-1); 0 }"),
            ("cl_vec_remove", "fn main() -> i32 { let mut v = Vec::new::<i32>(); v.push(1); let _x = v.remove(0); 0 }"),
        ];
        for (tag, src) in cl_cases {
            let err = compile_expect_err(tag, src, &["--backend=cranelift"]);
            assert!(err.contains("cranelift backend does not yet support"), "{tag}: {err}");
        }
    }

    let fs_cases: &[(&str, &str)] = &[
        ("fs_i64_abs", "pub fn f(x: i64) -> i64 { return i64_abs(x); }"),
        ("fs_str_slice", "pub fn f() -> i32 { let _s = str_slice(\"a\", 0, 0); return 0; }"),
        ("fs_buf_to_str", "pub fn f() -> i32 { let b = buf_new(4); let _s = buf_to_str(b, 0, 0); return 0; }"),
        ("fs_vec_remove", "pub fn f() -> i32 { let mut v = Vec::new::<i32>(); v.push(1); return v.remove(0); }"),
    ];
    for (tag, src) in fs_cases {
        let err = compile_expect_err(tag, src, &["obj", "--freestanding"]);
        assert!(err.contains("freestanding object"), "{tag}: {err}");
    }
}

#[test]
fn unit_match_arm_bare_assert_and_void_calls() {
    let src = r#"
fn main() -> i32 {
    let mut v = Vec::new::<i32>();
    let ok_r: Result<i32, i32> = Ok(42);
    match ok_r {
        Ok(x) => assert(x == 42),
        Err(_) => assert(false),
    }
    let none_o: Option<i32> = None;
    match none_o {
        Some(_) => assert(false),
        None => v.push(7),
    }
    assert(v.len() == 1);
    assert(v[0] == 7);
    let _u: () = match ok_r {
        Ok(x) => { assert(x == 42); },
        Err(_) => (),
    };
    0
}
"#;
    assert_run_ok("unit_match_void_arms", src);
}
