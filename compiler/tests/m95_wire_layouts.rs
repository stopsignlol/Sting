//! M95: Track 3 declarative `wire` binary layout synthesis (pure frontend
//! desugaring in `parse.rs` onto `copy struct` + `impl`).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m95_{tag}_{pid}_{n}"));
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

    let mut gcc = Command::new("gcc");
    gcc.args([
        "-std=c11",
        "-O2",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-Wno-unused-function",
    ]);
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
fn wire_bmp_elf_net_roundtrip_and_errors() {
    let src = r#"
pub wire BmpHeader {
    magic: u16be = 16973,
    file_size: u32le where >= 54,
    reserved1: u16le = 0,
    reserved2: u16le = 0,
    data_offset: u32le where >= 14,
}

wire Elf64Prefix {
    ei_mag0: u8 = 127,
    ei_mag1: u8 = 69,
    ei_mag2: u8 = 76,
    ei_mag3: u8 = 70,
    ei_class: u8 = 2,
    ei_data: u8 = 1,
    ei_version: u8 = 1,
    e_type_off: u8 = 0,
    entry_addr: u64le where != 0,
}

wire NetPacket {
    ver_ihl: u8 = 69,
    flags: u8,
    seq: u32be,
    delta: i32be,
    tag: u64be,
}

wire SignedLe {
    a: i32le,
    b: i32le,
}

fn check_buf_eq(a: Buf, b: Buf) -> bool {
    if a.len() != b.len() { return false; }
    let n: i32 = a.len();
    for i in 0..n {
        if a.get(i) != b.get(i) { return false; }
    }
    return true;
}

fn main() -> i32 {
    if BmpHeader::wire_size() != 14 { return 1; }
    if Elf64Prefix::wire_size() != 16 { return 2; }
    if NetPacket::wire_size() != 18 { return 3; }

    // BMP round-trip
    let bmp = BmpHeader { magic: 16973, file_size: 1024, reserved1: 0, reserved2: 0, data_offset: 54 };
    let b1: Buf = buf_new(32);
    if let Result::Err(_) = bmp.encode(b1) { return 10; }
    if b1.len() != 14 { return 11; }
    if b1.get(0) != 66 || b1.get(1) != 77 { return 12; }
    let b1d = BmpHeader::decode(b1, 0);
    if let Result::Ok(h) = b1d {
        if h.file_size != 1024 || h.data_offset != 54 { return 13; }
        let b1r: Buf = buf_new(32);
        if let Result::Err(_) = h.encode(b1r) { return 14; }
        if !check_buf_eq(b1, b1r) { return 15; }
        if b1r.free() != 0 { return 17; }
    } else {
        return 16;
    }

    // Truncation & negative offset -> Err(1)
    if let Result::Err(c) = BmpHeader::decode(b1, -1) { if c != 1 { return 20; } } else { return 21; }
    if let Result::Err(c) = BmpHeader::decode(b1, 1) { if c != 1 { return 22; } } else { return 23; }
    if let Result::Err(c) = BmpHeader::decode(b1, 100) { if c != 1 { return 24; } } else { return 25; }

    // Bad magic -> Err(2)
    if b1.set(0, 88) != 0 { return 29; }
    if let Result::Err(c) = BmpHeader::decode(b1, 0) { if c != 2 { return 30; } } else { return 31; }
    if b1.set(0, 66) != 0 { return 29; }

    // Failed where invariant -> Err(3)
    if b1.set(2, 10) != 0 { return 34; }
    if b1.set(3, 0) != 0 { return 34; }
    if b1.set(4, 0) != 0 { return 34; }
    if b1.set(5, 0) != 0 { return 34; }
    if let Result::Err(c) = BmpHeader::decode(b1, 0) { if c != 3 { return 32; } } else { return 33; }
    if b1.free() != 0 { return 35; }

    // ELF64 prefix round-trip with full 64-bit little-endian address
    let elf_addr: u64 = 18364758544493064721;
    let elf = Elf64Prefix {
        ei_mag0: 127, ei_mag1: 69, ei_mag2: 76, ei_mag3: 70,
        ei_class: 2, ei_data: 1, ei_version: 1, e_type_off: 0,
        entry_addr: elf_addr,
    };
    let eb: Buf = buf_new(32);
    if let Result::Err(_) = elf.encode(eb) { return 40; }
    if let Result::Ok(eh) = Elf64Prefix::decode(eb, 0) {
        if eh.entry_addr != elf_addr { return 41; }
    } else {
        return 42;
    }
    if eb.free() != 0 { return 43; }

    // Network big-endian packet with negative i32be (-1) and full 64-bit u64be
    let tag_val: u64 = 18446744073709551615;
    let pkt = NetPacket { ver_ihl: 69, flags: 170, seq: 305419896, delta: -1, tag: tag_val };
    let nb: Buf = buf_new(32);
    if let Result::Err(_) = pkt.encode(nb) { return 50; }
    if nb.get(2) != 18 || nb.get(3) != 52 || nb.get(4) != 86 || nb.get(5) != 120 { return 51; }
    if let Result::Ok(ph) = NetPacket::decode(nb, 0) {
        if ph.flags != 170 || ph.seq != 305419896 || ph.delta != -1 || ph.tag != tag_val { return 52; }
    } else {
        return 53;
    }
    if nb.free() != 0 { return 54; }

    // Signed i32le boundary values (-1 and INT32_MIN)
    let sl = SignedLe { a: -1, b: -2147483647 - 1 };
    let sb: Buf = buf_new(16);
    if let Result::Err(_) = sl.encode(sb) { return 60; }
    if let Result::Ok(sh) = SignedLe::decode(sb, 0) {
        if sh.a != -1 || sh.b != -2147483647 - 1 { return 61; }
    } else {
        return 62;
    }
    if sb.free() != 0 { return 63; }

    return 0;
}
"#;
    let (code, err) = build_and_run("wire_rt", src);
    assert_eq!(code, 0, "stderr: {err}");

    // fmt & doc compatibility on desugared wire layouts.
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2);

    let md = sting::doc::generate_markdown("test.sting", src, None).expect("doc render");
    assert!(md.contains("BmpHeader"), "doc missing BmpHeader:\n{md}");
    assert!(md.contains("wire_size"), "doc missing wire_size:\n{md}");
}

#[test]
fn wire_parse_rejections() {
    // Empty wire layout.
    assert!(check("wire Empty {}\nfn main() -> i32 { return 0; }\n").is_err());
    // Unknown wire type.
    assert!(check("wire Bad { x: u24le }\nfn main() -> i32 { return 0; }\n").is_err());
    // Duplicate field name.
    assert!(check("wire Dup { x: u8, x: u8 }\nfn main() -> i32 { return 0; }\n").is_err());
    // Negative literal on unsigned wire type.
    assert!(check("wire NegU { x: u32le = -1 }\nfn main() -> i32 { return 0; }\n").is_err());
    // Out-of-range magic literal.
    assert!(check("wire BigU8 { x: u8 = 256 }\nfn main() -> i32 { return 0; }\n").is_err());
    // Invalid `where` operator.
    assert!(check("wire BadOp { x: u16le where + 1 }\nfn main() -> i32 { return 0; }\n").is_err());
    // Contextual `wire` remains usable as a local variable name.
    assert!(check("fn main() -> i32 { let wire: i32 = 7; return wire; }\n").is_ok());
}
