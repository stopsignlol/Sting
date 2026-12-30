//! M108: First-class tuples `(T0, T1, ...)`, pure `needs()` integer/string
//! conversions, bounded `udp_*` datagrams sharing the tagged socket table,
//! and explicit rejections (bounds, arity, refs/slices, caps, freestanding, Cranelift).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m108_{tag}_{pid}_{n}"));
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
    if cfg!(unix) && c_src.contains("<pthread.h>") {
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
fn tuples_basic_eq_ref_and_auto_drop() {
    let src = r#"
fn divmod(a: i32, b: i32) -> (i32, i32) needs() {
    return (a / b, a % b);
}

fn sum_ref(p: &(i32, i32)) -> i32 needs() {
    return p.0 + p.1;
}

fn make_owned_pair(tag: str) -> (String, Vec<i32>) {
    let s: String = String::from(tag);
    let mut v: Vec<i32> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    return (s, v);
}

fn main() -> i32 {
    let (q, r) = divmod(17, 5);
    if q != 3 || r != 2 { return 1; }

    let (mut a, _): (i32, i32) = divmod(20, 6);
    a += 1;
    if a != 4 { return 2; }

    let p: (i32, i32) = divmod(11, 4);
    if p.0 != 2 || p.1 != 3 { return 3; }
    if sum_ref(&p) != 5 { return 4; }

    let p2: (i32, i32) = (2, 3);
    let p3: (i32, i32) = (2, 4);
    if !(p == p2) { return 5; }
    if !(p != p3) { return 6; }

    let n1: ((i32, i32), str) = ((1, 2), "hi");
    let n2: ((i32, i32), str) = ((1, 2), "hi");
    let n3: ((i32, i32), str) = ((1, 2), "no");
    if !(n1 == n2) { return 7; }
    if !(n1 != n3) { return 8; }

    // 100-iteration auto-Drop check for both named and wildcard tuple bindings.
    let mut i: i32 = 0;
    while i < 100 {
        let (s, _) = make_owned_pair("drop_wildcard");
        if s.len() != 13 { return 9; }
        let (s2, v2) = make_owned_pair("drop_both");
        if s2.len() != 9 || v2.len() != 3 { return 10; }
        i += 1;
    }

    return 0;
}
"#;
    let san = cfg!(unix);
    let (code, err) = build_and_run("tuples", src, san);
    assert_eq!(code, 0, "tuples test failed ({code}): {err}");
    assert!(err.is_empty(), "unexpected stderr: {err}");

    // Formatter round-trip.
    let formatted = sting::fmt::format_source("test.sting", src, None).expect("fmt tuples");
    assert!(formatted.contains("-> (i32, i32)"), "formatted missing tuple ret: {formatted}");
    assert!(formatted.contains("let (q, r) = divmod(17, 5);"), "formatted missing LetTuple: {formatted}");
}

#[test]
fn tuple_rejections_and_cranelift() {
    assert!(check("fn main() -> i32 { let t = (1, 2); return t.2; }").is_err(), "OOB tuple index");
    assert!(check("fn main() -> i32 { let (a, b, c) = (1, 2); return a + b + c; }").is_err(), "wrong arity");
    assert!(check("fn bad(p: (&i32, i32)) -> i32 { return p.1; } fn main() -> i32 { return 0; }").is_err(), "ref in tuple");
    assert!(check("fn bad(p: (&[i32], i32)) -> i32 { return p.1; } fn main() -> i32 { return 0; }").is_err(), "slice in tuple");
    assert!(check("fn bad() -> (i32, i32, i32, i32, i32, i32, i32, i32, i32) { return (1,2,3,4,5,6,7,8,9); } fn main() -> i32 { return 0; }").is_err(), ">8 tuple");

    let c_src = "fn main() -> i32 { let p: (i32, i32) = (1, 2); return p.0; }";
    let prog = check(c_src).expect("valid tuple");
    #[cfg(feature = "cranelift")]
    {
        let out = temp_dir("cranelift_tup").join("out");
        assert!(
            sting::cranelift::compile_to_exe(&prog, "test.sting", c_src, &out).is_err(),
            "cranelift must reject tuples"
        );
    }
    let _ = prog;
}

#[test]
fn pure_int_str_conversions() {
    let src = r#"
fn check_conv() -> i32 needs() {
    let s0: String = i32_to_str(0);
    if str_eq(s0.as_str(), "0") == 0 { return 1; }
    let smin32: String = i32_to_str(-2147483647 - 1);
    if str_eq(smin32.as_str(), "-2147483648") == 0 { return 2; }
    let smax32: String = i32_to_str(2147483647);
    if str_eq(smax32.as_str(), "2147483647") == 0 { return 3; }

    let smin64: String = i64_to_str(-9223372036854775807 - 1);
    if str_eq(smin64.as_str(), "-9223372036854775808") == 0 { return 4; }
    let smax64: String = i64_to_str(9223372036854775807);
    if str_eq(smax64.as_str(), "9223372036854775807") == 0 { return 5; }

    let umax: u64 = u64_wrapping_sub(0 as u64, 1 as u64);
    let sumax: String = u64_to_str(umax);
    if str_eq(sumax.as_str(), "18446744073709551615") == 0 { return 6; }

    if str_parse_i32("0").unwrap() != 0 { return 7; }
    if str_parse_i32("42").unwrap() != 42 { return 8; }
    if str_parse_i32("-2147483648").unwrap() != -2147483647 - 1 { return 9; }
    if str_parse_i32("2147483647").unwrap() != 2147483647 { return 10; }

    if str_parse_i32("").unwrap_err() != 1 { return 11; }
    if str_parse_i32("-").unwrap_err() != 1 { return 12; }
    if str_parse_i32(" 1").unwrap_err() != 1 { return 13; }
    if str_parse_i32("1 ").unwrap_err() != 1 { return 14; }
    if str_parse_i32("12a").unwrap_err() != 1 { return 15; }
    if str_parse_i32("+1").unwrap_err() != 1 { return 16; }
    if str_parse_i32("2147483648").unwrap_err() != 2 { return 17; }
    if str_parse_i32("-2147483649").unwrap_err() != 2 { return 18; }

    if str_parse_i64("-9223372036854775808").unwrap() != -9223372036854775807 - 1 { return 19; }
    if str_parse_i64("9223372036854775807").unwrap() != 9223372036854775807 { return 20; }
    if str_parse_i64("9223372036854775808").unwrap_err() != 2 { return 21; }
    if str_parse_i64("-9223372036854775809").unwrap_err() != 2 { return 22; }
    if str_parse_i64("abc").unwrap_err() != 1 { return 23; }

    return 0;
}

fn main() -> i32 needs() {
    return check_conv();
}
"#;
    let san = cfg!(unix);
    let (code, err) = build_and_run("conv", src, san);
    assert_eq!(code, 0, "conv test failed ({code}): {err}");
    assert!(err.is_empty(), "unexpected stderr: {err}");

    // Freestanding rejection.
    let f_src = "fn main() -> i32 needs() { let s = i32_to_str(1); return s.len(); }";
    let f_prog = check(f_src).expect("valid hosted conv");
    assert!(
        sting::check::check_freestanding("test.sting", f_src, &f_prog).is_err(),
        "freestanding must reject i32_to_str"
    );

    // Cranelift rejection.
    #[cfg(feature = "cranelift")]
    {
        let out = temp_dir("cranelift_conv").join("out");
        assert!(
            sting::cranelift::compile_to_exe(&f_prog, "test.sting", f_src, &out).is_err(),
            "cranelift must reject conv"
        );
    }
}

#[test]
fn udp_loopback_echo_and_cap_reject() {
    let src = r#"
fn main() -> i32 needs(net) {
    let srv: i32 = udp_bind(0).unwrap();
    let sport: i32 = udp_local_port(srv);
    if sport <= 0 { udp_close(srv); return 1; }

    let cli: i32 = udp_bind(0).unwrap();
    let cport: i32 = udp_local_port(cli);
    if cport <= 0 { udp_close(cli); udp_close(srv); return 2; }

    // Cross-kind guard: tcp_accept on a UDP handle must fail cleanly.
    if tcp_accept(srv).is_ok() { udp_close(cli); udp_close(srv); return 3; }

    let tx: Buf = buf_new(16);
    if tx.push(112) != 0 { return 4; }
    if tx.push(105) != 0 { return 5; }
    if tx.push(110) != 0 { return 6; }
    if tx.push(103) != 0 { return 7; }

    let sent: i32 = udp_send_to(cli, "127.0.0.1", sport, tx, 0, 4).unwrap();
    if sent != 4 { return 8; }

    let rx: Buf = buf_new(16);
    let n: i32 = udp_recv_from(srv, rx, 16).unwrap();
    if n != 4 { return 9; }
    if rx.get(0) != 112 || rx.get(1) != 105 || rx.get(2) != 110 || rx.get(3) != 103 { return 10; }

    let echoed: i32 = udp_send_to(srv, "127.0.0.1", cport, rx, 0, 4).unwrap();
    if echoed != 4 { return 11; }

    let rx2: Buf = buf_new(16);
    let n2: i32 = udp_recv_from(cli, rx2, 16).unwrap();
    if n2 != 4 { return 12; }
    if rx2.get(0) != 112 || rx2.get(1) != 105 || rx2.get(2) != 110 || rx2.get(3) != 103 { return 13; }

    tx.free();
    rx.free();
    rx2.free();
    udp_close(cli);
    udp_close(srv);
    return 0;
}
"#;
    let san = cfg!(unix);
    let (code, err) = build_and_run("udp_echo", src, san);
    assert_eq!(code, 0, "udp echo failed ({code}): {err}");
    assert!(err.is_empty(), "unexpected stderr: {err}");

    // Capability::Net enforcement.
    assert!(
        check("fn main() -> i32 needs() { let _s = udp_bind(0); return 0; }").is_err(),
        "udp_bind must require net capability"
    );

    // Cranelift rejection.
    let c_src = "fn main() -> i32 needs(net) { let s = udp_bind(0).unwrap(); udp_close(s); return 0; }";
    let c_prog = check(c_src).expect("valid udp prog");
    #[cfg(feature = "cranelift")]
    {
        let out = temp_dir("cranelift_udp").join("out");
        assert!(
            sting::cranelift::compile_to_exe(&c_prog, "test.sting", c_src, &out).is_err(),
            "cranelift must reject udp"
        );
    }
    let _ = c_prog;
}
