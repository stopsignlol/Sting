//! M93: Zero-alloc collection pipelines (`Vec::{map, filter, fold, any, all, for_each}`)
//! and `Secret<T>` sensitive data type (non-Copy, anti-leak, volatile zeroing).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m93_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check(src: &str) -> Result<sting::ast::Program, String> {
    sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())
}

fn build_and_run(tag: &str, src: &str) -> (i32, String, String) {
    let dir = temp_dir(tag);
    let prog = sting::check_source_in("test.sting", src, Some(&dir)).expect("check failed");
    let c_src = sting::codegen::emit_c(&prog);
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, &c_src).expect("write prog.c");

    let gcc = Command::new("gcc")
        .args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function"])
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
    (code, c_src, err)
}

#[test]
fn vec_pipelines_chained_capturing_and_short_circuit() {
    let src = r#"
fn main() -> i32 {
    let mut v: Vec<i32> = Vec::new();
    v.push(-2);
    v.push(1);
    v.push(2);
    v.push(3);
    v.push(4);

    // Chained filter -> map -> fold with contextual param inference and capturing closure.
    let offset: i32 = 10;
    let total: i32 = v
        .filter(|x| x > 0)
        .map(|x| x * 2 + offset)
        .fold(0, |acc, x| acc + x);
    // Positives: 1, 2, 3, 4 -> mapped: 12, 14, 16, 18 -> sum: 60
    if total != 60 { return 1; }

    // `any` and `all` return bool (and support closures).
    let has_big: bool = v.any(|x| x == 4);
    if !has_big { return 2; }
    let has_hundred: bool = v.any(|x| x == 100);
    if has_hundred { return 3; }
    let all_pos: bool = v.all(|x| x > 0);
    if all_pos { return 4; }
    let all_small: bool = v.all(|x| x < 10);
    if !all_small { return 5; }

    // `for_each` executes callback for each element.
    v.for_each(|x| {
        if x == 999 { return; }
        return;
    });

    // Passing a `fn` variable value.
    let dbl: fn(i32) -> i32 = |x| x * 2;
    let s2: i32 = v.filter(|x| x > 2).map(dbl).fold(0, |a, b| a + b);
    // 3, 4 -> 6, 8 -> 14
    if s2 != 14 { return 7; }

    // `map` changing element type `i32 -> i64`.
    let sum64: i64 = v.filter(|x| x > 0).map(|x| x as i64).fold(0 as i64, |a, b| a + b);
    if sum64 != 10 as i64 { return 8; }

    return 0;
}
"#;
    let (code, _c, err) = build_and_run("vec_pipe", src);
    assert_eq!(code, 0, "stderr: {err}");

    // Pure `needs()` allows pure collection pipelines.
    let pure_ok = r#"
fn calc(v: &Vec<i32>) -> i32 needs() {
    return v.filter(|x| x > 0).map(|x| x * 2).fold(0, |a, b| a + b);
}
fn main() -> i32 {
    let mut v: Vec<i32> = Vec::new();
    v.push(3);
    return calc(&v);
}
"#;
    assert!(check(pure_ok).is_ok());

    // `needs()` rejects effectful callback inside `for_each` / `map`.
    let pure_bad = r#"
fn bad(v: &Vec<i32>) -> i32 needs() {
    v.for_each(|x| {
        print_i32(x);
    });
    return 0;
}
fn main() -> i32 { return 0; }
"#;
    assert!(check(pure_bad).is_err(), "for_each callback must enforce needs()");
}

#[test]
fn secret_lifecycle_volatile_wipe_ct_eq_and_fmt() {
    let src = r#"
fn main() -> i32 {
    // Scalar Secret<i64>
    let mut k: Secret<i64> = Secret::new(123456789 as i64);
    let k2: Secret<i64> = Secret::new(123456789 as i64);
    let k3: Secret<i64> = Secret::new(987654321 as i64);
    if !k.ct_eq(&k2) { return 1; }
    if k.ct_eq(&k3) { return 2; }
    if k.expose() != 123456789 as i64 { return 3; }
    k.wipe();
    if k.expose() != 0 as i64 { return 4; }

    // Secret<String>
    let mut pw: Secret<String> = Secret::new(String::from("hunter2"));
    let pw2: Secret<String> = Secret::new(String::from("hunter2"));
    if !pw.ct_eq(&pw2) { return 5; }
    if pw.expose().len() != 7 { return 6; }
    pw.wipe();
    if pw.expose().len() != 0 { return 7; }

    // Secret<Buf>
    let b = buf_new(16);
    if buf_push(b, 65) != 0 { return 10; }
    if buf_push(b, 66) != 0 { return 11; }
    let mut sb: Secret<Buf> = Secret::new(b);
    let b2 = buf_new(16);
    if buf_push(b2, 65) != 0 { return 12; }
    if buf_push(b2, 66) != 0 { return 13; }
    let sb2: Secret<Buf> = Secret::new(b2);
    if !sb.ct_eq(&sb2) { return 8; }
    sb.wipe();
    if buf_len(sb.expose()) != 0 { return 9; }

    return 0;
}
"#;
    let (code, c_src, err) = build_and_run("secret", src);
    assert_eq!(code, 0, "stderr: {err}");
    assert!(c_src.contains("sting_secure_zero"), "must emit volatile sting_secure_zero");
    assert!(c_src.contains("volatile unsigned char"), "must use volatile byte zeroing");

    // fmt round-trip idempotence.
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2);
}

#[test]
fn secret_anti_leak_and_non_copy_rejections() {
    let cases: [(&str, &str); 7] = [
        (
            "non-Copy move",
            "fn main() -> i32 { let s: Secret<i32> = Secret::new(7); let a = s; let b = s; return 0; }\n",
        ),
        (
            "println leak",
            "fn main() -> i32 { let s: Secret<str> = Secret::new(\"tok\"); println(s); return 0; }\n",
        ),
        (
            "print_i32 leak",
            "fn main() -> i32 { let s: Secret<i32> = Secret::new(7); print_i32(s); return 0; }\n",
        ),
        (
            "file_write leak",
            "fn main() -> i32 { let s: Secret<str> = Secret::new(\"tok\"); let _w = file_write(\"out\", s); return 0; }\n",
        ),
        (
            "equality forbidden",
            "fn main() -> i32 { let a: Secret<i32> = Secret::new(1); let b: Secret<i32> = Secret::new(1); return if a == b { 1 } else { 0 }; }\n",
        ),
        (
            "wipe on immutable",
            "fn main() -> i32 { let s: Secret<i32> = Secret::new(1); s.wipe(); return 0; }\n",
        ),
        (
            "nested Secret<Secret<T>>",
            "fn main() -> i32 { let s: Secret<Secret<i32>> = Secret::new(Secret::new(1)); return 0; }\n",
        ),
    ];
    for (label, src) in cases {
        assert!(check(src).is_err(), "{label} must be rejected");
    }

    // Cranelift explicitly rejects Secret<T>.
    #[cfg(feature = "cranelift")]
    {
        let prog = check("fn main() -> i32 { let s: Secret<i32> = Secret::new(1); return s.expose(); }\n")
            .expect("hosted check ok");
        let dir = temp_dir("secret_cl");
        assert!(
            sting::cranelift::compile_to_exe(&prog, "test.sting", "fn main() -> i32 { 0 }", &dir.join("o.exe")).is_err(),
            "cranelift must reject Secret<T>"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
