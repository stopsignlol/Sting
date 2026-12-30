//! M67: Owned `String` type and RFC 3629 UTF-8 / string builtins.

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
    let d = std::env::temp_dir().join(format!("sting-m67-{}-{n}-{tag}", std::process::id()));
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
    let d = std::env::temp_dir().join(format!("sting-m67-err-{}-{n}-{tag}", std::process::id()));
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
        !built.status.success(),
        "{tag}: expected compile failure, succeeded"
    );
    String::from_utf8_lossy(&built.stderr).into_owned()
}

#[test]
fn string_owned_lifecycle_and_methods() {
    let out = compile_and_run(
        "lifecycle",
        r#"
fn inspect(s: &String) -> i32 {
    assert(s.is_utf8());
    s.char_count()
}

fn main() -> i32 {
    let mut s = String::new();
    defer { s.free(); }
    assert(s.is_empty());
    assert(s.len() == 0);
    assert(str_eq(s.as_str(), "") == 1);
    assert(s.is_utf8());
    assert(s.char_count() == 0);

    s.push_str("héllo ");
    s.push_str("🚀");
    assert(!s.is_empty());
    assert(s.len() == 11);
    assert(s.char_count() == 7);
    assert(inspect(&s) == 7);
    assert(str_find(s.as_str(), "llo") == 3);
    assert(str_find(s.as_str(), "xyz") == -1);
    assert(str_find(s.as_str(), "") == 0);
    assert(str_cmp("abc", "abd") < 0);
    assert(str_cmp("abc", "abc") == 0);
    assert(str_cmp("abd", "abc") > 0);

    s.clear();
    assert(s.is_empty());
    assert(s.len() == 0);
    assert(str_eq(s.as_str(), "") == 1);

    let mut s2 = String::from("ok");
    defer { s2.free(); }
    s2.push_byte(33);
    assert(s2.len() == 3);
    assert(str_eq(s2.as_str(), "ok!") == 1);
    print_str(s2.as_str());
    0
}
"#,
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ok!");
}

#[test]
fn utf8_rfc3629_validation_and_rejections() {
    compile_and_run(
        "utf8_valid_invalid",
        r#"
fn main() -> i32 {
    assert(str_is_utf8(""));
    assert(str_is_utf8("ascii"));
    assert(str_is_utf8("café"));
    assert(str_is_utf8("日本語"));
    assert(str_is_utf8("🦀"));
    assert(str_char_count("café") == 4);
    assert(str_char_count("日本語") == 3);
    assert(str_char_count("🦀") == 1);

    let mut bad1 = String::new();
    defer { bad1.free(); }
    bad1.push_byte(0x80);
    assert(!bad1.is_utf8());
    assert(bad1.char_count() == -1);

    let mut bad2 = String::new();
    defer { bad2.free(); }
    bad2.push_byte(0xC0);
    bad2.push_byte(0xAF);
    assert(!bad2.is_utf8());
    assert(bad2.char_count() == -1);

    let mut bad3 = String::new();
    defer { bad3.free(); }
    bad3.push_byte(0xED);
    bad3.push_byte(0xA0);
    bad3.push_byte(0x80);
    assert(!bad3.is_utf8());

    let mut bad4 = String::new();
    defer { bad4.free(); }
    bad4.push_byte(0xF4);
    bad4.push_byte(0x90);
    bad4.push_byte(0x80);
    bad4.push_byte(0x80);
    assert(!bad4.is_utf8());

    let mut bad5 = String::new();
    defer { bad5.free(); }
    bad5.push_byte(0xE2);
    bad5.push_byte(0x82);
    assert(!bad5.is_utf8());
    0
}
"#,
    );
}

#[test]
fn string_immutable_and_shared_ref_rejected() {
    let e1 = compile_err(
        "imm_push",
        r#"
fn main() -> i32 {
    let s = String::from("a");
    s.push_str("b");
    0
}
"#,
    );
    assert!(e1.contains("immutable"), "unexpected err: {e1}");

    let e2 = compile_err(
        "shared_ref_mut",
        r#"
fn bad(s: &String) -> i32 {
    s.clear();
    0
}
fn main() -> i32 { 0 }
"#,
    );
    assert!(e2.contains("&String"), "unexpected err: {e2}");
}
