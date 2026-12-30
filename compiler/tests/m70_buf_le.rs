//! M70: Checked `buf_{u16,u32}_le` / `buf_put_{u16,u32}_le` builtins,
//! `Buf` method dispatch forwarding directly to `buf_*`, and `Buf` auto-Drop.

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
    let d = std::env::temp_dir().join(format!("sting-m70-{}-{n}-{tag}", std::process::id()));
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

#[test]
fn buf_le_builtins_and_methods_match() {
    compile_and_run(
        "buf_le",
        r#"
fn main() -> i32 {
    let b = buf_new(8);
    for _ in 0..8 { assert(b.push(0) == 0); }
    assert(b.len() == 8);
    assert(b.put_u16_le(1, 513) == 0);
    assert(b.get(1) == 1 && b.get(2) == 2);
    assert(b.u16_le(1) == 513);
    assert(buf_u16_le(b, 1) == 513);
    assert(b.put_u16_le(0, 65536) == -1);
    assert(b.put_u32_le(4, 0xDEAD_BEEF) == 0);
    assert(b.u32_le(4) == 0xDEAD_BEEF);
    assert(buf_u32_le(b, 4) == 0xDEAD_BEEF);
    assert(b.put_u16_le(7, 0) == -3);
    assert(b.u32_le(5) == -3);
    assert(b.u32_le(-1) == -3);
    assert(b.set(0, 0x42) == 0);
    assert(b.get(0) == 0x42);
    assert(b.clear() == 0);
    assert(b.len() == 0);
    assert(b.u16_le(0) == -3);
    assert(b.free() == 0);
    assert(b.u16_le(0) == -1);
    0
}
"#,
    );
}

#[test]
fn buf_auto_drop_does_not_exhaust_slots_in_loop() {
    // STING_BUF_MAX is 64; 200 iterations without manual buf_free proves auto-Drop frees every handle.
    let src = r#"
fn main() -> i32 {
    let mut sum: i64 = 0;
    for i in 0..200 {
        let b = buf_new(4);
        assert(b.push(i % 256) == 0);
        assert(b.push(1) == 0);
        sum += b.u16_le(0);
    }
    assert(sum > 0);
    0
}
"#;
    let prog = sting::check_source_in("m70_drop.sting", src, None).expect("check");
    let c = sting::codegen::emit_c(&prog);
    assert!(c.contains("(void)buf_free(v_b);"), "missing buf auto-drop");
    compile_and_run("buf_drop_loop", src);
}
