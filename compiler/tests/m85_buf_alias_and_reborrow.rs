//! M85:
//! 1. `Ty::Buf` auto-drop only frees fresh owning constructors (`buf_new` /
//!    `buf_from_file`), never aliased `Buf` locals (`let target = if ...` or
//!    `let b2 = b;`), preventing silent caller-handle UAF/double-free.
//! 2. Implicit `&mut` parameter reborrowing works on inherent method calls
//!    inside loops (fixing `cannot move out in a loop`), while rejecting
//!    overlapping `&mut` aliases in the same call (`two_mut(out, out)` etc.).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::check_source;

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

fn work_dir(tag: &str) -> WorkDir {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m85-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    WorkDir(d)
}

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
    let work = work_dir(tag);
    let input = work.0.join("main.sting");
    let exe = work.0.join(if cfg!(windows) { "main.exe" } else { "main" });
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
    Command::new(&exe).output().expect("run compiled exe")
}

fn compile_emit_c(tag: &str, src: &str) -> String {
    let prog = sting::check_source_in(&format!("{tag}.sting"), src, None).expect("check_source_in");
    sting::codegen::emit_c(&prog)
}

#[test]
fn buf_alias_does_not_auto_free_and_fresh_buf_still_drops() {
    let src = r#"
fn write_selected(sel: i32, a: Buf, b: Buf, byte: i32) -> i32 {
    if sel >= 0 {
        let target = if sel == 1 { a } else { b };
        assert(target.push(byte) == 0);
    }
    let b2 = a;
    assert(b2.len() >= 0);
    0
}

fn main() -> i32 {
    let a = buf_new(8);
    let b = buf_new(8);
    assert(write_selected(1, a, b, 65) == 0);
    assert(write_selected(0, a, b, 66) == 0);
    assert(a.len() == 1);
    assert(a.get(0) == 65);
    assert(b.len() == 1);
    assert(b.get(0) == 66);

    // Fresh Buf inside a 200-iter loop (> STING_BUF_MAX = 64) must auto-free.
    let mut sum = 0;
    let mut i = 0;
    while i < 200 {
        let mut tmp_buf = buf_new(4);
        assert(tmp_buf.push(i % 256) == 0);
        sum += tmp_buf.get(0);
        i += 1;
    }
    assert(sum > 0);
    assert(a.free() == 0);
    assert(b.free() == 0);
    0
}
"#;
    let out = compile_and_run("buf_alias_drop", src);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));

    let c = compile_emit_c("buf_alias_c", src);
    assert!(!c.contains("buf_free(v_target)"), "aliased Buf `target` must not auto-free:\n{c}");
    assert!(!c.contains("buf_free(v_b2)"), "aliased Buf `b2` must not auto-free:\n{c}");
    assert!(c.contains("(void)buf_free(v_tmp_buf);"), "fresh `buf_new` must auto-free:\n{c}");
}

#[test]
fn mut_param_method_reborrow_in_loop_and_exclusivity() {
    let src = r#"
struct Schema { tag: i32 }

impl Schema {
    fn append_tag(&self, idx: i32, out: &mut String) -> () {
        out.push_byte(65 + (idx % 26));
        out.push_byte(48 + (self.tag % 10));
    }
    fn append_mut(&mut self, out: &mut String) -> () {
        self.tag += 1;
        out.push_str(",");
    }
}

fn two_mut(a: &mut String, b: &mut String) -> () {
    a.push_str("1");
    b.push_str("2");
}

fn two_shared(a: &String, b: &String) -> i32 {
    a.len() + b.len()
}

fn format_all(schema: &mut Schema, out: &mut String) -> i32 {
    let mut i = 0;
    while i < 3 {
        schema.append_tag(i, out);
        schema.append_mut(out);
        i += 1;
    }
    two_shared(out, out)
}

fn main() -> i32 {
    let mut sc = Schema { tag: 1 };
    let mut buf = String::new();
    let dbl_len = format_all(&mut sc, &mut buf);
    assert(str_eq(buf.as_str(), "A1,B2,C3,"));
    assert(dbl_len == 18);
    assert(sc.tag == 4);

    let mut x = String::new();
    let mut y = String::new();
    two_mut(&mut x, &mut y);
    assert(str_eq(x.as_str(), "1"));
    assert(str_eq(y.as_str(), "2"));
    0
}
"#;
    let out = compile_and_run("reborrow_loop", src);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));

    // Overlapping `&mut` / `&mut` and `&mut` / `&` reborrows in one call must fail.
    let e_two_mut = check_source(
        "m85_two_mut.sting",
        "fn g(a: &mut String, b: &mut String) -> () {} fn f(out: &mut String) -> () { g(out, out); } fn main() -> i32 { 0 }",
    )
    .expect_err("two_mut(out, out) must fail");
    assert!(e_two_mut.message.contains("because it is borrowed"), "{}", e_two_mut.message);

    let e_mut_shared = check_source(
        "m85_mut_shared.sting",
        "fn g(a: &mut String, b: &String) -> () {} fn f(out: &mut String) -> () { g(out, out); } fn main() -> i32 { 0 }",
    )
    .expect_err("mut_then_shared(out, out) must fail");
    assert!(e_mut_shared.message.contains("because it is borrowed"), "{}", e_mut_shared.message);

    let e_shared_mut = check_source(
        "m85_shared_mut.sting",
        "fn g(a: &String, b: &mut String) -> () {} fn f(out: &mut String) -> () { g(out, out); } fn main() -> i32 { 0 }",
    )
    .expect_err("shared_then_mut(out, out) must fail");
    assert!(e_shared_mut.message.contains("because it is borrowed"), "{}", e_shared_mut.message);

    let e_method_alias = check_source(
        "m85_method_alias.sting",
        "struct S { x: i32 } impl S { fn g(&self, a: &mut String, b: &mut String) -> () {} } fn f(s: &S, out: &mut String) -> () { s.g(out, out); } fn main() -> i32 { 0 }",
    )
    .expect_err("s.g(out, out) must fail");
    assert!(e_method_alias.message.contains("because it is borrowed"), "{}", e_method_alias.message);

    let e_loop_move = check_source(
        "m85_loop_move.sting",
        "fn f(out: &mut String) -> () { let mut i = 0; while i < 2 { let _r = out; i += 1; } } fn main() -> i32 { 0 }",
    )
    .expect_err("moving &mut param into local in loop must still fail");
    assert!(e_loop_move.message.contains("in a loop"), "{}", e_loop_move.message);
}
