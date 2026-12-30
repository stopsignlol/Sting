//! M63: First-class growable `Vec<T>`, `&mut T -> &T` auto-reborrow, and
//! dead-branch move narrowing on early-return `if` blocks.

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

fn compile_and_run(tag: &str, src: &str, extra_args: &[&str]) -> std::process::Output {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m63-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let work = WorkDir(d);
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
        "{tag}: compile failed\nstderr:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Command::new(&exe).output().expect("run exe")
}

fn compile_expect_err(tag: &str, src: &str, extra_args: &[&str]) -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m63-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let work = WorkDir(d);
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
    String::from_utf8_lossy(&built.stderr).into_owned()
}

#[test]
fn vec_i32_and_structs_push_pop_index_grow() {
    let src = r#"
struct Pt { x: i32, y: i32 }

fn sum_vec(v: &Vec<i32>) -> i32 {
    let mut s = 0;
    for i in 0..v.len() {
        s += v[i];
    }
    s
}

fn main() -> i32 {
    let mut v: Vec<i32> = Vec::new();
    if !v.is_empty() { return 1; }
    if v.len() != 0 { return 1; }
    for i in 0..100 {
        v.push(i);
    }
    if v.len() != 100 { return 2; }
    if v.is_empty() { return 2; }
    if v[0] != 0 || v[99] != 99 { return 3; }

    v[50] = 500;
    v[50] += 5;
    if v[50] != 505 { return 4; }
    if sum_vec(&v) != 4950 - 50 + 505 { return 5; }

    let last = v.pop();
    let lv = match last { Option::Some(x) => x, Option::None => -1 };
    if lv != 99 || v.len() != 99 { return 6; }

    v.clear();
    if !v.is_empty() { return 7; }
    if v.len() != 0 { return 7; }
    let empty_pop = v.pop();
    let ep = match empty_pop { Option::Some(_) => 1, Option::None => 0 };
    if ep != 0 { return 8; }
    v.free();

    // Turbofish inference + Vec of structs
    let mut pts = Vec::new::<Pt>();
    pts.push(Pt { x: 1, y: 2 });
    pts.push(Pt { x: 3, y: 4 });
    pts[1].x += 10;
    if pts[1].x + pts[1].y != 17 { return 9; }
    pts.free();

    // Vec of f64
    let mut fs: Vec<f64> = Vec::new();
    fs.push(1.5);
    fs.push(2.5);
    if f64_abs(fs[0] + fs[1] - 4.0) > 1e-9 { return 10; }
    fs.free();

    0
}
"#;
    let out = compile_and_run("vec_ops", src, &[]);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn vec_bounds_trap_and_immutable_errors() {
    let out_oob = compile_and_run(
        "vec_oob",
        "fn main() -> i32 { let mut v: Vec<i32> = Vec::new(); v.push(1); v[1] }",
        &[],
    );
    assert!(!out_oob.status.success());
    assert!(String::from_utf8_lossy(&out_oob.stderr).contains("index out of bounds"));

    let e_imm = compile_expect_err(
        "vec_imm",
        "fn main() -> i32 { let v: Vec<i32> = Vec::new(); v.push(1); 0 }",
        &[],
    );
    assert!(e_imm.contains("immutable"), "got: {e_imm}");

    if cfg!(feature = "cranelift") {
        let e_cl = compile_expect_err(
            "vec_cl",
            "fn main() -> i32 { let mut v: Vec<i32> = Vec::new(); 0 }",
            &["--backend=cranelift"],
        );
        assert!(e_cl.contains("Vec"), "got: {e_cl}");
    }
}

#[test]
fn auto_reborrow_and_dead_branch_move_narrowing() {
    let src = r#"
struct Res { status: i32, val: i32 }

fn read_val(r: &Res) -> i32 { r.val }

fn bump_and_read(r: &mut Res) -> i32 {
    r.val += 1;
    // M63: passing `&mut Res` directly where `&Res` is expected!
    read_val(r)
}

fn pass_through(r: Res) -> Res {
    if r.status != 0 {
        return r;
    }
    // M63: `r` was moved ONLY inside the always-returning `if` branch!
    Res { status: 0, val: r.val + 10 }
}

fn main() -> i32 {
    let mut r = Res { status: 0, val: 5 };
    if bump_and_read(&mut r) != 6 { return 1; }
    let r2 = pass_through(r);
    if r2.val != 16 { return 2; }
    let r_err = pass_through(Res { status: -1, val: 99 });
    if r_err.status != -1 || r_err.val != 99 { return 3; }
    0
}
"#;
    let out = compile_and_run("reborrow_narrow", src, &[]);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}
