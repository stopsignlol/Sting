//! M51: `for` range loops.
//! - `for i in START..END { body }` and `for i in START..=END { body }`
//! - `i` is an immutable `i32` loop variable scoped to the body; bounds are
//!   `i32` expressions evaluated once, in order, before the first iteration
//! - `break;` / `continue;` work like `while` (including inclusive loops and
//!   nested loops); `return` works; a `for` loop never satisfies the return
//!   path requirement (it may run zero times)
//! - type/mutability/scoping diagnostics
//! - `..` lexing (tags `DotDot = 63`, `In = 64` appended after `Caret = 62`),
//!   spacing, `1.5` float literal still rejected, `..=` only adjacent
//! - formatter round-trips
//! - Cranelift and `--freestanding` explicitly reject `for` loops

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::lex::{tokenize, TokenKind};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m51-{}-{n}-{tag}", std::process::id()));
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

fn assert_ok(tag: &str, src: &str) {
    let out = compile_and_run(tag, src, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------------------------------------------------------------------------
// 1. Runtime semantics: exclusive and inclusive ranges
// ---------------------------------------------------------------------------

#[test]
fn for_runtime_basic_exclusive_and_inclusive() {
    let src = r#"
fn sum_excl(n: i32) -> i32 {
    let mut s: i32 = 0;
    for i in 0..n {
        s = s + i;
    }
    return s;
}

fn sum_between(a: i32, b: i32) -> i32 {
    let mut s: i32 = 0;
    for i in a..b {
        s = s + i;
    }
    return s;
}

fn sum_incl_upto(n: i32) -> i32 {
    let mut s: i32 = 0;
    for i in 0..=n {
        s = s + i;
    }
    return s;
}

fn count_incl(a: i32, b: i32) -> i32 {
    let mut c: i32 = 0;
    for i in a..=b {
        c = c + 1;
    }
    return c;
}

fn main() -> i32 {
    // Exclusive: i = START..END-1.
    if sum_excl(5) != 10 { return 1; }
    if sum_excl(1) != 0 { return 2; }
    if sum_excl(0) != 0 { return 3; }
    if sum_excl(-3) != 0 { return 4; }
    if sum_between(-3, 2) != -5 { return 5; }
    if sum_between(5, 2) != 0 { return 6; }
    if sum_between(2, 2) != 0 { return 7; }
    if sum_between(-2147483647 - 1, -2147483647) != -2147483647 - 1 { return 8; }
    if sum_between(2147483646, 2147483647) != 2147483646 { return 9; }

    // Inclusive: i = START..=END.
    if sum_incl_upto(4) != 10 { return 10; }
    if sum_incl_upto(0) != 0 { return 11; }
    if count_incl(0, 0) != 1 { return 12; }
    if count_incl(-2, 2) != 5 { return 13; }
    if count_incl(5, 3) != 0 { return 14; }
    if count_incl(2147483646, 2147483647) != 2 { return 15; }
    if count_incl(2147483647, 2147483647) != 1 { return 16; }

    // The loop variable takes each expected value, including INT32_MAX
    // without overflowing the increment.
    let mut last: i32 = 0;
    let mut seen: i32 = 0;
    for i in 2147483645..=2147483647 {
        last = i;
        seen = seen + 1;
    }
    if seen != 3 || last != 2147483647 { return 17; }

    // Ranges with non-literal bounds.
    let mut n: i32 = 4;
    let mut s: i32 = 0;
    for i in 1..n {
        s = s + i;
    }
    if s != 6 { return 18; }
    n = 5;
    if s != 6 { return 19; }

    return 0;
}
"#;
    assert_ok("for_basic", src);
}

// ---------------------------------------------------------------------------
// 2. Nested loops, scoping and shadowing
// ---------------------------------------------------------------------------

#[test]
fn for_nested_and_scoping() {
    let src = r#"
fn main() -> i32 {
    // Nested loops.
    let mut total: i32 = 0;
    for i in 0..3 {
        for j in 0..4 {
            total = total + i * 10 + j;
        }
    }
    // sum_i (10*i*4) = 120; sum_j (6*3) = 18 => 138.
    if total != 138 { return 1; }

    // Inner loop variable may reuse the outer loop's name.
    let mut inner_runs: i32 = 0;
    for i in 0..3 {
        for i in 0..2 {
            inner_runs = inner_runs + 1;
        }
    }
    if inner_runs != 6 { return 2; }

    // Loop variable shadows an enclosing binding; the outer binding is
    // unchanged after the loop and remains usable/mutable.
    let mut i: i32 = 100;
    let mut seen: i32 = 0;
    for i in 0..3 {
        seen = seen + i;
    }
    if seen != 3 { return 3; }
    if i != 100 { return 4; }
    i = i + 1;
    if i != 101 { return 5; }

    // Bounds are evaluated in the enclosing scope: `i` in `0..i` is the
    // outer `i`, not the loop variable being declared.
    let mut sum: i32 = 0;
    for i in 0..i {
        sum = sum + i;
    }
    // Outer i is 101 here, so 0..101 sums to 5050.
    if sum != 5050 { return 6; }
    if i != 101 { return 7; }

    // A `let` inside the body is scoped to that iteration block.
    let mut last: i32 = -1;
    for k in 0..3 {
        let doubled: i32 = k * 2;
        last = doubled;
    }
    if last != 4 { return 8; }
    return 0;
}
"#;
    assert_ok("for_nested", src);
}

// ---------------------------------------------------------------------------
// 3. break / continue / return
// ---------------------------------------------------------------------------

#[test]
fn for_break_continue_return() {
    let src = r#"
fn find_first(n: i32) -> i32 {
    for i in 0..n {
        if i == 4 {
            return i * 10;
        }
    }
    return -1;
}

fn find_incl(n: i32) -> i32 {
    for i in 0..=n {
        if i == n {
            return i;
        }
    }
    return -1;
}

fn main() -> i32 {
    let mut s: i32 = 0;
    for i in 0..10 {
        if i == 5 {
            break;
        }
        s = s + i;
    }
    if s != 10 { return 1; }

    let mut s2: i32 = 0;
    for i in 0..10 {
        if i % 2 == 0 {
            continue;
        }
        s2 = s2 + i;
    }
    if s2 != 25 { return 2; }

    // `continue` in an inclusive loop still advances the loop variable.
    let mut s3: i32 = 0;
    let mut iters: i32 = 0;
    for i in 0..=5 {
        iters = iters + 1;
        if i % 2 == 0 {
            continue;
        }
        s3 = s3 + i;
    }
    if s3 != 9 || iters != 6 { return 3; }

    // Nested break/continue only affect the innermost loop.
    let mut total: i32 = 0;
    for outer in 0..3 {
        for inner in 0..5 {
            if inner == 2 {
                continue;
            }
            if inner == 4 {
                break;
            }
            total = total + inner;
        }
    }
    // Per outer: 0 + 1 + 3 = 4; three outer iterations => 12.
    if total != 12 { return 4; }

    // `break` in an inclusive loop at the final value does not increment it.
    let mut last: i32 = -1;
    for i in 0..=3 {
        last = i;
        if i == 3 {
            break;
        }
    }
    if last != 3 { return 5; }

    if find_first(10) != 40 { return 6; }
    if find_first(3) != -1 { return 7; }
    if find_incl(4) != 4 { return 8; }
    return 0;
}
"#;
    assert_ok("for_break_continue", src);
}

// ---------------------------------------------------------------------------
// 4. Bounds are evaluated once, in order, before the first iteration
// ---------------------------------------------------------------------------

#[test]
fn for_bounds_evaluated_once() {
    let src = r#"
struct Counter { n: i32 }

fn next(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    return c.n;
}

fn hoisted_bounds(n: i32) -> i32 {
    let mut s: i32 = 0;
    for i in match Some(1) { Some(v) => v, None => 0 }..match Some(n) { Some(v) => v, None => 0 } {
        s = s + i;
    }
    return s;
}

fn main() -> i32 {
    // Start is evaluated exactly once.
    let mut c1: Counter = Counter { n: 0 };
    let mut iters: i32 = 0;
    for i in next(&mut c1)..4 {
        iters = iters + 1;
    }
    if c1.n != 1 { return 1; }
    if iters != 3 { return 2; }

    // Start and end are evaluated once each, start before end.
    let mut c2: Counter = Counter { n: 0 };
    let mut sum: i32 = 0;
    for i in next(&mut c2)..next(&mut c2) {
        sum = sum + i;
    }
    if c2.n != 2 { return 3; }
    if sum != 1 { return 4; }

    // Inclusive end is also evaluated once.
    let mut c3: Counter = Counter { n: 0 };
    let mut count: i32 = 0;
    for i in 0..=next(&mut c3) {
        count = count + 1;
    }
    if c3.n != 1 { return 5; }
    if count != 2 { return 6; }

    // Changing a variable used as the bound inside the body does not change
    // the already-evaluated end.
    let mut n: i32 = 3;
    let mut ran: i32 = 0;
    for i in 0..n {
        n = 50;
        ran = ran + 1;
    }
    if n != 50 || ran != 3 { return 7; }

    // Hoisted bounds (match with Option scrutinee) work for both sides.
    if hoisted_bounds(4) != 6 { return 8; }
    return 0;
}
"#;
    assert_ok("for_eval_once", src);
}

// ---------------------------------------------------------------------------
// 5. Type, mutability, scoping and return-path diagnostics
// ---------------------------------------------------------------------------

#[test]
fn for_negative_diagnostics() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "bool_start",
            "fn main() -> i32 { for b in true..3 { } return 0; }",
            "`for` range start must be `i32`",
        ),
        (
            "bool_end",
            "fn main() -> i32 { for i in 0..false { } return 0; }",
            "`for` range end must be `i32`",
        ),
        (
            "str_start",
            "fn main() -> i32 { for i in \"a\"..3 { } return 0; }",
            "`for` range start must be `i32`",
        ),
        (
            "bool_var_end",
            "fn main() -> i32 { let b: bool = true; for i in 0..b { } return 0; }",
            "`for` range end must be `i32`",
        ),
        (
            "assign_loop_var",
            "fn main() -> i32 { for i in 0..3 { i = 1; } return 0; }",
            "cannot assign to immutable variable `i`",
        ),
        (
            "mut_loop_var_syntax",
            "fn main() -> i32 { for mut i in 0..3 { } return 0; }",
            "loop variable is immutable",
        ),
        (
            "loop_var_out_of_scope",
            "fn main() -> i32 { for i in 0..3 { } return i; }",
            "undefined variable `i`",
        ),
        (
            "duplicate_let_in_body",
            "fn main() -> i32 { for i in 0..3 { let i: i32 = 1; } return 0; }",
            "duplicate variable `i`",
        ),
        (
            "return_path_exclusive",
            "fn f() -> i32 { for i in 0..3 { return i; } } fn main() -> i32 { return f(); }",
            "may finish without `return`",
        ),
        (
            "return_path_inclusive",
            "fn f() -> i32 { for i in 0..=3 { return i; } } fn main() -> i32 { return f(); }",
            "may finish without `return`",
        ),
        (
            "return_path_empty_inclusive",
            "fn f() -> i32 { for i in 5..=3 { return i; } } fn main() -> i32 { return f(); }",
            "may finish without `return`",
        ),
        (
            "break_outside",
            "fn main() -> i32 { break; return 0; }",
            "`break` outside of a loop",
        ),
        (
            "continue_outside",
            "fn main() -> i32 { continue; return 0; }",
            "`continue` outside of a loop",
        ),
        (
            "missing_in",
            "fn main() -> i32 { for i 0..3 { } return 0; }",
            "expected `in` after `for` loop variable",
        ),
        (
            "missing_range",
            "fn main() -> i32 { for i in 0 { } return 0; }",
            "`for ... in` requires an array, slice, `Vec`, or `Map`, found `i32`",
        ),
        (
            "missing_loop_var",
            "fn main() -> i32 { for in 0..3 { } return 0; }",
            "expected identifier",
        ),
        (
            "in_is_keyword",
            "fn main() -> i32 { let in: i32 = 1; return in; }",
            "expected identifier",
        ),
        (
            "dotdot_outside_for_let",
            "fn main() -> i32 { let r: i32 = 0..3; return r; }",
            "expected `;`",
        ),
        (
            "spaced_dotdot",
            "fn main() -> i32 { for i in 0 . . 3 { } return 0; }",
            "expected identifier",
        ),
        (
            "single_dot_range",
            "fn main() -> i32 { for i in 0 . 3 { } return 0; }",
            "tuple indexing requires a tuple",
        ),
        (
            "inclusive_spaced_eq",
            "fn main() -> i32 { for i in 0.. = 3 { } return 0; }",
            "expected expression",
        ),
    ];
    for (tag, src, needle) in cases {
        let err = compile_expect_err(tag, src, &[]);
        assert!(err.contains(needle), "{tag}: expected `{needle}`, got:\n{err}");
    }
}

// ---------------------------------------------------------------------------
// 6. Lexing `..`, `in`, spacing and floats
// ---------------------------------------------------------------------------

#[test]
fn for_lexer_dotdot_in_and_adjacency() {
    let kinds: Vec<_> = tokenize("for i in 0..n").unwrap().into_iter().map(|t| t.kind).collect();
    assert!(matches!(kinds[0], TokenKind::For));
    assert!(matches!(kinds[1], TokenKind::Ident(ref s) if s == "i"));
    assert!(matches!(kinds[2], TokenKind::In));
    assert!(matches!(kinds[3], TokenKind::Int(0)));
    assert!(matches!(kinds[4], TokenKind::DotDot));
    assert!(matches!(kinds[5], TokenKind::Ident(ref s) if s == "n"));

    // `..=` lexes as DotDot followed by an adjacent Eq.
    let toks = tokenize("0..=3").unwrap();
    assert!(matches!(toks[1].kind, TokenKind::DotDot));
    assert!(matches!(toks[2].kind, TokenKind::Eq));
    assert_eq!(toks[1].span.end, toks[2].span.start);

    // `1.5` is still an unsupported float literal; `0..1.5` fails at `.5`.
    let err = tokenize("1.5").unwrap_err();
    assert!(err.message.contains("floating-point"), "{}", err.message);
    let err = tokenize("0..1.5").unwrap_err();
    assert!(err.message.contains("floating-point"), "{}", err.message);

    // A spaced `..` still lexes as one DotDot token; two separated dots do not.
    let spaced: Vec<_> = tokenize("0 .. 3").unwrap().into_iter().map(|t| t.kind).collect();
    assert!(matches!(spaced[1], TokenKind::DotDot));
    let split: Vec<_> = tokenize("0 . . 3").unwrap().into_iter().map(|t| t.kind).collect();
    assert!(matches!(split[1], TokenKind::Dot));
    assert!(matches!(split[2], TokenKind::Dot));

    // Both whitespace styles compile and run identically.
    let src = r#"
fn main() -> i32 {
    let n: i32 = 4;
    let mut a: i32 = 0;
    let mut b: i32 = 0;
    for i in 0..n { a = a + i; }
    for i in 0 .. n { b = b + i; }
    for i in 0..=n { b = b + 100; }
    if a != 6 { return 1; }
    if b != 506 { return 2; }
    return 0;
}
"#;
    assert_ok("for_spacing", src);
}

// ---------------------------------------------------------------------------
// 7. Formatter round-trip
// ---------------------------------------------------------------------------

#[test]
fn for_fmt_roundtrip() {
    let cases: &[(&str, &str)] = &[
        (
            "fn main()->i32{let mut s:i32=0;for i in 0..10{if i==5{break;}s=s+i;}return s;}",
            "fn main() -> i32 {\n    let mut s: i32 = 0;\n    for i in 0..10 {\n        if i == 5 {\n            break;\n        }\n        s = s + i;\n    }\n    return s;\n}\n",
        ),
        (
            "fn main()->i32{let mut s:i32=0;for i in 0..=n{if i%2==0{continue;}s=s+i;}return s;}",
            "fn main() -> i32 {\n    let mut s: i32 = 0;\n    for i in 0..=n {\n        if i % 2 == 0 {\n            continue;\n        }\n        s = s + i;\n    }\n    return s;\n}\n",
        ),
        (
            "fn main()->i32{let mut s:i32=0;for i in a+1..b*2{for j in f(x)..g(y+1){s=s+j;}}return s;}",
            "fn main() -> i32 {\n    let mut s: i32 = 0;\n    for i in a + 1..b * 2 {\n        for j in f(x)..g(y + 1) {\n            s = s + j;\n        }\n    }\n    return s;\n}\n",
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
// 8. Cranelift and freestanding reject `for` explicitly
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn for_cranelift_rejected() {
    let src = "fn main() -> i32 { let mut s: i32 = 0; for i in 0..3 { s = s + i; } return s; }";
    let err = compile_expect_err("for_cl", src, &["--backend=cranelift"]);
    assert!(err.contains("cranelift") && err.contains("for"), "{err}");
}

#[test]
fn for_freestanding_rejected() {
    let dir = work_dir("for_free");
    let input = dir.join("lib.sting");
    let obj = dir.join("lib.obj");
    std::fs::write(
        &input,
        "pub fn sum(n: i32) -> i32 {\n    let mut s: i32 = 0;\n    for i in 0..n {\n        s = s + i;\n    }\n    return s;\n}\n",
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
    assert!(!built.status.success(), "freestanding obj should reject `for`");
    assert!(!obj.exists(), "failed build must not leave an object");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(stderr.contains("`for` loops") && stderr.contains("pure i32 subset"), "{stderr}");
}
