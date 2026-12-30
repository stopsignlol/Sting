//! M105: Borrow Checker D3 (`*r = expr` / `*r += expr` deref assignment +
//! disjoint struct-field `&mut` borrows) and explicit `unsafe { ... }` blocks
//! with volatile MMIO intrinsics (`Capability::Proc`, `--freestanding`).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m105_{tag}_{pid}_{n}"));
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
fn deref_assign_and_compound_and_disjoint_fields() {
    let src = r#"
copy struct Pair {
    x: i32,
    y: i32,
}

copy struct Outer {
    a: Pair,
    b: Pair,
}

fn swap(a: &mut i32, b: &mut i32) {
    let tmp: i32 = *a;
    *a = *b;
    *b = tmp;
}

fn bump(r: &mut i32, d: i32) {
    *r += d;
    *r *= 2;
}

fn bump_f(r: &mut f64, d: f64) {
    *r += d;
}

fn main() -> i32 {
    let mut p: Pair = Pair { x: 10, y: 20 };
    swap(&mut p.x, &mut p.y);
    if p.x != 20 || p.y != 10 { return 1; }

    bump(&mut p.x, 5);
    if p.x != 50 { return 2; }
    if p.y != 10 { return 3; }

    // Coexisting local disjoint `&mut` borrows + writes + deref reads.
    let rx: &mut i32 = &mut p.x;
    let ry: &mut i32 = &mut p.y;
    *rx = 7;
    *ry = 3;
    if *rx + *ry != 10 { return 4; }

    // Nested disjoint struct fields.
    let mut o: Outer = Outer {
        a: Pair { x: 1, y: 2 },
        b: Pair { x: 3, y: 4 },
    };
    swap(&mut o.a.x, &mut o.b.y);
    if o.a.x != 4 || o.b.y != 1 { return 5; }

    // Disjoint field write & read while another field is mutably borrowed.
    let mut q: Pair = Pair { x: 11, y: 22 };
    let qx: &mut i32 = &mut q.x;
    q.y = 33;
    if q.y != 33 { return 6; }
    *qx = 44;
    if *qx != 44 { return 7; }

    let mut fv: f64 = 1.5;
    bump_f(&mut fv, 2.5);
    if fv != 4.0 { return 8; }

    return 0;
}
"#;
    let (code, err) = build_and_run("borrow_d3", src);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn borrow_d3_aliasing_and_deref_errors_rejected() {
    // `*r = expr` on shared `&T`, non-ref, non-Copy `T`.
    assert!(check("fn f(r: &i32) { *r = 1; }\nfn main() -> i32 { return 0; }\n").is_err());
    assert!(check("fn f(x: i32) { *x = 1; }\nfn main() -> i32 { return 0; }\n").is_err());
    assert!(
        check("fn f(s: &mut String) { *s = String::from(\"a\"); }\nfn main() -> i32 { return 0; }\n")
            .is_err()
    );
    assert!(check("fn f(r: &mut i32) { *r = true; }\nfn main() -> i32 { return 0; }\n").is_err());

    // Overlapping `&mut` same field.
    assert!(
        check(
            "copy struct P { x: i32, y: i32 }\nfn sw(a: &mut i32, b: &mut i32) { let t: i32 = *a; *a = *b; *b = t; }\nfn main() -> i32 { let mut p: P = P { x: 1, y: 2 }; sw(&mut p.x, &mut p.x); return 0; }\n"
        )
        .is_err()
    );
    // Whole-struct `&` + field `&mut`.
    assert!(
        check(
            "copy struct P { x: i32, y: i32 }\nfn tk(a: &P, b: &mut i32) { *b = a.x; }\nfn main() -> i32 { let mut p: P = P { x: 1, y: 2 }; tk(&p, &mut p.x); return 0; }\n"
        )
        .is_err()
    );
    // Whole-struct `&mut` + field `&mut`.
    assert!(
        check(
            "copy struct P { x: i32, y: i32 }\nfn tk(a: &mut P, b: &mut i32) { *b = a.x; }\nfn main() -> i32 { let mut p: P = P { x: 1, y: 2 }; tk(&mut p, &mut p.x); return 0; }\n"
        )
        .is_err()
    );
    // Shared + mutable on same field.
    assert!(
        check(
            "copy struct P { x: i32, y: i32 }\nfn tk(a: &i32, b: &mut i32) { *b = *a; }\nfn main() -> i32 { let mut p: P = P { x: 1, y: 2 }; tk(&p.x, &mut p.x); return 0; }\n"
        )
        .is_err()
    );
    // Local overlapping borrow + direct mutation of borrowed field.
    assert!(
        check(
            "copy struct P { x: i32, y: i32 }\nfn main() -> i32 { let mut p: P = P { x: 1, y: 2 }; let rx: &mut i32 = &mut p.x; p.x = 5; *rx = 6; return 0; }\n"
        )
        .is_err()
    );
}

#[test]
fn unsafe_volatile_mmio_round_trip() {
    let src = r#"
fn main() -> i32 needs(proc) {
    let mut cell32: u32 = 11;
    let mut cell64: u64 = 100;

    let v32: u32 = unsafe {
        let a32: u64 = addr_of_mut_u32(&mut cell32);
        volatile_write_u32(a32, 0x12345678);
        volatile_read_u32(a32)
    };
    if v32 != 0x12345678 { return 1; }
    if cell32 != 0x12345678 { return 2; }

    let b0: u32 = unsafe {
        let a32: u64 = addr_of_mut_u32(&mut cell32);
        volatile_write_u8(a32, 0xAB);
        volatile_read_u8(a32)
    };
    if b0 != 0xAB { return 3; }

    unsafe {
        let a64: u64 = addr_of_mut_u64(&mut cell64);
        volatile_write_u64(a64, 9876543210123);
    }
    let v64: u64 = unsafe {
        let a64: u64 = addr_of_mut_u64(&mut cell64);
        volatile_read_u64(a64)
    };
    if v64 != 9876543210123 { return 4; }
    if cell64 != 9876543210123 { return 5; }

    return 0;
}
"#;
    let (code, err) = build_and_run("unsafe_mmio", src);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn unsafe_mmio_rejections_and_capabilities() {
    // Outside `unsafe` block must fail with hint.
    let err = check(
        "fn main() -> i32 needs(proc) { let mut x: u32 = 0; let _a: u64 = addr_of_mut_u32(&mut x); return 0; }\n",
    )
    .expect_err("addr_of_mut_u32 outside unsafe must fail");
    assert!(
        err.contains("unsafe") && err.contains("wrap volatile MMIO"),
        "unexpected error: {err}"
    );
    let err2 = check(
        "fn main() -> i32 needs(proc) { volatile_write_u32(4096, 1); return 0; }\n",
    )
    .expect_err("volatile_write_u32 outside unsafe must fail");
    assert!(
        err2.contains("unsafe") && err2.contains("wrap volatile MMIO"),
        "unexpected error: {err2}"
    );

    // Missing `needs(proc)` capability under M91.
    let cap_err = check(
        "fn main() -> i32 needs() { let mut x: u32 = 0; unsafe { let a: u64 = addr_of_mut_u32(&mut x); volatile_write_u32(a, 1); } return 0; }\n",
    )
    .expect_err("missing proc capability must fail");
    assert!(cap_err.contains("proc"), "unexpected cap error: {cap_err}");
}

#[test]
fn unsafe_mmio_freestanding_obj_and_fmt_and_cranelift() {
    let fsrc = r#"
pub fn mmio_poke(addr: u64, val: u32) -> u32 {
    unsafe {
        volatile_write_u32(addr, val);
    }
    return unsafe {
        volatile_read_u32(addr)
    };
}
"#;
    let (_, mut prog) = sting::parse_source_in("kernel.sting", fsrc, None).expect("parse ok");
    sting::check::check_library("kernel.sting", fsrc, &mut prog).expect("check_library ok");
    sting::check::check_freestanding("kernel.sting", fsrc, &prog).expect("freestanding ok");
    let c_free = sting::codegen::emit_c_freestanding(&prog);
    assert!(c_free.contains("volatile uint32_t *"), "expected volatile cast:\n{c_free}");
    assert!(!c_free.contains("#include <stdio.h>"));

    let dir = temp_dir("free_mmio");
    let src_path = dir.join("kernel.sting");
    let obj_path = dir.join("kernel.o");
    fs::write(&src_path, fsrc).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sting"))
        .args([
            "obj",
            "--freestanding",
            src_path.to_str().unwrap(),
            "-o",
            obj_path.to_str().unwrap(),
        ])
        .output()
        .expect("run sting obj --freestanding");
    assert!(
        out.status.success(),
        "sting obj --freestanding failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(obj_path.exists());

    // `fmt` round-trip for `*r = expr`, `*r += expr`, and `unsafe { ... }`.
    let fmt_src = "fn f(r: &mut i32) { *r = 1; *r += 2; }\nfn g(a: u64) -> u32 needs(proc) { return unsafe { volatile_read_u32(a) }; }\n";
    let formatted = sting::fmt::format_source("t.sting", fmt_src, None).expect("fmt ok");
    assert!(formatted.contains("*r = 1;"), "fmt lost deref assign:\n{formatted}");
    assert!(formatted.contains("*r += 2;"), "fmt lost deref compound:\n{formatted}");
    assert!(formatted.contains("unsafe {"), "fmt lost unsafe block:\n{formatted}");
    let formatted2 = sting::fmt::format_source("t.sting", &formatted, None).expect("fmt idempotent");
    assert_eq!(formatted, formatted2);

    // Explicit Cranelift rejection.
    #[cfg(feature = "cranelift")]
    {
        let u_src = "fn main() -> i32 needs(proc) { unsafe { volatile_write_u32(4096, 1); } return 0; }\n";
        let u_prog = check(u_src).expect("check ok");
        let cl_err = sting::cranelift::compile_to_exe(&u_prog, "t.sting", u_src, &dir.join("u.exe"))
            .expect_err("cranelift must reject unsafe")
            .to_string();
        assert!(cl_err.contains("unsafe") || cl_err.contains("volatile"), "unexpected: {cl_err}");
    }

    let _ = fs::remove_dir_all(&dir);
}
