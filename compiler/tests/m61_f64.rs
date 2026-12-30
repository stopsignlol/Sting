//! M61: First-class `f64` IEEE-754 floating-point arithmetic, literals, casts,
//! compound assignment, math builtins (`<math.h>`, `-lm` on Unix), and
//! `print_f64`.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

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
    let d = std::env::temp_dir().join(format!("sting-m61-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    WorkDir(d)
}

fn compile_and_run(tag: &str, src: &str, extra_args: &[&str]) -> std::process::Output {
    let work = work_dir(tag);
    let input = work.0.join("main.sting");
    let exe = work.0.join("main.exe");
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

fn compile_expect_err(tag: &str, src: &str, extra_args: &[&str]) -> String {
    let work = work_dir(tag);
    let input = work.0.join("main.sting");
    let exe = work.0.join("main.exe");
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .args(extra_args)
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(!built.status.success(), "{tag}: expected compile failure");
    assert!(!exe.exists(), "{tag}: must not emit exe on error");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

#[test]
fn f64_arithmetic_literals_casts_and_compound() {
    let src = r#"
fn approx(a: f64, b: f64) -> i32 {
    (f64_abs(a - b) < 1e-9) as i32
}

fn main() -> i32 {
    let mut x = 1.5;
    let y: f64 = 2.5;
    if !approx(x + y, 4.0) { return 1; }
    if !approx(y - x, 1.0) { return 2; }
    if !approx(x * y, 3.75) { return 3; }
    if !approx(y / x, 5.0 / 3.0) { return 4; }
    if !approx(-x, -1.5) { return 5; }
    if !approx(5.5 % 2.0, 1.5) { return 6; }

    x += 3.5;
    x *= 2.0;
    x -= 1.0;
    x /= 3.0;
    if !approx(x, 3.0) { return 7; }

    // Casts between ints and f64
    let n = 7;
    let nf = n as f64;
    if !approx(nf + 0.5, 7.5) { return 8; }
    if (3.9 as i32) != 3 { return 9; }
    if ((-3.9) as i32) != -3 { return 10; }
    if (true as f64) != 1.0 { return 11; }

    // Scientific notation and underscores
    let big = 1_000.25e2;
    if !approx(big, 100025.0) { return 12; }

    // Math builtins
    if !approx(f64_sqrt(9.0), 3.0) { return 13; }
    if !approx(f64_floor(3.9), 3.0) { return 14; }
    if !approx(f64_ceil(3.1), 4.0) { return 15; }
    if !approx(f64_pow(2.0, 10.0), 1024.0) { return 16; }
    if !approx(f64_sin(0.0), 0.0) || !approx(f64_cos(0.0), 1.0) { return 17; }
    if !approx(f64_log(f64_exp(2.0)), 2.0) { return 18; }
    if !approx(f64_min(3.0, 5.0), 3.0) || !approx(f64_max(3.0, 5.0), 5.0) { return 19; }

    print_f64(3.25);
    0
}
"#;
    let out = compile_and_run("f64_all", src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "3.25");
}

#[test]
fn f64_rejects_bitwise_mixed_and_cranelift() {
    let e_bit = compile_expect_err(
        "f64_bitand",
        "fn main() -> i32 { let x = 1.0 & 2.0; 0 }",
        &[],
    );
    assert!(e_bit.contains("not supported on `f64`"), "got: {e_bit}");

    let e_mix = compile_expect_err(
        "f64_mix",
        "fn main() -> i32 { let x = 1.0 + 2; 0 }",
        &[],
    );
    assert!(!e_mix.is_empty());

    if cfg!(feature = "cranelift") {
        let e_cl = compile_expect_err(
            "f64_cl",
            "fn main() -> i32 { let x: f64 = 1.0; 0 }",
            &["--backend=cranelift"],
        );
        assert!(e_cl.contains("f64"), "got: {e_cl}");
    }
}

#[test]
fn f64_struct_array_option_and_fmt() {
    let src = r#"
struct Vec2 { x: f64, y: f64 }
fn len(v: Vec2) -> f64 { f64_sqrt(v.x * v.x + v.y * v.y) }
fn main() -> i32 {
    let v = Vec2 { x: 3.0, y: 4.0 };
    if f64_abs(len(v) - 5.0) > 1e-9 { return 1; }
    let mut a = [1.0, 2.0, 3.0];
    a[1] += 2.5;
    if f64_abs(a[1] - 4.5) > 1e-9 { return 2; }
    let opt = Option::Some(2.5);
    let r = match opt { Option::Some(z) => z * 2.0, Option::None => 0.0 };
    if f64_abs(r - 5.0) > 1e-9 { return 3; }
    0
}
"#;
    let out = compile_and_run("f64_comp", src, &[]);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));

    let work = work_dir("f64_fmt");
    let p = work.0.join("f.sting");
    std::fs::write(&p, "fn f() -> f64 { 3.5 }\n").unwrap();
    let fmt = Command::new(sting_bin()).args(["fmt"]).arg(&p).output().unwrap();
    assert!(fmt.status.success());
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains("3.5") && text.contains("f64"), "got:\n{text}");
}
