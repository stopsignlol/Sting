//! M54: dependency-ordered C type-definition emission.
//! - struct fields using `Option`/`Result`, fixed arrays, nested arrays and
//!   slices are fully defined before the struct that embeds them
//! - nested `Option<Struct>`, `Result<Struct, i32>` and `[Struct; N]` fields
//! - enum variants with struct payloads whose fields use `Option`/array/`Result`
//! - module structs/enums and monomorphized generic structs embedding composites
//! - duplicate-free, deterministic emission; no forward-order dependence
//! - recursive by-value structs are still rejected by the checker
//! - emitted C is clean under `-std=c11 -Wall -Wextra -Werror` (where `cc` exists)

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m54-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn compile_expect_ok(tag: &str, src: &str) -> PathBuf {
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
    exe
}

fn assert_exit(tag: &str, src: &str, expected: i32) {
    let exe = compile_expect_ok(tag, src);
    let out = Command::new(&exe).output().expect("run compiled exe");
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{tag}: expected exit {expected}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn emit_c_for(tag: &str, src: &str) -> String {
    let program = sting::check_source(&format!("{tag}.sting"), src)
        .unwrap_or_else(|e| panic!("{tag}: check failed: {e:?}"));
    sting::codegen::emit_c(&program)
}

// ---------------------------------------------------------------------------
// 1. The reported reproduction
// ---------------------------------------------------------------------------

#[test]
fn struct_option_and_result_fields_repro() {
    let src = r#"
struct Holder { opt: Option<i32>, res: Result<i32, i32> }
fn main() -> i32 {
    let h: Holder = Holder { opt: Some(1), res: Ok(2) };
    let v: i32 = match h.opt { Option::Some(x) => x, Option::None => 0 };
    return v;
}
"#;
    // The reproduction returns 1 from main.
    assert_exit("repro", src, 1);
}

#[test]
fn struct_option_result_field_mutation_readback() {
    let src = r#"
struct Holder { opt: Option<i32>, res: Result<i32, i32> }

fn main() -> i32 {
    let mut h: Holder = Holder { opt: Some(1), res: Ok(2) };
    let a: i32 = match h.opt { Option::Some(x) => x, Option::None => 0 };
    let b: i32 = match h.res { Result::Ok(x) => x, Result::Err(e) => e };
    if a != 1 || b != 2 { return 1; }
    h.opt = Option::None;
    h.res = Result::Err(7);
    let c: i32 = match h.opt { Option::Some(x) => x, Option::None => 0 };
    let d: i32 = match h.res { Result::Ok(x) => x, Result::Err(e) => e };
    if c != 0 || d != 7 { return 2; }
    h.opt = Option::Some(10);
    h.res = Result::Ok(3);
    let e: i32 = match h.opt { Option::Some(x) => x, Option::None => 0 };
    let f: i32 = match h.res { Result::Ok(x) => x, Result::Err(e) => e };
    if e != 10 || f != 3 { return 3; }
    return 0;
}
"#;
    assert_exit("opt_res_mut", src, 0);
}

// ---------------------------------------------------------------------------
// 2. Structural fields: arrays, nested arrays, slices
// ---------------------------------------------------------------------------

#[test]
fn struct_array_and_nested_array_fields() {
    let src = r#"
struct Grid {
    row: [i32; 3],
    m: [[i32; 2]; 2],
}

fn main() -> i32 {
    let mut g: Grid = Grid { row: [1, 2, 3], m: [[4, 5], [6, 7]] };
    g.row[1] = 20;
    g.m[1][0] = 60;
    let mut sum: i32 = 0;
    for i in 0..3 { sum = sum + g.row[i]; }
    if sum != 1 + 20 + 3 { return 1; }
    if g.m[0][1] != 5 || g.m[1][0] != 60 || g.m[1][1] != 7 { return 2; }
    let copy: Grid = g;
    if copy.row[1] != 20 || copy.m[1][0] != 60 { return 3; }
    return 0;
}
"#;
    assert_exit("array_fields", src, 0);
}

#[test]
fn struct_slice_field_defs_and_readback() {
    // The checker accepts slice fields; the C typedef for `[i32]` must be
    // defined before the struct that embeds it.
    let src = r#"
struct View {
    a: [i32; 2],
    s: [i32],
}

fn make(xs: [i32]) -> View {
    return View { a: [1, 2], s: xs };
}

fn get(v: View, i: i32) -> i32 {
    return v.s[i];
}

fn main() -> i32 {
    let mut arr: [i32; 3] = [10, 20, 30];
    let v: View = make(arr);
    if v.a[0] != 1 || v.a[1] != 2 { return 1; }
    if v.s[0] != 10 || v.s[1] != 20 || v.s[2] != 30 { return 2; }
    if get(v, 2) != 30 { return 3; }
    return 0;
}
"#;
    assert_exit("slice_field", src, 0);
}

// ---------------------------------------------------------------------------
// 3. Nested composites: Option<Struct>, Result<Struct, i32>, [Struct; N]
// ---------------------------------------------------------------------------

#[test]
fn nested_option_result_array_of_struct_fields() {
    let src = r#"
struct Inner { x: i32 }
struct Outer {
    o: Option<Inner>,
    r: Result<Inner, i32>,
    a: [Inner; 2],
}

fn main() -> i32 {
    let mut o: Outer = Outer {
        o: Some(Inner { x: 11 }),
        r: Ok(Inner { x: 22 }),
        a: [Inner { x: 33 }, Inner { x: 44 }],
    };
    let v: i32 = match o.o { Option::Some(i) => i.x, Option::None => 0 };
    let w: i32 = match o.r { Result::Ok(i) => i.x, Result::Err(e) => e };
    if v != 11 || w != 22 || o.a[0].x != 33 || o.a[1].x != 44 { return 1; }
    o.o = Option::None;
    o.r = Result::Err(5);
    o.a[1].x = 40;
    let v2: i32 = match o.o { Option::Some(i) => i.x, Option::None => 0 };
    let w2: i32 = match o.r { Result::Ok(i) => i.x, Result::Err(e) => e };
    if v2 != 0 || w2 != 5 || o.a[1].x != 40 { return 2; }
    return 0;
}
"#;
    assert_exit("nested_struct", src, 0);
}

#[test]
fn deeply_nested_composite_fields() {
    let src = r#"
struct P { x: i32 }
struct S {
    a: [Option<i32>; 2],
    b: Option<[i32; 2]>,
    c: Option<Result<i32, P>>,
    d: Result<[P; 2], Option<i32>>,
    e: [[i32; 2]; 2],
}

fn main() -> i32 {
    let s: S = S {
        a: [Some(2), None],
        b: Some([3, 4]),
        c: Some(Ok(5)),
        d: Ok([P { x: 1 }, P { x: 2 }]),
        e: [[1, 2], [3, 4]],
    };
    let b: i32 = match s.b { Option::Some(arr) => arr[1], Option::None => 0 };
    let d: i32 = match s.d { Result::Ok(arr) => arr[1].x, Result::Err(o) => 0 };
    let c: i32 = match s.c {
        Option::Some(r) => match r { Result::Ok(x) => x, Result::Err(p) => p.x },
        Option::None => 0,
    };
    let a: i32 = match s.a[0] { Option::Some(x) => x, Option::None => 0 };
    if b != 4 || d != 2 || c != 5 || a != 2 || s.e[1][0] != 3 { return 1; }
    return 0;
}
"#;
    assert_exit("nested_combo", src, 0);
}

// ---------------------------------------------------------------------------
// 4. Enum payloads
// ---------------------------------------------------------------------------

#[test]
fn enum_struct_payload_with_option_array_result_fields() {
    let src = r#"
struct Point { x: i32, y: i32 }
struct Inner { opt: Option<i32>, arr: [i32; 2], res: Result<Point, i32> }
enum Msg { A(Inner), B { p: Point }, Empty }

fn main() -> i32 {
    let i: Inner = Inner { opt: Some(1), arr: [5, 6], res: Ok(Point { x: 3, y: 4 }) };
    let m: Msg = Msg::A(i);
    let v: i32 = match m { Msg::A(x) => x.arr[1], Msg::B { p } => p.x, Msg::Empty => 0 };
    let m2: Msg = Msg::B { p: Point { x: 7, y: 8 } };
    let w: i32 = match m2 { Msg::A(x) => 0, Msg::B { p } => p.y, Msg::Empty => 0 };
    let m3: Msg = Msg::Empty;
    let z: i32 = match m3 { Msg::A(x) => 0, Msg::B { p } => 0, Msg::Empty => 9 };
    if v + w + z != 14 + 9 { return 1; }
    return 0;
}
"#;
    assert_exit("enum_payload", src, 0);
}

// ---------------------------------------------------------------------------
// 5. Modules
// ---------------------------------------------------------------------------

#[test]
fn module_struct_and_enum_with_composite_fields() {
    let src = r#"
mod m {
    pub struct Point { x: i32 }
    pub struct M { opt: Option<i32>, p: Option<Point>, arr: [Point; 2] }
    pub enum E { A(M), B { q: Point } }
}

fn main() -> i32 {
    let x: m::M = m::M {
        opt: Some(4),
        p: Some(m::Point { x: 9 }),
        arr: [m::Point { x: 1 }, m::Point { x: 2 }],
    };
    let e: m::E = m::E::A(x);
    let v: i32 = match e {
        m::E::A(z) => match z.opt { Option::Some(i) => i, Option::None => 0 },
        m::E::B { q } => q.x,
    };
    let e2: m::E = m::E::B { q: m::Point { x: 6 } };
    let w: i32 = match e2 { m::E::A(z) => 0, m::E::B { q } => q.x };
    if v != 4 || w != 6 { return 1; }
    return 0;
}
"#;
    assert_exit("module_types", src, 0);
}

// ---------------------------------------------------------------------------
// 6. Generic (monomorphized) structs
// ---------------------------------------------------------------------------

#[test]
fn generic_struct_instantiations_with_composite_fields() {
    let src = r#"
struct Point { x: i32 }
struct Wrapper<T> { value: T }
struct Pair {
    a: Wrapper<Option<Point>>,
    b: Wrapper<[i32; 2]>,
    c: Wrapper<Result<Point, i32>>,
}

fn main() -> i32 {
    let w: Wrapper<i32> = Wrapper::<i32> { value: 7 };
    let pr: Pair = Pair {
        a: Wrapper::<Option<Point>> { value: Some(Point { x: 3 }) },
        b: Wrapper::<[i32; 2]> { value: [4, 5] },
        c: Wrapper::<Result<Point, i32>> { value: Ok(Point { x: 9 }) },
    };
    let v: i32 = match pr.a.value { Option::Some(q) => q.x, Option::None => 0 };
    let c: i32 = match pr.c.value { Result::Ok(q) => q.x, Result::Err(e) => e };
    if v != 3 || w.value != 7 || pr.b.value[1] != 5 || c != 9 { return 1; }
    return 0;
}
"#;
    assert_exit("generic_fields", src, 0);
}

// ---------------------------------------------------------------------------
// 7. Checker constraint: recursive by-value structs stay rejected
// ---------------------------------------------------------------------------

#[test]
fn recursive_option_struct_still_rejected_by_checker() {
    let src = r#"
struct Node { next: Option<Node>, v: i32 }
fn main() -> i32 { return 0; }
"#;
    let err = sting::check_source("recur.sting", src)
        .expect_err("recursive by-value struct must be rejected");
    let msg = format!("{err:?}");
    assert!(
        msg.contains("recursive field") || msg.contains("without indirection"),
        "unexpected error: {msg}"
    );
    // `sting check` also fails and writes no exe.
    let dir = work_dir("recur");
    let input = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&input, src).unwrap();
    let checked = Command::new(sting_bin())
        .arg("check")
        .arg(&input)
        .output()
        .expect("run sting check");
    assert!(!checked.status.success());
    let built = Command::new(sting_bin())
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(!built.status.success());
    assert!(!exe.exists());
}

// ---------------------------------------------------------------------------
// 8. Emission ordering, duplicates, determinism
// ---------------------------------------------------------------------------

#[test]
fn emission_orders_dependencies_before_embedding_defs() {
    let src = r#"
struct Inner { opt: Option<i32> }
struct Holder {
    each: [Inner; 2],
    view: [i32],
    res: Result<i32, i32>,
}
enum Msg { A(Inner), B(Holder) }
fn main() -> i32 { return 0; }
"#;
    let c = emit_c_for("order", src);
    let pos = |needle: &str| -> usize {
        c.find(needle)
            .unwrap_or_else(|| panic!("missing `{needle}` in emitted C:\n{c}"))
    };
    let def_opt = pos("typedef struct sting_Option_i32");
    let def_res = pos("typedef struct sting_Result_i32_i32");
    let def_slice = pos("typedef struct sting_s_i32");
    let def_arr = pos("typedef struct sting_a_Inner_2");
    let def_inner = pos("struct sting_Inner {");
    let def_holder = pos("struct sting_Holder {");
    let def_msg = pos("struct sting_Msg {");

    // Composites used by Inner precede it; arrays of Inner follow Inner.
    assert!(def_opt < def_inner, "Option<i32> must precede struct Inner");
    assert!(def_inner < def_arr, "[Inner; 2] must follow struct Inner");
    assert!(def_arr < def_holder, "array must precede struct Holder");
    assert!(def_res < def_holder, "Result<i32, i32> must precede Holder");
    assert!(def_slice < def_holder, "slice must precede Holder");
    assert!(def_holder < def_msg, "Holder must precede enum Msg");
    // Forward typedefs remain at the top.
    assert!(c.find("typedef struct sting_Inner sting_Inner;").unwrap() < def_inner);
    assert!(c.find("typedef struct sting_Msg sting_Msg;").unwrap() < def_msg);
}

#[test]
fn emission_has_no_duplicate_typedefs_and_is_deterministic() {
    let src = r#"
struct A { x: Option<i32>, y: [i32; 2] }
struct B { a: A, z: Option<i32>, w: [i32; 2], r: Result<A, i32> }
enum E { X(A), Y(B) }
fn f(o: Option<i32>, r: Result<i32, i32>) -> i32 {
    let a: A = A { x: Some(1), y: [1, 2] };
    let arr: [i32; 2] = [3, 4];
    let b: B = B { a: a, z: o, w: arr, r: Ok(A { x: None, y: [5, 6] }) };
    let n: i32 = b.w[0];
    return n;
}
fn main() -> i32 {
    let o: Option<i32> = Some(1);
    let r: Result<i32, i32> = Ok(2);
    return f(o, r) - 3;
}
"#;
    let c1 = emit_c_for("dedup", src);
    let c2 = emit_c_for("dedup", src);
    assert_eq!(c1, c2, "codegen must be deterministic");
    for def in [
        "typedef struct sting_Option_i32",
        "typedef struct sting_Result_i32_i32",
        "typedef struct sting_Result_A_i32",
        "typedef struct sting_a_i32_2",
        "struct sting_A {",
        "struct sting_B {",
        "struct sting_E {",
    ] {
        assert_eq!(c1.matches(def).count(), 1, "duplicate/missing `{def}`:\n{c1}");
    }
    assert_eq!(c1.matches("typedef struct sting_Option_i32 ").count(), 1);
}

#[test]
fn primitive_only_program_has_unchanged_shape() {
    let src = r#"
fn add(a: i32, b: i32) -> i32 { return a + b; }
fn main() -> i32 { return add(2, 3) - 5; }
"#;
    let c = emit_c_for("prim", src);
    assert!(!c.contains("sting_Option_"));
    assert!(!c.contains("sting_Result_"));
    assert!(!c.contains("typedef struct"));
    assert_exit("prim_run", src, 0);
}

// ---------------------------------------------------------------------------
// 9. `sting check` and C warning cleanliness
// ---------------------------------------------------------------------------

#[test]
fn sting_check_succeeds_on_composite_type_program() {
    let src = r#"
struct Holder { opt: Option<i32>, res: Result<i32, i32>, arr: [i32; 2] }
fn main() -> i32 {
    let h: Holder = Holder { opt: Some(1), res: Ok(2), arr: [3, 4] };
    let v: i32 = match h.opt { Option::Some(x) => x, Option::None => 0 };
    return v;
}
"#;
    let dir = work_dir("check_ok");
    let input = dir.join("main.sting");
    std::fs::write(&input, src).unwrap();
    let checked = Command::new(sting_bin())
        .arg("check")
        .arg(&input)
        .output()
        .expect("run sting check");
    assert!(
        checked.status.success(),
        "sting check failed:\n{}",
        String::from_utf8_lossy(&checked.stderr)
    );
}

#[cfg(unix)]
#[test]
fn emitted_c_is_clean_under_strict_c11_warnings() {
    let src = r#"
struct Point { x: i32 }
struct Inner { opt: Option<i32>, arr: [i32; 2], res: Result<Point, i32> }
struct Holder { inner: Inner, o: Option<Inner>, r: Result<Inner, i32>, a: [Inner; 2] }
enum Msg { A(Inner), B { p: Point }, Empty }
mod m {
    pub struct M { opt: Option<i32>, arr: [i32; 2] }
}
fn main() -> i32 {
    let h: Holder = Holder {
        inner: Inner { opt: Some(1), arr: [2, 3], res: Ok(Point { x: 4 }) },
        o: Some(Inner { opt: Some(5), arr: [6, 7], res: Ok(Point { x: 8 }) }),
        r: Err(9),
        a: [Inner { opt: None, arr: [1, 1], res: Err(0) }, Inner { opt: None, arr: [2, 2], res: Err(1) }],
    };
    let x: m::M = m::M { opt: Some(2), arr: [3, 4] };
    let msg: Msg = Msg::Empty;
    let v: i32 = match h.o { Option::Some(i) => match i.opt { Option::Some(n) => n, Option::None => 0 }, Option::None => 0 };
    let w: i32 = match msg {
        Msg::A(v) => match v.opt { Option::Some(n) => n, Option::None => 0 },
        Msg::B { p } => p.x,
        Msg::Empty => 1,
    };
    return v + w + x.arr[0] - 9;
}
"#;
    let c = emit_c_for("warn", src);
    // Also exercise the library object emission path.
    let program = sting::check_source("warn.sting", src).unwrap();
    let obj_c = sting::codegen::emit_c_object(&program);
    let dir = work_dir("warn");
    let c_path = dir.join("main.c");
    std::fs::write(&c_path, &c).unwrap();
    let obj_path = dir.join("obj.c");
    std::fs::write(&obj_path, &obj_c).unwrap();
    let cc = Command::new("cc").arg("--version").output();
    if cc.is_err() {
        return; // No C compiler available in this environment.
    }
    for path in [&c_path, &obj_path] {
        let out = Command::new("cc")
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-fsyntax-only"])
            .arg(path)
            .output()
            .expect("run cc");
        assert!(
            out.status.success(),
            "cc warnings/errors for {}:\n{}",
            path.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_exit("warn_run", src, 0);
}
