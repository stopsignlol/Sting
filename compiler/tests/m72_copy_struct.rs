//! M72: Opt-in `copy struct` value semantics (2 tokens vs Rust's 9-token
//! `#[derive(Copy, Clone)]`), preserving move-by-default for plain structs,
//! allowing copy-out of `&self`/index/repeated calls, and rejecting non-Copy fields.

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
    let d = std::env::temp_dir().join(format!("sting-m72-{}-{n}-{tag}", std::process::id()));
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
    let out = Command::new(&exe).output().expect("run binary");
    assert!(
        out.status.success(),
        "{tag}: exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn compile_err(tag: &str, src: &str) -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m72-err-{}-{n}-{tag}", std::process::id()));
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
    assert!(!built.status.success(), "{tag}: expected compile error");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

#[test]
fn copy_struct_reuse_index_ref_and_nested() {
    compile_and_run(
        "copy_ok",
        r#"
copy struct Rat { num: i64, den: i64 }
copy struct Pair { a: Rat, b: Rat }
struct Store { slots: [Rat; 2] }

fn rat_eq(x: Rat, y: Rat) -> i32 {
    (x.num * y.den == y.num * x.den) as i32
}

fn get_slot(s: &Store, i: i32) -> Rat {
    s.slots[i]
}

fn main() -> i32 {
    let r = Rat { num: 2, den: 4 };
    let r2 = r; // copies instead of moving
    assert(rat_eq(r, r2) == 1);
    assert(rat_eq(r, Rat { num: 1, den: 2 }) == 1);
    assert(rat_eq(r, Rat { num: 1, den: 3 }) == 0);

    let p = Pair { a: r, b: r2 };
    let q = p;
    assert(p == q);

    let st = Store { slots: [r; 2] };
    let x = get_slot(&st, 0);
    let y = get_slot(&st, 1);
    assert(x == y);
    0
}
"#,
    );
}

#[test]
fn copy_struct_rejects_non_copy_fields_and_plain_struct_still_moves() {
    let e1 = compile_err(
        "copy_vec",
        "copy struct Bad { v: Vec<i32> }\nfn main() -> i32 { 0 }\n",
    );
    assert!(e1.contains("non-Copy"), "unexpected err: {e1}");

    let e2 = compile_err(
        "copy_string",
        "copy struct Bad { s: String }\nfn main() -> i32 { 0 }\n",
    );
    assert!(e2.contains("non-Copy"), "unexpected err: {e2}");

    let e3 = compile_err(
        "copy_plain_field",
        "struct Plain { x: i32 }\ncopy struct Bad { p: Plain }\nfn main() -> i32 { 0 }\n",
    );
    assert!(e3.contains("non-Copy"), "unexpected err: {e3}");

    let e4 = compile_err(
        "plain_still_moves",
        "struct Plain { x: i32 }\nfn main() -> i32 { let a = Plain { x: 1 }; let b = a; a.x }\n",
    );
    assert!(e4.contains("moved"), "unexpected err: {e4}");
}
