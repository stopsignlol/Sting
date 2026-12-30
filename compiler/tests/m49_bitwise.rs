//! M49: bitwise and shift operators.
//! - `&`, `|`, `^`, `<<`, `>>` (`BinOp::{BitAnd, BitOr, BitXor, Shl, Shr}`)
//! - precedence: `||` < `&&` < comparisons < `|` < `^` < `&` < shifts < `+ -` < `* / %`
//! - constant shift counts outside 0..32 are compile errors; runtime counts trap
//! - Cranelift backend rejects them with explicit diagnostics
//! - formatter preserves precedence and round-trips
//! - nested generics (`Option<Option<i32>>`) next to shifts
//! - SHA-256 `rotr`/`ch`/`maj`/sigma smoke test

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m49-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn compile_and_run(tag: &str, src: &str, args: &[&str]) -> std::process::Output {
    let dir = work_dir(tag);
    let input = dir.join("main.sting");
    let exe = dir.join("main.exe");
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
    let dir = work_dir(tag);
    let input = dir.join("main.sting");
    let exe = dir.join("main.exe");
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

// ---------------------------------------------------------------------------
// 1. Operators, precedence and negative operands
// ---------------------------------------------------------------------------

#[test]
fn bitwise_ops_precedence_and_negative_operands() {
    let src = r#"
fn bits(a: i32, b: i32) -> i32 {
    return (a & b) | (a ^ b);
}
fn shl(a: i32, b: i32) -> i32 { return a << b; }
fn shr(a: i32, b: i32) -> i32 { return a >> b; }

fn main() -> i32 {
    if (12 & 10) != 8 { return 1; }
    if (12 | 10) != 14 { return 2; }
    if (12 ^ 10) != 6 { return 3; }
    if (0 & 5) != 0 { return 4; }
    if (7 & 0) != 0 { return 5; }
    if (0 | 0) != 0 { return 6; }
    if (0 ^ 0) != 0 { return 7; }
    if (-1 & 255) != 255 { return 8; }
    if (-1 | 0) != -1 { return 9; }
    if (-1 ^ -1) != 0 { return 10; }
    if (-1 ^ 0) != -1 { return 11; }
    if (-8 >> 1) != -4 { return 12; }
    if (-1 >> 31) != -1 { return 13; }
    if (-2 >> 1) != -1 { return 14; }
    if (1 << 31) != -2147483647 - 1 { return 15; }
    if (-1 << 1) != -2 { return 16; }
    if (-1 << 31) != -2147483647 - 1 { return 17; }
    if (1 << 0) != 1 { return 18; }
    if (5 >> 0) != 5 { return 19; }

    // precedence: | < ^ < & < shift < + - < * / %
    if (1 | 2 ^ 3 & 6) != 1 { return 20; }
    if (1 + 2 << 2) != 12 { return 21; }
    if (1 << 2 + 1) != 8 { return 22; }
    if (2 * 3 << 1) != 12 { return 23; }
    if (8 >> 1 + 1) != 2 { return 24; }
    if (1 | 2 == 3) as i32 != 1 { return 25; }
    if (1 ^ 3 == 2) as i32 != 1 { return 26; }
    if (0 & 1 == 0) as i32 != 1 { return 27; }
    if (1 & 0 || 1) != 1 { return 28; }
    if (0 & 1 && 1) != 0 { return 29; }
    if (1 << 2 << 1) != 8 { return 30; }
    if (64 >> 2 >> 1) != 8 { return 31; }
    if (1 << 2 < 5) as i32 != 1 { return 32; }
    if (1 < 2 << 3) as i32 != 1 { return 33; }
    if ((1 | 2) & 1) != 1 { return 34; }
    if (1 - 2 << 3) != -8 { return 35; }
    if (3 ^ 1 << 2) != 7 { return 36; }

    // runtime operands
    if bits(12, 10) != 14 { return 37; }
    if shl(3, 4) != 48 { return 38; }
    if shr(-16, 2) != -4 { return 39; }
    if shl(1, 31) != -2147483647 - 1 { return 40; }
    if shr(-1, 31) != -1 { return 41; }
    if shr(-2147483647 - 1, 31) != -1 { return 42; }
    if shl(0, 31) != 0 { return 43; }
    if shr(2147483647, 31) != 0 { return 44; }

    // comptime folding
    if comptime(1 << 4) != 16 { return 45; }
    if comptime(255 & 15) != 15 { return 46; }
    if comptime(-8 >> 1) != -4 { return 47; }
    if comptime(12 ^ 10) != 6 { return 48; }
    if comptime(1 | 2) != 3 { return 49; }
    if comptime(1 << 31) != -2147483647 - 1 { return 50; }
    if comptime(-1 << 31) != -2147483647 - 1 { return 51; }
    if comptime(100 >> 2) != 25 { return 52; }
    return 0;
}
"#;
    let out = compile_and_run("bit_ops", src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------------------------------------------------------------------------
// 2. Compile-time errors
// ---------------------------------------------------------------------------

#[test]
fn bitwise_compile_time_errors() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "const_shl_32",
            "fn main() -> i32 { return 1 << 32; }",
            "shift count out of range",
        ),
        (
            "const_shr_32",
            "fn main() -> i32 { return 1 >> 32; }",
            "shift count out of range",
        ),
        (
            "const_shl_neg",
            "fn main() -> i32 { return 1 << -1; }",
            "shift count out of range",
        ),
        (
            "var_shr_const_33",
            "fn main() -> i32 { let x: i32 = 1; return x >> 33; }",
            "shift count out of range",
        ),
        (
            "comptime_shl_32",
            "fn main() -> i32 { return comptime(1 << 32); }",
            "shift count out of range in comptime expression",
        ),
        (
            "comptime_shr_neg",
            "fn main() -> i32 { return comptime(8 >> -2); }",
            "shift count out of range in comptime expression",
        ),
        (
            "bool_and",
            "fn main() -> i32 { let b: bool = true; return b & 1; }",
            "operator `&` requires `i32` operands",
        ),
        (
            "bool_or",
            "fn main() -> i32 { let b: bool = true; return 1 | b; }",
            "operator `|` requires `i32` operands",
        ),
        (
            "bool_xor",
            "fn main() -> i32 { let b: bool = true; return b ^ b; }",
            "operator `^` requires `i32` operands",
        ),
        (
            "bool_shl",
            "fn main() -> i32 { let b: bool = true; return 1 << b; }",
            "operator `<<` requires `i32` operands",
        ),
        (
            "bool_shr",
            "fn main() -> i32 { let b: bool = true; return 1 >> b; }",
            "operator `>>` requires `i32` operands",
        ),
        (
            "bool_both_and",
            "fn main() -> i32 { let b: bool = true; return b & false; }",
            "operator `&` requires `i32` operands",
        ),
    ];
    for (tag, src, needle) in cases {
        let err = compile_expect_err(tag, src, &[]);
        assert!(err.contains(needle), "{tag}: expected `{needle}`, got:\n{err}");
    }
}

// ---------------------------------------------------------------------------
// 3. Runtime shift range traps (and no short-circuit for bitwise ops)
// ---------------------------------------------------------------------------

#[test]
fn bitwise_runtime_shift_range_errors() {
    let cases: &[(&str, &str)] = &[
        (
            "rt_shl_32",
            "fn shl(a: i32, b: i32) -> i32 { return a << b; }\nfn main() -> i32 { return shl(1, 32); }",
        ),
        (
            "rt_shl_neg",
            "fn shl(a: i32, b: i32) -> i32 { return a << b; }\nfn main() -> i32 { return shl(1, -1); }",
        ),
        (
            "rt_shr_32",
            "fn shr(a: i32, b: i32) -> i32 { return a >> b; }\nfn main() -> i32 { return shr(8, 32); }",
        ),
        (
            "rt_shr_neg",
            "fn shr(a: i32, b: i32) -> i32 { return a >> b; }\nfn main() -> i32 { return shr(-8, -5); }",
        ),
        (
            "rt_and_no_short_circuit",
            "fn f(a: i32, b: i32) -> i32 { return a & (1 << b); }\nfn main() -> i32 { return f(0, 32); }",
        ),
        (
            "rt_or_no_short_circuit",
            "fn f(a: i32, b: i32) -> i32 { return a | (1 << b); }\nfn main() -> i32 { return f(0, 32); }",
        ),
        (
            "rt_xor_no_short_circuit",
            "fn f(a: i32, b: i32) -> i32 { return a ^ (1 << b); }\nfn main() -> i32 { return f(0, 32); }",
        ),
    ];
    for (tag, src) in cases {
        let out = compile_and_run(tag, src, &[]);
        assert!(!out.status.success(), "{tag}: expected runtime failure");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error: shift count out of range"),
            "{tag}: {stderr}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Cranelift rejects bitwise/shift operators
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn bitwise_cranelift_rejected() {
    let cases: &[(&str, &str, &str)] = &[
        ("cl_and", "a & b", "bitwise `&`"),
        ("cl_or", "a | b", "bitwise `|`"),
        ("cl_xor", "a ^ b", "bitwise `^`"),
        ("cl_shl", "a << b", "shift `<<`"),
        ("cl_shr", "a >> b", "shift `>>`"),
    ];
    for (tag, expr, needle) in cases {
        let src = format!(
            "fn main() -> i32 {{ let a: i32 = 6; let b: i32 = 3; return {expr}; }}"
        );
        let err = compile_expect_err(tag, &src, &["--backend=cranelift"]);
        assert!(
            err.contains("cranelift") && err.contains(needle),
            "{tag}: {err}"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Formatter precedence and round-trip
// ---------------------------------------------------------------------------

#[test]
fn bitwise_fmt_roundtrip_precedence() {
    let cases: &[(&str, &str)] = &[
        (
            "fn main()->i32{return (1+2)<<3|(4&1)^7;}",
            "fn main() -> i32 {\n    return 1 + 2 << 3 | 4 & 1 ^ 7;\n}\n",
        ),
        (
            "fn main()->i32{return 1<<(2<<1);}",
            "fn main() -> i32 {\n    return 1 << (2 << 1);\n}\n",
        ),
        (
            "fn main()->i32{return (1<<2)<<1;}",
            "fn main() -> i32 {\n    return 1 << 2 << 1;\n}\n",
        ),
        (
            "fn main()->i32{return -(1<<2)&!(3==4);}",
            "fn main() -> i32 {\n    return -(1 << 2) & !(3 == 4);\n}\n",
        ),
        (
            "fn f(a:i32,b:i32)->i32{let x:i32=(a+b)[0];let y:i32=(a|b)?;let z:i32=(a^b).go();let w:i32=(a&b).x;return x+y+z+w;}",
            "fn f(a: i32, b: i32) -> i32 {\n    let x: i32 = (a + b)[0];\n    let y: i32 = (a | b)?;\n    let z: i32 = (a ^ b).go();\n    let w: i32 = (a & b).x;\n    return x + y + z + w;\n}\n",
        ),
    ];
    for (src, expected) in cases {
        let once = sting::fmt::format_source("t.sting", src, None).unwrap();
        assert_eq!(once, *expected, "src: {src}");
        let twice = sting::fmt::format_source("t.sting", &once, None).unwrap();
        assert_eq!(once, twice, "src: {src}");
    }
}

// ---------------------------------------------------------------------------
// 6. Nested generics (`Option<Option<i32>>`) with shifts and `?`
// ---------------------------------------------------------------------------

#[test]
fn nested_generic_option_and_shift() {
    let src = r#"
fn wrap(x: i32) -> Option<Option<i32>> {
    return Some(Some(x));
}

fn unwrap_outer(o: Option<Option<i32>>) -> Option<i32> {
    let inner: Option<i32> = o?;
    return inner;
}

fn shift_nested(o: Option<Option<i32>>, n: i32) -> Option<Option<i32>> {
    let inner: Option<i32> = o?;
    let v: i32 = inner?;
    return Some(Some(v << n));
}

fn id<T>(x: T) -> T {
    return x;
}

fn main() -> i32 {
    let nested: Option<Option<i32>> = wrap(1 << 4);
    if match nested {
        Some(inner) => match inner { Some(v) => v, None => -1 },
        None => -2,
    } != 16 { return 1; }

    let same: Option<Option<i32>> = id::<Option<Option<i32>>>(nested);
    if match same {
        Some(inner) => match inner { Some(v) => v, None => -1 },
        None => -2,
    } != 16 { return 2; }

    let shifted: Option<Option<i32>> = shift_nested(wrap(3), 2);
    if match shifted {
        Some(inner) => match inner { Some(v) => v, None => -1 },
        None => -2,
    } != 12 { return 3; }

    let folded: Option<Option<i32>> = shift_nested(wrap(1), 31);
    if match folded {
        Some(inner) => match inner { Some(v) => v, None => -1 },
        None => -2,
    } != -2147483647 - 1 { return 4; }

    let y: Option<i32> = unwrap_outer(wrap(9));
    if match y { Some(v) => v, None => 0 } != 9 { return 5; }
    return 0;
}
"#;
    let out = compile_and_run("nested_opt_shift", src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------------------------------------------------------------------------
// 7. SHA-256 rotr/ch/maj/sigma smoke test
// ---------------------------------------------------------------------------

fn sting_i32(v: i32) -> String {
    if v == i32::MIN {
        "(-2147483647 - 1)".to_string()
    } else {
        format!("{v}")
    }
}

#[test]
fn sha256_rotr_ch_maj_smoke() {
    let helpers = r#"
fn rotr(x: i32, n: i32) -> i32 {
    if n == 0 { return x; }
    let mask: i32 = (-1 << (32 - n)) ^ -1;
    let hi: i32 = (x >> n) & mask;
    return hi | (x << (32 - n));
}
fn shr_logical(x: i32, n: i32) -> i32 {
    if n == 0 { return x; }
    let mask: i32 = (-1 << (32 - n)) ^ -1;
    return (x >> n) & mask;
}
fn ch(x: i32, y: i32, z: i32) -> i32 {
    return (x & y) ^ ((x ^ -1) & z);
}
fn maj(x: i32, y: i32, z: i32) -> i32 {
    return (x & y) ^ (x & z) ^ (y & z);
}
fn big_sigma0(x: i32) -> i32 { return rotr(x, 2) ^ rotr(x, 13) ^ rotr(x, 22); }
fn big_sigma1(x: i32) -> i32 { return rotr(x, 6) ^ rotr(x, 11) ^ rotr(x, 25); }
fn small_sigma0(x: i32) -> i32 { return rotr(x, 7) ^ rotr(x, 18) ^ shr_logical(x, 3); }
fn small_sigma1(x: i32) -> i32 { return rotr(x, 17) ^ rotr(x, 19) ^ shr_logical(x, 10); }

fn main() -> i32 {
"#;
    let xs: [u32; 4] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a];
    let y: u32 = 0x510e527f;
    let z: u32 = 0x9b05688c;
    let mut body = String::new();
    let mut code = 1;
    for &x in &xs {
        let calls: [(String, i32); 6] = [
            (
                format!("ch({}, {}, {})", x as i32, y as i32, z as i32),
                ((x & y) ^ ((!x) & z)) as i32,
            ),
            (
                format!("maj({}, {}, {})", x as i32, y as i32, z as i32),
                ((x & y) ^ (x & z) ^ (y & z)) as i32,
            ),
            (
                format!("big_sigma0({})", x as i32),
                (x.rotate_right(2) ^ x.rotate_right(13) ^ x.rotate_right(22)) as i32,
            ),
            (
                format!("big_sigma1({})", x as i32),
                (x.rotate_right(6) ^ x.rotate_right(11) ^ x.rotate_right(25)) as i32,
            ),
            (
                format!("small_sigma0({})", x as i32),
                (x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3)) as i32,
            ),
            (
                format!("small_sigma1({})", x as i32),
                (x.rotate_right(17) ^ x.rotate_right(19) ^ (x >> 10)) as i32,
            ),
        ];
        for (call, expected) in calls {
            body.push_str(&format!(
                "    if {call} != {} {{ return {code}; }}\n",
                sting_i32(expected)
            ));
            code += 1;
        }
        // direct rotate checks for each input at several counts
        for n in [1u32, 8, 31] {
            body.push_str(&format!(
                "    if rotr({}, {n}) != {} {{ return {code}; }}\n",
                x as i32,
                sting_i32(x.rotate_right(n) as i32)
            ));
            code += 1;
        }
    }
    body.push_str("    if rotr(0, 5) != 0 { return 250; }\n");
    body.push_str("    if rotr(-1, 7) != -1 { return 251; }\n");
    body.push_str("    if rotr(-2147483647 - 1, 1) != 1073741824 { return 252; }\n");
    body.push_str("    return 0;\n}\n");
    let src = format!("{helpers}{body}");
    let out = compile_and_run("sha256_smoke", &src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}\nsource:\n{src}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------------------------------------------------------------------------
// 8. Freestanding helpers compile with bitwise/shift runtime
// ---------------------------------------------------------------------------

#[test]
fn bitwise_freestanding_object_compiles() {
    let dir = work_dir("free_bits");
    let input = dir.join("lib.sting");
    let obj = dir.join("lib.obj");
    std::fs::write(
        &input,
        "pub fn mix(a: i32, b: i32) -> i32 {\n    return (a << b) | (a >> b) ^ (a & b);\n}\n",
    )
    .unwrap();
    let built = Command::new(sting_bin())
        .arg("obj")
        .arg("--freestanding")
        .arg(&input)
        .arg("-o")
        .arg(&obj)
        .output()
        .expect("run sting obj");
    assert!(
        built.status.success(),
        "freestanding obj failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(obj.exists(), "freestanding object missing");
}
