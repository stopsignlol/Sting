//! M101: Track 6 portable SIMD (`vec4i32` / `vec4f64`) + Track 5 optional
//! `cranelift` Cargo feature (`--no-default-features` slim C11-only core).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m101_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check(src: &str) -> Result<sting::ast::Program, String> {
    sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())
}

fn build_and_run(tag: &str, src: &str) -> (i32, String) {
    let dir = temp_dir(tag);
    let prog = sting::check_source_in("test.sting", src, Some(&dir)).expect("check failed");
    let c_src = sting::codegen::emit_c(&prog);
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, &c_src).expect("write prog.c");

    let gcc = Command::new("gcc")
        .args([
            "-std=c11",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-Wno-unused-function",
        ])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("run gcc");
    assert!(
        gcc.status.success(),
        "gcc failed for {tag}:\n{}\n--- C ---\n{c_src}",
        String::from_utf8_lossy(&gcc.stderr)
    );

    let run = Command::new(&bin_path).output().expect("run binary");
    let code = run.status.code().unwrap_or(-1);
    let err = String::from_utf8_lossy(&run.stderr).to_string();
    let _ = fs::remove_dir_all(&dir);
    (code, err)
}

#[test]
fn simd_vec4_ops_sizes_and_purity() {
    let src = r#"
fn compute_i(a: vec4i32, b: vec4i32) -> i32 needs() {
    let s: vec4i32 = a.add(b);
    let d: vec4i32 = a.sub(b);
    let p: vec4i32 = a.mul(b);
    if s.lane(0) != 11 { return 1; }
    if s.lane(3) != 44 { return 2; }
    if d.lane(0) != -9 { return 3; }
    if p.lane(2) != 90 { return 4; }
    if s.sum() != 110 { return 5; }
    if a.dot(b) != 300 { return 6; }
    // Copy reuse + chained rvalue method calls.
    if vec4i32::splat(3).add(a).sum() != 22 { return 7; }
    return 0;
}

fn compute_f(x: vec4f64, y: vec4f64) -> i32 needs() {
    let s: vec4f64 = x.add(y);
    let d: vec4f64 = s.sub(y);
    let p: vec4f64 = x.mul(y);
    let q: vec4f64 = p.div(y);
    if s.lane(0) != 3.5 { return 11; }
    if d.lane(1) != 2.0 { return 12; }
    if q.lane(2) != 3.0 { return 13; }
    if x.sum() != 10.0 { return 14; }
    if x.dot(y) != 10.0 { return 15; }
    if vec4f64::splat(2.5).mul(vec4f64::splat(2.0)).sum() != 20.0 { return 16; }
    return 0;
}

fn main() -> i32 needs() {
    if sizeof::<vec4i32>() != 16 { return 21; }
    if sizeof::<vec4f64>() != 32 { return 22; }
    let a: vec4i32 = vec4i32::new(1, 2, 3, 4);
    let b: vec4i32 = vec4i32::new(10, 20, 30, 40);
    let ri: i32 = compute_i(a, b);
    if ri != 0 { return ri; }
    // Confirm Copy semantics: a and b remain usable.
    if a.dot(b) != 300 { return 23; }
    let x: vec4f64 = vec4f64::new(1.0, 2.0, 3.0, 4.0);
    let y: vec4f64 = vec4f64::new(2.5, 1.5, 1.0, 0.375);
    let rf: i32 = compute_f(x, y);
    if rf != 0 { return rf; }
    return 0;
}
"#;
    let (code, err) = build_and_run("simd_ops", src);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn simd_lane_oob_traps() {
    for (tag, src) in [
        (
            "i32_neg",
            "fn main() -> i32 { let mut i: i32 = -1; let v: vec4i32 = vec4i32::new(1, 2, 3, 4); return v.lane(i); }\n",
        ),
        (
            "i32_hi",
            "fn main() -> i32 { let mut i: i32 = 4; let v: vec4i32 = vec4i32::new(1, 2, 3, 4); return v.lane(i); }\n",
        ),
        (
            "f64_hi",
            "fn main() -> i32 { let mut i: i32 = 4; let v: vec4f64 = vec4f64::splat(1.0); if v.lane(i) > 0.0 { return 1; } return 0; }\n",
        ),
    ] {
        let (code, err) = build_and_run(tag, src);
        assert_ne!(code, 0, "{tag} should trap");
        assert!(
            err.contains("error: index out of bounds"),
            "{tag} missing trap message, got: {err:?}"
        );
    }
}

#[test]
fn simd_type_errors_rejected() {
    assert!(check("fn f() -> vec4i32 { return vec4i32::new(1, 2, 3); }\n").is_err());
    assert!(check("fn f() -> vec4i32 { return vec4i32::splat(1.0); }\n").is_err());
    assert!(check("fn f(a: vec4i32, b: vec4i32) -> vec4i32 { return a.div(b); }\n").is_err());
    assert!(check("fn f(a: vec4f64) -> f64 { return a.lane(1.0); }\n").is_err());
}

#[test]
fn simd_freestanding_and_wasm32() {
    let src = r#"
pub fn dot_i(a: vec4i32, b: vec4i32) -> i32 {
    return a.dot(b);
}
pub fn dot_f(a: vec4f64, b: vec4f64) -> f64 {
    let s: vec4f64 = a.add(vec4f64::splat(1.0));
    return s.dot(b);
}
"#;
    let (_, mut prog) = sting::parse_source_in("test.sting", src, None).expect("parse ok");
    sting::check::check_library("test.sting", src, &mut prog).expect("check_library ok");
    sting::check::check_freestanding("test.sting", src, &prog).expect("freestanding ok");
    let c_free = sting::codegen::emit_c_freestanding(&prog);
    assert!(!c_free.contains("#include <stdio.h>"), "freestanding leaked stdio:\n{c_free}");
    assert!(!c_free.contains("#include <stdlib.h>"), "freestanding leaked stdlib:\n{c_free}");
    assert!(!c_free.contains("#include <string.h>"), "freestanding leaked string.h:\n{c_free}");
    assert!(c_free.contains("STING_FREESTANDING"), "expected STING_FREESTANDING guard");

    let dir = temp_dir("wasm_simd");
    let c_path = dir.join("free.c");
    let obj_path = dir.join("free.o");
    fs::write(&c_path, &c_free).unwrap();
    let gcc = Command::new("gcc")
        .args([
            "-std=c11",
            "-O2",
            "-c",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-Wno-unused-function",
        ])
        .arg(&c_path)
        .arg("-o")
        .arg(&obj_path)
        .output()
        .expect("run gcc -c");
    assert!(
        gcc.status.success(),
        "freestanding gcc failed:\n{}\n--- C ---\n{c_free}",
        String::from_utf8_lossy(&gcc.stderr)
    );

    let bin = env!("CARGO_BIN_EXE_sting");
    let s_path = dir.join("simd.sting");
    let wasm_path = dir.join("simd.wasm");
    fs::write(&s_path, src).unwrap();
    let clang_ok = Command::new("clang")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if clang_ok {
        let out = Command::new(bin)
            .args(["--target=wasm32", s_path.to_str().unwrap(), "-o", wasm_path.to_str().unwrap()])
            .output()
            .expect("run sting --target=wasm32");
        if out.status.success() {
            let bytes = fs::read(&wasm_path).expect("read .wasm");
            assert!(bytes.len() >= 8 && &bytes[0..4] == b"\0asm", "invalid wasm magic bytes");
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            eprintln!("note: host clang lacks wasm32 backend: {err}");
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn simd_cranelift_feature_behavior() {
    let dir = temp_dir("cl");
    let src = "fn main() -> i32 { let v: vec4i32 = vec4i32::splat(1); return v.sum(); }\n";
    let prog = check(src).expect("check ok");
    #[cfg(feature = "cranelift")]
    {
        let err = sting::cranelift::compile_to_exe(&prog, "test.sting", src, &dir.join("o.exe"))
            .expect_err("cranelift must reject vec4i32")
            .to_string();
        assert!(err.contains("vec4i32"), "unexpected error: {err}");
        let src_f = "fn main() -> i32 { if vec4f64::splat(1.0).sum() > 0.0 { return 1; } return 0; }\n";
        let prog_f = check(src_f).expect("check ok");
        let err_f = sting::cranelift::compile_to_exe(&prog_f, "test.sting", src_f, &dir.join("f.exe"))
            .expect_err("cranelift must reject vec4f64")
            .to_string();
        assert!(err_f.contains("vec4f64"), "unexpected error: {err_f}");
    }
    #[cfg(not(feature = "cranelift"))]
    {
        let err = sting::compile_source_in_opt_pco(
            "test.sting",
            src,
            &dir.join("o.exe"),
            None,
            None,
            sting::Backend::Cranelift,
            sting::OptLevel::Debug,
            false,
        )
        .expect_err("disabled cranelift must fail")
        .to_string();
        assert!(
            err.contains("cranelift backend not enabled in this build"),
            "unexpected error: {err}"
        );
        let _ = prog;
    }
    let _ = fs::remove_dir_all(&dir);
}
