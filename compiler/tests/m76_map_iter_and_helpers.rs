use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::check_source;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn run_sting(src: &str) -> i32 {
    let dir = std::env::temp_dir().join(format!(
        "sting-m76-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::create_dir_all(&dir);
    let input = dir.join("m76.sting");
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
fn map_foreach_get_or_and_vec_contains() {
    let src = r#"
fn sum_map_ref(m: &Map<i32, i32>) -> i32 {
    let mut s = 0;
    for k in m {
        s += k + m.get_or(k, 0);
    }
    s
}

fn main() -> i32 {
    let mut m: Map<str, i32> = Map::new();
    m.insert("a", 10);
    m.insert("b", 20);
    m.insert("c", 30);
    assert(m.get_or("b", -1) == 20);
    assert(m.get_or("missing", 99) == 99);
    assert(m.remove("b"));
    assert(m.get_or("b", -1) == -1);

    let mut total = 0;
    let mut count = 0;
    for k in m {
        total += m.get_or(k, 0);
        count += 1;
    }
    assert(count == 2);
    assert(total == 40);

    let mut im = Map::new::<i32, i32>();
    im.insert(1, 100);
    im.insert(2, 200);
    im.insert(3, 300);
    assert(sum_map_ref(&im) == 606);

    let mut v = Vec::new::<i32>();
    v.push(3);
    v.push(7);
    v.push(11);
    assert(v.contains(7));
    assert(!v.contains(9));

    let mut sv = Vec::new::<str>();
    sv.push("hello");
    sv.push("world");
    assert(sv.contains("world"));
    assert(!sv.contains("nope"));
    0
}
"#;
    assert_eq!(run_sting(src), 0);
}

#[test]
fn map_foreach_rejects_mutation_during_iteration() {
    let src = r#"
fn main() -> i32 {
    let mut m = Map::new::<i32, i32>();
    m.insert(1, 2);
    for k in m {
        m.insert(k + 1, 0);
    }
    0
}
"#;
    let err = check_source("m76_mut.sting", src).expect_err("must reject map mutation in for-in");
    assert!(err.message.contains("borrowed") || err.message.contains("cannot"), "{}", err.message);
}
