use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn run_sting(src: &str) -> i32 {
    let dir = std::env::temp_dir().join(format!(
        "sting-m79-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::create_dir_all(&dir);
    let input = dir.join("m79.sting");
    let exe = dir.join(if cfg!(windows) { "out.exe" } else { "out" });
    fs::write(&input, src).expect("write");
    let built = Command::new(env!("CARGO_BIN_EXE_sting"))
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("invoke sting");
    assert!(
        built.status.success(),
        "sting build failed:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let status = Command::new(&exe).status().expect("run");
    let _ = fs::remove_dir_all(&dir);
    status.code().unwrap_or(-1)
}

#[test]
fn option_and_result_methods_unwrap_or_is_some_is_ok() {
    let src = r#"
fn maybe(ok: bool) -> Option<i32> {
    if ok { Some(42) } else { None }
}

fn fallible(ok: bool) -> Result<i32, i32> {
    if ok { Ok(7) } else { Err(-1) }
}

fn main() -> i32 {
    assert(maybe(true).is_some());
    assert(!maybe(true).is_none());
    assert(maybe(false).is_none());
    assert(maybe(true).unwrap_or(-1) == 42);
    assert(maybe(false).unwrap_or(99) == 99);

    assert(fallible(true).is_ok());
    assert(!fallible(true).is_err());
    assert(fallible(false).is_err());
    assert(fallible(true).unwrap_or(-1) == 7);
    assert(fallible(false).unwrap_or(55) == 55);

    let mut v = Vec::new::<i32>();
    assert(v.max().unwrap_or(0) == 0);
    v.push(3);
    v.push(9);
    v.push(5);
    assert(v.max().unwrap_or(0) == 9);
    assert(v.min().unwrap_or(0) == 3);
    assert(v.sum() == 17);

    let mut m: Map<str, i32> = Map::new();
    m.insert("x", 123);
    assert(m.get("x").unwrap_or(0) == 123);
    assert(m.get("y").unwrap_or(-9) == -9);
    0
}
"#;
    assert_eq!(run_sting(src), 0);
}
