use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::{check_source, codegen, fmt};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn run_sting(src: &str) -> i32 {
    let dir = std::env::temp_dir().join(format!(
        "sting-m73-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::create_dir_all(&dir);
    let input = dir.join("m73.sting");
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
fn foreach_arrays_slices_vecs_and_copy_structs() {
    let src = r#"
copy struct Pair {
    a: i32,
    b: i32,
}

fn sum_slice(s: [i32]) -> i32 {
    let mut total = 0;
    for x in s {
        total += x;
    }
    total
}

fn sum_vec_ref(v: &Vec<i32>) -> i32 {
    let mut total = 0;
    for x in v {
        if x == 3 { continue; }
        total += x;
    }
    total
}

fn sum_arr_ref(a: &[i32; 4]) -> i32 {
    let mut total = 0;
    for x in a {
        total += x;
    }
    total
}

fn main() -> i32 {
    let arr: [i32; 4] = [10, 20, 30, 40];
    let mut s1 = 0;
    for x in arr {
        s1 += x;
    }
    assert(s1 == 100);
    assert(sum_slice(arr) == 100);
    assert(sum_arr_ref(&arr) == 100);

    let mut v = Vec::new::<i32>();
    v.push(1);
    v.push(2);
    v.push(3);
    v.push(4);
    let mut s2 = 0;
    for x in v {
        s2 += x;
    }
    assert(s2 == 10);
    // Borrowing `v` leaves it usable after the loop.
    assert(v.len() == 4);
    assert(sum_vec_ref(&v) == 7);

    let mut pairs = Vec::new::<Pair>();
    pairs.push(Pair { a: 3, b: 4 });
    pairs.push(Pair { a: 5, b: 6 });
    let mut ps = 0;
    for p in pairs {
        ps += p.a + p.b;
    }
    assert(ps == 18);

    // Non-Copy struct iterated by shared reference yields `&Item`.
    let mut s3 = 0;
    for x in [1, 2, 3, 4, 5] {
        if x == 4 { break; }
        s3 += x;
    }
    assert(s3 == 6);

    // Verify zero bounds checks emitted for for-each loops.
    0
}
"#;
    let prog = check_source("m73.sting", src).expect("check_source");
    let c = codegen::emit_c(&prog);
    // Extract only the user functions (skip runtime helper definitions).
    let user_c = c.split("int32_t sting_sum_slice").nth(1).unwrap_or(&c);
    assert!(!user_c.contains("sting_check_index"), "for-each should not emit bounds checks:\n{user_c}");
    assert_eq!(run_sting(src), 0);

    let formatted = fmt::format_source("m73.sting", src, None).expect("fmt");
    assert!(formatted.contains("for x in arr {"));
    let formatted2 = fmt::format_source("m73.sting", &formatted, None).expect("fmt2");
    assert_eq!(formatted, formatted2);
}

#[test]
fn foreach_rejects_mutation_during_iteration_and_non_copy_by_value() {
    let mut_during = r#"
fn main() -> i32 {
    let mut v = Vec::new::<i32>();
    v.push(1);
    for x in v {
        v.push(x);
    }
    0
}
"#;
    let err = check_source("m73_mut.sting", mut_during).expect_err("must reject mutation");
    assert!(err.message.contains("borrowed") || err.message.contains("cannot"), "{}", err.message);

    let non_copy_val = r#"
struct Boxed {
    n: i32,
}
fn main() -> i32 {
    let mut v = Vec::new::<Boxed>();
    v.push(Boxed { n: 1 });
    for b in v {
        let _ = b.n;
    }
    0
}
"#;
    let err2 = check_source("m73_nc.sting", non_copy_val).expect_err("must reject non-copy by value");
    assert!(err2.message.contains("non-Copy"), "{}", err2.message);

    let non_iter = r#"
fn main() -> i32 {
    for x in 42 {
        let _ = x;
    }
    0
}
"#;
    let err3 = check_source("m73_int.sting", non_iter).expect_err("must reject i32");
    assert!(err3.message.contains("array, slice, `Vec`, or `Map`"), "{}", err3.message);
}

#[test]
fn foreach_non_copy_elem_by_ref_and_reborrow_mut_to_shared() {
    let src = r#"
struct Item {
    n: i32,
}

fn read_items(xs: &Vec<Item>) -> i32 {
    let mut s = 0;
    for it in xs {
        s += it.n;
    }
    s
}

fn bump(xs: &mut Vec<Item>) -> i32 {
    let before = read_items(xs);
    xs.push(Item { n: 10 });
    before + read_items(xs)
}

fn main() -> i32 {
    let mut v = Vec::new::<Item>();
    v.push(Item { n: 3 });
    v.push(Item { n: 4 });
    let total = bump(&mut v);
    assert(total == 24);
    0
}
"#;
    assert_eq!(run_sting(src), 0);
}
