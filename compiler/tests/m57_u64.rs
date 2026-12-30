//! M57: first-class 64-bit unsigned integer `u64`.
//! - literals: full range `0..=18446744073709551615`; an unsuffixed literal is
//   contextually `u64` when the expected type is `u64` (otherwise `i32` when
//   it fits, `i64` above `i32::MAX`); `18446744073709551616` is rejected
// - checked `+ - * / %` with unsigned semantics and runtime traps
//   (`error: arithmetic overflow` on overflow/underflow, `error: division by
//   zero`); unary `-` is rejected (unsigned has no negation), also for constants
// - comparisons/equality `== != < <= > >=` are unsigned and return `i32`
// - bitwise `& | ^` with M49 precedence; shifts `<< >>` take a `u64` count in
//   `0..=63`, `>>` is a logical (unsigned) right shift, `<<` truncates to 64 bits
// - `print_u64(x: u64) -> i32` prints decimal via `%llu` without a newline
// - struct fields, `[u64; N]` arrays (read + write), `Option<u64>`,
//   `Result<u64, i32>`, enum payloads and trait methods
// - mixed `i32`/`i64`/`u64` operations, assignments, args, returns, fields,
//   array elements and indexes are explicit errors; `u64` `for` bounds rejected
// - Cranelift rejects `u64` with a diagnostic naming Cranelift and `u64`
// - `--freestanding` supports the `u64` runtime helpers and rejects `print_u64`
// - `comptime` rejects `u64` literals; contracts accept `u64` comparisons
// - formatter preserves `u64` types and literals; `sting check` accepts `u64`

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
    let d = std::env::temp_dir().join(format!("sting-m57-{}-{n}-{tag}", std::process::id()));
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

const U64_MAX: &str = "18446744073709551615";

// ---------------------------------------------------------------------------
// 1. Literals, checked arithmetic and contextual literal typing
// ---------------------------------------------------------------------------

#[test]
fn u64_literals_and_arithmetic_ok() {
    let src = r#"
fn add(a: u64, b: u64) -> u64 { return a + b; }
fn sub(a: u64, b: u64) -> u64 { return a - b; }
fn mul(a: u64, b: u64) -> u64 { return a * b; }
fn div(a: u64, b: u64) -> u64 { return a / b; }
fn rem(a: u64, b: u64) -> u64 { return a % b; }

fn main() -> i32 {
    let one: u64 = 1;
    let a: u64 = 5000000000;
    let b: u64 = 3000000000;
    let z: u64 = 0;
    if a + b != 8000000000 { return 1; }
    if a - b != 2000000000 { return 2; }
    let c: u64 = 9000000000;
    if c / 7 != 1285714285 { return 3; }
    if c % 7 != 5 { return 4; }

    // runtime helpers, not folded away
    if add(a, b) != 8000000000 { return 5; }
    if sub(a, b) != 2000000000 { return 6; }
    let u: u64 = 1;
    if sub(a, u) != 4999999999 { return 35; }
    if mul(3000000000, 3) != 9000000000 { return 7; }
    if div(9000000000, 7) != 1285714285 { return 8; }
    if rem(9000000000, 7) != 5 { return 9; }
    if add(z, z) != 0 { return 10; }

    // full unsigned range: values above i64::MAX are ordinary u64 values
    let max: u64 = 18446744073709551615;
    if max - 1 != 18446744073709551614 { return 11; }
    if max / 1 != max { return 12; }
    if max % 1 != 0 { return 13; }
    if max % 10 != 5 { return 14; }
    if max / 10 != 1844674407370955161 { return 15; }
    if max + z != max { return 16; }
    if max * 1 != max { return 17; }
    if max * 0 != 0 { return 18; }
    if z + max != max { return 19; }
    let hi: u64 = 9223372036854775808;
    if hi + 9223372036854775807 != max { return 20; }
    let h2: u64 = 4611686018427387904 * 2;
    if h2 != hi { return 21; }
    let h2m: u64 = h2 - 1;
    if h2m != 9223372036854775807 { return 36; }
    if hi / 2 != 4611686018427387904 { return 22; }
    if hi % 3 != 2 { return 23; }
    // NB: comparison literals are default i32 unless compared with a u64
    // *value*; keep the compared values u64.
    if hi - one != 9223372036854775807 { return 40; }
    if max % 2 != 1 { return 41; }
    if one << 63 != hi { return 42; }
    if add(max, 0) != max { return 24; }
    if sub(hi, hi) != 0 { return 25; }
    if mul(hi, 1) != hi { return 26; }

    // literals adapt to a u64 context; i32 default is unchanged
    let l1: u64 = 1 + a;
    if l1 != 5000000001 { return 27; }
    let l2: u64 = a + 1;
    if l2 != 5000000001 { return 28; }
    let l3: u64 = 1 + 5000000000;
    if l3 != 5000000001 { return 29; }
    let l4: u64 = (1 + 2) * 3000000000;
    if l4 != 9000000000 { return 30; }
    let l5: u64 = 0;
    if l5 != 0 { return 31; }
    // Small literals in a u64 context are u64, so u64 comparison works.
    if max != 18446744073709551615 { return 32; }

    let i: i32 = 2147483647;
    if i + 0 != 2147483647 { return 33; }
    let k: i32 = 7 / 2;
    if k != 3 { return 34; }
    return 0;
}
"#;
    assert_run_ok("u64_arith_ok", src);
}

#[test]
fn u64_literal_bounds_and_compile_time_errors() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "lit_u64_max_ok_bare_check",
            "fn main() -> i32 { let x: u64 = 18446744073709551615; return 0; }",
            "",
        ),
        (
            "lit_u64_overflow",
            "fn main() -> i32 { let x: u64 = 18446744073709551616; return 0; }",
            "does not fit in u64",
        ),
        (
            "lit_u64_max_beyond_u64",
            "fn main() -> i32 { let x: u64 = 99999999999999999999999; return 0; }",
            "does not fit in u64",
        ),
        (
            "lit_u64_in_i64",
            "fn main() -> i32 { let x: i64 = 18446744073709551615; return 0; }",
            "does not fit in `i64`",
        ),
        (
            "lit_u64_hi_in_i64",
            "fn main() -> i32 { let x: i64 = 9223372036854775808; return 0; }",
            "does not fit in `i64`",
        ),
        (
            "lit_u64_in_i32",
            "fn main() -> i32 { let x: i32 = 5000000000; return 0; }",
            "does not fit in `i32`",
        ),
        (
            // Above i64::MAX there is no i32/i64 value: the bare literal (in an
            // i32 context or an untyped call argument) does not fit i32.
            "lit_u64_bare_above_i64_not_i32",
            "fn main() -> i32 { let x: i32 = 18446744073709551614 + 1; return x; }",
            "does not fit in `i32`",
        ),
        (
            "lit_u64_bare_above_i64_in_arg",
            "fn f(x: i32) -> i32 { return x; } fn main() -> i32 { return f(18446744073709551615 + 0); }",
            "does not fit in `i32`",
        ),
        (
            "lit_u64_bare_in_i64_context",
            "fn main() -> i32 { let x: i64 = 18446744073709551615 + 0; return 0; }",
            "does not fit in `i64`",
        ),
        (
            "lit_u64_suffix",
            "fn main() -> i32 { let x: u64 = 5000000000u64; return 0; }",
            "invalid integer suffix",
        ),
        (
            "lit_u64_hex_empty",
            "fn main() -> i32 { let x: u64 = 0x; return 0; }",
            "expected digits",
        ),
        (
            "return_big_literal_for_i32",
            "fn main() -> i32 { return 5000000000; }",
            "does not fit in `i32`",
        ),
        (
            "return_call_u64_for_i32",
            "fn f() -> u64 { return 5000000000; } fn main() -> i32 { return f(); }",
            "expected `i32`, found `u64`",
        ),
        (
            "add_overflow_const",
            "fn main() -> i32 { let x: u64 = 18446744073709551615 + 1; return 0; }",
            "arithmetic overflowed `u64`",
        ),
        (
            "add_overflow_const_small",
            "fn main() -> i32 { let x: u64 = 1 + 18446744073709551615; return 0; }",
            "arithmetic overflowed `u64`",
        ),
        (
            "sub_underflow_const",
            "fn main() -> i32 { let x: u64 = 0 - 1; return 0; }",
            "arithmetic overflowed `u64`",
        ),
        (
            "sub_underflow_const_hi",
            "fn main() -> i32 { let x: u64 = 1 - 18446744073709551615; return 0; }",
            "arithmetic overflowed `u64`",
        ),
        (
            "mul_overflow_const",
            "fn main() -> i32 { let x: u64 = 18446744073709551615 * 2; return 0; }",
            "arithmetic overflowed `u64`",
        ),
        (
            "mul_overflow_const_pow2",
            "fn main() -> i32 { let x: u64 = 4294967296 * 4294967296; return 0; }",
            "arithmetic overflowed `u64`",
        ),
        (
            "div_zero_const",
            "fn main() -> i32 { let x: u64 = 1 / 0; return 0; }",
            "division by zero",
        ),
        (
            "rem_zero_const",
            "fn main() -> i32 { let x: u64 = 1 % 0; return 0; }",
            "division by zero",
        ),
        (
            "shl_64_const",
            "fn f(a: u64) -> u64 { return a << 64; } fn main() -> i32 { return 0; }",
            "shift count out of range",
        ),
        (
            "shr_64_const",
            "fn f(a: u64) -> u64 { return a >> 64; } fn main() -> i32 { return 0; }",
            "shift count out of range",
        ),
        (
            "shl_neg_const",
            "fn f(a: u64) -> u64 { return a << -1; } fn main() -> i32 { return 0; }",
            "unsigned `u64` has no negation",
        ),
        (
            "neg_u64_literal",
            "fn main() -> i32 { let x: u64 = -1; return 0; }",
            "unsigned `u64` has no negation",
        ),
        (
            "neg_u64_big_literal",
            "fn main() -> i32 { let x: u64 = -18446744073709551615; return 0; }",
            "unsigned `u64` has no negation",
        ),
        (
            "neg_u64_bare_hi_literal",
            "fn main() -> i32 { let x: i32 = -9223372036854775809; return 0; }",
            "unsigned `u64` has no negation",
        ),
        (
            // u64 shift count `1 << 63` is a valid u64 value, but the literal
            // `1` defaults to i32 when no u64 context flows into `<<`.
            "neg_u64_const_expr_i32_shift",
            "fn main() -> i32 { let x: u64 = -(1 << 63); return 0; }",
            "shift count out of range",
        ),
        (
            "neg_u64_const_expr",
            "fn main() -> i32 { let one: u64 = 1; let x: u64 = -(one << 63); return 0; }",
            "cannot negate a `u64` value",
        ),
        (
            "neg_u64_var",
            "fn f(x: u64) -> u64 { return -x; } fn main() -> i32 { return 0; }",
            "cannot negate a `u64` value",
        ),
        (
            "neg_u64_func_result",
            "fn g() -> u64 { return 5; } fn main() -> i32 { let x: u64 = -g(); return 0; }",
            "cannot negate a `u64` value",
        ),
        (
            "comptime_u64_literal",
            "fn main() -> i32 { return comptime(5000000000); }",
            "`comptime` supports only `i32`",
        ),
        (
            "comptime_u64_max_literal",
            "fn main() -> i32 { return comptime(18446744073709551615); }",
            "`comptime` supports only `i32`",
        ),
        (
            // u64 *literals* are rejected called out as u64; a plain variable
            // is not a compile-time integer.
            "comptime_u64_expr",
            "fn f(x: u64) -> i32 { return comptime(x); } fn main() -> i32 { return 0; }",
            "not a compile-time integer",
        ),
        (
            "comptime_i64_literal",
            "fn main() -> i32 { return comptime(5000000000 + 1); }",
            "`comptime` supports only `i32`",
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
// 2. Runtime checked-arithmetic traps (unsigned semantics)
// ---------------------------------------------------------------------------

#[test]
fn u64_runtime_arithmetic_traps() {
    let helpers = r#"
fn add(a: u64, b: u64) -> u64 { return a + b; }
fn sub(a: u64, b: u64) -> u64 { return a - b; }
fn mul(a: u64, b: u64) -> u64 { return a * b; }
fn div(a: u64, b: u64) -> u64 { return a / b; }
fn rem(a: u64, b: u64) -> u64 { return a % b; }
fn main() -> i32 {
"#;
    let overflow = "error: arithmetic overflow";
    let divzero = "error: division by zero";
    let cases: &[(&str, &str, &str)] = &[
        ("add_overflow", "let x: u64 = add(18446744073709551615, 1); return 0;", overflow),
        ("add_overflow_hi", "let x: u64 = add(9223372036854775808, 9223372036854775808); return 0;", overflow),
        ("add_overflow_small", "let x: u64 = add(1, 18446744073709551615); return 0;", overflow),
        ("sub_underflow_one", "let x: u64 = sub(0, 1); return 0;", overflow),
        ("sub_underflow_hi", "let x: u64 = sub(1, 18446744073709551615); return 0;", overflow),
        ("sub_underflow_eq1", "let x: u64 = sub(9223372036854775808, 9223372036854775809); return 0;", overflow),
        ("mul_overflow", "let x: u64 = mul(18446744073709551615, 2); return 0;", overflow),
        ("mul_overflow_pow2", "let x: u64 = mul(4294967296, 4294967296); return 0;", overflow),
        ("mul_overflow_hi", "let x: u64 = mul(9223372036854775808, 2); return 0;", overflow),
        ("div_zero", "let x: u64 = div(1, 0); return 0;", divzero),
        ("rem_zero", "let x: u64 = rem(1, 0); return 0;", divzero),
        ("div_zero_max", "let x: u64 = div(18446744073709551615, 0); return 0;", divzero),
    ];
    for (tag, body, needle) in cases {
        let src = format!("{helpers}    {body}\n}}\n");
        assert_runtime_trap(tag, &src, needle);
    }

    // No signed INT_MIN special case: u64::MIN / -1 does not exist; max / 1 and
    // max % 1 are plain values, and 2^63 / 2^63 = 1 (unsigned division).
    let ok = r#"
fn div(a: u64, b: u64) -> u64 { return a / b; }
fn rem(a: u64, b: u64) -> u64 { return a % b; }
fn main() -> i32 {
    if div(18446744073709551615, 1) != 18446744073709551615 { return 1; }
    if rem(18446744073709551615, 1) != 0 { return 2; }
    if div(9223372036854775808, 9223372036854775808) != 1 { return 3; }
    if div(18446744073709551615, 9223372036854775808) != 1 { return 4; }
    if rem(18446744073709551615, 9223372036854775808) != 9223372036854775807 { return 5; }
    return 0;
}
"#;
    assert_run_ok("u64_div_unsigned_ok", ok);
}

// ---------------------------------------------------------------------------
// 3. print_u64
// ---------------------------------------------------------------------------

#[test]
fn print_u64_exact_stdout() {
    let src = r#"
fn main() -> i32 {
    print_u64(0);
    print_u64(1);
    print_u64(5000000000);
    print_u64(9223372036854775807);
    print_u64(9223372036854775808);
    print_u64(18446744073709551615);
    return 0;
}
"#;
    let out = compile_and_run("print_u64", src, &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "0150000000009223372036854775807922337203685477580818446744073709551615"
    );
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Same convention as print_i32/print_i64: no newline is added by the builtin.
    let src2 = r#"
fn main() -> i32 {
    print_i64(-1);
    println("");
    print_u64(18446744073709551615);
    println("");
    let r: i32 = print_u64(7);
    if r != 0 { return 1; }
    return 0;
}
"#;
    let out2 = compile_and_run("print_u64_lines", src2, &[]);
    assert_eq!(out2.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out2.stdout), "-1\n18446744073709551615\n7");
}

// ---------------------------------------------------------------------------
// 4. Comparisons, equality and control flow (unsigned!)
// ---------------------------------------------------------------------------

#[test]
fn u64_comparisons_and_control_flow() {
    let src = r#"
fn max64(a: u64, b: u64) -> u64 {
    if a > b { return a; } else { return b; }
}
fn min64(a: u64, b: u64) -> u64 {
    if a < b { return a; } else { return b; }
}
fn count_down(n: u64) -> u64 {
    let mut acc: u64 = 0;
    let mut i: u64 = n;
    while i > 0 {
        acc = acc + i;
        i = i - 1;
    }
    return acc;
}
fn main() -> i32 {
    let lo: u64 = 1;
    let hi: u64 = 18446744073709551615;
    let mid: u64 = 9223372036854775808;
    // Unsigned ordering: the high-bit value is the largest.
    if !(hi > 0) { return 1; }
    if !(0 < hi) { return 2; }
    if !(mid > 9223372036854775807) { return 3; }
    if !(9223372036854775807 < mid) { return 4; }
    if hi < mid { return 5; }
    if mid < 5 { return 6; }
    if !(hi >= mid) { return 7; }
    if !(mid <= hi) { return 8; }
    if hi <= mid { return 9; }
    if mid >= hi { return 10; }
    if !(hi == hi) { return 11; }
    if hi == mid { return 12; }
    if !(hi != mid) { return 13; }
    if hi != hi { return 14; }
    if !(lo > 0) { return 15; }
    if lo < 0 { return 16; }

    // comparisons produce i32 usable as values
    let lt: i32 = (0 < hi) as i32;
    if lt != 1 { return 17; }
    let gt: i32 = (0 > hi) as i32;
    if gt != 0 { return 18; }
    let eq: i32 = (hi == 18446744073709551615) as i32;
    if eq != 1 { return 19; }
    let ne: i32 = (hi != 18446744073709551615) as i32;
    if ne != 0 { return 20; }

    // if / else and while compose with u64 comparisons
    if max64(mid, lo) != mid { return 21; }
    if max64(lo, mid) != mid { return 22; }
    if min64(hi, mid) != mid { return 23; }
    if min64(mid, hi) != mid { return 24; }
    if count_down(4) != 10 { return 25; }
    if !(mid == 9223372036854775808 && mid != 1) { return 26; }
    if mid < 1 || mid > hi { return 27; }
    let mut i: u64 = 0;
    let mut steps: i32 = 0;
    while i < 3 {
        i = i + 1;
        steps = steps + 1;
    }
    if steps != 3 { return 28; }
    if i != 3 { return 29; }

    // match arms yielding u64
    let m: u64 = match ok_or_err(hi) { Ok(v) => v, Err(e) => 0 };
    if m != hi { return 30; }
    return 0;
}
fn ok_or_err(x: u64) -> Result<u64, i32> {
    if x == 0 { return Err(1); }
    return Ok(x);
}
"#;
    assert_run_ok("u64_cmp_flow", src);
}

// ---------------------------------------------------------------------------
// 5. Bitwise and shift ops on u64
// ---------------------------------------------------------------------------

#[test]
fn u64_bitwise_shift_ops_and_precedence() {
    let src = r#"
fn shl(a: u64, b: u64) -> u64 { return a << b; }
fn shr(a: u64, b: u64) -> u64 { return a >> b; }
fn bits(a: u64, b: u64) -> u64 { return (a & b) | (a ^ b); }
fn main() -> i32 {
    let one: u64 = 1;
    let hi: u64 = 9223372036854775808;
    let max: u64 = 18446744073709551615;
    let a: u64 = 12;
    let b: u64 = 10;
    if (a & b) != 8 { return 1; }
    if (a | b) != 14 { return 2; }
    if (a ^ b) != 6 { return 3; }
    if (hi & max) != hi { return 4; }
    if (hi | 1) != 9223372036854775809 { return 5; }
    if (hi ^ max) != 9223372036854775807 { return 6; }
    if (max ^ max) != 0 { return 7; }
    // bitwise NOT idiom: xor with u64::MAX (there is no `~`; `x ^ -1` is a
    // type error, see u64_type_and_context_errors).
    if (hi ^ max) != 9223372036854775807 { return 8; }
    if (0 ^ max) != max { return 9; }
    if bits(a, b) != 14 { return 10; }

    // shifts: 0 and 63; << truncates to 64 bits; >> is logical (unsigned)
    let top: u64 = one << 63;
    if top != hi { return 11; }
    if shl(one, 63) != hi { return 12; }
    if shl(one, 0) != 1 { return 13; }
    if shl(max, 0) != max { return 14; }
    if shl(max, 1) != 18446744073709551614 { return 15; }
    if shl(max, 63) != hi { return 16; }
    if shl(hi, 1) != 0 { return 17; }
    if shl(3, 63) != hi { return 18; }
    if shl(hi, 63) != 0 { return 19; }
    if shr(hi, 63) != 1 { return 20; }
    if shr(max, 63) != 1 { return 21; }
    if shr(max, 1) != 9223372036854775807 { return 22; }
    if shr(hi, 1) != 4611686018427387904 { return 23; }
    if shr(hi, 0) != hi { return 24; }
    if shr(8, 1) != 4 { return 25; }
    if shr(5, 0) != 5 { return 26; }
    if shr(64, 2) != 16 { return 27; }

    // precedence: | < ^ < & < shifts < + - < * / %
    let p1: u64 = 1 + 2 << 2;
    if p1 != 12 { return 28; }
    let p2: u64 = 1 << 2 + 1;
    if p2 != 8 { return 29; }
    let p3: u64 = 2 * 3 << 1;
    if p3 != 12 { return 30; }
    let p4: u64 = 8 >> 1 + 1;
    if p4 != 2 { return 31; }
    let p5: u64 = 1 | 2 ^ 3 & 6;
    if p5 != 1 { return 32; }
    let p6: u64 = 1 << 2 << 1;
    if p6 != 8 { return 33; }
    let p7: u64 = 64 >> 2 >> 1;
    if p7 != 8 { return 34; }
    let p8: u64 = 1 << 3 + 1;
    if p8 != 16 { return 35; }
    let p9: u64 = 3 ^ 1 << 2;
    if p9 != 7 { return 36; }
    if (1 | 2 == 3) as i32 != 1 { return 37; }
    if (1 ^ 3 == 2) as i32 != 1 { return 38; }
    if (0 & 1 == 0) as i32 != 1 { return 39; }
    if (1 << 2 < 5) as i32 != 1 { return 40; }
    if (1 < 2 << 3) as i32 != 1 { return 41; }
    return 0;
}
"#;
    assert_run_ok("u64_bitwise_shift", src);
}

#[test]
fn u64_runtime_shift_range_traps() {
    let prelude = r#"
fn shl(a: u64, b: u64) -> u64 { return a << b; }
fn shr(a: u64, b: u64) -> u64 { return a >> b; }
fn main() -> i32 {
"#;
    let cases: &[(&str, &str)] = &[
        ("rt_shl_64", "let x: u64 = shl(1, 64); return 0;"),
        ("rt_shl_big", "let x: u64 = shl(1, 18446744073709551615); return 0;"),
        ("rt_shr_64", "let x: u64 = shr(8, 64); return 0;"),
        ("rt_shr_big", "let x: u64 = shr(18446744073709551615, 18446744073709551615); return 0;"),
    ];
    for (tag, body) in cases {
        let src = format!("{prelude}    {body}\n}}\n");
        assert_runtime_trap(tag, &src, "error: shift count out of range");
    }
}

// ---------------------------------------------------------------------------
// 6. Functions, structs, arrays, Option/Result, enums and trait methods
// ---------------------------------------------------------------------------

#[test]
fn u64_structs_arrays_options_results() {
    let src = r#"
struct Pair { lo: u64, hi: u64 }
trait Span { fn span(self) -> u64; }
impl Span for Pair {
    fn span(self) -> u64 { return self.hi - self.lo; }
}
enum Val { U(u64), None }
fn make_pair(lo: u64, hi: u64) -> Pair {
    return Pair { lo: lo, hi: hi };
}
fn opt_wrap(x: u64) -> Option<u64> { return Some(x); }
fn res_wrap(x: u64) -> Result<u64, i32> {
    if x < 10 { return Err(1); }
    return Ok(x);
}
fn bump(x: u64) -> u64 { return x + 1; }
fn main() -> i32 {
    let mut p: Pair = make_pair(5000000000, 9000000000);
    if p.lo != 5000000000 || p.hi != 9000000000 { return 1; }
    p.lo = 18446744073709551614;
    p.hi = 18446744073709551615;
    if p.hi - p.lo != 1 { return 2; }
    // unsigned comparisons on high-bit fields
    if !(p.lo < p.hi) { return 25; }
    if p.hi <= p.lo { return 26; }
    if p.lo >= p.hi { return 27; }
    if p.span() != 1 { return 3; }
    let rp: Pair = make_pair(18446744073709551615, 18446744073709551614);
    if !(rp.lo > rp.hi) { return 29; }
    if rp.hi >= rp.lo { return 30; }
    let q: Pair = Pair { lo: 0, hi: 18446744073709551615 };
    let qlo: u64 = q.lo;
    let qhi: u64 = q.hi;
    if q.span() != 18446744073709551615 { return 4; }
    let qd: u64 = qhi - qlo;
    if qd != 18446744073709551615 { return 28; }
    let mut arr_eq: [u64; 2] = [qlo, qhi];
    arr_eq[0] = arr_eq[1] - 5;
    if arr_eq[0] != 18446744073709551610 { return 23; }
    if bump(18446744073709551614) != 18446744073709551615 { return 5; }
    if bump(0) != 1 { return 6; }

    let mut arr: [u64; 4] = [5000000000, 1, 2, 3];
    arr[1] = 9000000000;
    if arr[0] + arr[1] != 14000000000 { return 7; }
    arr[0] = 18446744073709551615;
    if arr[0] != 18446744073709551615 { return 8; }
    if arr[3] != 3 { return 9; }
    let idx: i32 = 2;
    if arr[idx] != 2 { return 10; }
    arr[0] = 18446744073709551614;
    let mut k: i32 = 0;
    while k < 4 {
        arr[k] = arr[k] + 1;
        k = k + 1;
    }
    if arr[0] != 18446744073709551615 { return 37; }
    if arr[3] != 4 { return 11; }
    let one_arr: [u64; 1] = [18446744073709551615];
    if one_arr[0] != 18446744073709551615 { return 12; }

    let o: Option<u64> = opt_wrap(18446744073709551615);
    if match o { Some(v) => v, None => 0 } != 18446744073709551615 { return 13; }
    let n: Option<u64> = None;
    if match n { Some(v) => v, None => 7 } != 7 { return 14; }
    let o0: Option<u64> = Some(0);
    if match o0 { Some(v) => v + 1, None => 9 } != 1 { return 15; }
    let r: Result<u64, i32> = res_wrap(18446744073709551615);
    if match r { Ok(v) => v, Err(e) => 0 } != 18446744073709551615 { return 16; }
    let bad: Result<u64, i32> = res_wrap(1);
    if match bad { Ok(v) => 0, Err(e) => e } != 1 { return 17; }
    let v: Val = Val::U(18446744073709551615);
    if match v { Val::U(x) => x, Val::None => 0 } != 18446744073709551615 { return 18; }
    let vn: Val = Val::None;
    if match vn { Val::U(x) => 1, Val::None => 0 } != 0 { return 19; }
    return 0;
}
"#;
    assert_run_ok("u64_aggregates", src);
}

// ---------------------------------------------------------------------------
// 7. Mixed-type and unsupported-context diagnostics
// ---------------------------------------------------------------------------

#[test]
fn u64_type_and_context_errors() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "mix_add_u64_i32",
            "fn main() -> i32 { let a: u64 = 1; let b: i32 = 2; let c: u64 = a + b; return 0; }",
            "both operands to be `i32`, both `i64`, or both `u64`",
        ),
        (
            "mix_add_i32_u64",
            "fn main() -> i32 { let a: i32 = 1; let b: u64 = 2; let c: i32 = a + b; return 0; }",
            "both operands to be `i32`, both `i64`, or both `u64`",
        ),
        (
            "mix_add_u64_i64",
            "fn main() -> i32 { let a: u64 = 1; let b: i64 = 2; let c: u64 = a + b; return 0; }",
            "found `u64` and `i64`",
        ),
        (
            "mix_add_i64_u64",
            "fn main() -> i32 { let a: i64 = 1; let b: u64 = 2; let c: i64 = a + b; return 0; }",
            "found `i64` and `u64`",
        ),
        (
            "mix_eq_u64_i32",
            "fn main() -> i32 { let a: u64 = 1; let b: i32 = 2; if a == b { return 1; } return 0; }",
            "found `u64` and `i32`",
        ),
        (
            "mix_cmp_i64_u64",
            "fn main() -> i32 { let a: i64 = 1; let b: u64 = 2; if a < b { return 1; } return 0; }",
            "found `i64` and `u64`",
        ),
        (
            // A literal compared with a u64 value adopts u64. A literal that
            // does not fit i64 (9223372036854775808) cannot be compared with
            // an i64 value: it is only a u64 literal.
            "mix_cmp_u64_literal_i64",
            "fn main() -> i32 { let a: i64 = 9223372036854775807; if a == 9223372036854775808 { return 1; } return 0; }",
            "does not fit in `i64`",
        ),
        (
            "mix_bitand_u64_i32",
            "fn main() -> i32 { let a: u64 = 1; let b: i32 = 2; if (a & b) != 0 { return 1; } return 0; }",
            "both operands to be `i32`, both `i64`, or both `u64`",
        ),
        (
            "mix_shift_count_i32",
            "fn sh(a: u64, b: i32) -> u64 { return a << b; } fn main() -> i32 { return 0; }",
            "both operands to be `i32`, both `i64`, or both `u64`",
        ),
        (
            "mix_shift_value_i32",
            "fn sh(a: i32, b: u64) -> i32 { return a << b; } fn main() -> i32 { return 0; }",
            "both operands to be `i32`, both `i64`, or both `u64`",
        ),
        (
            // `^ -1` is not the NOT idiom for u64: unary `-` is rejected
            // outright (unsigned has no negation). Use `x ^ 18446744073709551615`.
            "mix_xor_neg1",
            "fn main() -> i32 { let a: u64 = 1; let b: u64 = a ^ -1; return 0; }",
            "unsigned `u64` has no negation",
        ),
        (
            "mix_xor_i32_var",
            "fn main() -> i32 { let a: u64 = 1; let m: i32 = 5; let b: u64 = a ^ m; return 0; }",
            "found `u64` and `i32`",
        ),
        (
            "mix_assign",
            "fn main() -> i32 { let a: i32 = 1; let mut b: u64 = 2; b = a; return 0; }",
            "expected `u64`, found `i32`",
        ),
        (
            "mix_assign_i64",
            "fn main() -> i32 { let a: i64 = 1; let mut b: u64 = 2; b = a; return 0; }",
            "expected `u64`, found `i64`",
        ),
        (
            "mix_assign_u64_to_i32",
            "fn main() -> i32 { let a: u64 = 1; let mut b: i32 = 2; b = a; return 0; }",
            "expected `i32`, found `u64`",
        ),
        (
            "mix_let",
            "fn main() -> i32 { let b: u64 = 2; let a: i32 = b; return 0; }",
            "expected `i32`, found `u64`",
        ),
        (
            "mix_let_i64",
            "fn main() -> i32 { let b: u64 = 2; let a: i64 = b; return 0; }",
            "expected `i64`, found `u64`",
        ),
        (
            "mix_arg",
            "fn f(x: u64) -> i32 { return 0; } fn main() -> i32 { let a: i32 = 1; return f(a); }",
            "expected `u64`, found `i32`",
        ),
        (
            "mix_arg_i64",
            "fn f(x: u64) -> i32 { return 0; } fn main() -> i32 { let a: i64 = 1; return f(a); }",
            "expected `u64`, found `i64`",
        ),
        (
            "mix_arg_u64_literal_for_i64",
            "fn f(x: i64) -> i32 { return 0; } fn main() -> i32 { return f(18446744073709551615); }",
            "does not fit in `i64`",
        ),
        (
            "mix_return",
            "fn f() -> u64 { return 1; } fn main() -> i32 { let a: i32 = f(); return a; }",
            "expected `i32`, found `u64`",
        ),
        (
            "mix_return_field",
            "fn f() -> i32 { return 1; } fn g() -> u64 { return f(); } fn main() -> i32 { return 0; }",
            "expected `u64`, found `i32`",
        ),
        (
            "mix_struct_field",
            "struct S { x: u64 } fn main() -> i32 { let a: i32 = 1; let s: S = S { x: a }; return 0; }",
            "expected `u64`, found `i32`",
        ),
        (
            "mix_struct_field_i64",
            "struct S { x: u64 } fn main() -> i32 { let a: i64 = 1; let s: S = S { x: a }; return 0; }",
            "expected `u64`, found `i64`",
        ),
        (
            "mix_array_elem",
            "fn main() -> i32 { let a: i32 = 1; let arr: [u64; 1] = [a]; return 0; }",
            "expected `u64`, found `i32`",
        ),
        (
            "mix_array_elem_i64",
            "fn main() -> i32 { let a: i64 = 1; let arr: [u64; 1] = [a]; return 0; }",
            "expected `u64`, found `i64`",
        ),
        (
            "mix_array_index",
            "fn main() -> i32 { let i: u64 = 0; let a: [i32; 2] = [1, 2]; return a[i]; }",
            "expected `i32`, found `u64`",
        ),
        (
            "mix_array_index_u64_arr",
            "fn main() -> i32 { let i: u64 = 0; let a: [u64; 2] = [1, 2]; return a[i] == 1; }",
            "expected `i32`, found `u64`",
        ),
        (
            "mix_array_assign_index",
            "fn main() -> i32 { let i: u64 = 0; let mut a: [u64; 2] = [1, 2]; a[i] = 5; return 0; }",
            "expected `i32`, found `u64`",
        ),
        (
            "mix_array_index_i64",
            "fn main() -> i32 { let i: i64 = 0; let a: [u64; 2] = [1, 2]; return a[i] == 1; }",
            "expected `i32`, found `i64`",
        ),
        (
            "mix_print_u64",
            "fn main() -> i32 { let a: i32 = 1; print_u64(a); return 0; }",
            "expected `u64`, found `i32`",
        ),
        (
            "mix_print_u64_i64",
            "fn main() -> i32 { let a: i64 = 1; print_u64(a); return 0; }",
            "expected `u64`, found `i64`",
        ),
        (
            "mix_print_i64_u64",
            "fn main() -> i32 { let a: u64 = 1; print_i64(a); return 0; }",
            "expected `i64`, found `u64`",
        ),
        (
            "mix_print_i32_u64",
            "fn main() -> i32 { let a: u64 = 1; print_i32(a); return 0; }",
            "expected `i32`, found `u64`",
        ),
        (
            "for_start_u64",
            "fn main() -> i32 { let n: u64 = 3; for i in n..5 { } return 0; }",
            "`for` range start must be `i32`, found `u64`",
        ),
        (
            "for_end_u64",
            "fn main() -> i32 { let n: u64 = 3; for i in 0..n { } return 0; }",
            "`for` range end must be `i32`, found `u64`",
        ),
        (
            "for_end_u64_literal",
            "fn main() -> i32 { for i in 0..18446744073709551615 { } return 0; }",
            "`for` range end must be `i32`, found `i64`",
        ),
        (
            "if_u64_cond",
            "fn main() -> i32 { let x: u64 = 1; if x { return 1; } return 0; }",
            "if condition must be `bool` or `i32`, found `u64`",
        ),
        (
            "while_u64_cond",
            "fn main() -> i32 { let x: u64 = 1; while x { return 1; } return 0; }",
            "while condition must be `bool` or `i32`, found `u64`",
        ),
        (
            "not_u64",
            "fn main() -> i32 { let x: u64 = 1; let y: i32 = !x; return y; }",
            "operator `!` requires a `bool` or `i32` operand, found `u64`",
        ),
        (
            "logical_and_u64",
            "fn main() -> i32 { let x: u64 = 1; let y: u64 = 2; if x && y { return 1; } return 0; }",
            "`u64` does not support `&&`/`||`",
        ),
        (
            "logical_or_u64",
            "fn main() -> i32 { let x: u64 = 1; let y: i32 = 2; if x || y { return 1; } return 0; }",
            "`u64` does not support `&&`/`||`",
        ),
        // M96 widened `extern "C"` to accept `u64` (covered by m96_pco_v3_and_systems).
        (
            "extern_c_struct_param",
            "struct S { x: u64 } extern \"C\" fn foo(x: S) -> i32; fn main() -> i32 { return 0; }",
            "extern \"C\" parameter",
        ),
        (
            "extern_c_struct_ret",
            "struct S { x: u64 } extern \"C\" fn foo() -> S; fn main() -> i32 { return 0; }",
            "extern \"C\" return type must be",
        ),
        (
            // A bare u64 value in `requires` is not an i32 condition.
            "requires_u64",
            "fn f(x: u64) -> i32 requires x { return 0; } fn main() -> i32 { return 0; }",
            "`requires` must be an `i32` condition, found `u64`",
        ),
        (
            "ensures_u64",
            "fn f(x: u64) -> u64 ensures result { return x; } fn main() -> i32 { return 0; }",
            "`ensures` must be an `i32` condition, found `u64`",
        ),
        (
            "payload_u64_ok_check",
            "enum E { A(u64) } fn main() -> i32 { let e: E = E::A(18446744073709551615); return match e { E::A(v) => (v == 18446744073709551615) as i32, }; }",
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

    // `requires`/`ensures` conditions are i32: comparing u64 values is fine
    // (the comparison produces i32). A condition's integer literals keep their
    // default i32 type, so using a bare u64 value as the condition is rejected.
    let ok = r#"
fn f(x: u64) -> u64 requires x > 0 ensures result >= x {
    if x > 18446744073709551614 { return x; }
    return x + 1;
}
fn main() -> i32 {
    let r1: u64 = f(5000000000);
    if r1 != 5000000001 { return 1; }
    let r2: u64 = f(1);
    if r2 != 2 { return 2; }
    let mx: u64 = 18446744073709551615;
    let r3: u64 = f(mx);
    if r3 != mx { return 3; }
    return 0;
}
"#;
    assert_run_ok("contracts_u64_cmp", ok);

    // A unsuffixed literal compared against a u64 value adopts u64 (including
    // high-bit literals in contracts and `==`/`>` comparisons with `u64`
    // operands), so no mixed-type error.
    assert_run_ok(
        "contract_u64_hi_lit_cmp",
        "fn f(x: u64) -> i32 requires x > 18446744073709551614 { return 0; } fn main() -> i32 { let mx: u64 = 18446744073709551615; let r: i32 = f(mx); return r; }",
    );
    // A literal on the left of a comparison adopts the u64 right operand too.
    assert_run_ok(
        "u64_lit_left_cmp",
        "fn main() -> i32 { let x: u64 = 5000000000; if !(x < 5000000001) { return 1; } if !(4999999999 < x) { return 2; } if 5000000001 <= x { return 3; } if !(5000000000 <= x) { return 4; } return 0; }",
    );
    // `i64` keeps M55 diagnostics: a comparison literal defaults to i32 so a
    // high-bit literal against an i64 is a mixed-type error.
    let err = compile_expect_err(
        "i64_cmp_hi_lit_mixed",
        "fn main() -> i32 { let x: i64 = 9223372036854775807; if x == 9223372036854775808 { return 1; } return 0; }",
        &[],
    );
    assert!(
        err.contains("does not fit in `i64`") || err.contains("found `i64` and `u64`"),
        "i64_cmp_hi_lit_mixed: {err}"
    );

    // Constant contract folding still checks in-range i64 literals; u64
    // expressions are not folded by the i32 constant-contract evaluator and
    // are checked at runtime instead.
    let err = compile_expect_err(
        "contract_i64_const_violation",
        "fn f(x: i64) -> i32 requires x > 10 { return 0; } fn main() -> i32 { return f(5); }",
        &[],
    );
    assert!(err.contains("requires"), "contract_i64_const_violation: {err}");
    assert_run_ok(
        "contract_u64_hi_cmp",
        "fn f(x: u64) -> i32 requires x == x && x >= x && x <= x { return 0; } fn main() -> i32 { if f(18446744073709551615) != 0 { return 1; } if f(0) != 0 { return 2; } return 0; }",
    );
    assert_runtime_trap(
        "contract_u64_runtime_violation",
        "fn f(x: u64) -> i32 requires x < 1 { return 0; } fn main() -> i32 { return f(1); }",
        "contract violation",
    );
}

// ---------------------------------------------------------------------------
// 8. Cranelift explicit rejection
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn u64_cranelift_rejected() {
    let cases: &[(&str, &str)] = &[
        (
            "cl_local",
            "fn main() -> i32 { let x: u64 = 1; let y: u64 = x + 2; return 0; }",
        ),
        (
            "cl_param_ret",
            "fn f(x: u64) -> u64 { return x; } fn main() -> i32 { return 0; }",
        ),
        (
            "cl_struct_field",
            "struct S { x: u64 } fn main() -> i32 { return 0; }",
        ),
        (
            "cl_print",
            "fn main() -> i32 { print_u64(1); return 0; }",
        ),
        (
            "cl_print_big_literal",
            "fn main() -> i32 { print_u64(18446744073709551615); return 0; }",
        ),
        (
            "cl_array",
            "fn main() -> i32 { let a: [u64; 2] = [1, 2]; return 0; }",
        ),
    ];
    for (tag, src) in cases {
        let err = compile_expect_err(tag, src, &["--backend=cranelift"]);
        assert!(
            err.contains("cranelift") && err.contains("`u64`"),
            "{tag}: expected explicit cranelift u64 diagnostic, got:\n{err}"
        );
    }
}

// ---------------------------------------------------------------------------
// 9. Freestanding support (including linking a C caller)
// ---------------------------------------------------------------------------

#[test]
fn u64_freestanding_object_and_c_caller() {
    let work = work_dir("free_u64");
    let src = work.0.join("lib.sting");
    let obj = work.0.join("lib.obj");
    std::fs::write(
        &src,
        r#"
pub fn mix64(a: u64, b: u64) -> u64 {
    let s: u64 = a + b;
    if s > 100 { return s - b; }
    return s * 3;
}
pub fn shift64(a: u64, b: u64) -> u64 {
    return (a << b) >> 1;
}
pub fn divmod64(a: u64, b: u64) -> u64 {
    return a / b + a % b;
}
pub fn cmp64(a: u64, b: u64) -> i32 {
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
        "freestanding u64 obj failed:\nstdout:\n{}\nstderr:\n{}",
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
uint64_t sting_mix64(uint64_t a, uint64_t b);
uint64_t sting_shift64(uint64_t a, uint64_t b);
uint64_t sting_divmod64(uint64_t a, uint64_t b);
int32_t sting_cmp64(uint64_t a, uint64_t b);
int main(void) {
    if (sting_mix64(20, 22) != 126) return 1;
    if (sting_mix64(10, 3) != 39) return 2;
    if (sting_mix64(5000000000ULL, 3000000000ULL) != 5000000000ULL) return 3;
    if (sting_mix64(200, 22) != 200) return 9;
    if (sting_mix64(4611686018427387904ULL, 4611686018427387904ULL) != 4611686018427387904ULL) return 14;
    if (sting_shift64(1, 4) != 8) return 4;
    if (sting_shift64(1, 63) != 4611686018427387904ULL) return 5;
    if (sting_shift64(18446744073709551615ULL, 63) != 4611686018427387904ULL) return 6;
    if (sting_divmod64(100, 7) != 16) return 7;
    if (sting_divmod64(18446744073709551615ULL, 9223372036854775808ULL) != 9223372036854775808ULL) return 8;
    if (sting_shift64(1, 0) != 0) return 18;
    if (sting_cmp64(18446744073709551615ULL, 1) != 2) return 11;
    if (sting_cmp64(1, 18446744073709551615ULL) != 1) return 12;
    if (sting_cmp64(5, 5) != 0) return 13;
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
        .expect("link C caller with freestanding u64 object");
    let run = Command::new(&exe).output().expect("run C caller");
    assert_eq!(run.status.code(), Some(0), "C caller observed wrong u64 results");
}

#[test]
fn u64_freestanding_rejects_hosted_print() {
    let work = work_dir("free_print_u64");
    let src = work.0.join("lib.sting");
    let obj = work.0.join("lib.obj");
    std::fs::write(
        &src,
        "pub fn p() -> i32 { print_u64(18446744073709551615); return 0; }\n",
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
    assert!(!built.status.success(), "freestanding must reject print_u64");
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
fn u64_fmt_roundtrip() {
    let src = "fn main()->i32{let x:u64=18446744073709551615;let y:u64=9223372036854775808;let z:u64=0;let w:u64=(1+2)*x;return 0;}";
    let expected = "fn main() -> i32 {\n    let x: u64 = 18446744073709551615;\n    let y: u64 = 9223372036854775808;\n    let z: u64 = 0;\n    let w: u64 = (1 + 2) * x;\n    return 0;\n}\n";
    let once = sting::fmt::format_source("t.sting", src, None).unwrap();
    assert_eq!(once, expected, "src: {src}");
    let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
    assert_eq!(once, twice, "src: {src}");

    let complex = "struct P{x:u64,y:u64}trait S{fn s(self)->u64;}fn add(a:u64,b:u64)->u64{return a+b;}fn arr(a:[u64;2],o:Option<u64>)->u64{return a[0];}fn main()->i32{let p:P=P{x:18446744073709551615,y:1};let o:Option<u64> = Some(18446744073709551615);let r:Result<u64,i32> = Ok(5);print_u64(p.x);return 0;}";
    let f1 = sting::fmt::format_source("t.sting", complex, None).unwrap();
    let f2 = sting::fmt::format_source("t.sting", &f1, None).unwrap();
    assert_eq!(f1, f2, "format must be idempotent");
    for needle in [
        "x: u64",
        "y: u64",
        "a: u64, b: u64",
        "-> u64",
        "[u64; 2]",
        "Option<u64>",
        "Result<u64, i32>",
        "18446744073709551615",
        "print_u64",
    ] {
        assert!(f1.contains(needle), "formatted output missing `{needle}`:\n{f1}");
    }
    // The formatted source still parses and checks.
    let (_, mut program) = sting::parse_source_in("t.sting", &f1, None).unwrap();
    sting::check::check("t.sting", &f1, &mut program).unwrap();
}

#[test]
fn u64_sting_check_accepts_and_rejects() {
    let work = work_dir("check_u64");
    let good = work.0.join("good.sting");
    let bad = work.0.join("bad.sting");
    std::fs::write(
        &good,
        "fn add(a: u64, b: u64) -> u64 { return a + b; }\nfn main() -> i32 { let x: u64 = add(18446744073709551614, 1); if x > 0 { print_u64(x); return 0; } return 1; }\n",
    )
    .unwrap();
    let ok = Command::new(sting_bin())
        .arg("check")
        .arg(&good)
        .output()
        .expect("run sting check");
    assert!(
        ok.status.success(),
        "sting check rejected valid u64 program:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(!work.0.join("good.exe").exists());

    std::fs::write(
        &bad,
        "fn main() -> i32 { let a: i32 = 1; let b: u64 = 2; let c: u64 = a + b; return 0; }\n",
    )
    .unwrap();
    let err = Command::new(sting_bin())
        .arg("check")
        .arg(&bad)
        .output()
        .expect("run sting check");
    assert!(!err.status.success(), "sting check must reject mixed i32/u64");
    let text = String::from_utf8_lossy(&err.stderr);
    assert!(
        text.contains("both operands to be `i32`, both `i64`, or both `u64`"),
        "unexpected check error: {text}"
    );
    let _ = U64_MAX;
}
