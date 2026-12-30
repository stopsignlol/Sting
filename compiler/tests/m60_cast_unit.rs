//! M60: Explicit `as` integer/bool conversions + `()` unit type + omitted
//! return types + bare `return;`.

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
    let d = std::env::temp_dir().join(format!("sting-m60-{}-{n}-{tag}", std::process::id()));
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

fn assert_ok(tag: &str, src: &str) {
    let out = compile_and_run(tag, src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: exit={:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn as_casts_all_valid_integer_and_bool_pairs() {
    let src = r#"
fn main() -> i32 {
    let a: i32 = 42;
    let b = a as i64;
    if b != 42 { return 1; }
    let c = a as u32;
    if c != 42 { return 2; }
    let d = a as u64;
    if d != 42 { return 3; }

    // Sign extension matches Rust: (-1i32) as u64 == u64::MAX
    let neg: i32 = -1;
    let nu64 = neg as u64;
    if nu64 != 0xFFFF_FFFF_FFFF_FFFF { return 4; }
    let nu32 = neg as u32;
    if nu32 != 0xFFFF_FFFF { return 5; }
    let ni64 = neg as i64;
    if ni64 != -1 { return 6; }

    // Zero extension from u32 to i64/u64
    let hi: u32 = 0xFFFF_FFFF;
    if (hi as u64) != 0x0000_0000_FFFF_FFFF { return 7; }
    if (hi as i64) != 4_294_967_295 { return 8; }
    if (hi as i32) != -1 { return 9; }

    // Narrowing truncates cleanly
    let big: u64 = 0x1_0000_002A;
    if (big as u32) != 0x2A { return 10; }
    if (big as i32) != 42 { return 11; }

    // Chained casts and precedence (`a as i64 + b as i64`, `(-neg) as u32`)
    let sum = a as i64 + (100 as i64);
    if sum != 142 { return 12; }
    if (-neg) as u32 != 1 { return 13; }

    // bool as integer
    let t = true;
    let f = false;
    if (t as i32) != 1 || (f as i32) != 0 { return 14; }
    if (t as u64) != 1 || (f as u32) != 0 { return 15; }
    if (t as bool) != true { return 16; }

    0
}
"#;
    assert_ok("as_casts", src);
}

#[test]
fn as_casts_reject_invalid_pairs_and_cranelift() {
    let e_bool = compile_expect_err(
        "int_as_bool",
        "fn main() -> i32 { let x = 1; let b = x as bool; 0 }",
        &[],
    );
    assert!(e_bool.contains("cannot cast"), "got: {e_bool}");

    let e_str = compile_expect_err(
        "str_as_i32",
        "fn main() -> i32 { let s = \"hi\"; s as i32 }",
        &[],
    );
    assert!(e_str.contains("cannot cast"), "got: {e_str}");

    if cfg!(feature = "cranelift") {
        let e_cl = compile_expect_err(
            "cast_cl",
            "fn main() -> i32 { let x: i32 = 1; return x as i32; }",
            &["--backend=cranelift"],
        );
        assert!(e_cl.contains("as"), "got: {e_cl}");
    }
}

#[test]
fn unit_type_omitted_return_and_result_unit() {
    let src = r#"
struct Acc { v: i32 }

fn bump(a: &mut Acc, n: i32) {
    if n <= 0 {
        return;
    }
    a.v += n;
}

fn explicit_unit(a: &mut Acc) -> () {
    a.v *= 2;
    ()
}

fn check_pos(x: i32) -> Result<(), i32> {
    if x < 0 {
        return Result::Err(-1);
    }
    Result::Ok(())
}

fn run_checks(x: i32) -> Result<i32, i32> {
    check_pos(x)?;
    Result::Ok(x + 10)
}

fn main() -> i32 {
    let mut a = Acc { v: 1 };
    bump(&mut a, 4);
    bump(&mut a, -9);
    explicit_unit(&mut a);
    if a.v != 10 { return 1; }

    let r1 = run_checks(5);
    let v1 = match r1 { Result::Ok(v) => v, Result::Err(_) => -1 };
    if v1 != 15 { return 2; }

    let r2 = run_checks(-3);
    let v2 = match r2 { Result::Ok(v) => v, Result::Err(e) => e };
    if v2 != -1 { return 3; }

    let u: () = ();
    let opt: Option<()> = Option::Some(u);
    let hit = match opt { Option::Some(_) => 1, Option::None => 0 };
    if hit != 1 { return 4; }
    0
}
"#;
    assert_ok("unit_type", src);
}

#[test]
fn unit_fmt_round_trip() {
    let work = work_dir("fmt_unit");
    let p = work.0.join("u.sting");
    let src = "fn f(x: i32) -> i32 { return x as i32; }\nfn g() -> () { return; }\n";
    std::fs::write(&p, src).unwrap();
    let out = Command::new(sting_bin()).args(["fmt"]).arg(&p).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let formatted = std::fs::read_to_string(&p).unwrap();
    assert!(formatted.contains("x as i32"), "got:\n{formatted}");
    assert!(formatted.contains("return;"), "got:\n{formatted}");
    let chk = Command::new(sting_bin()).args(["fmt", "--check"]).arg(&p).output().unwrap();
    assert!(chk.status.success(), "fmt not idempotent:\n{formatted}");
}
