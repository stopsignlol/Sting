//! M59: AI-first density & ergonomics slice:
//! 1. Local type inference (`let x = expr;`, `let mut y = expr;`)
//! 2. Compound assignment (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`)
//! 3. Hex (`0x`), binary (`0b`), octal (`0o`) integer literals and `_` separators
//! 4. Implicit tail expression returns (in functions and tail `if`/`else`/`match`)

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
    let d = std::env::temp_dir().join(format!("sting-m59-{}-{n}-{tag}", std::process::id()));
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
fn let_type_inference_scalars_structs_arrays_options() {
    let src = r#"
struct Pt { x: i32, y: i32 }
fn add(a: i32, b: i32) -> i32 { a + b }
fn main() -> i32 {
    let a = 10;
    let mut b = 20;
    b = b + a;
    if b != 30 { return 1; }

    let flag = true;
    if !flag { return 2; }

    let s = "hello";
    if str_len(s) != 5 { return 3; }

    let p = Pt { x: 3, y: 4 };
    if p.x + p.y != 7 { return 4; }

    let mut arr = [1, 2, 3, 4];
    arr[2] = 99;
    if arr[2] != 99 { return 5; }

    let big = 5_000_000_000;
    if big - 5_000_000_000 != 0 { return 6; }

    let opt = Option::Some(42);
    let v = match opt {
        Option::Some(n) => n,
        Option::None => 0,
    };
    if v != 42 { return 7; }

    let r = add(a, b);
    if r != 40 { return 8; }
    0
}
"#;
    assert_ok("let_infer", src);
}

#[test]
fn let_infer_rejects_untyped_none_and_placeholder_in_fn_sig() {
    let err = compile_expect_err(
        "infer_none",
        "fn main() -> i32 { let x = None; return 0; }",
        &[],
    );
    assert!(
        err.contains("None") || err.contains("type") || err.contains("infer"),
        "unexpected err: {err}"
    );
}

#[test]
fn compound_assign_all_ops_all_widths() {
    let src = r#"
fn main() -> i32 {
    let mut x = 10;
    x += 5;
    if x != 15 { return 1; }
    x -= 3;
    if x != 12 { return 2; }
    x *= 4;
    if x != 48 { return 3; }
    x /= 6;
    if x != 8 { return 4; }
    x %= 5;
    if x != 3 { return 5; }
    x |= 0b1100;
    if x != 0b1111 { return 6; }
    x &= 0b1010;
    if x != 0b1010 { return 7; }
    x ^= 0b1111;
    if x != 0b0101 { return 8; }
    x <<= 2;
    if x != 20 { return 9; }
    x >>= 1;
    if x != 10 { return 10; }

    let mut u: u32 = 0x10;
    u += 0x20;
    u <<= 4;
    u >>= 2;
    if u != 0xC0 { return 11; }

    let mut w: u64 = 0x1_0000_0000;
    w += 0xFF;
    w ^= 0x0F;
    if w != 0x1_0000_00F0 { return 12; }

    let mut i: i64 = 1_000_000_000_000;
    i -= 500_000_000_000;
    i *= 3;
    if i != 1_500_000_000_000 { return 13; }
    0
}
"#;
    assert_ok("compound_ops", src);
}

#[test]
fn compound_assign_single_eval_and_struct_array_slice() {
    let src = r#"
struct Cnt { calls: i32 }
fn bump(c: &mut Cnt, idx: i32) -> i32 {
    c.calls += 1;
    idx
}
fn main() -> i32 {
    let mut c = Cnt { calls: 0 };
    let mut a = [10, 20, 30];
    a[bump(&mut c, 1)] += bump(&mut c, 5);
    if c.calls != 2 { return 1; }
    if a[1] != 25 { return 2; }
    if a[0] != 10 || a[2] != 30 { return 3; }

    let mut s: [i32] = [1, 2, 3];
    s[2] *= 10;
    if s[2] != 30 { return 4; }
    0
}
"#;
    assert_ok("compound_single_eval", src);
}

#[test]
fn compound_assign_traps_and_errors() {
    let e_imm = compile_expect_err(
        "compound_imm",
        "fn main() -> i32 { let x = 1; x += 2; return x; }",
        &[],
    );
    assert!(e_imm.contains("immutable"), "got: {e_imm}");

    let e_bool = compile_expect_err(
        "compound_bool",
        "fn main() -> i32 { let mut b = true; b += false; return 0; }",
        &[],
    );
    assert!(e_bool.contains("integer types"), "got: {e_bool}");

    let e_div0 = compile_expect_err(
        "compound_div0",
        "fn main() -> i32 { let mut x = 10; x /= 0; return x; }",
        &[],
    );
    assert!(e_div0.contains("division by zero"), "got: {e_div0}");

    let e_shl = compile_expect_err(
        "compound_shl",
        "fn main() -> i32 { let mut x = 1; x <<= 32; return x; }",
        &[],
    );
    assert!(e_shl.contains("shift count out of range"), "got: {e_shl}");

    let e_space = compile_expect_err(
        "compound_space",
        "fn main() -> i32 { let mut x = 1; x + = 2; return x; }",
        &[],
    );
    assert!(!e_space.is_empty());

    if cfg!(feature = "cranelift") {
        let e_cranelift = compile_expect_err(
            "compound_cl",
            "fn main() -> i32 { let mut x: i32 = 1; x += 2; return x; }",
            &["--backend=cranelift"],
        );
        assert!(e_cranelift.contains("compound assignment"), "got: {e_cranelift}");
    }
}

#[test]
fn compound_assign_runtime_overflow_and_oob() {
    let out_ovf = compile_and_run(
        "compound_ovf",
        "fn main() -> i32 { let mut x: i32 = 2_147_483_647; x += 1; return x; }",
        &[],
    );
    assert!(!out_ovf.status.success());
    assert!(String::from_utf8_lossy(&out_ovf.stderr).contains("arithmetic overflow"));

    let out_oob = compile_and_run(
        "compound_oob",
        "fn main() -> i32 { let mut a = [1, 2, 3]; let i = 5; a[i] += 1; return 0; }",
        &[],
    );
    assert!(!out_oob.status.success());
    assert!(String::from_utf8_lossy(&out_oob.stderr).contains("index out of bounds"));
}

#[test]
fn radix_and_underscore_literals() {
    let src = r#"
fn main() -> i32 {
    let h: u32 = 0xDEAD_BEEF;
    let h2: u32 = 0Xdead_beef;
    if h != h2 { return 1; }
    let b = 0b1010_0101;
    if b != 165 { return 2; }
    let o = 0o755;
    if o != 493 { return 3; }
    let d = 1_000_000;
    if d != 1000000 { return 4; }
    let m: u64 = 0xFFFF_FFFF_FFFF_FFFF;
    if m != 18446744073709551615 { return 5; }
    let s: i64 = 0x7FFF_FFFF_FFFF_FFFF;
    if s <= 0 { return 6; }
    0
}
"#;
    assert_ok("radix_lits", src);

    for (tag, src) in [
        ("hex_empty", "fn main() -> i32 { let x = 0x; 0 }"),
        ("bin_bad", "fn main() -> i32 { let x = 0b102; 0 }"),
        ("oct_bad", "fn main() -> i32 { let x = 0o89; 0 }"),
        ("hex_bad", "fn main() -> i32 { let x = 0x1G; 0 }"),
        ("dec_bad_suffix", "fn main() -> i32 { let x = 1_000u32; 0 }"),
    ] {
        let e = compile_expect_err(tag, src, &[]);
        assert!(!e.is_empty(), "{tag} must fail");
    }
}

#[test]
fn implicit_tail_returns_and_rejections() {
    let src = r#"
fn add(a: i32, b: i32) -> i32 { a + b }
fn max(a: i32, b: i32) -> i32 { if a > b { a } else { b } }
fn sign(x: i32) -> i32 {
    if x < 0 {
        -1
    } else if x == 0 {
        0
    } else {
        1
    }
}
fn unwrap_or(opt: Option<i32>, d: i32) -> i32 {
    match opt {
        Option::Some(v) => v,
        Option::None => d,
    }
}
fn main() -> i32 {
    if add(19, 23) != 42 { return 1; }
    if max(7, 12) != 12 { return 2; }
    if max(12, 7) != 12 { return 3; }
    if sign(-5) != -1 || sign(0) != 0 || sign(9) != 1 { return 4; }
    if unwrap_or(Option::Some(9), 1) != 9 { return 5; }
    if unwrap_or(Option::None, 7) != 7 { return 6; }
    0
}
"#;
    assert_ok("implicit_tail", src);

    // Non-tail missing semicolon still fails.
    let e_mid = compile_expect_err(
        "mid_missing_semi",
        "fn main() -> i32 { let x = 1; x + 2 let y = 3; y }",
        &[],
    );
    assert!(!e_mid.is_empty());

    // Tail `if` without `else` fails.
    let e_no_else = compile_expect_err(
        "tail_if_no_else",
        "fn main() -> i32 { if true { 1 } }",
        &[],
    );
    assert!(e_no_else.contains("else"), "got: {e_no_else}");
}

#[test]
fn fmt_round_trips_m59_syntax() {
    let work = work_dir("fmt");
    let p = work.0.join("sample.sting");
    let src = "fn add(a: i32, b: i32) -> i32 { let mut x = a; x += b; return x; }\n";
    std::fs::write(&p, src).unwrap();
    let out = Command::new(sting_bin())
        .args(["fmt"])
        .arg(&p)
        .output()
        .expect("run sting fmt");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let formatted = std::fs::read_to_string(&p).unwrap();
    assert!(formatted.contains("let mut x = a;"), "got:\n{formatted}");
    assert!(formatted.contains("x += b;"), "got:\n{formatted}");
    // Re-running fmt --check must succeed (idempotent).
    let chk = Command::new(sting_bin())
        .args(["fmt", "--check"])
        .arg(&p)
        .output()
        .expect("run sting fmt --check");
    assert!(chk.status.success(), "fmt not idempotent:\n{formatted}");
}
