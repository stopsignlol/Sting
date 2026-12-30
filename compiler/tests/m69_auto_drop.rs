//! M69: Automatic scope-exit Drop for unmoved `Vec<T>` and `String` locals
//! (normal exit, `return`, `?`, `break`, `continue`, manual `.free()` idempotence,
//! and move/return safety).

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

fn compile_emit_c(_tag: &str, src: &str) -> String {
    let prog = sting::check_source_in("m69.sting", src, None).expect("check_source_in");
    sting::codegen::emit_c(&prog)
}

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m69-{}-{n}-{tag}", std::process::id()));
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
fn auto_drop_emits_free_and_skips_moved_or_returned() {
    let src = r#"
fn make_vec() -> Vec<i32> {
    let mut out = Vec::new::<i32>();
    out.push(42);
    out
}

fn make_str() -> String {
    let mut out = String::from("hello");
    out.push_str("!");
    out
}

fn try_work(fail: bool) -> Option<i32> {
    let mut tmp = Vec::new::<i32>();
    tmp.push(7);
    let mut s = String::from("ok");
    s.push_byte(33);
    if fail {
        return None;
    }
    Some(tmp[0] + s.len())
}

fn main() -> i32 {
    let mut v = Vec::new::<i32>();
    for i in 0..100 {
        let mut inner = String::from("loop");
        inner.push_str("!");
        v.push(i + inner.len());
    }
    let got = make_vec();
    let gs = make_str();
    assert(got[0] == 42);
    assert(str_eq(gs.as_str(), "hello!") == 1);
    assert(v.len() == 100);
    // Manual free remains idempotent alongside auto-drop.
    let mut m = String::from("manual");
    m.free();
    assert(m.is_empty());
    assert(match try_work(true) { None => 1, Some(_) => 0 });
    assert(match try_work(false) { Some(n) => n == 10, None => false });
    0
}
"#;
    let c = compile_emit_c("check_c", src);
    // Unmoved locals get auto-freed.
    assert!(c.contains("sting_vec_i32_free(&v_v);"), "missing auto-drop for v");
    assert!(c.contains("sting_string_free(&v_inner);"), "missing auto-drop for inner");
    assert!(c.contains("sting_vec_i32_free(&v_tmp);"), "missing auto-drop for tmp");
    assert!(c.contains("sting_string_free(&v_s);"), "missing auto-drop for s");
    // Returned locals must NOT be auto-freed before returning.
    assert!(!c.contains("sting_vec_i32_free(&v_out);"), "returned vec must not auto-drop");
    assert!(!c.contains("sting_string_free(&v_out);"), "returned string must not auto-drop");

    compile_and_run("run_ok", src);

    #[cfg(unix)]
    {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("sting-m69-asan-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let work = WorkDir(d);
        let c_path = work.0.join("m69.c");
        let bin_path = work.0.join("m69_asan");
        std::fs::write(&c_path, &c).unwrap();
        let cc = Command::new("cc")
            .args(["-O1", "-g", "-std=c11", "-Wall", "-Wextra", "-Wno-unused-function", "-Werror", "-fsanitize=address,undefined"])
            .arg(&c_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("run cc -fsanitize=address,undefined");
        assert!(
            cc.status.success(),
            "ASan compile failed:\n{}",
            String::from_utf8_lossy(&cc.stderr)
        );
        let run = Command::new(&bin_path)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .output()
            .expect("run asan binary");
        assert!(
            run.status.success(),
            "ASan/LSan/UBSan failed:\n{}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

#[test]
fn auto_drop_break_continue_and_move_to_call() {
    compile_and_run(
        "control_flow",
        r#"
fn consume(s: String) -> i32 {
    s.len()
}

fn main() -> i32 {
    let owned = String::from("move-me");
    assert(consume(owned) == 7);

    let mut total = 0;
    for i in 0..20 {
        let mut s = String::from("x");
        s.push_str("y");
        if i == 3 { continue; }
        if i == 10 { break; }
        total += s.len();
    }
    // 9 iterations (0,1,2,4,5,6,7,8,9) * 2
    assert(total == 18);
    0
}
"#,
    );
}
