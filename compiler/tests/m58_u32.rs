//! M58: first-class 32-bit unsigned integer `u32`.
//! - literals: full range `0..=4294967295`; unsuffixed literals are contextually
//!   `u32` when the expected type is `u32`; `4294967296` is rejected
//! - checked `+ - * / %` with unsigned 32-bit semantics and runtime traps
//!   (`error: arithmetic overflow` on overflow/underflow, `error: division by
//!   zero`); unary `-` is rejected (`unsigned u32 has no negation`)
//! - comparisons/equality `== != < <= > >=` are unsigned and return `i32`
//! - bitwise `& | ^` with M49 precedence; shifts `<< >>` take a `u32` count in
//!   `0..=31`, `>>` is logical, `<<` truncates to 32 bits; `x ^ 4294967295`
//!   is the NOT idiom (`x ^ -1` is rejected because unary `-` is rejected)
//! - `print_u32(x: u32) -> i32` prints decimal via `%u` without a newline
//! - struct fields, `[u32; N]` arrays (read + write), `Option<u32>`,
//!   `Result<u32, i32>`, enum payloads and trait methods
//! - mixed `i32`/`i64`/`u64`/`u32` operations, assignments, args, returns,
//!   fields, array elements and indexes are explicit errors; `u32` array
//!   indexes and `for` bounds are rejected
//! - Cranelift rejects `u32` naming Cranelift and `u32`; `--freestanding`
//!   supports the `u32` runtime helpers and rejects hosted `print_u32`
//! - `comptime` rejects `u32` literals (i32 only); contracts accept `u32`
//!   comparisons; constant contract folding skips `u32` expressions (runtime
//!   contract check covers them, like `u64`)
//! - formatter preserves `u32` types and literals; `sting check` accepts `u32`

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
    let d = std::env::temp_dir().join(format!("sting-m58-{}-{n}-{tag}", std::process::id()));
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

const U32_MAX: &str = "4294967295";

// ---------------------------------------------------------------------------
// 1. Literals, checked arithmetic and contextual literal typing
// ---------------------------------------------------------------------------

#[test]
fn u32_literals_and_arithmetic_ok() {
    let src = r#"
fn add(a: u32, b: u32) -> u32 { return a + b; }
fn sub(a: u32, b: u32) -> u32 { return a - b; }
fn mul(a: u32, b: u32) -> u32 { return a * b; }
fn div(a: u32, b: u32) -> u32 { return a / b; }
fn rem(a: u32, b: u32) -> u32 { return a % b; }

fn main() -> i32 {
    let zero: u32 = 0;
    let one: u32 = 1;
    let a: u32 = 4000000000;
    let b: u32 = 3000000000;
    if a + 294967295 != 4294967295 { return 1; }
    if a - b != 1000000000 { return 2; }
    if a + 200000000 != 4200000000 { return 3; }
    if a / 3 != 1333333333 { return 4; }
    if a % 3 != 1 { return 5; }

    // runtime helpers, not folded away
    if add(4000000000, 200000000) != 4200000000 { return 6; }
    if sub(4000000000, 3000000000) != 1000000000 { return 7; }
    if sub(a, one) != 3999999999 { return 8; }
    if mul(100000, 40000) != 4000000000 { return 9; }
    if div(4294967295, 3) != 1431655765 { return 10; }
    if rem(4294967295, 7) != 3 { return 11; }
    if add(zero, zero) != 0 { return 12; }

    // full unsigned 32-bit range (high bit is not a sign bit)
    let max: u32 = 4294967295;
    if max - 1 != 4294967294 { return 13; }
    if max / 1 != max { return 14; }
    if max % 1 != 0 { return 15; }
    if max % 10 != 5 { return 16; }
    if max / 10 != 429496729 { return 17; }
    if max + zero != max { return 18; }
    if max * 1 != max { return 19; }
    if max * 0 != 0 { return 20; }
    if zero + max != max { return 21; }
    let hi: u32 = 2147483648;
    if hi / 2 != 1073741824 { return 22; }
    if hi % 3 != 2 { return 23; }
    if hi - one != 2147483647 { return 24; }
    if hi + (hi - 1) != max { return 25; }
    let h2: u32 = 1073741824 * 2;
    if h2 != hi { return 26; }
    if add(max, 0) != max { return 27; }
    if sub(hi, hi) != 0 { return 28; }
    if mul(hi, 1) != hi { return 29; }
    if max % 2 != 1 { return 30; }

    // literals adapt to a u32 context; i32 default is unchanged
    let l1: u32 = 1 + a;
    if l1 != 4000000001 { return 31; }
    let l2: u32 = a + 1;
    if l2 != 4000000001 { return 32; }
    let l3: u32 = 1 + 2;
    if l3 != 3 { return 33; }
    let l4: u32 = (1 + 2) * 1000000;
    if l4 != 3000000 { return 34; }
    let l5: u32 = 0;
    if l5 != 0 { return 35; }
    if max != 4294967295 { return 36; }

    let i: i32 = 2147483647;
    if i + 0 != 2147483647 { return 37; }
    let k: i32 = 7 / 2;
    if k != 3 { return 38; }
    return 0;
}
"#;
    assert_run_ok("u32_arith_ok", src);
}

#[test]
fn u32_literal_bounds_and_compile_time_errors() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "lit_u32_max_ok_bare_check",
            "fn main() -> i32 { let x: u32 = 4294967295; return 0; }",
            "",
        ),
        (
            "lit_u32_overflow",
            "fn main() -> i32 { let x: u32 = 4294967296; return 0; }",
            "does not fit in `u32`",
        ),
        (
            "lit_u32_max_plus_one_expr",
            "fn main() -> i32 { let x: u32 = 4294967296 - 1; return 0; }",
            "does not fit in `u32`",
        ),
        (
            "lit_u32_in_arg",
            "fn f(x: u32) -> i32 { return 0; } fn main() -> i32 { return f(4294967296); }",
            "does not fit in `u32`",
        ),
        (
            "lit_u32_in_i32",
            "fn main() -> i32 { let x: i32 = 4294967295; return 0; }",
            "does not fit in `i32`",
        ),
        (
            "lit_u32_huge_beyond_lexer",
            "fn main() -> i32 { let x: u32 = 99999999999999999999999; return 0; }",
            "does not fit in u64",
        ),
        (
            "lit_u32_suffix",
            "fn main() -> i32 { let x: u32 = 1u32; return 0; }",
            "invalid integer suffix",
        ),
        (
            "lit_u32_hex_empty",
            "fn main() -> i32 { let x: u32 = 0x; return 0; }",
            "expected digits",
        ),
        (
            "return_big_literal_for_u32",
            "fn f() -> u32 { return 4294967296; } fn main() -> i32 { return 0; }",
            "does not fit in `u32`",
        ),
        (
            "return_u32_for_i32",
            "fn f() -> u32 { return 1; } fn main() -> i32 { return f(); }",
            "expected `i32`, found `u32`",
        ),
        (
            "add_overflow_const",
            "fn main() -> i32 { let x: u32 = 4294967295 + 1; return 0; }",
            "arithmetic overflowed `u32`",
        ),
        (
            "add_overflow_const_small",
            "fn main() -> i32 { let x: u32 = 1 + 4294967295; return 0; }",
            "arithmetic overflowed `u32`",
        ),
        (
            "sub_underflow_const",
            "fn main() -> i32 { let x: u32 = 0 - 1; return 0; }",
            "arithmetic overflowed `u32`",
        ),
        (
            "sub_underflow_const_hi",
            "fn main() -> i32 { let x: u32 = 1 - 4294967295; return 0; }",
            "arithmetic overflowed `u32`",
        ),
        (
            "mul_overflow_const",
            "fn main() -> i32 { let x: u32 = 4294967295 * 2; return 0; }",
            "arithmetic overflowed `u32`",
        ),
        (
            "mul_overflow_const_pow2",
            "fn main() -> i32 { let x: u32 = 65536 * 65536; return 0; }",
            "arithmetic overflowed `u32`",
        ),
        (
            "mul_overflow_i32_range_not_i64",
            "fn main() -> i32 { let x: u32 = 2147483648 * 2; return 0; }",
            "arithmetic overflowed `u32`",
        ),
        (
            "div_zero_const",
            "fn main() -> i32 { let x: u32 = 1 / 0; return 0; }",
            "division by zero",
        ),
        (
            "rem_zero_const",
            "fn main() -> i32 { let x: u32 = 1 % 0; return 0; }",
            "division by zero",
        ),
        (
            "shl_32_const",
            "fn f(a: u32) -> u32 { return a << 32; } fn main() -> i32 { return 0; }",
            "shift count out of range",
        ),
        (
            "shr_32_const",
            "fn f(a: u32) -> u32 { return a >> 32; } fn main() -> i32 { return 0; }",
            "shift count out of range",
        ),
        (
            "shl_neg_const",
            "fn f(a: u32) -> u32 { return a << -1; } fn main() -> i32 { return 0; }",
            "unsigned `u32` has no negation",
        ),
        (
            "neg_u32_literal",
            "fn main() -> i32 { let x: u32 = -1; return 0; }",
            "unsigned `u32` has no negation",
        ),
        (
            "neg_u32_big_literal",
            "fn main() -> i32 { let x: u32 = -4294967295; return 0; }",
            "unsigned `u32` has no negation",
        ),
        (
            "neg_u32_i64_min_literal",
            "fn main() -> i32 { let x: u32 = -9223372036854775808; return 0; }",
            "unsigned `u32` has no negation",
        ),
        (
            "neg_u32_const_expr",
            "fn main() -> i32 { let x: u32 = -(1 << 31); return 0; }",
            "unsigned `u32` has no negation",
        ),
        (
            "neg_u32_var_expr",
            "fn main() -> i32 { let one: u32 = 1; let x: u32 = -(one << 31); return 0; }",
            "unsigned `u32` has no negation",
        ),
        (
            "neg_u32_var",
            "fn f(x: u32) -> u32 { return -x; } fn main() -> i32 { return 0; }",
            "cannot negate a `u32` value",
        ),
        (
            "neg_u32_func_result",
            "fn g() -> u32 { return 5; } fn main() -> i32 { let x: u32 = -g(); return 0; }",
            "cannot negate a `u32` value",
        ),
        (
            "mix_xor_neg1",
            "fn main() -> i32 { let a: u32 = 1; let b: u32 = a ^ -1; return 0; }",
            "unsigned `u32` has no negation",
        ),
        (
            "comptime_u32_literal",
            "fn main() -> i32 { return comptime(3000000000); }",
            "`comptime` supports only `i32`",
        ),
        (
            "comptime_u32_max_literal",
            "fn main() -> i32 { return comptime(4294967295); }",
            "`comptime` supports only `i32`",
        ),
        (
            "comptime_u32_expr",
            "fn f(x: u32) -> i32 { return comptime(x); } fn main() -> i32 { return 0; }",
            "not a compile-time integer",
        ),
    ];
    for (tag, src, needle) in cases {
        if needle.is_empty() {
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
                "{tag}: expected success, got:\n{}",
                String::from_utf8_lossy(&built.stderr)
            );
            continue;
        }
        let err = compile_expect_err(tag, src, &[]);
        assert!(err.contains(needle), "{tag}: expected `{needle}`, got:\n{err}");
    }
}

// ---------------------------------------------------------------------------
// 2. Runtime checked-arithmetic traps (unsigned 32-bit semantics)
// ---------------------------------------------------------------------------

#[test]
fn u32_runtime_arithmetic_traps() {
    let helpers = r#"
fn add(a: u32, b: u32) -> u32 { return a + b; }
fn sub(a: u32, b: u32) -> u32 { return a - b; }
fn mul(a: u32, b: u32) -> u32 { return a * b; }
fn div(a: u32, b: u32) -> u32 { return a / b; }
fn rem(a: u32, b: u32) -> u32 { return a % b; }
"#;
    let add_overflow = format!(
        "{helpers}\nfn main() -> i32 {{ let a: u32 = 4294967295; let b: u32 = 1; let c: u32 = add(a, b); if c == 0 {{ return 1; }} return 0; }}"
    );
    assert_runtime_trap("u32_rt_add_overflow", &add_overflow, "error: arithmetic overflow");

    let add_ok = format!(
        "{helpers}\nfn main() -> i32 {{ let a: u32 = 4294967294; let b: u32 = 1; let c: u32 = add(a, b); if c != 4294967295 {{ return 1; }} return 0; }}"
    );
    assert_run_ok("u32_rt_add_ok", &add_ok);

    let sub_underflow = format!(
        "{helpers}\nfn main() -> i32 {{ let a: u32 = 0; let b: u32 = 1; let c: u32 = sub(a, b); if c == 0 {{ return 1; }} return 0; }}"
    );
    assert_runtime_trap("u32_rt_sub_underflow", &sub_underflow, "error: arithmetic overflow");

    let mul_overflow = format!(
        "{helpers}\nfn main() -> i32 {{ let a: u32 = 65536; let b: u32 = 65536; let c: u32 = mul(a, b); if c == 0 {{ return 1; }} return 0; }}"
    );
    assert_runtime_trap("u32_rt_mul_overflow", &mul_overflow, "error: arithmetic overflow");

    let div_zero = format!(
        "{helpers}\nfn main() -> i32 {{ let a: u32 = 1; let b: u32 = 0; let c: u32 = div(a, b); if c == 0 {{ return 1; }} return 0; }}"
    );
    assert_runtime_trap("u32_rt_div_zero", &div_zero, "error: division by zero");

    let rem_zero = format!(
        "{helpers}\nfn main() -> i32 {{ let a: u32 = 1; let b: u32 = 0; let c: u32 = rem(a, b); if c == 0 {{ return 1; }} return 0; }}"
    );
    assert_runtime_trap("u32_rt_rem_zero", &rem_zero, "error: division by zero");

    let hi_ok = format!(
        "{helpers}\nfn main() -> i32 {{ let hi: u32 = 2147483648; let one: u32 = 1; if add(hi, hi - one) != 4294967295 {{ return 1; }} if sub(hi, 2147483647) != 1 {{ return 2; }} if mul(hi, 1) != hi {{ return 3; }} if div(4294967295, hi) != 1 {{ return 4; }} if rem(4294967295, hi) != 2147483647 {{ return 5; }} return 0; }}"
    );
    assert_run_ok("u32_rt_hi_ok", &hi_ok);
}

// ---------------------------------------------------------------------------
// 3. print_u32
// ---------------------------------------------------------------------------

#[test]
fn print_u32_exact_stdout() {
    let src = r#"
fn main() -> i32 {
    print_u32(0);
    print_u32(1);
    print_u32(2147483647);
    print_u32(2147483648);
    print_u32(4294967295);
    print_u32(4294967295 - 1);
    return 0;
}
"#;
    let out = compile_and_run("print_u32", src, &[]);
    assert_eq!(out.status.code(), Some(0), "print_u32: wrong exit");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "012147483647214748364842949672954294967294"
    );

    // Same convention as print_i32/print_i64/print_u64: no newline is added by
    // the builtin, and the call expression yields i32 0.
    let src2 = r#"
fn main() -> i32 {
    print_i64(-1);
    println("");
    print_u32(4294967295);
    println("");
    let r: i32 = print_u32(7);
    if r != 0 { return 1; }
    return 0;
}
"#;
    let out2 = compile_and_run("print_u32_lines", src2, &[]);
    assert_eq!(out2.status.code(), Some(0), "print_u32_lines: wrong exit");
    assert_eq!(
        String::from_utf8_lossy(&out2.stdout),
        "-1\n4294967295\n7"
    );
}

// ---------------------------------------------------------------------------
// 4. Comparisons, equality and control flow
// ---------------------------------------------------------------------------

#[test]
fn u32_comparisons_and_control_flow() {
    let src = r#"
fn max32(a: u32, b: u32) -> u32 {
    if a > b { return a; }
    return b;
}
fn min32(a: u32, b: u32) -> u32 {
    if a < b { return a; }
    return b;
}
fn count_down(n: u32) -> u32 {
    let mut k: u32 = n;
    let mut steps: u32 = 0;
    while k > 0 {
        k = k - 1;
        steps = steps + 1;
    }
    return steps;
}
enum Flag { High, Low(u32) }
fn pick(x: u32) -> u32 {
    let mut f: Flag = Flag::High;
    if x <= 2147483647 { f = Flag::Low(x); }
    return match f {
        Flag::High => x,
        Flag::Low(v) => v + 1,
    };
}
fn main() -> i32 {
    let max: u32 = 4294967295;
    let hi: u32 = 2147483648;
    let lo: u32 = 2147483647;
    if !(max > 0) { return 1; }
    if !(0 < max) { return 2; }
    if !(max >= max) { return 3; }
    if !(max <= max) { return 4; }
    if max == 0 { return 5; }
    if !(max != 0) { return 6; }
    if !(hi > lo) { return 7; }
    if hi <= lo { return 8; }
    if lo >= hi { return 9; }
    if hi < 0 { return 10; }
    if !(0 <= hi) { return 11; }
    if !(lo < hi + 1) { return 12; }
    if max != 4294967295 { return 13; }
    // literal on the left adopts the u32 right operand
    if !(4294967294 < max) { return 14; }
    if 4294967295 <= hi { return 15; }
    if max32(hi, lo) != hi { return 16; }
    if max32(max, 0) != max { return 17; }
    if min32(hi, lo) != lo { return 18; }
    if min32(max, 0) != 0 { return 19; }
    if count_down(5) != 5 { return 20; }
    if count_down(0) != 0 { return 21; }
    if pick(max) != max { return 22; }
    if pick(lo) != hi { return 23; }
    let mut x: u32 = 10;
    if x == 10 { x = x + 1; } else { x = 0; }
    if x != 11 { return 24; }
    let mut flag: u32 = 0;
    if hi > lo { flag = 1; }
    if flag != 1 { return 25; }
    return 0;
}
"#;
    assert_run_ok("u32_cmp", src);
}

// ---------------------------------------------------------------------------
// 5. Bitwise and shift ops on u32
// ---------------------------------------------------------------------------

#[test]
fn u32_bitwise_shift_ops_and_precedence() {
    let src = r#"
fn shl(a: u32, b: u32) -> u32 { return a << b; }
fn shr(a: u32, b: u32) -> u32 { return a >> b; }
fn bits(a: u32, b: u32) -> u32 { return (a & b) | (a ^ b); }
fn main() -> i32 {
    let one: u32 = 1;
    let max: u32 = 4294967295;
    let hi: u32 = 2147483648;

    // shifts: 0 and 31; << truncates to 32 bits; >> is logical (unsigned)
    if one << 0 != 1 { return 1; }
    if one << 31 != 2147483648 { return 2; }
    if one << 30 != 1073741824 { return 3; }
    if max >> 0 != max { return 4; }
    if max >> 1 != 2147483647 { return 5; }
    if max >> 31 != 1 { return 6; }
    if hi >> 31 != 1 { return 7; }
    if hi >> 1 != 1073741824 { return 8; }
    if max << 1 != 4294967294 { return 9; }
    if hi << 1 != 0 { return 10; }
    if shl(one, 31) != 2147483648 { return 11; }
    if shl(max, 1) != 4294967294 { return 12; }
    if shl(hi, 1) != 0 { return 13; }
    if shr(hi, 31) != 1 { return 14; }
    if shr(max, 1) != 2147483647 { return 15; }

    // bitwise & | ^ and NOT via x ^ 4294967295
    if (255 & 15) != 15 { return 16; }
    if (240 | 15) != 255 { return 17; }
    if (255 ^ 15) != 240 { return 18; }
    if (max & 255) != 255 { return 19; }
    if (max | 0) != max { return 20; }
    if (max ^ max) != 0 { return 21; }
    let x: u32 = 252645135;
    if (x ^ 4294967295) != 4042322160 { return 22; }
    if (x ^ max) + x != max { return 23; }
    if bits(255, 15) != 255 { return 24; }

    // precedence: | < ^ < & < shifts < + - < * / %
    let a: u32 = 4 | 1 ^ 3 & 1;
    if a != 4 { return 25; }
    let b: u32 = 5 & 3 + 1;
    if b != 4 { return 26; }
    let c: u32 = 1 + 2 << 3;
    if c != 24 { return 27; }
    let d: u32 = 1 << 2 + 1;
    if d != 8 { return 28; }
    let e: u32 = 5 & 1 << 2;
    if e != 4 { return 29; }
    let f: u32 = 1 | 2 + 1;
    if f != 3 { return 30; }
    let g: u32 = 1 + 2 * 3 << 1;
    if g != 14 { return 31; }
    return 0;
}
"#;
    assert_run_ok("u32_bitwise_shift", src);
}

#[test]
fn u32_runtime_shift_range_traps() {
    let shl = r#"
fn shl(a: u32, b: u32) -> u32 { return a << b; }
fn main() -> i32 {
    let one: u32 = 1;
    let n: u32 = 32;
    let r: u32 = shl(one, n);
    if r == 0 { return 1; }
    return 0;
}
"#;
    assert_runtime_trap("u32_rt_shl_32", shl, "error: shift count out of range");

    let shr = r#"
fn shr(a: u32, b: u32) -> u32 { return a >> b; }
fn main() -> i32 {
    let hi: u32 = 2147483648;
    let n: u32 = 32;
    let r: u32 = shr(hi, n);
    if r == 0 { return 1; }
    return 0;
}
"#;
    assert_runtime_trap("u32_rt_shr_32", shr, "error: shift count out of range");

    let huge = r#"
fn shl(a: u32, b: u32) -> u32 { return a << b; }
fn main() -> i32 {
    let one: u32 = 1;
    let n: u32 = 4294967295;
    let r: u32 = shl(one, n);
    if r == 0 { return 1; }
    return 0;
}
"#;
    assert_runtime_trap("u32_rt_shl_huge", huge, "error: shift count out of range");
}

// ---------------------------------------------------------------------------
// 6. Functions, structs, arrays, Option/Result, enums, traits
// ---------------------------------------------------------------------------

#[test]
fn u32_structs_arrays_options_results_enums_traits() {
    let src = r#"
struct Pair { lo: u32, hi: u32 }
enum E { A, B(u32), C { v: u32 } }
trait Val { fn get(self) -> u32; }
struct BoxU { v: u32 }
impl Val for BoxU { fn get(self) -> u32 { return self.v; } }

fn make_pair(lo: u32, hi: u32) -> Pair { return Pair { lo: lo, hi: hi }; }
fn sum_pair(p: Pair) -> u32 {
    let s: u32 = p.lo + p.hi;
    return s;
}
fn bump(x: u32) -> u32 { return x + 1; }
fn opt_wrap(x: u32) -> Option<u32> { return Some(x); }
fn res_wrap(x: u32) -> Result<u32, i32> {
    if x > 0 { return Ok(x); }
    return Err(1);
}
fn take_arr(a: [u32; 3]) -> u32 { return a[0] + a[1] + a[2]; }
fn main() -> i32 {
    let max: u32 = 4294967295;
    let hi: u32 = 2147483648;
    if bump(0) != 1 { return 1; }
    if bump(max - 1) != max { return 2; }

    let p: Pair = make_pair(hi, 2147483647);
    if p.lo != hi { return 3; }
    if p.hi != 2147483647 { return 4; }
    if sum_pair(p) != max { return 5; }
    let mut mp: Pair = Pair { lo: 1, hi: 2 };
    mp.lo = max;
    mp.hi = mp.lo - 1;
    if mp.lo != max { return 6; }
    if mp.hi != 4294967294 { return 7; }

    let a: [u32; 3] = [1, 2147483648, 2147483646];
    if a[0] != 1 { return 8; }
    if a[1] != hi { return 9; }
    if a[2] != 2147483646 { return 10; }
    if take_arr(a) != max { return 11; }
    let mut w: [u32; 2] = [1, 2];
    w[0] = max;
    w[1] = w[0] - 1;
    if w[0] != max { return 12; }
    if w[1] != 4294967294 { return 13; }
    let mut k: i32 = 1;
    while k < 2 {
        w[k] = w[k] + 1;
        k = k + 1;
    }
    if w[1] != max { return 14; }

    let o: Option<u32> = opt_wrap(hi);
    let got: u32 = match o {
        Some(v) => v,
        None => 0,
    };
    if got != hi { return 15; }

    let r: Result<u32, i32> = res_wrap(max);
    let rv: u32 = match r {
        Ok(v) => v,
        Err(e) => 0,
    };
    if rv != max { return 16; }
    let r2: Result<u32, i32> = res_wrap(0);
    let ev: i32 = match r2 {
        Ok(v) => 0,
        Err(e) => e,
    };
    if ev != 1 { return 17; }

    let e1: E = E::A;
    let e2: E = E::B(max);
    let e3: E = E::C { v: hi };
    let v2: u32 = match e2 {
        E::A => 0,
        E::B(v) => v,
        E::C { v } => v,
    };
    if v2 != max { return 18; }
    let v1: u32 = match e1 {
        E::A => 7,
        E::B(v) => v,
        E::C { v } => v,
    };
    if v1 != 7 { return 19; }
    let v3: u32 = match e3 {
        E::A => 0,
        E::B(v) => v,
        E::C { v } => v,
    };
    if v3 != hi { return 20; }

    let b: BoxU = BoxU { v: max - 1 };
    let g: u32 = b.get();
    if g != max - 1 { return 21; }
    let b2: BoxU = BoxU { v: 7 };
    if bump(b2.get()) != 8 { return 22; }
    return 0;
}
"#;
    assert_run_ok("u32_aggregates", src);
}

// ---------------------------------------------------------------------------
// 7. Mixed-type and unsupported-context diagnostics
// ---------------------------------------------------------------------------

#[test]
fn u32_type_and_context_errors() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "mix_add_u32_i32",
            "fn main() -> i32 { let a: u32 = 1; let b: i32 = 2; let c: u32 = a + b; return 0; }",
            "both operands to be `i32`, both `i64`, both `u64`, or both `u32`",
        ),
        (
            "mix_add_u32_i32_order",
            "fn main() -> i32 { let a: u32 = 1; let b: i32 = 2; let c: u32 = a + b; return 0; }",
            "found `u32` and `i32`",
        ),
        (
            "mix_add_i32_u32",
            "fn main() -> i32 { let a: i32 = 1; let b: u32 = 2; let c: i32 = a + b; return 0; }",
            "found `i32` and `u32`",
        ),
        (
            "mix_add_u32_i64",
            "fn main() -> i32 { let a: u32 = 1; let b: i64 = 2; let c: u32 = a + b; return 0; }",
            "found `u32` and `i64`",
        ),
        (
            "mix_add_u32_u64",
            "fn main() -> i32 { let a: u32 = 1; let b: u64 = 2; let c: u32 = a + b; return 0; }",
            "found `u32` and `u64`",
        ),
        (
            "mix_eq_u32_i32",
            "fn main() -> i32 { let a: u32 = 1; let b: i32 = 2; if a == b { return 1; } return 0; }",
            "found `u32` and `i32`",
        ),
        (
            "mix_cmp_u32_i64",
            "fn main() -> i32 { let a: u32 = 1; let b: i64 = 2; if a < b { return 1; } return 0; }",
            "found `u32` and `i64`",
        ),
        (
            "mix_bitand_u32_i32",
            "fn main() -> i32 { let a: u32 = 1; let b: i32 = 2; if (a & b) != 0 { return 1; } return 0; }",
            "both operands to be `i32`, both `i64`, both `u64`, or both `u32`",
        ),
        (
            "mix_shift_count_i32",
            "fn sh(a: u32, b: i32) -> u32 { return a << b; } fn main() -> i32 { return 0; }",
            "found `u32` and `i32`",
        ),
        (
            "mix_shift_value_i32",
            "fn sh(a: i32, b: u32) -> i32 { return a << b; } fn main() -> i32 { return 0; }",
            "found `i32` and `u32`",
        ),
        (
            "mix_assign",
            "fn main() -> i32 { let a: i32 = 1; let mut b: u32 = 2; b = a; return 0; }",
            "expected `u32`, found `i32`",
        ),
        (
            "mix_assign_i64",
            "fn main() -> i32 { let a: i64 = 1; let mut b: u32 = 2; b = a; return 0; }",
            "expected `u32`, found `i64`",
        ),
        (
            "mix_assign_u32_to_i32",
            "fn main() -> i32 { let a: u32 = 1; let mut b: i32 = 2; b = a; return 0; }",
            "expected `i32`, found `u32`",
        ),
        (
            "mix_let",
            "fn main() -> i32 { let b: u32 = 2; let a: i32 = b; return 0; }",
            "expected `i32`, found `u32`",
        ),
        (
            "mix_let_i64",
            "fn main() -> i32 { let b: u32 = 2; let a: i64 = b; return 0; }",
            "expected `i64`, found `u32`",
        ),
        (
            "mix_let_u64",
            "fn main() -> i32 { let b: u32 = 2; let a: u64 = b; return 0; }",
            "expected `u64`, found `u32`",
        ),
        (
            "mix_arg",
            "fn f(x: u32) -> i32 { return 0; } fn main() -> i32 { let a: i32 = 1; return f(a); }",
            "expected `u32`, found `i32`",
        ),
        (
            "mix_arg_i64",
            "fn f(x: u32) -> i32 { return 0; } fn main() -> i32 { let a: i64 = 1; return f(a); }",
            "expected `u32`, found `i64`",
        ),
        (
            "mix_arg_u32_for_i64",
            "fn f(x: i64) -> i32 { return 0; } fn main() -> i32 { let a: u32 = 1; return f(a); }",
            "expected `i64`, found `u32`",
        ),
        (
            "mix_return",
            "fn f() -> u32 { return 1; } fn main() -> i32 { let a: i32 = f(); return a; }",
            "expected `i32`, found `u32`",
        ),
        (
            "mix_return_field",
            "fn f() -> i32 { return 1; } fn g() -> u32 { return f(); } fn main() -> i32 { return 0; }",
            "expected `u32`, found `i32`",
        ),
        (
            "mix_struct_field",
            "struct S { x: u32 } fn main() -> i32 { let a: i32 = 1; let s: S = S { x: a }; return 0; }",
            "expected `u32`, found `i32`",
        ),
        (
            "mix_struct_field_i64",
            "struct S { x: u32 } fn main() -> i32 { let a: i64 = 1; let s: S = S { x: a }; return 0; }",
            "expected `u32`, found `i64`",
        ),
        (
            "mix_array_elem",
            "fn main() -> i32 { let a: i32 = 1; let arr: [u32; 1] = [a]; return 0; }",
            "expected `u32`, found `i32`",
        ),
        (
            "mix_array_elem_i64",
            "fn main() -> i32 { let a: i64 = 1; let arr: [u32; 1] = [a]; return 0; }",
            "expected `u32`, found `i64`",
        ),
        (
            "mix_array_index",
            "fn main() -> i32 { let i: u32 = 0; let a: [i32; 2] = [1, 2]; return a[i]; }",
            "expected `i32`, found `u32`",
        ),
        (
            "mix_array_index_u32_arr",
            "fn main() -> i32 { let i: u32 = 0; let a: [u32; 2] = [1, 2]; return a[i] == 1; }",
            "expected `i32`, found `u32`",
        ),
        (
            "mix_array_assign_index",
            "fn main() -> i32 { let i: u32 = 0; let mut a: [u32; 2] = [1, 2]; a[i] = 5; return 0; }",
            "expected `i32`, found `u32`",
        ),
        (
            "mix_print_u32",
            "fn main() -> i32 { let a: i32 = 1; print_u32(a); return 0; }",
            "expected `u32`, found `i32`",
        ),
        (
            "mix_print_u32_i64",
            "fn main() -> i32 { let a: i64 = 1; print_u32(a); return 0; }",
            "expected `u32`, found `i64`",
        ),
        (
            "mix_print_u32_u64",
            "fn main() -> i32 { let a: u64 = 1; print_u32(a); return 0; }",
            "expected `u32`, found `u64`",
        ),
        (
            "mix_print_i64_u32",
            "fn main() -> i32 { let a: u32 = 1; print_i64(a); return 0; }",
            "expected `i64`, found `u32`",
        ),
        (
            "mix_print_i32_u32",
            "fn main() -> i32 { let a: u32 = 1; print_i32(a); return 0; }",
            "expected `i32`, found `u32`",
        ),
        (
            "for_start_u32",
            "fn main() -> i32 { let n: u32 = 3; for i in n..5 { } return 0; }",
            "`for` range start must be `i32`, found `u32`",
        ),
        (
            "for_end_u32",
            "fn main() -> i32 { let n: u32 = 3; for i in 0..n { } return 0; }",
            "`for` range end must be `i32`, found `u32`",
        ),
        (
            "if_u32_cond",
            "fn main() -> i32 { let x: u32 = 1; if x { return 1; } return 0; }",
            "if condition must be `bool` or `i32`, found `u32`",
        ),
        (
            "while_u32_cond",
            "fn main() -> i32 { let x: u32 = 1; while x { return 1; } return 0; }",
            "while condition must be `bool` or `i32`, found `u32`",
        ),
        (
            "not_u32",
            "fn main() -> i32 { let x: u32 = 1; let y: i32 = !x; return y; }",
            "operator `!` requires a `bool` or `i32` operand, found `u32`",
        ),
        (
            "logical_and_u32",
            "fn main() -> i32 { let x: u32 = 1; let y: u32 = 2; if x && y { return 1; } return 0; }",
            "`u32` does not support `&&`/`||`",
        ),
        (
            "logical_or_u32",
            "fn main() -> i32 { let x: u32 = 1; let y: i32 = 2; if x || y { return 1; } return 0; }",
            "`u32` does not support `&&`/`||`",
        ),
        // M96 widened `extern "C"` to accept `u32` (covered by m96_pco_v3_and_systems).
        (
            "extern_c_struct_param",
            "struct S { x: u32 } extern \"C\" fn foo(x: S) -> i32; fn main() -> i32 { return 0; }",
            "extern \"C\" parameter",
        ),
        (
            "extern_c_struct_ret",
            "struct S { x: u32 } extern \"C\" fn foo() -> S; fn main() -> i32 { return 0; }",
            "extern \"C\" return type must be",
        ),
        (
            "requires_u32",
            "fn f(x: u32) -> i32 requires x { return 0; } fn main() -> i32 { return 0; }",
            "`requires` must be an `i32` condition, found `u32`",
        ),
        (
            "ensures_u32",
            "fn f(x: u32) -> u32 ensures result { return x; } fn main() -> i32 { return 0; }",
            "`ensures` must be an `i32` condition, found `u32`",
        ),
        (
            "payload_u32_ok_check",
            "enum E { A(u32) } fn main() -> i32 { let e: E = E::A(4294967295); return match e { E::A(v) => (v == 4294967295) as i32, }; }",
            "",
        ),
    ];
    for (tag, src, needle) in cases {
        if needle.is_empty() {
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
                "{tag}: expected success, got:\n{}",
                String::from_utf8_lossy(&built.stderr)
            );
            continue;
        }
        let err = compile_expect_err(tag, src, &[]);
        assert!(err.contains(needle), "{tag}: expected `{needle}`, got:\n{err}");
    }

    // requires/ensures conditions are i32: comparing u32 values is fine.
    let ok = r#"
fn f(x: u32) -> u32 requires x > 0 ensures result >= x {
    if x > 4294967294 { return x; }
    return x + 1;
}
fn main() -> i32 {
    let r1: u32 = f(1);
    if r1 != 2 { return 1; }
    let mx: u32 = 4294967295;
    let r2: u32 = f(mx - 1);
    if r2 != mx { return 2; }
    let r3: u32 = f(mx);
    if r3 != mx { return 3; }
    return 0;
}
"#;
    assert_run_ok("contracts_u32_cmp", ok);

    // High-bit literals in contracts and comparisons with u32 operands adopt u32.
    assert_run_ok(
        "contract_u32_hi_lit_cmp",
        "fn f(x: u32) -> i32 requires x > 4294967294 { return 0; } fn main() -> i32 { let mx: u32 = 4294967295; return f(mx); }",
    );
    assert_run_ok(
        "u32_lit_left_cmp",
        "fn main() -> i32 { let x: u32 = 4000000000; if !(x < 4000000001) { return 1; } if !(3999999999 < x) { return 2; } if 4000000001 <= x { return 3; } if !(4000000000 <= x) { return 4; } return 0; }",
    );

    // Constant contract folding is an i32 evaluator and skips u32 expressions
    // (like u64); the runtime contract check still rejects the constant call.
    assert_runtime_trap(
        "contract_u32_skip_fold_runtime_violation",
        "fn f(x: u32) -> i32 requires x > 10 { return 0; } fn main() -> i32 { return f(5); }",
        "contract violation",
    );
    assert_runtime_trap(
        "contract_u32_runtime_violation",
        "fn f(x: u32) -> i32 requires x < 1 { return 0; } fn main() -> i32 { return f(1); }",
        "contract violation",
    );
}

// ---------------------------------------------------------------------------
// 8. Cranelift explicit rejection
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn u32_cranelift_rejected() {
    let cases: &[(&str, &str)] = &[
        (
            "cl_local",
            "fn main() -> i32 { let x: u32 = 1; let y: u32 = x + 2; return 0; }",
        ),
        (
            "cl_param_ret",
            "fn f(x: u32) -> u32 { return x; } fn main() -> i32 { return 0; }",
        ),
        (
            "cl_struct_field",
            "struct S { x: u32 } fn main() -> i32 { return 0; }",
        ),
        (
            "cl_print",
            "fn main() -> i32 { print_u32(1); return 0; }",
        ),
        (
            "cl_print_max_literal",
            "fn main() -> i32 { print_u32(4294967295); return 0; }",
        ),
        (
            "cl_array",
            "fn main() -> i32 { let a: [u32; 2] = [1, 2]; return 0; }",
        ),
        (
            "cl_option",
            "fn main() -> i32 { let o: Option<u32> = Some(1); return 0; }",
        ),
        (
            "cl_enum_payload",
            "enum E { A(u32) } fn main() -> i32 { return 0; }",
        ),
    ];
    for (tag, src) in cases {
        let err = compile_expect_err(tag, src, &["--backend=cranelift"]);
        assert!(
            err.contains("cranelift") && err.contains("`u32`"),
            "{tag}: expected explicit cranelift u32 diagnostic, got:\n{err}"
        );
    }
}

// ---------------------------------------------------------------------------
// 9. Freestanding support (including linking a C caller)
// ---------------------------------------------------------------------------

#[test]
fn u32_freestanding_object_and_c_caller() {
    let work = work_dir("free_u32");
    let src = work.0.join("lib.sting");
    let obj = work.0.join("lib.obj");
    std::fs::write(
        &src,
        r#"
pub fn mix32(a: u32, b: u32) -> u32 {
    let s: u32 = a + b;
    if s > 100 { return s - b; }
    return s * 3;
}
pub fn shift32(a: u32, b: u32) -> u32 {
    return (a << b) >> 1;
}
pub fn divmod32(a: u32, b: u32) -> u32 {
    return a / b + a % b;
}
pub fn cmp32(a: u32, b: u32) -> i32 {
    if a < b { return 1; }
    if a > b { return 2; }
    return 0;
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
        "freestanding u32 obj failed:\nstdout:\n{}\nstderr:\n{}",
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
uint32_t sting_mix32(uint32_t a, uint32_t b);
uint32_t sting_shift32(uint32_t a, uint32_t b);
uint32_t sting_divmod32(uint32_t a, uint32_t b);
int32_t sting_cmp32(uint32_t a, uint32_t b);
int main(void) {
    if (sting_mix32(20U, 22U) != 126U) return 1;
    if (sting_mix32(10U, 3U) != 39U) return 2;
    if (sting_mix32(4000000000U, 200000000U) != 4000000000U) return 3;
    if (sting_mix32(200U, 22U) != 200U) return 4;
    if (sting_mix32(2147483648U, 2147483647U) != 2147483648U) return 5;
    if (sting_shift32(1U, 4U) != 8U) return 6;
    if (sting_shift32(1U, 31U) != 1073741824U) return 7;
    if (sting_shift32(4294967295U, 31U) != 1073741824U) return 8;
    if (sting_shift32(1U, 0U) != 0U) return 9;
    if (sting_divmod32(100U, 7U) != 16U) return 10;
    if (sting_divmod32(4294967295U, 2147483648U) != 2147483648U) return 11;
    if (sting_cmp32(4294967295U, 1U) != 2) return 12;
    if (sting_cmp32(1U, 4294967295U) != 1) return 13;
    if (sting_cmp32(5U, 5U) != 0) return 14;
    if (sting_cmp32(2147483648U, 2147483647U) != 2) return 15;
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
        .expect("link C caller with freestanding u32 object");
    let run = Command::new(&exe).output().expect("run C caller");
    assert_eq!(run.status.code(), Some(0), "C caller observed wrong u32 results");
}

#[test]
fn u32_freestanding_rejects_hosted_print() {
    let work = work_dir("free_print_u32");
    let src = work.0.join("lib.sting");
    let obj = work.0.join("lib.obj");
    std::fs::write(
        &src,
        "pub fn p() -> i32 { print_u32(4294967295); return 0; }\n",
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
    assert!(!built.status.success(), "freestanding must reject print_u32");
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
fn u32_fmt_roundtrip() {
    let src = "fn main()->i32{let x:u32=4294967295;let y:u32=2147483648;let z:u32=0;let w:u32=(1+2)*x;return 0;}";
    let expected = "fn main() -> i32 {\n    let x: u32 = 4294967295;\n    let y: u32 = 2147483648;\n    let z: u32 = 0;\n    let w: u32 = (1 + 2) * x;\n    return 0;\n}\n";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    assert_eq!(once, expected, "src: {src}");
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice, "src: {src}");

    let complex = "struct P{x:u32,y:u32}trait S{fn s(self)->u32;}fn add(a:u32,b:u32)->u32{return a+b;}fn arr(a:[u32;2],o:Option<u32>)->u32{return a[0];}fn main()->i32{let p:P=P{x:4294967295,y:1};let o:Option<u32> = Some(4294967295);let r:Result<u32,i32> = Ok(5);print_u32(p.x);return 0;}";
    let f1 = sting::fmt::format_source("t.sting", complex, None).unwrap();
    let f2 = sting::fmt::format_source("t.sting", &f1, None).unwrap();
    assert_eq!(f1, f2, "format must be idempotent");
    for needle in [
        "x: u32",
        "y: u32",
        "a: u32, b: u32",
        "-> u32",
        "[u32; 2]",
        "Option<u32>",
        "Result<u32, i32>",
        "4294967295",
        "print_u32",
    ] {
        assert!(f1.contains(needle), "formatted output missing `{needle}`:\n{f1}");
    }
    // The formatted source still parses and checks.
    let (_, mut program) = sting::parse_source_in("t.sting", &f1, None).unwrap();
    sting::check::check("t.sting", &f1, &mut program).unwrap();
}

#[test]
fn u32_sting_check_accepts_and_rejects() {
    let work = work_dir("check_u32");
    let good = work.0.join("good.sting");
    let bad = work.0.join("bad.sting");
    std::fs::write(
        &good,
        "fn add(a: u32, b: u32) -> u32 { return a + b; }\nfn main() -> i32 { let x: u32 = add(4294967294, 1); if x > 0 { print_u32(x); return 0; } return 1; }\n",
    )
    .unwrap();
    let ok = Command::new(sting_bin())
        .arg("check")
        .arg(&good)
        .output()
        .expect("run sting check");
    assert!(
        ok.status.success(),
        "sting check rejected valid u32 program:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(!work.0.join("good.exe").exists());

    std::fs::write(
        &bad,
        "fn main() -> i32 { let a: i32 = 1; let b: u32 = 2; let c: u32 = a + b; return 0; }\n",
    )
    .unwrap();
    let err = Command::new(sting_bin())
        .arg("check")
        .arg(&bad)
        .output()
        .expect("run sting check");
    assert!(!err.status.success(), "sting check must reject mixed i32/u32");
    let text = String::from_utf8_lossy(&err.stderr);
    assert!(
        text.contains("both operands to be `i32`, both `i64`, both `u64`, or both `u32`"),
        "unexpected check error: {text}"
    );
    let over = work.0.join("over.sting");
    std::fs::write(&over, "fn main() -> i32 { let x: u32 = 4294967296; return 0; }\n").unwrap();
    let err2 = Command::new(sting_bin())
        .arg("check")
        .arg(&over)
        .output()
        .expect("run sting check");
    assert!(!err2.status.success(), "sting check must reject 4294967296 as u32");
    let text2 = String::from_utf8_lossy(&err2.stderr);
    assert!(
        text2.contains("does not fit in `u32`"),
        "unexpected overflow check error: {text2}"
    );
    let _ = U32_MAX;
}
