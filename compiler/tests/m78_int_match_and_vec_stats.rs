use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::{check_source, fmt};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn run_sting(src: &str) -> i32 {
    let dir = std::env::temp_dir().join(format!(
        "sting-m78-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::create_dir_all(&dir);
    let input = dir.join("m78.sting");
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
fn int_match_and_vec_sum_min_max() {
    let src = r#"
fn classify(code: i32) -> i32 {
    match code {
        -1 => 9,
        200 => 0,
        404 => 1,
        500 => {
            let p = 2;
            p
        }
        _ => return -5,
    }
}

fn classify_u64(x: u64) -> i32 {
    match x {
        0 => 10,
        42 => 20,
        _ => 30,
    }
}

fn main() -> i32 {
    assert(classify(-1) == 9);
    assert(classify(200) == 0);
    assert(classify(404) == 1);
    assert(classify(500) == 2);
    assert(classify(418) == -5);
    assert(classify_u64(0) == 10);
    assert(classify_u64(42) == 20);
    assert(classify_u64(99) == 30);

    let mut v = Vec::new::<i32>();
    assert(match v.min() { Some(_) => false, None => true });
    assert(match v.max() { Some(_) => false, None => true });
    assert(v.sum() == 0);
    v.push(12);
    v.push(120);
    v.push(2);
    v.push(45);
    assert(v.sum() == 179);
    assert(match v.min() { Some(x) => x, None => -1 } == 2);
    assert(match v.max() { Some(x) => x, None => -1 } == 120);
    0
}
"#;
    assert_eq!(run_sting(src), 0);
    let f1 = fmt::format_source("m78.sting", src, None).expect("fmt");
    let f2 = fmt::format_source("m78.sting", &f1, None).expect("fmt2");
    assert_eq!(f1, f2);
}

#[test]
fn int_match_rejects_non_exhaustive_duplicate_and_out_of_range() {
    let non_exh = "fn main() -> i32 { let x = 1; match x { 1 => 1, 2 => 2 } }";
    let e1 = check_source("m78_ne.sting", non_exh).expect_err("must reject");
    assert!(e1.message.contains("non-exhaustive"), "{}", e1.message);

    let dup = "fn main() -> i32 { let x = 1; match x { 1 => 1, 1 => 2, _ => 0 } }";
    let e2 = check_source("m78_dup.sting", dup).expect_err("must reject");
    assert!(e2.message.contains("unreachable"), "{}", e2.message);

    let oor = "fn main() -> i32 { let x: u32 = 1; match x { -1 => 0, _ => 1 } }";
    let e3 = check_source("m78_oor.sting", oor).expect_err("must reject");
    assert!(e3.message.contains("does not fit"), "{}", e3.message);
}
