//! M65: `if cond { a } else { b }` expressions (including `else if`, nesting,
//! `let` inference, and non-scalar struct/`Option`/`Result` branches).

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
    let d = std::env::temp_dir().join(format!("sting-m65-{}-{n}-{tag}", std::process::id()));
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
    Command::new(&exe).output().expect("run exe")
}

#[test]
fn if_expr_scalars_else_if_structs_and_short_circuit() {
    let src = r#"
struct Pair { a: i32, b: i32 }

fn clamp(x: i32, lo: i32, hi: i32) -> i32 {
    if x < lo { lo } else if x > hi { hi } else { x }
}

fn main() -> i32 {
    let x = if 3 < 5 { 10 } else { 20 };
    if x != 10 { return 1; }
    let y = if false { 1 } else if true { 42 } else { 3 };
    if y != 42 { return 2; }
    if clamp(-5, 0, 10) != 0 || clamp(50, 0, 10) != 10 || clamp(7, 0, 10) != 7 { return 3; }

    let p = if true { Pair { a: 1, b: 2 } } else { Pair { a: 3, b: 4 } };
    if p.a + p.b != 3 { return 4; }

    // Untaken branch must NOT divide by zero.
    let d = 0;
    let safe = if d == 0 { 99 } else { 10 / d };
    if safe != 99 { return 5; }
    0
}
"#;
    let out = compile_and_run("m65_if", src);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}
