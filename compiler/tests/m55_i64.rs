//! M55: first-class 64-bit signed integer `i64`.
//! - literals: i32 default when the value fits, i64 for larger values or an
//!   `i64` expected type; `-9223372036854775808` is `i64::MIN`
//! - checked `+ - * / %` and unary `-` with runtime traps matching i32
//! - comparisons/equality usable in conditions, `i32` result
//! - bitwise/shift with M49 precedence; shifts are 0..=63 and arithmetic `>>`
//! - function params/returns, struct fields, fixed arrays, `Option`/`Result`
//! - `print_i64` prints decimal without a newline, like `print_i32`
//! - mixed i32/i64 operations and i64 `for` bounds are explicit errors
//! - Cranelift rejects i64; `--freestanding` supports i64; `comptime` rejects it
//! - formatter preserves i64 types and literals; `sting check` accepts i64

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
    let d = std::env::temp_dir().join(format!("sting-m55-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    WorkDir(d)
}

fn compile_and_run(tag: &str, src: &str, args: &[&str]) -> std::process::Output {
    let work = work_dir(tag);
    let input = work.0.join("main.sting");
    let exe = work.0.join("main.exe");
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
    Command::new(&exe).args(args).output().expect("run compiled exe")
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
    assert!(
        !exe.exists(),
        "{tag}: compiler must not leave an output artifact on failure"
    );
    String::from_utf8_lossy(&built.stderr).into_owned()
}

fn assert_run_ok(tag: &str, src: &str) {
    let out = compile_and_run(tag, src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: wrong exit\nstderr: {}",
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

// ---------------------------------------------------------------------------
// 1. Literals, checked arithmetic and contextual literal typing
// ---------------------------------------------------------------------------

#[test]
fn i64_literals_and_arithmetic_ok() {
    let src = r#"
fn add(a: i64, b: i64) -> i64 { return a + b; }
fn sub(a: i64, b: i64) -> i64 { return a - b; }
fn mul(a: i64, b: i64) -> i64 { return a * b; }
fn div(a: i64, b: i64) -> i64 { return a / b; }
fn rem(a: i64, b: i64) -> i64 { return a % b; }
fn neg(a: i64) -> i64 { return -a; }

fn main() -> i32 {
    let a: i64 = 5000000000;
    let b: i64 = 3000000000;
    if a + b != 8000000000 { return 1; }
    if a - b != 2000000000 { return 2; }
    let c: i64 = 9000000000;
    if c / 7 != 1285714285 { return 3; }
    if c % 7 != 5 { return 4; }

    // runtime helpers, not folded away
    if add(a, b) != 8000000000 { return 5; }
    if sub(5000000000, 8000000000) != -3000000000 { return 6; }
    if mul(3000000000, 3) != 9000000000 { return 7; }
    if div(-9000000000, 7) != -1285714285 { return 8; }
    if rem(-9000000000, 7) != -5 { return 9; }
    if neg(5000000000) != -5000000000 { return 10; }

    // exact boundaries that do not overflow
    let max: i64 = 9223372036854775807;
    let min: i64 = -9223372036854775808;
    if max - 1 != 9223372036854775806 { return 11; }
    if min + 1 != -9223372036854775807 { return 12; }
    if max / 1 != max { return 13; }
    if min / 2 != -4611686018427387904 { return 14; }
    if min % 2 != 0 { return 15; }
    let z: i64 = 0;
    if max + z != max { return 16; }
    if min + z != min { return 17; }
    if max * 1 != max { return 18; }
    if min * 1 != min { return 19; }
    if -(-max) != max { return 20; }
    if neg(-9223372036854775807) != 9223372036854775807 { return 21; }
    if add(max, -1) != 9223372036854775806 { return 22; }

    // literals adapt to an i64 context; i32 default is unchanged
    let l1: i64 = 1 + a;
    if l1 != 5000000001 { return 23; }
    let l2: i64 = a + 1;
    if l2 != 5000000001 { return 24; }
    let l3: i64 = 1 + 5000000000;
    if l3 != 5000000001 { return 25; }
    let l4: i64 = 5000000000 + 1;
    if l4 != 5000000001 { return 26; }
    let l5: i64 = (1 + 2) * 3000000000;
    if l5 != 9000000000 { return 27; }
    let neg_small: i64 = -5;
    if neg_small != -5 { return 28; }

    let i: i32 = 2147483647;
    if i + 0 != 2147483647 { return 29; }
    let j: i32 = 1 << 31;
    if j != -2147483647 - 1 { return 30; }
    let k: i32 = 7 / 2;
    if k != 3 { return 31; }
    return 0;
}
"#;
    assert_run_ok("arith_ok", src);
}

#[test]
fn i64_literal_bounds_and_compile_time_errors() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "lit_i64_too_big",
            "fn main() -> i32 { let x: i64 = 9223372036854775808; return 0; }",
            "does not fit in `i64`",
        ),
        (
            "lit_i64_huge",
            "fn main() -> i32 { let x: i64 = 18446744073709551616; return 0; }",
            "does not fit in u64",
        ),
        (
            "lit_i32_too_big",
            "fn main() -> i32 { let x: i32 = 5000000000; return 0; }",
            "does not fit in `i32`",
        ),
        (
            "lit_i32_magnitude",
            "fn main() -> i32 { let x: i32 = 2147483648; return 0; }",
            "does not fit in `i32`",
        ),
        (
            "lit_suffix",
            "fn main() -> i32 { let x: i64 = 5000000000i64; return 0; }",
            "invalid integer suffix",
        ),
        (
            "return_big_literal_for_i32",
            "fn main() -> i32 { return 5000000000; }",
            "does not fit in `i32`",
        ),
        (
            "return_call_i64_for_i32",
            "fn f() -> i64 { return 5000000000; } fn main() -> i32 { return f(); }",
            "expected `i32`, found `i64`",
        ),
        (
            "add_overflow_const",
            "fn main() -> i32 { let x: i64 = 9223372036854775807 + 1; return 0; }",
            "arithmetic overflowed `i64`",
        ),
        (
            "sub_overflow_const",
            "fn main() -> i32 { let x: i64 = -9223372036854775807 - 2; return 0; }",
            "arithmetic overflowed `i64`",
        ),
        (
            "mul_overflow_const",
            "fn main() -> i32 { let x: i64 = 9223372036854775807 * 2; return 0; }",
            "arithmetic overflowed `i64`",
        ),
        (
            "neg_min_const",
            "fn main() -> i32 { let x: i64 = -(-9223372036854775808); return 0; }",
            "arithmetic overflowed `i64`",
        ),
        (
            "neg_folded_min_const",
            "fn main() -> i32 { let x: i64 = -(-9223372036854775807 - 1); return 0; }",
            "arithmetic overflowed `i64`",
        ),
        (
            "div_zero_const",
            "fn main() -> i32 { let x: i64 = 1 / 0; return 0; }",
            "division by zero",
        ),
        (
            "rem_zero_const",
            "fn main() -> i32 { let x: i64 = 1 % 0; return 0; }",
            "division by zero",
        ),
        (
            "div_min_neg1_const",
            "fn main() -> i32 { let x: i64 = (-9223372036854775807 - 1) / -1; return 0; }",
            "arithmetic overflowed `i64`",
        ),
        (
            "rem_min_neg1_const",
            "fn main() -> i32 { let x: i64 = (-9223372036854775807 - 1) % -1; return 0; }",
            "arithmetic overflowed `i64`",
        ),
        (
            "shl_64_const",
            "fn f(a: i64) -> i64 { return a << 64; } fn main() -> i32 { return 0; }",
            "shift count out of range",
        ),
        (
            "shr_64_const",
            "fn f(a: i64) -> i64 { return a >> 64; } fn main() -> i32 { return 0; }",
            "shift count out of range",
        ),
        (
            "shl_neg_const",
            "fn f(a: i64) -> i64 { return a << -1; } fn main() -> i32 { return 0; }",
            "shift count out of range",
        ),
        (
            "comptime_i64_literal",
            "fn main() -> i32 { return comptime(5000000000); }",
            "`comptime` supports only `i32`",
        ),
        (
            "comptime_i64_min",
            "fn main() -> i32 { return comptime(-9223372036854775808); }",
            "`comptime` supports only `i32`",
        ),
    ];
    for (tag, src, needle) in cases {
        let err = compile_expect_err(tag, src, &[]);
        assert!(err.contains(needle), "{tag}: expected `{needle}`, got:\n{err}");
    }
}

// ---------------------------------------------------------------------------
// 2. Runtime checked-arithmetic traps
// ---------------------------------------------------------------------------

#[test]
fn i64_runtime_arithmetic_traps() {
    let helpers = r#"
fn add(a: i64, b: i64) -> i64 { return a + b; }
fn sub(a: i64, b: i64) -> i64 { return a - b; }
fn mul(a: i64, b: i64) -> i64 { return a * b; }
fn div(a: i64, b: i64) -> i64 { return a / b; }
fn rem(a: i64, b: i64) -> i64 { return a % b; }
fn neg(a: i64) -> i64 { return -a; }
fn main() -> i32 {
"#;
    let overflow = "error: arithmetic overflow";
    let divzero = "error: division by zero";
    let cases: &[(&str, &str, &str)] = &[
        ("add_overflow", "let x: i64 = add(9223372036854775807, 1); return 0;", overflow),
        ("add_underflow", "let x: i64 = add(-9223372036854775808, -1); return 0;", overflow),
        ("sub_overflow", "let x: i64 = sub(9223372036854775807, -1); return 0;", overflow),
        ("sub_underflow", "let x: i64 = sub(-9223372036854775808, 1); return 0;", overflow),
        ("mul_overflow", "let x: i64 = mul(9223372036854775807, 2); return 0;", overflow),
        ("mul_min_neg1", "let x: i64 = mul(-9223372036854775808, -1); return 0;", overflow),
        ("mul_big", "let x: i64 = mul(4000000000, 3000000000); return 0;", overflow),
        ("mul_both_neg", "let x: i64 = mul(-4000000000, -3000000000); return 0;", overflow),
        ("neg_min", "let a: i64 = -9223372036854775808; let x: i64 = neg(a); return 0;", overflow),
        ("div_zero", "let x: i64 = div(1, 0); return 0;", divzero),
        ("rem_zero", "let x: i64 = rem(1, 0); return 0;", divzero),
        ("div_min_neg1", "let x: i64 = div(-9223372036854775808, -1); return 0;", overflow),
        ("rem_min_neg1", "let x: i64 = rem(-9223372036854775808, -1); return 0;", overflow),
    ];
    for (tag, body, needle) in cases {
        let src = format!("{helpers}    {body}\n}}\n");
        assert_runtime_trap(tag, &src, needle);
    }
}

// ---------------------------------------------------------------------------
// 3. print_i64
// ---------------------------------------------------------------------------

#[test]
fn print_i64_exact_stdout() {
    let src = r#"
fn main() -> i32 {
    print_i64(0);
    print_i64(-1);
    print_i64(5000000000);
    print_i64(-9223372036854775808);
    print_i64(9223372036854775807);
    return 0;
}
"#;
    let out = compile_and_run("print_i64", src, &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "0-15000000000-92233720368547758089223372036854775807"
    );
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Same convention as print_i32: no newline is added by the builtin.
    let src2 = r#"
fn main() -> i32 {
    print_i32(7);
    println("");
    print_i64(5000000000);
    println("");
    return 0;
}
"#;
    let out2 = compile_and_run("print_i64_lines", src2, &[]);
    assert_eq!(out2.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out2.stdout), "7\n5000000000\n");
}

// ---------------------------------------------------------------------------
// 4. Comparisons, equality and control flow
// ---------------------------------------------------------------------------

#[test]
fn i64_comparisons_and_control_flow() {
    let src = r#"
fn max64(a: i64, b: i64) -> i64 {
    if a > b { return a; } else { return b; }
}
fn abs64(x: i64) -> i64 {
    if x < 0 { return -x; } else { return x; }
}
fn count_down(n: i64) -> i64 {
    let mut acc: i64 = 0;
    let mut i: i64 = n;
    while i > 0 {
        acc = acc + i;
        i = i - 1;
    }
    return acc;
}
fn main() -> i32 {
    let a: i64 = -5000000000;
    let b: i64 = 5000000000;
    if !(a < b) { return 1; }
    if a >= b { return 2; }
    if !(b > a) { return 3; }
    if !(a <= b) { return 4; }
    if a == b { return 5; }
    if !(a != b) { return 6; }
    if a == -5000000000 { } else { return 7; }
    if b == 5000000001 { return 8; }
    let eq: i32 = (a == b) as i32;
    if eq != 0 { return 9; }
    let ne: i32 = (a != b) as i32;
    if ne != 1 { return 10; }
    let lt: i32 = (a < b) as i32;
    if lt != 1 { return 11; }
    if max64(a, b) != b { return 12; }
    if max64(-9223372036854775808, 9223372036854775807) != 9223372036854775807 { return 13; }
    if abs64(-5000000000) != 5000000000 { return 14; }
    if abs64(-9223372036854775807) != 9223372036854775807 { return 15; }
    if abs64(5000000000) != 5000000000 { return 16; }
    if count_down(10) != 55 { return 17; }
    let x: i64 = 5000000000;
    if x == 5000000000 && x != 1 { } else { return 18; }
    if x < 1 || x > 9000000000 { return 19; }
    let mut i: i64 = 0;
    let mut steps: i32 = 0;
    while i < 3 {
        i = i + 1;
        steps = steps + 1;
    }
    if steps != 3 { return 20; }
    return 0;
}
"#;
    assert_run_ok("cmp_flow", src);
}

// ---------------------------------------------------------------------------
// 5. Bitwise and shift ops on i64
// ---------------------------------------------------------------------------

#[test]
fn i64_bitwise_shift_ops_and_precedence() {
    let src = r#"
fn shl(a: i64, b: i64) -> i64 { return a << b; }
fn shr(a: i64, b: i64) -> i64 { return a >> b; }
fn bits(a: i64, b: i64) -> i64 { return (a & b) | (a ^ b); }
fn main() -> i32 {
    let one: i64 = 1;
    let x: i64 = 5000000000;
    let a: i64 = 12;
    let b: i64 = 10;
    if (a & b) != 8 { return 1; }
    if (a | b) != 14 { return 2; }
    if (a ^ b) != 6 { return 3; }
    if (x & 4294967295) != 705032704 { return 4; }
    if (x | 1) != 5000000001 { return 5; }
    if (x ^ x) != 0 { return 6; }
    if (-1 & 255) != 255 { return 7; }
    if (-1 | 0) != -1 { return 8; }
    if (x ^ -1) != -5000000001 { return 9; }
    if bits(a, b) != 14 { return 10; }

    // shifts 0 and 63; << truncates to 64 bits; >> is arithmetic
    let one_m: i64 = one << 63;
    if one_m != -9223372036854775808 { return 11; }
    if shl(one, 63) != -9223372036854775808 { return 12; }
    if shl(one, 0) != 1 { return 13; }
    if shl(-1, 63) != -9223372036854775808 { return 14; }
    if shl(-1, 1) != -2 { return 15; }
    if shl(3, 62) != -4611686018427387904 { return 16; }
    if shr(-8, 1) != -4 { return 17; }
    if shr(-1, 63) != -1 { return 18; }
    if shr(-9223372036854775808, 63) != -1 { return 19; }
    if shr(9223372036854775807, 63) != 0 { return 20; }
    if shr(5, 0) != 5 { return 21; }
    if shr(64, 2) != 16 { return 22; }
    if shl(x, 0) != x { return 23; }

    // precedence: | < ^ < & < shifts < + - < * / %
    let p1: i64 = 1 + 2 << 2;
    if p1 != 12 { return 24; }
    let p2: i64 = 1 << 2 + 1;
    if p2 != 8 { return 25; }
    let p3: i64 = 2 * 3 << 1;
    if p3 != 12 { return 26; }
    let p4: i64 = 8 >> 1 + 1;
    if p4 != 2 { return 27; }
    let p5: i64 = 1 | 2 ^ 3 & 6;
    if p5 != 1 { return 28; }
    let p6: i64 = 1 << 2 << 1;
    if p6 != 8 { return 29; }
    let p7: i64 = 64 >> 2 >> 1;
    if p7 != 8 { return 30; }
    let p8: i64 = 1 - 2 << 3;
    if p8 != -8 { return 31; }
    let p9: i64 = 3 ^ 1 << 2;
    if p9 != 7 { return 32; }
    if (1 | 2 == 3) as i32 != 1 { return 33; }
    if (1 ^ 3 == 2) as i32 != 1 { return 34; }
    if (0 & 1 == 0) as i32 != 1 { return 35; }
    if (1 << 2 < 5) as i32 != 1 { return 36; }
    if (1 < 2 << 3) as i32 != 1 { return 37; }
    return 0;
}
"#;
    assert_run_ok("bitwise_shift", src);
}

#[test]
fn i64_runtime_shift_range_traps() {
    let prelude = r#"
fn shl(a: i64, b: i64) -> i64 { return a << b; }
fn shr(a: i64, b: i64) -> i64 { return a >> b; }
fn main() -> i32 {
"#;
    let cases: &[(&str, &str)] = &[
        ("rt_shl_64", "let x: i64 = shl(1, 64); return 0;"),
        ("rt_shl_neg", "let x: i64 = shl(1, -1); return 0;"),
        ("rt_shr_64", "let x: i64 = shr(8, 64); return 0;"),
        ("rt_shr_neg", "let x: i64 = shr(-8, -5); return 0;"),
    ];
    for (tag, body) in cases {
        let src = format!("{prelude}    {body}\n}}\n");
        assert_runtime_trap(tag, &src, "error: shift count out of range");
    }
}

// ---------------------------------------------------------------------------
// 6. Functions, structs, arrays, Option/Result and trait methods
// ---------------------------------------------------------------------------

#[test]
fn i64_structs_arrays_options_results() {
    let src = r#"
struct Pair { lo: i64, hi: i64 }
trait Span { fn span(self) -> i64; }
impl Span for Pair {
    fn span(self) -> i64 { return self.hi - self.lo; }
}
fn make_pair(lo: i64, hi: i64) -> Pair {
    return Pair { lo: lo, hi: hi };
}
fn opt_wrap(x: i64) -> Option<i64> { return Some(x); }
fn res_wrap(x: i64) -> Result<i64, i32> {
    if x < 0 { return Err(1); }
    return Ok(x);
}
fn main() -> i32 {
    let mut p: Pair = make_pair(5000000000, 9000000000);
    if p.lo != 5000000000 || p.hi != 9000000000 { return 1; }
    p.lo = -5000000000;
    if p.hi - p.lo != 14000000000 { return 2; }
    if p.span() != 14000000000 { return 3; }
    let q: Pair = Pair { lo: 9223372036854775807, hi: 9223372036854775806 };
    if q.span() != -1 { return 4; }

    let mut arr: [i64; 4] = [5000000000, -1, 2, 3];
    arr[1] = 9000000000;
    if arr[0] + arr[1] != 14000000000 { return 5; }
    arr[0] = arr[0] + 1;
    if arr[0] != 5000000001 { return 6; }
    if arr[3] != 3 { return 7; }
    let idx: i32 = 2;
    if arr[idx] != 2 { return 8; }

    let o: Option<i64> = opt_wrap(5000000000);
    if match o { Some(v) => v, None => 0 } != 5000000000 { return 9; }
    let n: Option<i64> = None;
    if match n { Some(v) => v, None => -1 } != -1 { return 10; }
    let r: Result<i64, i32> = res_wrap(5000000000);
    if match r { Ok(v) => v, Err(e) => 0 } != 5000000000 { return 11; }
    let bad: Result<i64, i32> = res_wrap(-1);
    if match bad { Ok(v) => v, Err(e) => -1 } != -1 { return 12; }
    let opt_arr: [i64; 2] = [o_lo(), o_hi()];
    if opt_arr[0] + opt_arr[1] != 14000000000 { return 13; }
    return 0;
}
fn o_lo() -> i64 { return 5000000000; }
fn o_hi() -> i64 { return 9000000000; }
"#;
    assert_run_ok("aggregates", src);
}

// ---------------------------------------------------------------------------
// 7. Mixed-type and unsupported-context diagnostics
// ---------------------------------------------------------------------------

#[test]
fn i64_type_and_context_errors() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "mix_add_lr",
            "fn main() -> i32 { let a: i32 = 1; let b: i64 = 2; return a + b; }",
            "both operands to be `i32` or both `i64`",
        ),
        (
            "mix_add_rl",
            "fn main() -> i32 { let a: i64 = 1; let b: i32 = 2; return 0; }",
            "",
        ),
        (
            "mix_eq",
            "fn main() -> i32 { let a: i32 = 1; let b: i64 = 2; if a == b { return 1; } return 0; }",
            "found `i64`",
        ),
        (
            "mix_bitand",
            "fn main() -> i32 { let a: i32 = 1; let b: i64 = 2; if (a & b) != 0 { return 1; } return 0; }",
            "both operands to be `i32` or both `i64`",
        ),
        (
            "mix_assign",
            "fn main() -> i32 { let a: i32 = 1; let mut b: i64 = 2; b = a; return 0; }",
            "expected `i64`, found `i32`",
        ),
        (
            "mix_let",
            "fn main() -> i32 { let b: i64 = 2; let a: i32 = b; return 0; }",
            "expected `i32`, found `i64`",
        ),
        (
            "mix_arg",
            "fn f(x: i64) -> i32 { return 0; } fn main() -> i32 { let a: i32 = 1; return f(a); }",
            "expected `i64`, found `i32`",
        ),
        (
            "mix_arg_literal",
            "fn f(x: i64) -> i32 { return 0; } fn main() -> i32 { let a: i32 = 1; return f(a + 0); }",
            "expected `i64`, found `i32`",
        ),
        (
            "mix_return",
            "fn f() -> i64 { return 1; } fn main() -> i32 { let a: i32 = f(); return a; }",
            "expected `i32`, found `i64`",
        ),
        (
            "mix_struct_field",
            "struct S { x: i64 } fn main() -> i32 { let a: i32 = 1; let s: S = S { x: a }; return 0; }",
            "expected `i64`, found `i32`",
        ),
        (
            "mix_array_elem",
            "fn main() -> i32 { let a: i32 = 1; let arr: [i64; 1] = [a]; return 0; }",
            "expected `i64`, found `i32`",
        ),
        (
            "mix_array_index",
            "fn main() -> i32 { let i: i64 = 0; let a: [i32; 2] = [1, 2]; return a[i]; }",
            "found `i64`",
        ),
        (
            "mix_print_i64",
            "fn main() -> i32 { let a: i32 = 1; print_i64(a); return 0; }",
            "expected `i64`, found `i32`",
        ),
        (
            "mix_shift_count_i32",
            "fn sh(a: i64, b: i32) -> i64 { return a << b; } fn main() -> i32 { return 0; }",
            "both operands to be `i32` or both `i64`",
        ),
        (
            "for_start_i64",
            "fn main() -> i32 { let n: i64 = 3; for i in n..5 { } return 0; }",
            "`for` range start must be `i32`, found `i64`",
        ),
        (
            "for_end_i64",
            "fn main() -> i32 { let n: i64 = 3; for i in 0..n { } return 0; }",
            "`for` range end must be `i32`, found `i64`",
        ),
        (
            "for_end_big_literal",
            "fn main() -> i32 { for i in 0..5000000000 { } return 0; }",
            "`for` range end must be `i32`, found `i64`",
        ),
        (
            "if_i64_cond",
            "fn main() -> i32 { let x: i64 = 1; if x { return 1; } return 0; }",
            "if condition must be `bool` or `i32`, found `i64`",
        ),
        (
            "while_i64_cond",
            "fn main() -> i32 { let x: i64 = 1; while x { return 1; } return 0; }",
            "while condition must be `bool` or `i32`, found `i64`",
        ),
        (
            "not_i64",
            "fn main() -> i32 { let x: i64 = 1; let y: i32 = !x; return y; }",
            "operator `!` requires a `bool` or `i32` operand, found `i64`",
        ),
        (
            "logical_i64",
            "fn main() -> i32 { let x: i64 = 1; let y: i64 = 2; if x && y { return 1; } return 0; }",
            "`i64` does not support `&&`/`||`",
        ),
        // M96 widened `extern "C"` to accept `i64` (covered by m96_pco_v3_and_systems).
        (
            "extern_c_struct_param",
            "struct S { x: i64 } extern \"C\" fn foo(x: S) -> i32; fn main() -> i32 { return 0; }",
            "extern \"C\" parameter",
        ),
        (
            "requires_i64",
            "fn f(x: i64) -> i32 requires x { return 0; } fn main() -> i32 { return 0; }",
            "found `i64`",
        ),
    ];
    for (tag, src, needle) in cases {
        if needle.is_empty() {
            continue;
        }
        let err = compile_expect_err(tag, src, &[]);
        assert!(err.contains(needle), "{tag}: expected `{needle}`, got:\n{err}");
    }

    // Explicit second direction of arithmetic mixing.
    let err = compile_expect_err(
        "mix_add_rl2",
        "fn main() -> i32 { let a: i64 = 1; let b: i32 = 2; let c: i64 = a + b; return 0; }",
        &[],
    );
    assert!(
        err.contains("both operands to be `i32` or both `i64`") && err.contains("i64") && err.contains("i32"),
        "mix_add_rl2: {err}"
    );

    // `requires`/`ensures` conditions are i32: comparing i64 is fine.
    let ok = r#"
fn f(x: i64) -> i32 requires x > 0 ensures result >= 0 {
    if x > 5000000000 { return 2; }
    return 1;
}
fn main() -> i32 {
    return f(5000000001) - 2 + f(1) - 1;
}
"#;
    assert_run_ok("contracts_i64_cmp", ok);

    // Constant contract checking still works for in-range i64 literals.
    let err = compile_expect_err(
        "contract_i64_const_violation",
        "fn f(x: i64) -> i32 requires x > 10 { return 0; } fn main() -> i32 { return f(5); }",
        &[],
    );
    assert!(err.contains("requires"), "contract_i64_const_violation: {err}");
}

// ---------------------------------------------------------------------------
// 8. Cranelift explicit rejection
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn i64_cranelift_rejected() {
    let cases: &[(&str, &str)] = &[
        (
            "cl_local",
            "fn main() -> i32 { let x: i64 = 1; let y: i64 = x + 2; return 0; }",
        ),
        (
            "cl_param_ret",
            "fn f(x: i64) -> i64 { return x; } fn main() -> i32 { return 0; }",
        ),
        (
            "cl_struct_field",
            "struct S { x: i64 } fn main() -> i32 { return 0; }",
        ),
        (
            "cl_print",
            "fn main() -> i32 { print_i64(1); return 0; }",
        ),
        (
            "cl_array",
            "fn main() -> i32 { let a: [i64; 2] = [1, 2]; return 0; }",
        ),
    ];
    for (tag, src) in cases {
        let err = compile_expect_err(tag, src, &["--backend=cranelift"]);
        assert!(
            err.contains("cranelift") && err.contains("`i64`"),
            "{tag}: expected explicit cranelift i64 diagnostic, got:\n{err}"
        );
    }
}

// ---------------------------------------------------------------------------
// 9. Freestanding support (including linking a C caller)
// ---------------------------------------------------------------------------

#[test]
fn i64_freestanding_object_and_c_caller() {
    let work = work_dir("free_i64");
    let src = work.0.join("lib.sting");
    let obj = work.0.join("lib.obj");
    std::fs::write(
        &src,
        r#"
pub fn mix64(a: i64, b: i64) -> i64 {
    let s: i64 = a + b;
    if s > 100 { return s - b; }
    return s * 3;
}
pub fn shift64(a: i64, b: i64) -> i64 {
    return (a << b) >> 1;
}
pub fn divmod64(a: i64, b: i64) -> i64 {
    return a / b + a % b;
}
pub fn neg64(a: i64) -> i64 {
    return -a;
}
"#,
    )
    .unwrap();
    let built = Command::new(sting_bin())
        .arg("obj")
        .arg("--freestanding")
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .output()
        .expect("run sting obj");
    assert!(
        built.status.success(),
        "freestanding i64 obj failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    let obj_bytes = std::fs::read(&obj).unwrap();
    assert!(!obj_bytes.is_empty());

    let caller_c = work.0.join("caller.c");
    let caller_obj = work.0.join("caller.obj");
    std::fs::write(
        &caller_c,
        r#"#include <stdint.h>
int64_t sting_mix64(int64_t a, int64_t b);
int64_t sting_shift64(int64_t a, int64_t b);
int64_t sting_divmod64(int64_t a, int64_t b);
int64_t sting_neg64(int64_t a);
int main(void) {
    if (sting_mix64(20, 22) != 126) return 1;
    if (sting_mix64(-10, 3) != -21) return 2;
    if (sting_mix64(5000000000LL, 3000000000LL) != 5000000000LL) return 3;
    if (sting_mix64(200, 22) != 200) return 9;
    if (sting_shift64(1, 4) != 8) return 4;
    if (sting_shift64(-16, 1) != -16) return 5;
    if (sting_shift64(1, 62) != 2305843009213693952LL) return 6;
    if (sting_divmod64(100, 7) != 16) return 7;
    if (sting_neg64(5000000000LL) != -5000000000LL) return 8;
    return 0;
}
"#,
    )
    .unwrap();
    sting::link::compile_c_to_obj_file(
        &std::fs::read_to_string(&caller_c).unwrap(),
        &caller_obj,
    )
    .expect("compile C caller");
    let caller_bytes = std::fs::read(&caller_obj).unwrap();
    let exe = work.0.join("c_calls_sting");
    sting::link::link_objs_to_exe(&[&obj_bytes, &caller_bytes], &exe, false)
        .expect("link C caller with freestanding i64 object");
    let run = Command::new(&exe).output().expect("run C caller");
    assert_eq!(run.status.code(), Some(0), "C caller observed wrong i64 results");
}

#[test]
fn i64_freestanding_rejects_hosted_print() {
    let work = work_dir("free_print");
    let src = work.0.join("lib.sting");
    let obj = work.0.join("lib.obj");
    std::fs::write(
        &src,
        "pub fn p() -> i32 { print_i64(5000000000); return 0; }\n",
    )
    .unwrap();
    let built = Command::new(sting_bin())
        .arg("obj")
        .arg("--freestanding")
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .output()
        .expect("run sting obj");
    assert!(!built.status.success(), "freestanding must reject print_i64");
    assert!(!obj.exists(), "freestanding must not leave an object on failure");
    let err = String::from_utf8_lossy(&built.stderr);
    assert!(
        err.contains("freestanding object") && err.contains("hosted"),
        "unexpected freestanding print error: {err}"
    );
}

// ---------------------------------------------------------------------------
// 10. Formatter round-trip and `sting check`
// ---------------------------------------------------------------------------

#[test]
fn i64_fmt_roundtrip() {
    let src = "fn main()->i32{let x:i64=5000000000;let y:i64=-9223372036854775808;let z:i64=9223372036854775807;let w:i64=(1+2)*x;return 0;}";
    let expected = "fn main() -> i32 {\n    let x: i64 = 5000000000;\n    let y: i64 = -9223372036854775808;\n    let z: i64 = 9223372036854775807;\n    let w: i64 = (1 + 2) * x;\n    return 0;\n}\n";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    assert_eq!(once, expected, "src: {src}");
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice, "src: {src}");

    let complex = "struct P{x:i64,y:i64}fn add(a:i64,b:i64)->i64{return a+b;}fn arr(a:[i64;2],o:Option<i64>)->i64{return a[0];}fn main()->i32{let p:P=P{x:5000000000,y:-5000000000};let o:Option<i64> = Some(5000000000);return 0;}";
    let f1 = sting::fmt::format_source("t.sting", complex, None).unwrap();
    let f2 = sting::fmt::format_source("t.sting", &f1, None).unwrap();
    assert_eq!(f1, f2, "format must be idempotent");
    for needle in [
        "x: i64",
        "a: i64, b: i64",
        "-> i64",
        "[i64; 2]",
        "Option<i64>",
        "5000000000",
        "-5000000000",
    ] {
        assert!(f1.contains(needle), "formatted output missing `{needle}`:\n{f1}");
    }
    // The formatted source still parses and checks.
    let (_, mut program) = sting::parse_source_in("t.sting", &f1, None).unwrap();
    sting::check::check("t.sting", &f1, &mut program).unwrap();
}

#[test]
fn i64_sting_check_accepts_and_rejects() {
    let work = work_dir("check_i64");
    let good = work.0.join("good.sting");
    let bad = work.0.join("bad.sting");
    std::fs::write(
        &good,
        "fn add(a: i64, b: i64) -> i64 { return a + b; }\nfn main() -> i32 { let x: i64 = add(5000000000, 1); if x > 0 { return 0; } return 1; }\n",
    )
    .unwrap();
    let ok = Command::new(sting_bin())
        .arg("check")
        .arg(&good)
        .output()
        .expect("run sting check");
    assert!(
        ok.status.success(),
        "sting check rejected valid i64 program:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(!work.0.join("good.exe").exists());

    std::fs::write(
        &bad,
        "fn main() -> i32 { let a: i32 = 1; let b: i64 = 2; return a + b; }\n",
    )
    .unwrap();
    let err = Command::new(sting_bin())
        .arg("check")
        .arg(&bad)
        .output()
        .expect("run sting check");
    assert!(!err.status.success(), "sting check must reject mixed i32/i64");
    let text = String::from_utf8_lossy(&err.stderr);
    assert!(
        text.contains("both operands to be `i32` or both `i64`"),
        "unexpected check error: {text}"
    );
}
