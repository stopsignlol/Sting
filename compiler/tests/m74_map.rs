use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::check_source;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn run_sting_flags(src: &str, extra_c_flags: &[&str]) -> i32 {
    let dir = std::env::temp_dir().join(format!(
        "sting-m74-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::create_dir_all(&dir);
    let input = dir.join("m74.sting");
    let exe = dir.join(if cfg!(windows) { "out.exe" } else { "out" });
    fs::write(&input, src).expect("write");
    if extra_c_flags.is_empty() {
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
    } else {
        let prog = check_source("m74.sting", src).expect("check");
        let c = sting::codegen::emit_c(&prog);
        let c_path = dir.join("m74.c");
        fs::write(&c_path, &c).expect("write c");
        let mut cmd = Command::new("cc");
        cmd.arg("-std=c11").arg("-O1").arg("-Wno-unused-function");
        for fl in extra_c_flags {
            cmd.arg(fl);
        }
        cmd.arg("-o").arg(&exe).arg(&c_path);
        let out = cmd.output().expect("cc");
        assert!(
            out.status.success(),
            "cc failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mut run = Command::new(&exe);
    if !extra_c_flags.is_empty() {
        run.env("ASAN_OPTIONS", "detect_leaks=1");
    }
    let status = run.status().expect("run");
    let _ = fs::remove_dir_all(&dir);
    status.code().unwrap_or(-1)
}

#[test]
fn map_i32_and_str_crud_rehash_tombstones_and_auto_drop() {
    let src = r#"
copy struct Entry {
    score: i32,
    tag: i32,
}

fn fill_and_drop() -> i32 {
    let mut m: Map<str, i32> = Map::new();
    m.insert("alpha", 10);
    m.insert("beta", 20);
    m.insert("gamma", 30);
    m.insert("beta", 25); // overwrite
    assert(m.len() == 3);
    assert(m.contains("beta"));
    assert(!m.contains("delta"));
    let v = match m.get("beta") {
        Some(x) => x,
        None => -1,
    };
    assert(v == 25);
    assert(m.remove("alpha"));
    assert(!m.remove("alpha"));
    assert(m.len() == 2);
    m.insert("alpha", 99);
    let v2 = match m.get("alpha") {
        Some(x) => x,
        None => -1,
    };
    assert(v2 == 99);
    m.clear();
    assert(m.is_empty());
    m.len()
    // `m` auto-dropped here.
}

fn main() -> i32 {
    for _ in 0..50 {
        assert(fill_and_drop() == 0);
    }

    let mut im = Map::new::<i32, i32>();
    for i in 0..200 {
        im.insert(i, i * 3 + 1);
    }
    assert(im.len() == 200);
    // Delete evens to force tombstones, then re-insert to exercise rehash.
    for i in 0..100 {
        assert(im.remove(i * 2));
    }
    assert(im.len() == 100);
    for i in 0..100 {
        im.insert(i * 2 + 1000, i);
    }
    assert(im.len() == 200);
    let mut sum = 0;
    for i in 0..100 {
        let v = match im.get(i * 2 + 1) {
            Some(x) => x,
            None => 0,
        };
        sum += v;
    }
    assert(sum == 30100);

    let mut sm = Map::new::<str, Entry>();
    sm.insert("alice", Entry { score: 42, tag: 1 });
    let s = match sm.get("alice") {
        Some(e) => e.score + e.tag,
        None => -1,
    };
    assert(s == 43);

    // Owned `String` key buffer freed before lookup proves `Map<str, V>` duplicates keys.
    let mut kbuf = String::from("owned-key");
    let mut km: Map<str, i32> = Map::new();
    km.insert(kbuf.as_str(), 77);
    kbuf.clear();
    kbuf.push_str("clobbered");
    let got = match km.get("owned-key") {
        Some(x) => x,
        None => -1,
    };
    assert(got == 77);
    0
}
"#;
    assert_eq!(run_sting_flags(src, &[]), 0);
    #[cfg(unix)]
    assert_eq!(run_sting_flags(src, &["-fsanitize=address,undefined"]), 0);
}

#[test]
fn map_rejects_bad_key_immutable_and_non_copy_get() {
    let bad_key = r#"
fn main() -> i32 {
    let mut m: Map<f64, i32> = Map::new();
    0
}
"#;
    let err = check_source("m74_bad_key.sting", bad_key).expect_err("must reject f64 key");
    assert!(err.message.contains("key type"), "{}", err.message);

    let immut = r#"
fn main() -> i32 {
    let m: Map<i32, i32> = Map::new();
    m.insert(1, 2);
    0
}
"#;
    let err2 = check_source("m74_immut.sting", immut).expect_err("must reject immutable insert");
    assert!(err2.message.contains("immutable"), "{}", err2.message);

    let non_copy_val = r#"
struct Boxed { n: i32 }
fn main() -> i32 {
    let mut m: Map<i32, Boxed> = Map::new();
    m.insert(1, Boxed { n: 5 });
    let _ = m.get(1);
    0
}
"#;
    let err3 = check_source("m74_nc.sting", non_copy_val).expect_err("must reject non-Copy get");
    assert!(err3.message.contains("Copy"), "{}", err3.message);
}
