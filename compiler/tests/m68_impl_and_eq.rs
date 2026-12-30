//! M68: Inherent `impl Type { ... }` (`self`, `&self`, `&mut self`, extra args,
//! associated `Type::fn(...)`) and structural `==`/`!=` on structs and unit enums.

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

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m68-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let work = WorkDir(d);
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
        "{tag}: compile failed\nstderr:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let out = Command::new(&exe).output().expect("run compiled binary");
    assert!(
        out.status.success(),
        "{tag}: exited {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn compile_err(tag: &str, src: &str) -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m68-err-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let work = WorkDir(d);
    let input = work.0.join("main.sting");
    let exe = work.0.join("main.exe");
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(!built.status.success(), "{tag}: expected compile failure");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

#[test]
fn inherent_impl_assoc_and_methods() {
    compile_and_run(
        "inherent",
        r#"
struct Point { x: i32, y: i32 }

impl Point {
    fn origin() -> Self { Self { x: 0, y: 0 } }
    fn new(x: i32, y: i32) -> Self { Self { x, y } }
    fn shift(&mut self, dx: i32, dy: i32) {
        self.x += dx;
        self.y += dy;
    }
    fn dot(&self, other: &Point) -> i32 {
        self.x * other.x + self.y * other.y
    }
    fn sum(self) -> i32 {
        self.x + self.y
    }
}

fn main() -> i32 {
    let mut p = Point::origin();
    p.shift(3, 4);
    let q = Point::new(2, 5);
    assert(p.x == 3 && p.y == 4);
    assert(p.dot(&q) == 26);
    assert(p == Point::new(3, 4));
    assert(p != q);
    assert(p.sum() == 7);
    0
}
"#,
    );
}

#[test]
fn structural_eq_nested_str_array_enum_and_single_eval() {
    let out = compile_and_run(
        "struct_eq",
        r#"
enum Color { Red, Green, Blue }

struct Label { name: str, c: Color }
struct Box2 { lbl: Label, vals: [i32; 3] }

fn make_box(tag: str, n: i32) -> Box2 {
    print_str(tag);
    Box2 { lbl: Label { name: "ok", c: Color::Green }, vals: [n, n + 1, n + 2] }
}

fn main() -> i32 {
    assert(Color::Red == Color::Red);
    assert(Color::Red != Color::Blue);
    assert(make_box("L", 10) == make_box("R", 10));
    assert(make_box("A", 1) != make_box("B", 2));
    0
}
"#,
    );
    // Each operand of `==` and `!=` evaluated exactly once (C arg eval order is unspecified).
    let s = String::from_utf8_lossy(&out.stdout);
    assert_eq!(s.len(), 4, "expected 4 evals, got {s:?}");
    for ch in ['L', 'R', 'A', 'B'] {
        assert_eq!(s.chars().filter(|&c| c == ch).count(), 1, "missing/dup {ch} in {s:?}");
    }
}

#[test]
fn inherent_impl_and_eq_rejections() {
    let e1 = compile_err(
        "imm_mut_self",
        r#"
struct Cnt { n: i32 }
impl Cnt { fn inc(&mut self) { self.n += 1; } }
fn main() -> i32 {
    let c = Cnt { n: 0 };
    c.inc();
    0
}
"#,
    );
    assert!(e1.contains("immutable"), "unexpected err: {e1}");

    let e2 = compile_err(
        "shared_ref_mut_self",
        r#"
struct Cnt { n: i32 }
impl Cnt { fn inc(&mut self) { self.n += 1; } }
fn f(c: &Cnt) { c.inc(); }
fn main() -> i32 { 0 }
"#,
    );
    assert!(e2.contains("&mut self"), "unexpected err: {e2}");

    let e3 = compile_err(
        "wrong_arg_count",
        r#"
struct Cnt { n: i32 }
impl Cnt { fn add(&mut self, v: i32) { self.n += v; } }
fn main() -> i32 {
    let mut c = Cnt { n: 0 };
    c.add(1, 2);
    0
}
"#,
    );
    assert!(e3.contains("expects 1 argument"), "unexpected err: {e3}");

    let e4 = compile_err(
        "vec_field_no_eq",
        r#"
struct Hold { v: Vec<i32> }
fn main() -> i32 {
    let a = Hold { v: Vec::new() };
    let b = Hold { v: Vec::new() };
    let eq = a == b;
    0
}
"#,
    );
    assert!(e4.contains("operator `==`"), "unexpected err: {e4}");
}
