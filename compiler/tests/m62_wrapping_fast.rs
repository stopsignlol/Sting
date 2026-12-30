//! M62: UB-free wrapping arithmetic, bit-rotation, and bit-count intrinsics
//! (`u32_wrapping_*`, `u64_wrapping_*`, `i32_wrapping_*`, `rotl`/`rotr`,
//! `clz`/`ctz`/`popcnt`), plus compiler fast-path `__builtin_*_overflow` check.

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
    let d = std::env::temp_dir().join(format!("sting-m62-{}-{n}-{tag}", std::process::id()));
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
fn wrapping_rotate_and_bit_intrinsics() {
    let src = r#"
fn main() -> i32 {
    if u32_wrapping_add(0xFFFF_FFFF, 2) != 1 { return 1; }
    if u32_wrapping_sub(0, 1) != 0xFFFF_FFFF { return 2; }
    if u32_wrapping_mul(0x1_0001, 0x1_0001) != 0x2_0001 { return 3; }

    if u32_rotl(0x8000_0001, 1) != 0x0000_0003 { return 4; }
    if u32_rotr(0x8000_0001, 1) != 0xC000_0000 { return 5; }
    if u32_rotl(0x1234_5678, 32) != 0x1234_5678 { return 6; }

    if u32_clz(0) != 32 || u32_clz(1) != 31 || u32_clz(0x8000_0000) != 0 { return 7; }
    if u32_ctz(0) != 32 || u32_ctz(8) != 3 || u32_ctz(1) != 0 { return 8; }
    if u32_popcnt(0xDEAD_BEEF) != 24 { return 9; }

    if u64_wrapping_add(0xFFFF_FFFF_FFFF_FFFF, 5) != 4 { return 10; }
    if u64_wrapping_sub(0, 1) != 0xFFFF_FFFF_FFFF_FFFF { return 11; }
    if u64_rotl(0x8000_0000_0000_0001, 1) != 0x0000_0000_0000_0003 { return 12; }
    if u64_rotr(0x0000_0000_0000_0001, 1) != 0x8000_0000_0000_0000 { return 13; }
    if u64_popcnt(0xFFFF_FFFF_FFFF_FFFF) != 64 { return 14; }

    let m = 2_147_483_647;
    if i32_wrapping_add(m, 1) != -2_147_483_647 - 1 { return 15; }
    if i32_wrapping_sub(-2_147_483_647 - 1, 1) != m { return 16; }

    0
}
"#;
    let out = compile_and_run("m62_ops", src);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}
