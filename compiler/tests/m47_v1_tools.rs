//! M47: remaining v1 standard builtins and CLI ergonomics.
//! - Console output builtins: `print_str`, `println`, `print_i32`, `eprint_str`
//! - In-place `Buf` mutation: `buf_set`, `buf_clear`
//! - File existence probe: `file_exists`
//! - `sting fmt --check <input.sting>`

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m47-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sting_path_lit(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"")
}

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
    let dir = work_dir(tag);
    let input = dir.join("main.sting");
    let exe = dir.join("main.exe");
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
    let out = Command::new(&exe).output().expect("run compiled exe");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[cfg(feature = "cranelift")]
fn compile_expect_err(tag: &str, src: &str, extra_args: &[&str]) -> String {
    let dir = work_dir(tag);
    let input = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .args(extra_args)
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(!built.status.success(), "{tag}: expected compile failure");
    assert!(
        !exe.exists(),
        "{tag}: compiler must not leave an output artifact on failure"
    );
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    stderr
}

// ---------------------------------------------------------------------------
// 1. Console output builtins
// ---------------------------------------------------------------------------

#[test]
fn console_output_builtins_runtime() {
    let src = r#"
fn main() -> i32 {
    if print_str("hi ") != 0 { return 1; }
    if print_str("") != 0 { return 2; }
    if println("world") != 0 { return 3; }
    if print_i32(0) != 0 { return 4; }
    if print_str(",") != 0 { return 5; }
    if print_i32(42) != 0 { return 6; }
    if print_str(",") != 0 { return 7; }
    if print_i32(-7) != 0 { return 8; }
    if print_str(",") != 0 { return 9; }
    let min_i32: i32 = -2147483647 - 1;
    if print_i32(min_i32) != 0 { return 10; }
    if println("") != 0 { return 11; }
    if eprint_str("diag-line\n") != 0 { return 12; }
    return 0;
}
"#;
    let out = compile_and_run("console_out", src);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "hi world\n0,42,-7,-2147483648\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stderr), "diag-line\n");
}

// ---------------------------------------------------------------------------
// 2. `buf_set` and `buf_clear`
// ---------------------------------------------------------------------------

#[test]
fn buf_set_and_buf_clear_runtime() {
    let src = r#"
fn main() -> i32 {
    let b: Buf = buf_new(4);
    if buf_push(b, 10) != 0 { return 1; }
    if buf_push(b, 20) != 0 { return 2; }
    if buf_push(b, 30) != 0 { return 3; }
    if buf_push(b, 40) != 0 { return 4; }
    if buf_push(b, 50) != -2 { return 5; }

    // Valid overwrites including boundary byte values 0 and 255.
    if buf_set(b, 0, 0) != 0 { return 6; }
    if buf_set(b, 1, 99) != 0 { return 7; }
    if buf_set(b, 3, 255) != 0 { return 8; }
    if buf_get(b, 0) != 0 { return 9; }
    if buf_get(b, 1) != 99 { return 10; }
    if buf_get(b, 2) != 30 { return 11; }
    if buf_get(b, 3) != 255 { return 12; }
    if buf_len(b) != 4 { return 13; }

    // Out-of-range index -> -3.
    if buf_set(b, -1, 1) != -3 { return 14; }
    if buf_set(b, 4, 1) != -3 { return 15; }

    // Invalid byte value -> -1 (and does not mutate).
    if buf_set(b, 1, -1) != -1 { return 16; }
    if buf_set(b, 1, 256) != -1 { return 17; }
    if buf_get(b, 1) != 99 { return 18; }

    // Clear resets len to 0 while preserving capacity (4) and handle generation.
    if buf_clear(b) != 0 { return 19; }
    if buf_len(b) != 0 { return 20; }
    if buf_get(b, 0) != -3 { return 21; }
    if buf_set(b, 0, 7) != -3 { return 22; }

    // Reuse without reallocation across > 64 iterations (exceeds STING_BUF_MAX).
    let mut round: i32 = 0;
    while round < 80 {
        if buf_clear(b) != 0 { return 23; }
        if buf_push(b, round) != 0 { return 24; }
        if buf_push(b, 2) != 0 { return 25; }
        if buf_push(b, 3) != 0 { return 26; }
        if buf_push(b, 4) != 0 { return 27; }
        if buf_push(b, 5) != -2 { return 28; }
        if buf_get(b, 0) != round { return 29; }
        round = round + 1;
    }

    // Free invalidates handle; stale handle returns -1.
    if buf_free(b) != 0 { return 30; }
    if buf_set(b, 0, 1) != -1 { return 31; }
    if buf_clear(b) != -1 { return 32; }

    // Failed negative handles propagate unchanged.
    let bad: Buf = buf_new(-1);
    if buf_set(bad, 0, 1) != -1 { return 33; }
    if buf_clear(bad) != -1 { return 34; }
    return 0;
}
"#;
    let out = compile_and_run("buf_mut", src);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------------------------------------------------------------------------
// 3. `file_exists`
// ---------------------------------------------------------------------------

#[test]
fn file_exists_runtime() {
    let dir = work_dir("file_exists");
    let present = dir.join("present.txt");
    let missing = dir.join("missing.txt");
    std::fs::write(&present, "hello").unwrap();

    let src = format!(
        r#"
fn main() -> i32 {{
    if file_exists("{}") != 1 {{ return 1; }}
    if file_exists("{}") != 0 {{ return 2; }}
    if file_exists("") != -1 {{ return 3; }}
    return 0;
}}
"#,
        sting_path_lit(&present),
        sting_path_lit(&missing),
    );
    let out = compile_and_run("file_exists_run", &src);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------------------------------------------------------------------------
// 4. `sting fmt --check`
// ---------------------------------------------------------------------------

#[test]
fn fmt_check_verifies_without_modifying() {
    let dir = work_dir("fmt_check");

    // Already canonical -> exit 0, untouched.
    let clean = dir.join("clean.sting");
    let canonical = "fn main() -> i32 {\n    return 2 + 3 * 4;\n}\n";
    std::fs::write(&clean, canonical).unwrap();
    let res = Command::new(sting_bin())
        .args(["fmt", "--check"])
        .arg(&clean)
        .output()
        .expect("run sting fmt --check clean");
    assert!(
        res.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&res.stderr)
    );
    assert_eq!(std::fs::read_to_string(&clean).unwrap(), canonical);
    assert!(sting::fmt::check_file(&clean).unwrap());

    // Unformatted -> exit 1, stderr mentions path & "is not formatted", file untouched.
    let messy = dir.join("messy.sting");
    let messy_src = "fn   main()->i32{return 2+3*4;}";
    std::fs::write(&messy, messy_src).unwrap();
    let res = Command::new(sting_bin())
        .args(["fmt", "--check"])
        .arg(&messy)
        .output()
        .expect("run sting fmt --check messy");
    assert_eq!(res.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(
        stderr.contains("is not formatted") && stderr.contains("messy.sting"),
        "{stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(&messy).unwrap(),
        messy_src,
        "fmt --check must never modify the file"
    );
    assert!(!sting::fmt::check_file(&messy).unwrap());

    // Unparseable -> exit 1, file untouched.
    let broken = dir.join("broken.sting");
    let broken_src = "fn main() -> i32 { return 1 }";
    std::fs::write(&broken, broken_src).unwrap();
    let res = Command::new(sting_bin())
        .args(["fmt", "--check"])
        .arg(&broken)
        .output()
        .expect("run sting fmt --check broken");
    assert_eq!(res.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&res.stderr).is_empty());
    assert_eq!(std::fs::read_to_string(&broken).unwrap(), broken_src);

    // `--check` outside `fmt` is rejected.
    let res = Command::new(sting_bin())
        .args(["--check"])
        .arg(&clean)
        .output()
        .expect("run sting --check");
    assert_eq!(res.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(stderr.contains("fmt"), "{stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 5. Cranelift & freestanding explicit rejections
// ---------------------------------------------------------------------------

#[cfg(feature = "cranelift")]
#[test]
fn v1_tools_rejected_by_cranelift() {
    let cases = [
        ("cl_println", "fn main() -> i32 { return println(\"hi\"); }"),
        (
            "cl_buf_set",
            "fn main() -> i32 { let b: Buf = buf_new(4); return buf_set(b, 0, 1); }",
        ),
        (
            "cl_buf_clear",
            "fn main() -> i32 { let b: Buf = buf_new(4); return buf_clear(b); }",
        ),
        (
            "cl_file_exists",
            "fn main() -> i32 { return file_exists(\"a.txt\"); }",
        ),
    ];
    for (tag, src) in cases {
        let err = compile_expect_err(tag, src, &["--backend=cranelift"]);
        assert!(err.contains("cranelift"), "{tag}: {err}");
    }
}

#[test]
fn v1_tools_rejected_by_freestanding() {
    let cases = [
        ("fs_println", "pub fn f() -> i32 { return println(\"hi\"); }\n"),
        (
            "fs_buf_set",
            "pub fn f() -> i32 { let b: Buf = buf_new(4); return buf_set(b, 0, 1); }\n",
        ),
        (
            "fs_file_exists",
            "pub fn f() -> i32 { return file_exists(\"a.txt\"); }\n",
        ),
    ];
    for (tag, src) in cases {
        let dir = work_dir(tag);
        let input = dir.join("lib.sting");
        let obj = dir.join("lib.obj");
        std::fs::write(&input, src).unwrap();
        let built = Command::new(sting_bin())
            .args(["obj", "--freestanding"])
            .arg(&input)
            .arg("-o")
            .arg(&obj)
            .output()
            .expect("run sting obj --freestanding");
        assert!(!built.status.success(), "{tag}: freestanding must reject");
        assert!(!obj.exists(), "{tag}: freestanding must not leave an object file");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
