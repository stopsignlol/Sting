use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::check_source;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn run_sting_flags(src: &str, extra_c_flags: &[&str]) -> i32 {
    let dir = std::env::temp_dir().join(format!(
        "sting-m77-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::create_dir_all(&dir);
    let input = dir.join("m77.sting");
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
        let prog = check_source("m77.sting", src).expect("check");
        let c = sting::codegen::emit_c(&prog);
        let c_path = dir.join("m77.c");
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
fn recursive_struct_drop_frees_nested_owners_and_bufs() {
    let src = r#"
struct Inner {
    label: String,
    nums: Vec<i32>,
}

struct Outer {
    name: String,
    inner: Inner,
    counts: Map<str, i32>,
    raw: Buf,
}

fn make_and_drop(i: i32) -> i32 {
    let mut o = Outer {
        name: String::from("server"),
        inner: Inner {
            label: String::from("inner"),
            nums: Vec::new::<i32>(),
        },
        counts: Map::new::<str, i32>(),
        raw: buf_new(16),
    };
    o.inner.nums.push(i);
    o.counts.insert("hits", i + 1);
    let _p = o.raw.push(42);
    let _f = o.raw.free();
    if i == 10 {
        return o.counts.get_or("hits", 0);
    }
    o.inner.nums[0]
    // `o` recursively dropped here (counts, inner.nums, inner.label, name).
    // `Buf` field is a Copy handle and is NOT auto-dropped inside structs.
}

fn main() -> i32 {
    let mut sum = 0;
    for i in 0..150 {
        sum += make_and_drop(i);
    }
    // i==10 returns 11 instead of 10, so sum = 0..149 + 1 = 11176.
    assert(sum == 11176);
    0
}
"#;
    assert_eq!(run_sting_flags(src, &[]), 0);
    #[cfg(unix)]
    assert_eq!(run_sting_flags(src, &["-fsanitize=address,undefined"]), 0);
}

#[test]
fn recursive_drop_skips_returned_struct_and_extracted_buf() {
    let src = r#"
struct Holder {
    buf: Buf,
    s: String,
}

fn extract_buf() -> Buf {
    let mut h = Holder {
        buf: buf_new(8),
        s: String::from("tmp"),
    };
    // `h.buf` is a Copy handle (not auto-dropped); `h.s` is freed safely.
    h.s.free();
    h.buf
}

struct BorrowedBuf {
    out: Buf,
    tag: String,
}

fn write_via_struct(out: Buf) -> i32 {
    let mut w = BorrowedBuf {
        out: out,
        tag: String::from("writer"),
    };
    w.out.push(77)
    // `w.tag` is auto-dropped, `w.out` (caller's Buf) MUST remain alive!
}

fn main() -> i32 {
    let b = extract_buf();
    assert(b.push(9) == 0);
    assert(write_via_struct(b) == 0);
    assert(b.len() == 2);
    assert(b.get(1) == 77);
    // `b` auto-dropped here.
    0
}
"#;
    assert_eq!(run_sting_flags(src, &[]), 0);
    #[cfg(unix)]
    assert_eq!(run_sting_flags(src, &["-fsanitize=address,undefined"]), 0);
}
