//! M53: mutable array element assignment (`a[i] = v;`).
//! - `a[i] = v;` for fixed arrays `[T; N]` (i32, bool, nested arrays)
//! - loop/for-driven initialization and mutation
//! - struct field assignment through array elements (`a[i].f = v;`,
//!   nested `a[i].b.c = v;`) and whole struct element assignment
//! - compile-time constant index bounds, immutable base, type diagnostics
//! - runtime out-of-bounds trap matches read indexing (`error: index out of
//!   bounds`, exit 1); RHS/index are each evaluated once, index first, RHS
//!   before the bounds check/store
//! - slice element assignment and indexing through references are rejected
//! - formatter round-trips indexed assignment targets
//! - Cranelift and `--freestanding` reject arrays (and therefore indexed
//!   assignment) explicitly without emitting an artifact

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m53-{}-{n}-{tag}", std::process::id()));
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
        "{tag}: stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
}

fn assert_trap(tag: &str, src: &str, expected_stdout: &str) {
    let out = compile_and_run(tag, src, &[]);
    assert_eq!(out.status.code(), Some(1), "{tag}: expected exit 1");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error: index out of bounds"),
        "{tag}: expected bounds message, got:\n{stderr}"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        expected_stdout,
        "{tag}: unexpected stdout"
    );
}

// ---------------------------------------------------------------------------
// 1. Basic runtime semantics
// ---------------------------------------------------------------------------

#[test]
fn array_assign_basic_i32_write_read() {
    let src = r#"
fn main() -> i32 {
    let mut a: [i32; 4] = [1, 2, 3, 4];
    a[0] = 10;
    if a[0] != 10 { return 1; }
    if a[1] != 2 || a[2] != 3 || a[3] != 4 { return 2; }
    let i: i32 = 2;
    a[i] = 30;
    if a[i] != 30 { return 3; }
    a[3] = a[0] + a[i];
    if a[3] != 40 { return 4; }
    let mut j: i32 = 1;
    j = j + 1;
    a[j] = -7;
    if a[j] != -7 { return 5; }
    // Overwriting an element twice keeps only the latest value.
    a[0] = 100;
    a[0] = 5;
    if a[0] != 5 { return 6; }
    // Reading back through a slice conversion still sees the mutated array.
    let total: i32 = sum(a);
    if total != 5 + 2 + -7 + 40 { return 7; }
    return 0;
}

fn sum(xs: [i32]) -> i32 {
    let mut s: i32 = 0;
    let mut i: i32 = 0;
    while i < 4 {
        s = s + xs[i];
        i = i + 1;
    }
    return s;
}
"#;
    assert_ok("basic", src);
}

#[test]
fn array_assign_for_loop_init_and_mutation() {
    let src = r#"
fn main() -> i32 {
    let mut a: [i32; 6] = [0, 0, 0, 0, 0, 0];
    for i in 0..6 {
        a[i] = i * 3;
    }
    if a[0] != 0 || a[1] != 3 || a[2] != 6 || a[3] != 9 || a[4] != 12 || a[5] != 15 {
        return 1;
    }
    // Mutate inside a loop based on current element values.
    for i in 0..6 {
        a[i] = a[i] + i;
    }
    let mut sum: i32 = 0;
    for i in 0..6 {
        sum = sum + a[i];
    }
    // (0+3+6+9+12+15) + (0+1+2+3+4+5) = 45 + 15 = 60
    if sum != 60 { return 2; }
    // Inclusive loop and continue/break interplay.
    let mut c: i32 = 0;
    for i in 0..=5 {
        if i == 2 { continue; }
        a[i] = 0 - i;
        c = c + 1;
        if i == 4 { break; }
    }
    if c != 4 { return 3; }
    if a[0] != 0 || a[1] != -1 || a[2] != 8 || a[3] != -3 || a[4] != -4 || a[5] != 20 {
        return 4;
    }
    return 0;
}
"#;
    assert_ok("for", src);
}

#[test]
fn array_assign_nested_arrays_and_bool_elements() {
    let src = r#"
fn main() -> i32 {
    let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]];
    m[0][1] = 20;
    m[1][0] = 30;
    let i: i32 = 1;
    let j: i32 = 1;
    m[i][j] = m[0][1] + m[1][0];
    if m[0][0] != 1 || m[0][1] != 20 || m[1][0] != 30 || m[1][1] != 50 {
        return 1;
    }
    let mut flags: [bool; 3] = [false, false, false];
    flags[1] = true;
    if flags[0] || !flags[1] || flags[2] { return 2; }
    let k: i32 = 2;
    let yes: bool = true;
    flags[k] = yes;
    if !flags[k] { return 3; }
    flags[k] = false;
    if flags[k] { return 4; }
    return 0;
}
"#;
    assert_ok("nested_bool", src);
}

#[test]
fn array_assign_const_valid_and_dynamic_valid_index() {
    let src = r#"
fn main() -> i32 {
    let mut a: [i32; 3] = [0, 0, 0];
    a[2] = 9;
    let mut i: i32 = 0;
    a[i] = 4;
    if a[0] != 4 || a[1] != 0 || a[2] != 9 { return 1; }
    return 0;
}
"#;
    assert_ok("const_dynamic", src);
}

// ---------------------------------------------------------------------------
// 2. Runtime out-of-bounds trap
// ---------------------------------------------------------------------------

#[test]
fn array_assign_runtime_oob_traps() {
    let high = r#"
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    let i: i32 = 2;
    a[i] = 5;
    return a[0];
}
"#;
    assert_trap("oob_high", high, "");

    let neg = r#"
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    let i: i32 = -1;
    a[i] = 5;
    return a[0];
}
"#;
    assert_trap("oob_neg", neg, "");

    let loop_oob = r#"
fn main() -> i32 {
    let mut a: [i32; 3] = [0, 0, 0];
    for i in 0..=3 {
        a[i] = i;
    }
    return 0;
}
"#;
    assert_trap("oob_loop", loop_oob, "");

    // Assignment nested in an array of arrays also traps on the inner bounds.
    let nested = r#"
fn main() -> i32 {
    let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]];
    let j: i32 = 2;
    m[1][j] = 7;
    return 0;
}
"#;
    assert_trap("oob_nested", nested, "");
}

#[test]
fn array_assign_oob_does_not_store_or_evaluate_twice() {
    // Index and RHS each print exactly once (index first), the RHS runs before
    // the bounds check, and the trap happens before any store.
    let src = r#"
struct Counter { n: i32 }

fn next_index(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    print_str("I");
    return 5;
}

fn rhs() -> i32 {
    print_str("R");
    return 7;
}

fn main() -> i32 {
    let mut c: Counter = Counter { n: 0 };
    let mut a: [i32; 2] = [11, 22];
    a[next_index(&mut c)] = rhs();
    return a[0] + c.n;
}
"#;
    assert_trap("oob_once", src, "IR");
}

// ---------------------------------------------------------------------------
// 3. Compile-time diagnostics
// ---------------------------------------------------------------------------

#[test]
fn array_assign_const_oob_is_compile_error() {
    let src = "fn main() -> i32 { let mut a: [i32; 3] = [1, 2, 3]; a[3] = 9; return a[0]; }";
    let err = compile_expect_err("const_oob", src, &[]);
    assert!(
        err.contains("index `3` is out of bounds for array of length 3"),
        "{err}"
    );

    let nested_src =
        "fn main() -> i32 { let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]]; m[0][2] = 9; return 0; }";
    let err = compile_expect_err("const_oob_nested", nested_src, &[]);
    assert!(
        err.contains("index `2` is out of bounds for array of length 2"),
        "{err}"
    );
}

#[test]
fn array_assign_immutable_base_is_error() {
    let src = "fn main() -> i32 { let a: [i32; 3] = [1, 2, 3]; a[0] = 9; return a[0]; }";
    let err = compile_expect_err("immut", src, &[]);
    assert!(
        err.contains("cannot assign to array element of immutable binding `a`"),
        "{err}"
    );
    assert!(err.contains("let mut"), "{err}");

    let struct_src = r#"
struct Point { x: i32 }
fn main() -> i32 {
    let a: [Point; 2] = [Point { x: 1 }, Point { x: 2 }];
    a[1].x = 9;
    return 0;
}
"#;
    let err = compile_expect_err("immut_struct", struct_src, &[]);
    assert!(err.contains("immutable binding `a`"), "{err}");

    // Immutable loop variable? `for` variable is i32, not indexable; verify
    // assignment to a `let` binding rather than an index stays rejected too.
    let plain = "fn main() -> i32 { let x: i32 = 1; x = 2; return x; }";
    let err = compile_expect_err("immut_plain", plain, &[]);
    assert!(err.contains("immutable variable `x`"), "{err}");
}

#[test]
fn array_assign_type_mismatch_errors() {
    let rhs_str = r#"fn main() -> i32 { let mut a: [i32; 2] = [1, 2]; a[0] = "no"; return 0; }"#;
    let err = compile_expect_err("rhs_str", rhs_str, &[]);
    assert!(err.contains("expected `i32`, found `str`"), "{err}");

    let rhs_bool = "fn main() -> i32 { let mut a: [i32; 2] = [1, 2]; a[0] = true; return 0; }";
    let err = compile_expect_err("rhs_bool", rhs_bool, &[]);
    assert!(err.contains("expected `i32`, found `bool`"), "{err}");

    let idx_bool = r#"
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    let i: bool = true;
    a[i] = 3;
    return 0;
}
"#;
    let err = compile_expect_err("idx_bool", idx_bool, &[]);
    assert!(
        err.contains("expected `i32`, found `bool`") || err.contains("array index must be `i32`"),
        "{err}"
    );

    let struct_rhs = r#"
struct Point { x: i32 }
fn main() -> i32 {
    let mut a: [Point; 2] = [Point { x: 1 }, Point { x: 2 }];
    a[0].x = "bad";
    return 0;
}
"#;
    let err = compile_expect_err("struct_rhs", struct_rhs, &[]);
    assert!(err.contains("expected `i32`, found `str`"), "{err}");
}

#[test]
fn array_assign_slice_and_reference_rejected() {
    let slice_src = r#"
fn set(xs: [i32], i: i32, v: i32) -> i32 {
    xs[i] = v;
    return 0;
}
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    return set(a, 0, 5);
}
"#;
    let err = compile_expect_err("slice_elem", slice_src, &[]);
    assert!(
        err.contains("cannot assign to a slice element") && err.contains("fixed arrays"),
        "{err}"
    );

    // M107: `&mut [i32; 2]` element assignment is allowed; shared `&[i32; 2]` is rejected.
    let ref_src = r#"
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    let r: &[i32; 2] = &a;
    r[0] = 5;
    return 0;
}
"#;
    let err = compile_expect_err("ref_elem", ref_src, &[]);
    assert!(
        err.contains("cannot assign to array element through a shared reference"),
        "{err}"
    );

    // Assigning to the array while a shared borrow is alive is rejected.
    let borrow_src = r#"
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    let r: &[i32; 2] = &a;
    a[0] = 5;
    return 0;
}
"#;
    let err = compile_expect_err("borrowed_elem", borrow_src, &[]);
    assert!(err.contains("because it is borrowed"), "{err}");
}

// ---------------------------------------------------------------------------
// 4. Single evaluation and evaluation order
// ---------------------------------------------------------------------------

#[test]
fn array_assign_index_and_rhs_evaluated_once() {
    let src = r#"
struct Counter { n: i32 }

fn next_index(c: &mut Counter) -> i32 {
    let old: i32 = c.n;
    c.n = c.n + 1;
    return old;
}

fn next_value(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    return c.n * 10;
}

fn main() -> i32 {
    let mut ci: Counter = Counter { n: 0 };
    let mut cv: Counter = Counter { n: 0 };
    let mut a: [i32; 4] = [10, 20, 30, 40];
    a[next_index(&mut ci)] = next_value(&mut cv) + 1;
    if ci.n != 1 { return 1; }
    if cv.n != 1 { return 2; }
    if a[0] != 11 || a[1] != 20 || a[2] != 30 || a[3] != 40 { return 3; }

    // Dynamic index that is also used in the RHS; both see the same value.
    let mut i: i32 = 1;
    a[i] = a[i] + 5;
    i = i + 1;
    a[i] = a[i] + 6;
    i = i + 1;
    a[i] = a[i] + 7;
    if a[0] != 11 || a[1] != 25 || a[2] != 36 || a[3] != 47 { return 4; }
    return 0;
}
"#;
    assert_ok("once", src);
}

// ---------------------------------------------------------------------------
// 5. Arrays of structs: field and whole-element assignment
// ---------------------------------------------------------------------------

#[test]
fn array_of_struct_field_assignment() {
    let src = r#"
struct Inner { c: i32 }
struct Point { x: i32, b: Inner }

fn main() -> i32 {
    let mut a: [Point; 2] = [
        Point { x: 1, b: Inner { c: 2 } },
        Point { x: 3, b: Inner { c: 4 } },
    ];
    a[1].x = 30;
    if a[0].x != 1 || a[1].x != 30 { return 1; }
    a[0].b.c = 20;
    a[1].b.c = 40;
    if a[0].b.c != 20 || a[1].b.c != 40 { return 2; }
    let i: i32 = 1;
    a[i].x = a[i].x + a[0].b.c;
    if a[1].x != 50 { return 3; }
    a[i].b.c = a[i].x + 1;
    if a[1].b.c != 51 { return 4; }
    // Whole struct element assignment.
    let p: Point = Point { x: 77, b: Inner { c: 88 } };
    a[0] = p;
    if a[0].x != 77 || a[0].b.c != 88 { return 5; }
    if a[1].x != 50 || a[1].b.c != 51 { return 6; }
    return 0;
}
"#;
    assert_ok("struct_arr", src);
}

#[test]
fn array_of_struct_field_assignment_oob_traps() {
    let src = r#"
struct Point { x: i32 }
fn main() -> i32 {
    let mut a: [Point; 2] = [Point { x: 1 }, Point { x: 2 }];
    let i: i32 = 2;
    a[i].x = 9;
    return 0;
}
"#;
    assert_trap("struct_arr_oob", src, "");

    let const_oob = r#"
struct Point { x: i32 }
fn main() -> i32 {
    let mut a: [Point; 2] = [Point { x: 1 }, Point { x: 2 }];
    a[2].x = 9;
    return 0;
}
"#;
    let err = compile_expect_err("struct_arr_const_oob", const_oob, &[]);
    assert!(
        err.contains("index `2` is out of bounds for array of length 2"),
        "{err}"
    );
}

// ---------------------------------------------------------------------------
// 6. Formatter round-trip
// ---------------------------------------------------------------------------

#[test]
fn array_assign_fmt_roundtrip() {
    let cases: &[(&str, &str)] = &[
        (
            "fn main()->i32{let mut a:[i32;2]=[1,2];a[0]=5;a[1]=a[0]+1;return a[1];}",
            "fn main() -> i32 {\n    let mut a: [i32; 2] = [1, 2];\n    a[0] = 5;\n    a[1] = a[0] + 1;\n    return a[1];\n}\n",
        ),
        (
            "struct Point{x:i32}fn main()->i32{let mut a:[Point;2]=[Point{x:1},Point{x:2}];a[1].x=9;return a[1].x;}",
            "struct Point {\n    x: i32,\n}\n\nfn main() -> i32 {\n    let mut a: [Point; 2] = [Point { x: 1 }, Point { x: 2 }];\n    a[1].x = 9;\n    return a[1].x;\n}\n",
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
// 7. Cranelift and freestanding reject arrays explicitly
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn array_assign_cranelift_rejected() {
    let src = "fn main() -> i32 { let mut a: [i32; 2] = [1, 2]; a[0] = 5; return a[0]; }";
    let err = compile_expect_err("cl_arr", src, &["--backend=cranelift"]);
    assert!(
        err.contains("cranelift backend does not yet support"),
        "expected cranelift diagnostic, got:\n{err}"
    );
}

#[test]
fn array_assign_freestanding_rejected() {
    let dir = work_dir("free_arr");
    let input = dir.join("lib.sting");
    let obj = dir.join("lib.obj");
    std::fs::write(
        &input,
        "pub fn set() -> i32 {\n    let mut a: [i32; 2] = [1, 2];\n    a[0] = 5;\n    return a[0];\n}\n",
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
        !built.status.success(),
        "freestanding obj should reject array element assignment / arrays"
    );
    assert!(!obj.exists(), "failed build must not leave an object");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(
        stderr.contains("pure i32 subset") || stderr.contains("i32` locals are allowed"),
        "{stderr}"
    );
}
