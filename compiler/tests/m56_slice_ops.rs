//! M56: slice codegen gaps and slice element operations.
//! - Struct slice fields initialized from inline array literals (and from
//!   local array variables) now emit an array-to-slice coercion instead of
//!   invalid C; multiple/nested literals work, elements are evaluated once.
//! - Slice indexing evaluates the slice base exactly once and in order before
//!   the index expression (reads and both success/trap paths); array indexes
//!   with a call base also evaluate the base once.
//! - Slice element assignment `s[i] = v` for mutable slice bindings and
//!   mutable slice struct fields, including `s[i].f = v` and nested fields.
//!   Index is evaluated once, then the RHS, then the bounds check and store;
//!   out-of-bounds traps at run time with `error: index out of bounds` exit 1.
//! - Immutable slice bindings/parameters, assignment through references,
//!   live borrows, and mismatched types are rejected by the checker.
//! - Returning a struct whose slice field points at local storage (inline
//!   array literal, local array/slice) is rejected instead of dangling.
//! - Formatter round-trips slice assignment targets.
//! - Cranelift and `--freestanding` reject slice operations explicitly and
//!   leave no artifact.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m56-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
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
    Command::new(&exe).output().expect("run compiled exe")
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
    let out = compile_and_run(tag, src);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
}

fn assert_stdout_ok(tag: &str, src: &str, expected_stdout: &str) {
    let out = compile_and_run(tag, src);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        expected_stdout,
        "{tag}: unexpected stdout"
    );
}

fn assert_trap(tag: &str, src: &str, expected_stdout: &str) {
    let out = compile_and_run(tag, src);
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
// 1. Struct slice fields: inline array literals and array variables
// ---------------------------------------------------------------------------

#[test]
fn slice_field_inline_literal_read_index_write_and_pass() {
    let src = r#"
struct S {
    a: [i32; 2],
    s: [i32],
}
struct Pair {
    x: [i32],
    y: [i32],
}

fn first(xs: [i32]) -> i32 {
    return xs[0];
}

fn read_s(v: S, i: i32) -> i32 {
    return v.a[0] + v.s[i];
}

fn main() -> i32 {
    let mut v: S = S { a: [1, 2], s: [10, 20, 30] };
    if v.a[0] != 1 || v.a[1] != 2 { return 1; }
    if v.s[0] != 10 || v.s[1] != 20 || v.s[2] != 30 { return 2; }
    let i: i32 = 2;
    if v.s[i] != 30 { return 3; }
    v.s[1] = 99;
    if v.s[1] != 99 || v.s[0] != 10 || v.s[2] != 30 { return 4; }

    let mut p: Pair = Pair { x: [4, 5], y: [6, 7, 8] };
    if p.x[1] != 5 || p.y[2] != 8 { return 5; }
    p.y[0] = 60;
    p.x[1] = 50;
    if p.x[1] != 50 || p.y[0] != 60 || p.y[1] != 7 { return 6; }

    let arr: [i32; 2] = [3, 4];
    if first(arr) != 3 { return 7; }

    // Reading through a by-value struct parameter still sees the slice.
    if read_s(v, 1) != 100 { return 8; }
    return 0;
}
"#;
    assert_ok("inline_field", src);
}

#[test]
fn slice_field_from_local_array_and_whole_field_assignment() {
    let src = r#"
struct S {
    s: [i32],
}

fn main() -> i32 {
    let a: [i32; 3] = [5, 6, 7];
    let mut v: S = S { s: a };
    if v.s[0] != 5 || v.s[1] != 6 || v.s[2] != 7 { return 1; }
    v.s[1] = 66;
    if v.s[1] != 66 || v.s[0] != 5 || v.s[2] != 7 { return 2; }

    // Whole slice field assignment from an inline array literal (coerced)
    // replaces the fat pointer and length.
    v.s = [1, 2];
    if v.s[0] != 1 || v.s[1] != 2 { return 3; }
    let j: i32 = 1;
    v.s[j] = 22;
    if v.s[j] != 22 { return 4; }
    return 0;
}
"#;
    assert_ok("field_from_local_arr", src);
}

#[test]
fn slice_field_inline_literal_elements_evaluated_once() {
    let src = r#"
struct Counter { n: i32 }
struct S { s: [i32] }

fn tick(c: &mut Counter, v: i32) -> i32 {
    c.n = c.n + 1;
    return v;
}

fn main() -> i32 {
    let mut c0: Counter = Counter { n: 0 };
    let mut c1: Counter = Counter { n: 0 };
    let mut c2: Counter = Counter { n: 0 };
    let v: S = S { s: [tick(&mut c0, 10), tick(&mut c1, 20), tick(&mut c2, 30)] };
    if c0.n != 1 || c1.n != 1 || c2.n != 1 { return 1; }
    if v.s[0] != 10 || v.s[1] != 20 || v.s[2] != 30 { return 2; }
    return 0;
}
"#;
    assert_ok("inline_once", src);
}

#[test]
fn slice_field_return_from_parameter_is_still_allowed() {
    // Regression guard: a struct whose slice field comes from a slice
    // parameter points into caller storage and may be returned.
    let src = r#"
struct View {
    a: [i32; 2],
    s: [i32],
}

fn make(xs: [i32]) -> View {
    return View { a: [1, 2], s: xs };
}

fn main() -> i32 {
    let arr: [i32; 3] = [10, 20, 30];
    let v: View = make(arr);
    let i: i32 = 1;
    if v.a[0] != 1 || v.a[1] != 2 { return 1; }
    if v.s[i] != 20 { return 2; }
    return 0;
}
"#;
    assert_ok("return_param_slice", src);
}

// ---------------------------------------------------------------------------
// 2. Slice indexing single evaluation (reads, success and trap)
// ---------------------------------------------------------------------------

#[test]
fn slice_index_base_and_index_evaluated_once_in_order() {
    let src = r#"
struct Counter { n: i32 }
struct View {
    a: [i32; 2],
    s: [i32],
}

fn make(xs: [i32], c: &mut Counter) -> View {
    c.n = c.n + 1;
    print_str("B");
    return View { a: [7, 8], s: xs };
}

fn next_index(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    print_str("I");
    return 1;
}

fn main() -> i32 {
    let mut cb: Counter = Counter { n: 0 };
    let mut ci: Counter = Counter { n: 0 };
    let arr: [i32; 3] = [10, 20, 30];
    let x: i32 = make(arr, &mut cb).s[next_index(&mut ci)];
    if x != 20 { return 1; }
    if cb.n != 1 || ci.n != 1 { return 2; }

    // Local slice binding read with a side-effecting index.
    let s: [i32] = [4, 5, 6];
    let mut cj: Counter = Counter { n: 0 };
    let y: i32 = s[next_index(&mut cj)];
    if y != 5 || cj.n != 1 { return 3; }
    return 0;
}
"#;
    assert_stdout_ok("slice_read_once", src, "BII");
}

#[test]
fn slice_index_read_oob_trap_evaluates_base_and_index_once() {
    let src = r#"
struct Counter { n: i32 }
struct View {
    a: [i32; 2],
    s: [i32],
}

fn make(xs: [i32], c: &mut Counter) -> View {
    c.n = c.n + 1;
    print_str("B");
    return View { a: [7, 8], s: xs };
}

fn bad_index(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    print_str("I");
    return 9;
}

fn main() -> i32 {
    let mut cb: Counter = Counter { n: 0 };
    let mut ci: Counter = Counter { n: 0 };
    let arr: [i32; 3] = [10, 20, 30];
    let x: i32 = make(arr, &mut cb).s[bad_index(&mut ci)];
    return x;
}
"#;
    assert_trap("slice_read_oob_once", src, "BI");
}

#[test]
fn array_index_call_base_evaluated_once_in_order() {
    let src = r#"
struct Counter { n: i32 }

fn make_arr(c: &mut Counter) -> [i32; 3] {
    c.n = c.n + 1;
    print_str("A");
    return [4, 5, 6];
}

fn idx(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    print_str("I");
    return 2;
}

fn main() -> i32 {
    let mut ca: Counter = Counter { n: 0 };
    let mut ci: Counter = Counter { n: 0 };
    let x: i32 = make_arr(&mut ca)[idx(&mut ci)];
    if x != 6 { return 1; }
    if ca.n != 1 || ci.n != 1 { return 2; }
    return 0;
}
"#;
    assert_stdout_ok("array_call_base_once", src, "AI");
}

// ---------------------------------------------------------------------------
// 3. Slice element assignment
// ---------------------------------------------------------------------------

#[test]
fn slice_element_assignment_basic_and_loops() {
    let src = r#"
fn main() -> i32 {
    let mut s: [i32] = [0, 0, 0, 0];
    let mut i: i32 = 0;
    while i < 4 {
        s[i] = i * 10;
        i = i + 1;
    }
    if s[0] != 0 || s[1] != 10 || s[2] != 20 || s[3] != 30 { return 1; }
    s[2] = s[0] + s[1] + 7;
    if s[2] != 17 { return 2; }
    // Overwriting the same element keeps the latest value.
    s[3] = 1;
    s[3] = 33;
    if s[3] != 33 { return 3; }

    // Slice converted from a local fixed array; mutation is visible through
    // the slice itself.
    let a: [i32; 3] = [1, 2, 3];
    let mut t: [i32] = a;
    for k in 0..3 {
        t[k] = t[k] + 1;
    }
    if t[0] != 2 || t[1] != 3 || t[2] != 4 { return 4; }

    // Bool slices share the same machinery.
    let mut flags: [bool] = [false, false];
    flags[1] = true;
    if !flags[1] || flags[0] { return 5; }
    return 0;
}
"#;
    assert_ok("slice_assign_basic", src);
}

#[test]
fn slice_element_assignment_eval_order_single_eval_success() {
    let src = r#"
struct Counter { n: i32 }

fn next_index(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    print_str("I");
    return c.n - 1;
}

fn next_value(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    print_str("R");
    return 40 + c.n;
}

fn main() -> i32 {
    let mut ci: Counter = Counter { n: 0 };
    let mut cv: Counter = Counter { n: 0 };
    let mut s: [i32] = [10, 20, 30];
    s[next_index(&mut ci)] = next_value(&mut cv);
    if ci.n != 1 || cv.n != 1 { return 1; }
    if s[0] != 41 || s[1] != 20 || s[2] != 30 { return 2; }
    return 0;
}
"#;
    assert_stdout_ok("slice_assign_once", src, "IR");
}

#[test]
fn slice_element_assignment_oob_runs_index_then_rhs_then_traps() {
    let src = r#"
struct Counter { n: i32 }

fn next_index(c: &mut Counter) -> i32 {
    c.n = c.n + 1;
    print_str("I");
    return 9;
}

fn rhs() -> i32 {
    print_str("R");
    return 7;
}

fn main() -> i32 {
    let mut c: Counter = Counter { n: 0 };
    let mut s: [i32] = [11, 22];
    s[next_index(&mut c)] = rhs();
    return 0;
}
"#;
    assert_trap("slice_assign_oob_once", src, "IR");
}

#[test]
fn slice_element_assignment_runtime_oob_traps() {
    let high = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    let i: i32 = 2;
    s[i] = 5;
    return 0;
}
"#;
    assert_trap("slice_oob_high", high, "");

    let neg = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    let i: i32 = -1;
    s[i] = 5;
    return 0;
}
"#;
    assert_trap("slice_oob_neg", neg, "");

    let loop_oob = r#"
fn main() -> i32 {
    let mut s: [i32] = [0, 0, 0];
    for i in 0..=3 {
        s[i] = i;
    }
    return 0;
}
"#;
    assert_trap("slice_oob_loop", loop_oob, "");

    // The length of a slice is not part of its type, so even a literal index
    // is checked at run time (unlike fixed arrays, whose constant OOB index
    // is a compile error).
    let const_oob = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    s[5] = 9;
    return 0;
}
"#;
    assert_trap("slice_oob_const_runtime", const_oob, "");
}

#[test]
fn slice_of_structs_field_and_whole_element_assignment() {
    let src = r#"
struct Inner { c: i32 }
struct Point { x: i32, b: Inner }

fn main() -> i32 {
    let mut pts: [Point] = [
        Point { x: 1, b: Inner { c: 2 } },
        Point { x: 3, b: Inner { c: 4 } },
    ];
    pts[1].x = 30;
    pts[0].b.c = 20;
    if pts[0].x != 1 || pts[1].x != 30 { return 1; }
    if pts[0].b.c != 20 || pts[1].b.c != 4 { return 2; }
    let i: i32 = 1;
    pts[i].x = pts[i].x + pts[0].b.c;
    if pts[1].x != 50 { return 3; }
    pts[i].b.c = pts[i].x + 1;
    if pts[1].b.c != 51 { return 4; }
    let p: Point = Point { x: 77, b: Inner { c: 88 } };
    pts[0] = p;
    if pts[0].x != 77 || pts[0].b.c != 88 { return 5; }
    if pts[1].x != 50 || pts[1].b.c != 51 { return 6; }
    return 0;
}
"#;
    assert_ok("slice_struct_fields", src);

    let oob = r#"
struct Point { x: i32 }
fn main() -> i32 {
    let mut pts: [Point] = [Point { x: 1 }, Point { x: 2 }];
    let i: i32 = 2;
    pts[i].x = 9;
    return 0;
}
"#;
    assert_trap("slice_struct_oob", oob, "");
}

#[test]
fn slice_struct_field_assignment_through_mutable_struct() {
    let src = r#"
struct S { s: [i32] }
struct Outer { v: S }

fn main() -> i32 {
    let mut o: Outer = Outer { v: S { s: [1, 2, 3] } };
    o.v.s[1] = 42;
    if o.v.s[0] != 1 || o.v.s[1] != 42 || o.v.s[2] != 3 { return 1; }
    let i: i32 = 2;
    o.v.s[i] = o.v.s[0] + o.v.s[1];
    if o.v.s[2] != 43 { return 2; }
    return 0;
}
"#;
    assert_ok("slice_field_through_struct", src);
}

// ---------------------------------------------------------------------------
// 4. Mutability, borrows, types, and dangling-slice diagnostics
// ---------------------------------------------------------------------------

#[test]
fn slice_assignment_requires_mutable_base() {
    let local = r#"
fn main() -> i32 {
    let s: [i32] = [1, 2, 3];
    s[0] = 9;
    return 0;
}
"#;
    let err = compile_expect_err("slice_immut_local", local, &[]);
    assert!(
        err.contains("cannot assign to a slice element")
            && err.contains("immutable binding `s`")
            && err.contains("let mut"),
        "{err}"
    );

    let field = r#"
struct S { s: [i32] }
fn main() -> i32 {
    let v: S = S { s: [1, 2, 3] };
    v.s[0] = 9;
    return 0;
}
"#;
    let err = compile_expect_err("slice_immut_field", field, &[]);
    assert!(
        err.contains("cannot assign to a slice element")
            && err.contains("immutable binding `v`")
            && err.contains("let mut"),
        "{err}"
    );

    // Parameters are immutable in this compiler slice, so slice-parameter
    // element assignment stays rejected. The diagnostic keeps the historical
    // wording fragments checked by M53.
    let param = r#"
fn set(xs: [i32], i: i32, v: i32) -> i32 {
    xs[i] = v;
    return 0;
}
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    return set(a, 0, 5);
}
"#;
    let err = compile_expect_err("slice_immut_param", param, &[]);
    assert!(
        err.contains("cannot assign to a slice element")
            && err.contains("immutable binding `xs`")
            && err.contains("fixed arrays"),
        "{err}"
    );
}

#[test]
fn slice_assignment_borrow_and_reference_diagnostics() {
    let shared = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    let r: &[i32] = &s;
    s[0] = 9;
    return 0;
}
"#;
    let err = compile_expect_err("slice_shared_borrow", shared, &[]);
    assert!(err.contains("because it is borrowed"), "{err}");

    let mutable = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    let r: &mut [i32] = &mut s;
    s[0] = 9;
    return 0;
}
"#;
    let err = compile_expect_err("slice_mut_borrow", mutable, &[]);
    assert!(
        err.contains("use of mutably borrowed") || err.contains("because it is borrowed"),
        "{err}"
    );

    let through_ref = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    let r: &mut [i32] = &mut s;
    r[0] = 9;
    return 0;
}
"#;
    let err = compile_expect_err("slice_through_ref", through_ref, &[]);
    assert!(
        err.contains("indexing through references is not supported"),
        "{err}"
    );

    let shared_ref = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    let r: &[i32] = &s;
    r[0] = 9;
    return 0;
}
"#;
    let err = compile_expect_err("slice_through_shared_ref", shared_ref, &[]);
    assert!(
        err.contains("indexing through references is not supported")
            || err.contains("shared reference"),
        "{err}"
    );
}

#[test]
fn slice_assignment_type_and_literal_diagnostics() {
    let bad_rhs = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    s[0] = "no";
    return 0;
}
"#;
    let err = compile_expect_err("slice_bad_rhs", bad_rhs, &[]);
    assert!(err.contains("expected `i32`, found `str`"), "{err}");

    let bad_index = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    let b: bool = true;
    s[b] = 1;
    return 0;
}
"#;
    let err = compile_expect_err("slice_bad_index", bad_index, &[]);
    assert!(
        err.contains("expected `i32`, found `bool`")
            || err.contains("array index must be `i32`"),
        "{err}"
    );

    let bad_field_rhs = r#"
struct Point { x: i32 }
fn main() -> i32 {
    let mut s: [Point] = [Point { x: 1 }, Point { x: 2 }];
    s[0].x = true;
    return 0;
}
"#;
    let err = compile_expect_err("slice_bad_field_rhs", bad_field_rhs, &[]);
    assert!(err.contains("expected `i32`, found `bool`"), "{err}");

    let empty_slice = r#"
fn main() -> i32 {
    let s: [i32] = [];
    return 0;
}
"#;
    let err = compile_expect_err("slice_empty_local", empty_slice, &[]);
    assert!(err.contains("array literal cannot be empty"), "{err}");

    let empty_field = r#"
struct S { s: [i32] }
fn main() -> i32 {
    let v: S = S { s: [] };
    return 0;
}
"#;
    let err = compile_expect_err("slice_empty_field", empty_field, &[]);
    assert!(err.contains("array literal cannot be empty"), "{err}");
}

#[test]
fn slice_field_local_storage_cannot_escape_its_scope() {
    // Returning a struct literal with an inline array-literal slice field.
    let inline = r#"
struct S { s: [i32] }
fn make() -> S {
    return S { s: [1, 2, 3] };
}
fn main() -> i32 { let x: S = make(); return x.s[0]; }
"#;
    let err = compile_expect_err("return_inline_slice", inline, &[]);
    assert!(
        err.contains("cannot return") && err.contains("slice") && err.contains("dangle"),
        "{err}"
    );

    // Returning a slice field backed by a local array variable.
    let local_arr = r#"
struct S { s: [i32] }
fn make() -> S {
    let a: [i32; 3] = [1, 2, 3];
    return S { s: a };
}
fn main() -> i32 { let x: S = make(); return x.s[0]; }
"#;
    let err = compile_expect_err("return_local_arr_slice", local_arr, &[]);
    assert!(
        err.contains("cannot return") && err.contains("slice") && err.contains("dangle"),
        "{err}"
    );

    // Returning a slice field backed by a local slice binding (which itself
    // points at local array storage).
    let local_slice = r#"
struct S { s: [i32] }
fn make() -> S {
    let a: [i32; 3] = [7, 8, 9];
    let s: [i32] = a;
    return S { s: s };
}
fn main() -> i32 { let x: S = make(); return x.s[0]; }
"#;
    let err = compile_expect_err("return_local_slice", local_slice, &[]);
    assert!(
        err.contains("cannot return") && err.contains("slice") && err.contains("dangle"),
        "{err}"
    );

    // Assigning an inline array-literal slice field to an outer struct from
    // an inner block would leave the inner block's backing array dangling.
    let inner_block = r#"
struct S { s: [i32] }
fn main() -> i32 {
    let mut v: S = S { s: [1, 2, 3] };
    if 1 == 1 {
        v.s = [7, 8, 9];
    }
    return v.s[0];
}
"#;
    let err = compile_expect_err("inner_block_slice_assign", inner_block, &[]);
    assert!(err.contains("slice does not live long enough"), "{err}");

    // Reassigning a slice field to local storage and then returning the
    // struct is also rejected.
    let reassign_return = r#"
struct S { s: [i32] }
fn make(xs: [i32]) -> S {
    let mut v: S = S { s: xs };
    v.s = [3, 4, 5];
    return v;
}
fn main() -> i32 { let a: [i32; 2] = [1, 2]; let x: S = make(a); return x.s[0]; }
"#;
    let err = compile_expect_err("reassign_then_return", reassign_return, &[]);
    assert!(
        err.contains("cannot return") && err.contains("slice") && err.contains("dangle"),
        "{err}"
    );
}

// ---------------------------------------------------------------------------
// 5. Formatter round-trip
// ---------------------------------------------------------------------------

#[test]
fn slice_ops_fmt_roundtrip() {
    let cases: &[(&str, &str)] = &[
        (
            "fn main()->i32{let mut s:[i32]=[1,2,3];s[1]=9;return s[1];}",
            "fn main() -> i32 {\n    let mut s: [i32] = [1, 2, 3];\n    s[1] = 9;\n    return s[1];\n}\n",
        ),
        (
            "struct S{s:[i32]}fn main()->i32{let mut v:S=S{s:[1,2]};v.s[1]=9;return v.s[1];}",
            "struct S {\n    s: [i32],\n}\n\nfn main() -> i32 {\n    let mut v: S = S { s: [1, 2] };\n    v.s[1] = 9;\n    return v.s[1];\n}\n",
        ),
        (
            "struct P{x:i32}fn main()->i32{let mut s:[P]=[P{x:1},P{x:2}];s[1].x=9;return s[1].x;}",
            "struct P {\n    x: i32,\n}\n\nfn main() -> i32 {\n    let mut s: [P] = [P { x: 1 }, P { x: 2 }];\n    s[1].x = 9;\n    return s[1].x;\n}\n",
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
// 6. Cranelift and freestanding reject slice operations explicitly
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn slice_ops_cranelift_rejected() {
    let field = r#"
struct S { s: [i32] }
fn main() -> i32 {
    let mut a: [i32; 2] = [1, 2];
    let x: S = S { s: a };
    return x.s[0];
}
"#;
    let err = compile_expect_err("cl_slice_field", field, &["--backend=cranelift"]);
    assert!(
        err.contains("cranelift backend does not yet support"),
        "expected cranelift diagnostic, got:\n{err}"
    );

    let assign = r#"
fn main() -> i32 {
    let mut s: [i32] = [1, 2];
    s[0] = 5;
    return s[0];
}
"#;
    let err = compile_expect_err("cl_slice_assign", assign, &["--backend=cranelift"]);
    assert!(
        err.contains("cranelift backend does not yet support"),
        "expected cranelift diagnostic, got:\n{err}"
    );
}

#[test]
fn slice_ops_freestanding_rejected() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "free_slice_assign",
            "pub fn set() -> i32 {\n    let mut s: [i32] = [1, 2];\n    s[0] = 5;\n    return s[0];\n}\n",
            "pure i32 subset",
        ),
        (
            "free_slice_param",
            "pub fn get(xs: [i32]) -> i32 {\n    return xs[0];\n}\n",
            "only `i32`, `i64`, `u32`, `u64`, `f64`, `vec4i32`, and `vec4f64` parameters are allowed",
        ),
        (
            "free_slice_struct",
            "pub struct S { s: [i32] }\npub fn f() -> i32 { return 0; }\n",
            "structs are not in the pure i32 subset",
        ),
    ];
    for (tag, src, want) in cases {
        let dir = work_dir(tag);
        let input = dir.join("lib.sting");
        let obj = dir.join("lib.obj");
        std::fs::write(&input, src).unwrap();
        let built = Command::new(sting_bin())
            .arg("obj")
            .arg("--freestanding")
            .arg(&input)
            .arg("-o")
            .arg(&obj)
            .output()
            .expect("run sting obj");
        assert!(!built.status.success(), "{tag}: freestanding should reject");
        assert!(!obj.exists(), "{tag}: failed build must not leave an object");
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(
            stderr.contains("freestanding object") && stderr.contains(want),
            "{tag}: expected freestanding diagnostic containing {want:?}, got:\n{stderr}"
        );
    }
}
