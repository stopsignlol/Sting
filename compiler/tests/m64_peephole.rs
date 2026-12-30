//! M64: Sound algebraic peephole (`a - (a / b) * b` -> `sting_rt_rem(a, b)` for
//! pure variable names), preserving exact division-by-zero and `INT_MIN / -1`
//! overflow traps across `i32`, `i64`, `u32`, and `u64`.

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
    let d = std::env::temp_dir().join(format!("sting-m64-{}-{n}-{tag}", std::process::id()));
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
fn peephole_rem_equivalence_all_widths() {
    let src = r#"
fn rem_i32(a: i32, b: i32) -> i32 { a - (a / b) * b }
fn rem_i32_comm(a: i32, b: i32) -> i32 { a - b * (a / b) }
fn rem_i64(a: i64, b: i64) -> i64 { a - (a / b) * b }
fn rem_u32(a: u32, b: u32) -> u32 { a - (a / b) * b }
fn rem_u64(a: u64, b: u64) -> u64 { a - (a / b) * b }
fn main() -> i32 {
    if rem_i32(17, 5) != 2 { return 1; }
    if rem_i32_comm(-17, 5) != -2 { return 2; }
    if rem_i32(17, -5) != 2 { return 3; }
    if rem_i32(-17, -5) != -2 { return 4; }
    if rem_i32(0, 7) != 0 { return 5; }
    if rem_i64(1_000_000_000_007, 1_000_000) != 7 { return 6; }
    if rem_u32(0xFFFF_FFFF, 10) != 5 { return 7; }
    if rem_u64(0xFFFF_FFFF_FFFF_FFFF, 100) != 15 { return 8; }
    0
}
"#;
    let out = compile_and_run("m64_eq", src);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn peephole_preserves_div0_and_min_overflow_traps() {
    let out0 = compile_and_run(
        "m64_div0",
        "fn r(a: i32, b: i32) -> i32 { a - (a / b) * b }\nfn main() -> i32 { let z = 0; r(10, z) }",
    );
    assert!(!out0.status.success());
    assert!(String::from_utf8_lossy(&out0.stderr).contains("division by zero"));

    let out_min = compile_and_run(
        "m64_min",
        "fn r(a: i32, b: i32) -> i32 { a - (a / b) * b }\nfn main() -> i32 { let m = -2147483647 - 1; let neg = -1; r(m, neg) }",
    );
    assert!(!out_min.status.success());
    assert!(String::from_utf8_lossy(&out_min.stderr).contains("arithmetic overflow"));
}
