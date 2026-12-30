//! M107: Real-world ergonomics (pure `needs()` `wire` methods, `Result::unwrap_err()`,
//! `&mut [T; N]` element read/write/compound-assign), bare-metal freestanding
//! `#[repr(C, align(16))]` + `memory_fence()` + MMIO object (`nm -u` + C harness),
//! and bounded thread-safe loopback TCP sockets (`Capability::Net`).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m107_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check(src: &str) -> Result<sting::ast::Program, String> {
    sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())
}

fn build_and_run(tag: &str, src: &str, san: bool) -> (i32, String) {
    let dir = temp_dir(tag);
    let prog = sting::check_source_in("test.sting", src, Some(&dir)).expect("check failed");
    let c_src = sting::codegen::emit_c(&prog);
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, &c_src).expect("write prog.c");

    let mut gcc = Command::new("gcc");
    gcc.args([
        "-std=c11",
        "-O2",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-Wno-unused-function",
    ]);
    if cfg!(unix) && c_src.lines().any(|l| l == "#include <pthread.h>") {
        gcc.arg("-pthread");
    }
    if san && cfg!(unix) {
        gcc.args(["-fsanitize=address,undefined"]);
    }
    gcc.arg(&c_path).arg("-o").arg(&bin_path);
    let out = gcc.output().expect("run gcc");
    assert!(
        out.status.success(),
        "gcc failed for {tag}:\n{}\n--- C ---\n{c_src}",
        String::from_utf8_lossy(&out.stderr)
    );

    let run = Command::new(&bin_path).output().expect("run binary");
    let code = run.status.code().unwrap_or(-1);
    let err = String::from_utf8_lossy(&run.stderr).to_string();
    let _ = fs::remove_dir_all(&dir);
    (code, err)
}

#[test]
fn wire_is_pure_and_unwrap_err_and_ref_array_index() {
    let src = r#"
wire Pkt {
    magic: u16le = 0xCAFE,
    len: u16le where <= 64,
}

fn pure_wire_roundtrip() -> i32 needs() {
    if Pkt::wire_size() != 4 { return 1; }
    let b: Buf = buf_new(16);
    let p: Pkt = Pkt { magic: 0xCAFE, len: 12 };
    let e_res: Result<(), i32> = p.encode(b);
    if !e_res.is_ok() { b.free(); return 2; }
    let d: Pkt = Pkt::decode(b, 0).unwrap();
    if d.len != 12 { b.free(); return 3; }

    // Bad magic -> Err -> unwrap_err()!
    let bad: Buf = buf_new(16);
    if bad.push(0) != 0 { b.free(); bad.free(); return 4; }
    if bad.push(0) != 0 { b.free(); bad.free(); return 5; }
    if bad.push(1) != 0 { b.free(); bad.free(); return 6; }
    if bad.push(0) != 0 { b.free(); bad.free(); return 7; }
    let err_code: i32 = Pkt::decode(bad, 0).unwrap_err();
    if err_code == 0 { b.free(); bad.free(); return 8; }
    b.free();
    bad.free();
    return 0;
}

fn mutate_arr(a: &mut [u32; 5], idx: i32, delta: u32) needs() {
    a[idx] = delta;
    a[0] += a[idx];
}

fn read_arr(a: &[u32; 5], idx: i32) -> u32 needs() {
    return a[idx];
}

fn main() -> i32 needs() {
    let rw: i32 = pure_wire_roundtrip();
    if rw != 0 { return rw; }

    let mut arr: [u32; 5] = [10, 20, 30, 40, 50];
    mutate_arr(&mut arr, 2, 7);
    if read_arr(&arr, 2) != 7 { return 11; }
    if read_arr(&arr, 0) != 17 { return 12; }
    return 0;
}
"#;
    let (code, err) = build_and_run("wire_unwrap_refarr", src, true);
    assert_eq!(code, 0, "stderr: {err}");

    // `unwrap_err` on `Ok` must trap cleanly.
    let (tcode, terr) = build_and_run(
        "unwrap_err_trap",
        "fn main() -> i32 { let r: Result<i32, i32> = Result::Ok(5); return r.unwrap_err(); }\n",
        false,
    );
    assert_ne!(tcode, 0);
    assert!(terr.contains("error: called unwrap_err on Ok"), "got: {terr:?}");

    // Write through shared `&[u32; 5]` must be rejected.
    assert!(
        check("fn f(a: &[u32; 5]) { a[0] = 1; }\nfn main() -> i32 { return 0; }\n").is_err()
    );
}

#[test]
fn freestanding_bare_metal_driver_nm_and_c_harness() {
    let driver_src = r#"
const MAGIC: u32 = 0xCAFEBABE;

#[repr(C, align(16))]
copy struct Regs {
    ctrl: u32,
    status: u32,
    data: u64,
}

pub fn regs_size() -> i32 {
    return sizeof::<Regs>();
}

pub fn regs_align() -> i32 {
    return alignof::<Regs>();
}

pub fn mmio_write_and_fence(base: u64) -> u32 {
    unsafe {
        volatile_write_u32(base, MAGIC);
        memory_fence();
    }
    return unsafe {
        volatile_read_u32(base)
    };
}
"#;
    let dir = temp_dir("bare_metal");
    let d_path = dir.join("driver.sting");
    let o_path = dir.join("driver.o");
    fs::write(&d_path, driver_src).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_sting"))
        .args([
            "obj",
            "--freestanding",
            d_path.to_str().unwrap(),
            "-o",
            o_path.to_str().unwrap(),
        ])
        .output()
        .expect("run sting obj --freestanding");
    assert!(
        out.status.success(),
        "sting obj --freestanding failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Check zero undefined libc symbols via `nm -u` on Unix.
    if cfg!(unix) {
        let nm = Command::new("nm").args(["-u", o_path.to_str().unwrap()]).output();
        if let Ok(nm_out) = nm {
            if nm_out.status.success() {
                let syms = String::from_utf8_lossy(&nm_out.stdout);
                for bad in ["printf", "fprintf", "malloc", "free", "exit", "abort", "pthread"] {
                    assert!(
                        !syms.contains(bad),
                        "freestanding object unexpectedly references `{bad}`:\n{syms}"
                    );
                }
            }
        }
    }

    // Link against a tiny C harness and execute.
    let harness_c = r#"
#include <stdint.h>
#include <stdio.h>
extern int32_t sting_regs_size(void);
extern int32_t sting_regs_align(void);
extern uint32_t sting_mmio_write_and_fence(uint64_t base);
int main(void) {
    if (sting_regs_size() != 16) return 1;
    if (sting_regs_align() != 16) return 2;
    uint32_t cell = 0;
    uint32_t got = sting_mmio_write_and_fence((uint64_t)(uintptr_t)&cell);
    if (got != 0xCAFEBABEu || cell != 0xCAFEBABEu) return 3;
    return 0;
}
"#;
    let hc_path = dir.join("harness.c");
    let bin_path = dir.join(if cfg!(windows) { "harness.exe" } else { "harness" });
    fs::write(&hc_path, harness_c).unwrap();
    let cc = Command::new("gcc")
        .args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror"])
        .arg(&hc_path)
        .arg(&o_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("link harness");
    assert!(
        cc.status.success(),
        "harness link failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    let run = Command::new(&bin_path).output().expect("run harness");
    assert_eq!(run.status.code(), Some(0), "harness stderr: {}", String::from_utf8_lossy(&run.stderr));

    // Reject `memory_fence()` outside `unsafe`.
    assert!(
        check("fn main() -> i32 needs(proc) { memory_fence(); return 0; }\n").is_err()
    );
    // Reject `memory_fence()` without `needs(proc)`.
    assert!(
        check("fn main() -> i32 needs() { unsafe { memory_fence(); } return 0; }\n").is_err()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tcp_loopback_spawn_roundtrip_and_capabilities() {
    // Reject without `Capability::Net`.
    assert!(
        check("fn main() -> i32 needs() { let _r: Result<i32, i32> = tcp_listen(0); return 0; }\n")
            .is_err()
    );

    let src = r#"
fn server_worker(listener: i32, sbuf: Buf) -> i32 needs(net, concurrency) {
    let conn: i32 = tcp_accept(listener).unwrap();
    if !tcp_set_timeout_ms(conn, 3000).is_ok() {
        tcp_close(conn);
        return 1;
    }
    let n: i32 = tcp_read(conn, sbuf, 128).unwrap();
    if n != 5 {
        tcp_close(conn);
        return 100 + n;
    }
    if buf_get(sbuf, 0) != 104 || buf_get(sbuf, 4) != 111 {
        tcp_close(conn);
        return 2;
    }
    let w: i32 = tcp_write(conn, sbuf, 0, n).unwrap();
    tcp_close(conn);
    if w != 5 { return 3; }
    return 0;
}

fn main() -> i32 needs(net, concurrency) {
    let listener: i32 = tcp_listen(0).unwrap();
    let port: i32 = tcp_local_port(listener);
    if port <= 0 || port > 65535 {
        tcp_close(listener);
        return 10;
    }

    let sbuf: Buf = buf_new(256);
    let tx: Buf = buf_new(64);
    let rx: Buf = buf_new(64);
    // "hello"
    if tx.push(104) != 0 { return 11; }
    if tx.push(101) != 0 { return 12; }
    if tx.push(108) != 0 { return 13; }
    if tx.push(108) != 0 { return 14; }
    if tx.push(111) != 0 { return 15; }

    let h = spawn server_worker(listener, sbuf);

    let client: i32 = tcp_connect("127.0.0.1", port).unwrap();
    if !tcp_set_timeout_ms(client, 3000).is_ok() { return 15; }
    let sent: i32 = tcp_write(client, tx, 0, 5).unwrap();
    if sent != 5 { return 16; }
    let got: i32 = tcp_read(client, rx, 64).unwrap();
    if got != 5 { return 17; }
    if buf_get(rx, 0) != 104 || buf_get(rx, 1) != 101 || buf_get(rx, 4) != 111 { return 18; }
    let eof: i32 = tcp_read(client, rx, 64).unwrap();
    if eof != 0 { return 19; }
    tcp_close(client);
    // Double-close must be idempotent.
    tcp_close(client);

    let sres: i32 = join(h);
    tcp_close(listener);
    if sres != 0 { return sres; }

    // Invalid handle returns Err / -1.
    if tcp_local_port(99) != -1 { return 20; }
    if !tcp_accept(99).is_err() { return 21; }

    sbuf.free();
    tx.free();
    rx.free();
    return 0;
}
"#;
    let (code, err) = build_and_run("tcp_loopback", src, true);
    assert_eq!(code, 0, "stderr: {err}");
}
