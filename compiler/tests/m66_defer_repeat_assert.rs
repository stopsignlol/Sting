//! M66: Field init shorthand (`Pt { x, y }`), array repeat (`[e; N]`),
//! deterministic scope-exit `defer { ... }` (normal exit, `return`, `?`,
//! `break`, `continue`), and built-in `assert(cond)`.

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
    let d = std::env::temp_dir().join(format!("sting-m66-{}-{n}-{tag}", std::process::id()));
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

#[test]
fn shorthand_array_repeat_and_assert() {
    let src = r#"
struct Pt { x: i32, y: i32 }
fn make_pt(x: i32, y: i32) -> Pt { Pt { x, y } }
fn zero_pt() -> Pt { Pt { x: 0, y: 0 } }

fn main() -> i32 {
    let p = make_pt(3, 4);
    assert(p.x == 3);
    assert(p.y == 4);
    assert(true);

    let nums = [7; 5];
    for i in 0..5 {
        assert(nums[i] == 7);
    }

    let mut pts = [zero_pt(); 4];
    pts[2] = Pt { x: 10, y: 20 };
    assert(pts[0].x == 0);
    assert(pts[2].x == 10);
    assert(pts[2].y == 20);
    0
}
"#;
    let out = compile_and_run("m66_core", src, &[]);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn defer_lifo_on_return_try_break_continue() {
    let src = r#"
fn push_val(v: &mut Vec<i32>, x: i32) { v.push(x); }

fn test_order(log: &mut Vec<i32>) -> i32 {
    defer { log.push(1); }
    defer { log.push(2); }
    defer { log.push(3); }
    99
}

fn may_fail(flag: i32) -> Result<i32, i32> {
    if flag != 0 { return Err(-1); }
    Ok(42)
}

fn test_try(log: &mut Vec<i32>, flag: i32) -> Result<i32, i32> {
    defer { log.push(10); }
    let x = may_fail(flag)?;
    defer { log.push(20); }
    Ok(x)
}

fn test_loop(log: &mut Vec<i32>) {
    let mut i = 0;
    while i < 3 {
        defer { log.push(100 + i); }
        if i == 1 {
            i += 1;
            continue;
        }
        if i == 2 {
            break;
        }
        i += 1;
    }
}

fn main() -> i32 {
    let mut log = Vec::new::<i32>();
    defer { log.free(); }

    let r = test_order(&mut log);
    assert(r == 99);
    assert(log.len() == 3);
    assert(log[0] == 3);
    assert(log[1] == 2);
    assert(log[2] == 1);

    log.clear();
    let e = test_try(&mut log, 1);
    assert(match e { Ok(_) => 0, Err(c) => c } == -1);
    // Only the defer registered BEFORE `?` ran!
    assert(log.len() == 1);
    assert(log[0] == 10);

    log.clear();
    let ok = test_try(&mut log, 0);
    assert(match ok { Ok(v) => v, Err(_) => -1 } == 42);
    assert(log.len() == 2);
    assert(log[0] == 20);
    assert(log[1] == 10);

    log.clear();
    test_loop(&mut log);
    assert(log.len() == 3);
    assert(log[0] == 101); // `i += 1` ran before end-of-block defer
    assert(log[1] == 102); // `i += 1` ran before `continue`
    assert(log[2] == 102);
    0
}
"#;
    let out = compile_and_run("m66_defer", src, &[]);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn assert_failure_traps_cleanly() {
    let out = compile_and_run("m66_assert_fail", "fn main() -> i32 { assert(1 == 2); 0 }", &[]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("assertion failed"));
}
