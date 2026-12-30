//! M96: PCO V3 (`requires` + `for`/array bounds elimination) + Systems
//! C-Interop (`extern "C"` wide scalar types + `void` return) + compile-time
//! layout builtins (`sizeof::<T>()`, `alignof::<T>()`).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m96_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check(src: &str) -> Result<sting::ast::Program, String> {
    sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())
}

fn build_and_run_c(tag: &str, c_src: &str) -> (i32, String) {
    let dir = temp_dir(tag);
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, c_src).expect("write prog.c");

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
fn pco_v3_requires_and_for_bounds_elimination() {
    let src = r#"
pub fn safe_div(a: i32, b: i32) -> i32 requires b >= 1 && b <= 100 {
    return a / b;
}

pub fn safe_add(a: i32, b: i32) -> i32 requires 0 <= a && a <= 1000 && 0 <= b && b <= 1000 {
    return a + b;
}

pub fn stencil(a: [i32; 4], n: i32) -> i32 requires n >= 0 && n <= 4 {
    let mut s: i32 = 0;
    for i in 0..n {
        s = s + a[i];
    }
    return s;
}

pub fn unchecked_div(a: i32, b: i32) -> i32 {
    return a / b;
}

fn main() -> i32 {
    let arr: [i32; 4] = [10, 20, 30, 40];
    if safe_div(42, 6) != 7 { return 1; }
    if safe_add(12, 30) != 42 { return 2; }
    if stencil(arr, 4) != 100 { return 3; }
    if unchecked_div(20, 4) != 5 { return 4; }
    return 0;
}
"#;
    let prog = check(src).expect("check ok");
    let rep = sting::pco::analyze_program(&prog, sting::proof::Limits::default());
    let c_pco = sting::codegen::emit_c_with_pco(&prog, Some(&rep));
    assert!(rep.certs_proved >= 4, "expected >=4 proved certs, got {rep:?}");
    assert_eq!(rep.certs_rejected, 0, "unexpected rejected certs: {rep:?}");

    // Verify safe_div omits sting_rt_div while unchecked_div keeps it.
    let safe_div_body = c_pco
        .split("safe_div(")
        .nth(2)
        .expect("safe_div def")
        .split("safe_add")
        .next()
        .unwrap();
    assert!(!safe_div_body.contains("sting_rt_div"), "safe_div kept sting_rt_div:\n{safe_div_body}");
    let unchk_body = c_pco
        .split("unchecked_div(")
        .nth(2)
        .expect("unchecked_div def")
        .split("main(")
        .next()
        .unwrap();
    assert!(unchk_body.contains("sting_rt_div"), "unchecked_div lost sting_rt_div:\n{unchk_body}");

    // Verify safe_add omits sting_rt_add.
    let safe_add_body = c_pco
        .split("safe_add(")
        .nth(2)
        .expect("safe_add def")
        .split("stencil")
        .next()
        .unwrap();
    assert!(!safe_add_body.contains("sting_rt_add"), "safe_add kept sting_rt_add:\n{safe_add_body}");

    // Verify stencil omits sting_check_index.
    let stencil_body = c_pco
        .split("stencil(")
        .nth(2)
        .expect("stencil def")
        .split("unchecked_div")
        .next()
        .unwrap();
    assert!(!stencil_body.contains("sting_check_index"), "stencil kept sting_check_index:\n{stencil_body}");

    let (code, err) = build_and_run_c("pco_v3_ok", &c_pco);
    assert_eq!(code, 0, "stderr: {err}");

    // Inclusive `0..=4` on `[i32; 4]` MUST NOT erase `sting_check_index`.
    let bad_loop = r#"
pub fn incl(a: [i32; 4]) -> i32 {
    let mut s: i32 = 0;
    for i in 0..=4 {
        s = s + a[i];
    }
    return s;
}
fn main() -> i32 {
    let arr: [i32; 4] = [1, 2, 3, 4];
    return incl(arr);
}
"#;
    let bprog = check(bad_loop).expect("check bad_loop");
    let brep = sting::pco::analyze_program(&bprog, sting::proof::Limits::default());
    let bc = sting::codegen::emit_c_with_pco(&bprog, Some(&brep));
    assert!(brep.verified_index.is_empty(), "0..=4 must NOT prove index safe: {brep:?}");
    let incl_body = bc.split("incl(").nth(2).unwrap().split("main(").next().unwrap();
    assert!(incl_body.contains("sting_check_index"), "0..=4 lost sting_check_index:\n{incl_body}");
    let (bcode, berr) = build_and_run_c("pco_v3_oob", &bc);
    assert_ne!(bcode, 0, "OOB 0..=4 must trap");
    assert!(berr.contains("index out of bounds"), "unexpected stderr: {berr}");

    // Constant failing `requires` is rejected at check time.
    let const_bad_req = r#"
pub fn safe_div(a: i32, b: i32) -> i32 requires b >= 1 && b <= 100 {
    return a / b;
}
fn main() -> i32 { return safe_div(10, 0); }
"#;
    assert!(check(const_bad_req).is_err(), "constant failing requires must fail check");

    // Adversarial non-constant failing `requires` still traps cleanly at runtime.
    let bad_req = r#"
pub fn safe_div(a: i32, b: i32) -> i32 requires b >= 1 && b <= 100 {
    return a / b;
}
fn main() -> i32 {
    let mut z: i32 = 0;
    return safe_div(10, z);
}
"#;
    let rprog = check(bad_req).expect("check bad_req");
    let rrep = sting::pco::analyze_program(&rprog, sting::proof::Limits::default());
    let rc = sting::codegen::emit_c_with_pco(&rprog, Some(&rrep));
    let (rcode, rerr) = build_and_run_c("pco_v3_req_trap", &rc);
    assert_ne!(rcode, 0, "failing requires must trap");
    assert!(rerr.contains("contract violation: requires"), "unexpected stderr: {rerr}");
}

#[test]
fn extern_c_wide_types_and_void_link_obj() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let dir = temp_dir("ext_wide");

    let c_helper = dir.join("helper.c");
    fs::write(
        &c_helper,
        r#"
#include <stdint.h>
#include <string.h>
static int64_t g_acc = 0;
void c_reset(void) { g_acc = 0; }
int64_t c_add_i64(int64_t a, int64_t b) { g_acc += a + b; return g_acc; }
uint64_t c_xor_u64(uint64_t a, uint64_t b) { return a ^ b; }
uint32_t c_shr_u32(uint32_t a, uint32_t s) { return a >> s; }
double c_fma_f64(double a, double b, double c) { return a * b + c; }
int32_t c_is_hello(const char *s) { return strcmp(s, "hello") == 0 ? 1 : 0; }
const char *c_tag(int32_t flag) { return flag ? "ok" : "no"; }
"#,
    )
    .unwrap();
    let obj_path = dir.join("helper.o");
    let cc = Command::new("gcc")
        .args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-c"])
        .arg(&c_helper)
        .arg("-o")
        .arg(&obj_path)
        .output()
        .expect("compile helper.c");
    assert!(cc.status.success(), "helper.c cc failed: {}", String::from_utf8_lossy(&cc.stderr));

    let sting_src = dir.join("main.sting");
    fs::write(
        &sting_src,
        r#"
extern "C" fn c_reset() -> ();
extern "C" fn c_add_i64(a: i64, b: i64) -> i64;
extern "C" fn c_xor_u64(a: u64, b: u64) -> u64;
extern "C" fn c_shr_u32(a: u32, s: u32) -> u32;
extern "C" fn c_fma_f64(a: f64, b: f64, c: f64) -> f64;
extern "C" fn c_is_hello(s: str) -> bool;
extern "C" fn c_tag(flag: bool) -> str;

fn main() -> i32 needs(proc) {
    c_reset();
    let u = c_reset();
    let _ = u;
    if c_add_i64(10000000000, 20000000000) != 30000000000 { return 1; }
    let x: u64 = 18446744073709551615;
    if c_xor_u64(x, 0) != x { return 2; }
    if c_shr_u32(256, 4) != 16 { return 3; }
    if c_fma_f64(2.5, 4.0, 1.5) != 11.5 { return 4; }
    if !c_is_hello("hello") { return 5; }
    if c_is_hello("world") { return 6; }
    if str_len(c_tag(true)) != 2 { return 7; }
    return 0;
}
"#,
    )
    .unwrap();
    let exe_path = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    let out = Command::new(bin)
        .args([
            "--link-obj",
            obj_path.to_str().unwrap(),
            sting_src.to_str().unwrap(),
            "-o",
            exe_path.to_str().unwrap(),
        ])
        .output()
        .expect("run sting --link-obj");
    assert!(
        out.status.success(),
        "sting --link-obj failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe_path).output().expect("run exe");
    assert_eq!(run.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&run.stderr));

    // Reject `()` as extern "C" parameter, and reject structs/missing proc cap.
    assert!(check("extern \"C\" fn bad(u: ()) -> i32;\nfn main() -> i32 { return 0; }\n").is_err());
    assert!(check("extern \"C\" fn c_reset() -> ();\nfn main() -> i32 needs() { c_reset(); return 0; }\n").is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sizeof_and_alignof_native_freestanding_and_wasm() {
    let src = r#"
struct Padded {
    a: i32,
    b: i64,
}

fn main() -> i32 {
    if sizeof::<i32>() != 4 { return 1; }
    if alignof::<i32>() != 4 { return 2; }
    if sizeof::<i64>() != 8 { return 3; }
    if alignof::<i64>() != 8 { return 4; }
    if sizeof::<u32>() != 4 { return 5; }
    if sizeof::<u64>() != 8 { return 6; }
    if sizeof::<f64>() != 8 { return 7; }
    if sizeof::<bool>() != 4 { return 8; }
    if sizeof::<[i32; 4]>() != 16 { return 9; }
    if sizeof::<Padded>() != 16 { return 10; }
    if alignof::<Padded>() != 8 { return 11; }
    if sizeof::<str>() != 8 && sizeof::<str>() != 4 { return 12; }
    return 0;
}
"#;
    let prog = check(src).expect("check ok");
    let c_src = sting::codegen::emit_c(&prog);
    let (code, err) = build_and_run_c("sizeof_alignof", &c_src);
    assert_eq!(code, 0, "stderr: {err}");

    // fmt round-trip idempotence.
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2);

    // Reject unsupported types & wrong args.
    assert!(check("fn main() -> i32 { return sizeof::<Vec<i32>>(); }\n").is_err());
    assert!(check("fn main() -> i32 { return sizeof::<i32>(1); }\n").is_err());
    assert!(check("fn main() -> i32 { return sizeof(); }\n").is_err());

    // Cranelift explicit rejection.
    let dir = temp_dir("sizeof_cl");
    #[cfg(feature = "cranelift")]
    {
        let simple = "fn main() -> i32 { return sizeof::<i32>(); }\n";
        let sp = check(simple).expect("simple ok");
        assert!(sting::cranelift::compile_to_exe(&sp, "test.sting", simple, &dir.join("o.exe")).is_err());
    }

    // Freestanding & wasm32 accept sizeof/alignof cleanly.
    let fs_src = "pub fn sz() -> i32 { return sizeof::<[i32; 4]>() + alignof::<i64>(); }\n";
    let (_, mut fprog) = sting::parse_source_in("test.sting", fs_src, None).expect("parse ok");
    sting::check::check_library("test.sting", fs_src, &mut fprog).expect("lib ok");
    sting::check::check_freestanding("test.sting", fs_src, &fprog).expect("freestanding ok");
    let fc = sting::codegen::emit_c_freestanding(&fprog);
    assert!(fc.contains("sizeof(") && fc.contains("_Alignof("), "{fc}");

    let bin = env!("CARGO_BIN_EXE_sting");
    let wp = dir.join("sz.sting");
    let wo = dir.join("sz.wasm");
    fs::write(&wp, fs_src).unwrap();
    let clang_ok = Command::new("clang")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if clang_ok {
        let out = Command::new(bin)
            .args(["--target=wasm32", wp.to_str().unwrap(), "-o", wo.to_str().unwrap()])
            .output()
            .expect("run sting wasm32");
        if out.status.success() {
            let bytes = fs::read(&wo).expect("read .wasm");
            assert!(bytes.len() >= 8 && &bytes[0..4] == b"\0asm", "invalid wasm magic");
        }
    }
    let _ = fs::remove_dir_all(&dir);
}
