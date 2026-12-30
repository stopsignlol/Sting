//! Bounded `Buf` byte buffers on the C backend. Cranelift rejects them.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m35-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn write_src(name: &str, src: &str) -> PathBuf {
    let p = tmp_name("src", name).with_extension("sting");
    std::fs::write(&p, src).unwrap();
    p
}

fn compile_backend(src: &Path, out: &Path, backend: Option<&str>) -> std::process::Output {
    let mut cmd = Command::new(sting_bin());
    if let Some(b) = backend {
        cmd.arg(format!("--backend={b}"));
    }
    cmd.arg(src).arg("-o").arg(out).output().expect("run sting")
}

fn compile_ok(src: &Path, out: &Path) {
    let output = compile_backend(src, out, None);
    assert!(
        output.status.success(),
        "sting failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn run_code(out: &Path) -> (Option<i32>, String, String) {
    let run = Command::new(out).output().expect("run compiled exe");
    (
        run.status.code(),
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    )
}

#[test]
fn buf_new_push_get_len_and_bounds_codes() {
    let src = write_src(
        "buf_ops",
        r#"fn main() -> i32 {
    let b: Buf = buf_new(3);
    if buf_len(b) != 0 { return 90; }
    if buf_push(b, 0) != 0 { return 91; }
    if buf_push(b, 255) != 0 { return 92; }
    if buf_push(b, 65) != 0 { return 93; }
    if buf_len(b) != 3 { return 94; }
    if buf_get(b, 0) != 0 { return 95; }
    if buf_get(b, 1) != 255 { return 96; }
    if buf_get(b, 2) != 65 { return 97; }
    if buf_get(b, -1) != -3 { return 98; }
    if buf_get(b, 3) != -3 { return 99; }
    if buf_push(b, 1) != -2 { return 100; }
    if buf_push(b, 256) != -1 { return 101; }
    if buf_push(b, -1) != -1 { return 102; }
    if buf_free(b) != 0 { return 103; }
    if buf_len(b) != -1 { return 104; }
    if buf_free(b) != -1 { return 105; }
    if buf_push(b, 1) != -1 { return 106; }
    return 42;
}
"#,
    );
    let out = tmp_name("exe", "buf_ops").with_extension("exe");
    compile_ok(&src, &out);
    let (code, stdout, stderr) = run_code(&out);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, Some(42), "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");
}

#[test]
fn buf_copy_after_free_is_not_a_valid_handle() {
    let src = write_src(
        "buf_stale",
        r#"fn main() -> i32 {
    let a: Buf = buf_new(2);
    let copy: Buf = a;
    if buf_push(a, 7) != 0 { return 90; }
    if buf_free(a) != 0 { return 91; }
    if buf_len(copy) != -1 { return 92; }
    if buf_get(copy, 0) != -1 { return 93; }
    if buf_push(copy, 1) != -1 { return 94; }
    if buf_free(copy) != -1 { return 95; }
    return 43;
}
"#,
    );
    let out = tmp_name("exe", "buf_stale").with_extension("exe");
    compile_ok(&src, &out);
    let (code, _, stderr) = run_code(&out);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, Some(43), "stderr:\n{stderr}");
}

#[test]
fn buf_from_file_and_write_file_are_binary_safe() {
    let data: Vec<u8> = vec![0, 1, 255, 13, 10, 0, 127, 128, 65, 0];
    let inp = tmp_name("in", "binary").with_extension("bin");
    let outp = tmp_name("out", "binary").with_extension("bin");
    std::fs::write(&inp, &data).unwrap();
    let src = write_src(
        "buf_file",
        &format!(
            r#"fn main() -> i32 {{
    let b: Buf = buf_from_file("{}", {len});
    if buf_len(b) != {len} {{ return 90; }}
    if buf_get(b, 0) != 0 {{ return 91; }}
    if buf_get(b, 2) != 255 {{ return 92; }}
    if buf_get(b, 9) != 0 {{ return 93; }}
    if buf_write_file("{}", b) != 0 {{ return 94; }}
    if buf_free(b) != 0 {{ return 95; }}
    return 44;
}}
"#,
            sting_path(&inp),
            sting_path(&outp),
            len = data.len()
        ),
    );
    let out = tmp_name("exe", "buf_file").with_extension("exe");
    compile_ok(&src, &out);
    let (code, _, stderr) = run_code(&out);
    let actual = std::fs::read(&outp).unwrap_or_default();
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&inp);
    let _ = std::fs::remove_file(&outp);
    assert_eq!(code, Some(44), "stderr:\n{stderr}");
    assert_eq!(actual, data, "binary bytes must round-trip exactly");
}

#[test]
fn buf_from_file_errors_propagate_without_aborting() {
    let existing = tmp_name("in", "small").with_extension("bin");
    let missing = tmp_name("in", "does-not-exist").with_extension("bin");
    let outp = tmp_name("out", "never").with_extension("bin");
    std::fs::write(&existing, b"ABCD").unwrap();
    let src = write_src(
        "buf_errors",
        &format!(
            r#"fn main() -> i32 {{
    let miss: Buf = buf_from_file("{}", 4);
    if buf_len(miss) != -1 {{ return 90; }}
    if buf_get(miss, 0) != -1 {{ return 91; }}
    if buf_push(miss, 1) != -1 {{ return 92; }}
    if buf_write_file("{}", miss) != -1 {{ return 93; }}
    if buf_free(miss) != -1 {{ return 94; }}
    let small: Buf = buf_from_file("{}", 2);
    if buf_len(small) != -2 {{ return 95; }}
    if buf_get(small, 0) != -2 {{ return 96; }}
    if buf_push(small, 65) != -2 {{ return 97; }}
    if buf_write_file("{}", small) != -2 {{ return 98; }}
    if buf_free(small) != -2 {{ return 99; }}
    let bad: Buf = buf_new(-1);
    if buf_len(bad) != -1 {{ return 100; }}
    if buf_push(bad, 1) != -1 {{ return 101; }}
    if buf_free(bad) != -1 {{ return 102; }}
    return 45;
}}
"#,
            sting_path(&missing),
            sting_path(&outp),
            sting_path(&existing),
            sting_path(&outp)
        ),
    );
    let out = tmp_name("exe", "buf_errors").with_extension("exe");
    compile_ok(&src, &out);
    let (code, stdout, stderr) = run_code(&out);
    let wrote = outp.exists();
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&existing);
    let _ = std::fs::remove_file(&outp);
    assert_eq!(code, Some(45), "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.is_empty(), "{stdout}");
    assert!(
        stderr.is_empty(),
        "fallible buffer errors must not print or exit:\n{stderr}"
    );
    assert!(!wrote, "failed write must not create an output file");
}

#[test]
fn buf_zero_limit_writes_empty_file_and_reads_empty_file() {
    let empty_in = tmp_name("in", "empty").with_extension("bin");
    let empty_out = tmp_name("out", "empty").with_extension("bin");
    std::fs::write(&empty_in, b"").unwrap();
    let src = write_src(
        "buf_empty",
        &format!(
            r#"fn main() -> i32 {{
    let a: Buf = buf_new(0);
    if buf_len(a) != 0 {{ return 90; }}
    if buf_push(a, 65) != -2 {{ return 91; }}
    if buf_write_file("{}", a) != 0 {{ return 92; }}
    let b: Buf = buf_from_file("{}", 0);
    if buf_len(b) != 0 {{ return 93; }}
    return 46;
}}
"#,
            sting_path(&empty_out),
            sting_path(&empty_in)
        ),
    );
    let out = tmp_name("exe", "buf_empty").with_extension("exe");
    compile_ok(&src, &out);
    let (code, _, stderr) = run_code(&out);
    let actual = std::fs::read(&empty_out).unwrap_or_default();
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&empty_in);
    let _ = std::fs::remove_file(&empty_out);
    assert_eq!(code, Some(46), "stderr:\n{stderr}");
    assert!(actual.is_empty());
}

#[test]
fn buf_slots_grow_and_stale_handles_stay_invalid_after_reuse() {
    let mut src_text = String::from("fn main() -> i32 {\n");
    for i in 0..300 {
        src_text.push_str(&format!("    let b{i}: Buf = buf_new(1);\n"));
    }
    src_text.push_str(
        r#"    if buf_len(b0) != 0 { return 90; }
    let full: Buf = buf_new(1);
    if buf_len(full) != 0 { return 91; }
    if buf_free(b7) != 0 { return 92; }
    let reused: Buf = buf_new(1);
    if buf_len(reused) != 0 { return 93; }
    if buf_len(b7) != -1 { return 94; }
    if buf_push(reused, 9) != 0 { return 95; }
    if buf_get(reused, 0) != 9 { return 96; }
    return 47;
}
"#,
    );
    let src = write_src("buf_slots", &src_text);
    let out = tmp_name("exe", "buf_slots").with_extension("exe");
    compile_ok(&src, &out);
    let (code, _, stderr) = run_code(&out);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, Some(47), "stderr:\n{stderr}");
}

#[test]
fn buf_large_file_roundtrip_and_limit_failure() {
    let n: usize = 70_000;
    let mut data = Vec::with_capacity(n);
    let mut x: u32 = 0x1234_5678;
    for _ in 0..n {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        data.push((x >> 24) as u8);
    }
    let sum: i64 = data.iter().map(|&b| i64::from(b)).sum();
    let inp = tmp_name("in", "large").with_extension("bin");
    let outp = tmp_name("out", "large").with_extension("bin");
    std::fs::write(&inp, &data).unwrap();
    let src = write_src(
        "buf_large",
        &format!(
            r#"fn main() -> i32 {{
    let b: Buf = buf_from_file("{}", {n});
    if buf_len(b) != {n} {{ return 90; }}
    let mut i: i32 = 0;
    let mut sum: i32 = 0;
    while i < {n} {{
        let v: i32 = buf_get(b, i);
        if v < 0 {{ return 91; }}
        sum = sum + v;
        i = i + 1;
    }}
    if sum != {sum} {{ return 92; }}
    if buf_write_file("{}", b) != 0 {{ return 93; }}
    let too_small: Buf = buf_from_file("{}", {short});
    if buf_len(too_small) != -2 {{ return 94; }}
    return 48;
}}
"#,
            sting_path(&inp),
            sting_path(&outp),
            sting_path(&inp),
            n = n,
            sum = sum,
            short = n - 1
        ),
    );
    let out = tmp_name("exe", "buf_large").with_extension("exe");
    compile_ok(&src, &out);
    let (code, _, stderr) = run_code(&out);
    let actual = std::fs::read(&outp).unwrap_or_default();
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&inp);
    let _ = std::fs::remove_file(&outp);
    assert_eq!(code, Some(48), "stderr:\n{stderr}");
    assert_eq!(actual.len(), data.len());
    assert_eq!(actual, data);
}

#[test]
fn buf_type_errors_are_sting_errors() {
    let src = write_src(
        "buf_type",
        "fn main() -> i32 { let b: Buf = buf_new(4); return b; }\n",
    );
    let out = tmp_name("exe", "buf_type").with_extension("exe");
    let output = compile_backend(&src, &out, None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("expected `i32`, found `Buf`"), "{stderr}");
    assert!(!out.exists());
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_rejects_buf_without_writing_an_exe() {
    let src = write_src(
        "buf_clif",
        "fn main() -> i32 { let b: Buf = buf_new(4); return buf_len(b); }\n",
    );
    let out = tmp_name("exe", "buf_clif").with_extension("exe");
    let output = compile_backend(&src, &out, Some("cranelift"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src);
    assert!(!output.status.success(), "cranelift must reject Buf");
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "{stderr}"
    );
    assert!(stderr.contains("bounded byte buffers"), "{stderr}");
    assert!(!out.exists());
}
