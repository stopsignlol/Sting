//! M3 writer slice: checked little-endian writer over bounded `Buf`.
//!
//! Compares Sting-emitted BMP bytes with an independent Rust fixture builder
//! and checks atomic capacity/range failures, sticky errors, and reader/writer
//! round-trips.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m37-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn probe_dir(tag: &str) -> PathBuf {
    let dir = tmp_name("probe", tag);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(repo_root().join("examples/binary.sting"), dir.join("binary.sting")).unwrap();
    std::fs::copy(repo_root().join("examples/bmp.sting"), dir.join("bmp.sting")).unwrap();
    dir
}

fn build_and_run(dir: &Path, main_src: &str) -> (Option<i32>, String, String) {
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&src, main_src).unwrap();
    let compiled = Command::new(sting_bin())
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(
        compiled.status.success(),
        "compile failed:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&exe).output().expect("run probe");
    (
        run.status.code(),
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    )
}

fn w16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn w32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

/// Independent Rust fixture: 14-byte BITMAPFILEHEADER + 40-byte
/// BITMAPINFOHEADER, 24 bpp, BI_RGB, bottom-up, deterministic pixel bytes.
fn reference_bmp(width: usize, height: usize) -> Vec<u8> {
    assert!(width > 0 && height > 0);
    let stride = ((width * 3 + 3) / 4) * 4;
    let pixel_bytes = stride * height;
    let file_len = 54 + pixel_bytes;
    let mut b = vec![0u8; file_len];
    b[0] = b'B';
    b[1] = b'M';
    w32(&mut b, 2, file_len as u32);
    w32(&mut b, 10, 54);
    w32(&mut b, 14, 40);
    w32(&mut b, 18, width as u32);
    w32(&mut b, 22, height as u32);
    w16(&mut b, 26, 1);
    w16(&mut b, 28, 24);
    w32(&mut b, 30, 0);
    w32(&mut b, 34, pixel_bytes as u32);
    w32(&mut b, 38, 2835);
    w32(&mut b, 42, 2835);
    for (i, slot) in b[54..].iter_mut().enumerate() {
        *slot = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    b
}

const WRITE_BMP_TEMPLATE: &str = r#"mod binary;

fn write_bmp(w: &mut binary::Writer, width: i32, height: i32) -> i32 {
    let q: i32 = width * 3 / 4;
    let mut unpadded: i32 = width * 3;
    let mut stride: i32 = unpadded;
    if q * 4 != unpadded {
        stride = (q + 1) * 4;
    }
    let pixel_bytes: i32 = stride * height;
    let file_len: i32 = 54 + pixel_bytes;

    let mut rc: i32 = binary::write_u8(w, 66);
    if rc != 0 { return rc; }
    rc = binary::write_u8(w, 77);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, file_len, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 0, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 54, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 40, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, width, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, height, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u16_le(w, 1);
    if rc != 0 { return rc; }
    rc = binary::write_u16_le(w, 24);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 0, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, pixel_bytes, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 2835, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 2835, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 0, 0);
    if rc != 0 { return rc; }
    rc = binary::write_u32_le(w, 0, 0);
    if rc != 0 { return rc; }

    let mut i: i32 = 0;
    while i < pixel_bytes {
        let qb: i32 = i / 256;
        let rb: i32 = i - qb * 256;
        let value: i32 = rb * 37 + 11 - ((rb * 37 + 11) / 256) * 256;
        rc = binary::write_u8(w, value);
        if rc != 0 { return rc; }
        i = i + 1;
    }
    return 0;
}

fn main() -> i32 {
    let mut w: binary::Writer = binary::writer(__LEN__);
    if binary::writer_len(&w) != 0 { return 80; }
    let rc: i32 = write_bmp(&mut w, __W__, __H__);
    if rc != binary::writer_status(&w) { return 81; }
    if rc != 0 { return 90 + binary::writer_status(&w) * -1; }
    if binary::writer_len(&w) != __LEN__ { return 82; }
    let b: Buf = binary::writer_buf(&w);
    if buf_len(b) != __LEN__ { return 83; }
    if buf_write_file("__OUT__", b) != 0 { return 84; }
    if buf_free(b) != 0 { return 85; }
    return 0;
}
"#;

#[test]
fn writer_emits_exact_bmp_bytes_matching_independent_reference() {
    for (tag, (width, height)) in [("bmp_3x2", (3usize, 2usize)), ("bmp_1x1", (1, 1)), ("bmp_4x3", (4, 3))]
    {
        let reference = reference_bmp(width, height);
        let dir = probe_dir(tag);
        let outp = dir.join("out.bmp");
        let src = WRITE_BMP_TEMPLATE
            .replace("__LEN__", &reference.len().to_string())
            .replace("__W__", &width.to_string())
            .replace("__H__", &height.to_string())
            .replace("__OUT__", &sting_path(&outp));
        let (code, stdout, stderr) = build_and_run(&dir, &src);
        let got = std::fs::read(&outp).unwrap_or_default();
        assert!(stdout.is_empty(), "stdout:\n{stdout}");
        assert!(stderr.is_empty(), "stderr:\n{stderr}");
        assert_eq!(code, Some(0), "case {tag}");
        assert_eq!(got, reference, "case {tag}: byte mismatch");
        assert_eq!(tag, tag);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

const ERROR_TEMPLATE: &str = r#"mod binary;

fn main() -> i32 {
    // Capacity failure is atomic: no partial field and no later writes.
    let mut small: binary::Writer = binary::writer(3);
    if binary::writer_status(&small) != 0 { return 80; }
    if binary::write_u32_le(&mut small, 1, 0) != -2 { return 81; }
    if binary::writer_len(&small) != -2 { return 82; }
    if binary::write_u8(&mut small, 9) != -2 { return 83; }
    let sb: Buf = binary::writer_buf(&small);
    if buf_len(sb) != 0 { return 84; }
    if buf_free(sb) != 0 { return 85; }

    // Range failure is sticky and changes nothing.
    let mut w: binary::Writer = binary::writer(8);
    if binary::write_u16_le(&mut w, 70000) != -3 { return 86; }
    if binary::writer_len(&w) != -3 { return 87; }
    if binary::write_u16_le(&mut w, 258) != -3 { return 88; }
    let wb: Buf = binary::writer_buf(&w);
    if buf_len(wb) != 0 { return 89; }
    if buf_free(wb) != 0 { return 90; }

    // Valid writes are little-endian and exactly bounded.
    let mut ok: binary::Writer = binary::writer(4);
    if binary::write_u16_le(&mut ok, 258) != 0 { return 91; }
    if binary::write_u16_le(&mut ok, 65535) != 0 { return 92; }
    if binary::write_u8(&mut ok, 1) != -2 { return 93; }
    let ob: Buf = binary::writer_buf(&ok);
    if buf_len(ob) != 4 { return 94; }
    if buf_get(ob, 0) != 2 { return 95; }
    if buf_get(ob, 1) != 1 { return 96; }
    if buf_get(ob, 2) != 255 { return 97; }
    if buf_get(ob, 3) != 255 { return 98; }
    if buf_free(ob) != 0 { return 99; }

    // Invalid creation limit fails without allocating a usable buffer.
    let mut bad: binary::Writer = binary::writer(-1);
    if binary::writer_status(&bad) != -1 { return 100; }
    if binary::writer_len(&bad) != -1 { return 101; }
    if binary::write_u8(&mut bad, 0) != -1 { return 102; }
    let bb: Buf = binary::writer_buf(&bad);
    if buf_len(bb) != -1 { return 103; }

    // Source range is checked before any byte is appended.
    let src: Buf = buf_from_file("__IN__", 16);
    if buf_len(src) != 5 { return 104; }
    let mut bw: binary::Writer = binary::writer(10);
    if binary::write_bytes(&mut bw, src, 3, 3) != -3 { return 105; }
    if binary::writer_len(&bw) != -3 { return 106; }
    let mut bw2: binary::Writer = binary::writer(10);
    if binary::write_bytes(&mut bw2, src, 1, 2) != 0 { return 107; }
    if binary::write_bytes(&mut bw2, src, -1, 1) != -3 { return 108; }
    let b2: Buf = binary::writer_buf(&bw2);
    if buf_len(b2) != 2 { return 109; }
    if buf_get(b2, 0) != 2 { return 110; }
    if buf_get(b2, 1) != 3 { return 111; }
    if buf_free(b2) != 0 { return 112; }

    // Length-prefixed record: writer output feeds the checked reader, and the
    // payload bytes round-trip exactly.
    let payload: Buf = buf_new(3);
    if buf_push(payload, 9) != 0 { return 113; }
    if buf_push(payload, 0) != 0 { return 114; }
    if buf_push(payload, 255) != 0 { return 115; }
    let mut rw: binary::Writer = binary::writer(5);
    if binary::write_u16_le(&mut rw, 3) != 0 { return 116; }
    if binary::write_bytes(&mut rw, payload, 0, 3) != 0 { return 117; }
    if binary::writer_len(&rw) != 5 { return 118; }
    let rb: Buf = binary::writer_buf(&rw);
    if buf_write_file("__OUT__", rb) != 0 { return 119; }
    if buf_free(rb) != 0 { return 120; }
    if buf_free(payload) != 0 { return 121; }
    if buf_free(src) != 0 { return 122; }

    let back: Buf = buf_from_file("__OUT__", 5);
    if buf_len(back) != 5 { return 123; }
    let mut c: binary::Cursor = binary::cursor(back, 0, 5);
    if binary::read_u16_le(&mut c) != 3 { return 124; }
    if binary::read_u8(&mut c) != 9 { return 125; }
    if binary::read_u8(&mut c) != 0 { return 126; }
    if binary::read_u8(&mut c) != 255 { return 127; }
    if binary::remaining(&c) != 0 { return 128; }
    if binary::read_u8(&mut c) != -2 { return 129; }
    if buf_free(back) != 0 { return 130; }

    // The written record decodes in the BMP metadata decoder only when it is
    // a real BMP; arbitrary record bytes must be rejected, not accepted.
    let bmp: Buf = buf_from_file("__OUT__", 5);
    let info: bmp::BmpInfo = bmp::decode(bmp);
    if info.status != 2 { return 131; }
    if buf_free(bmp) != 0 { return 132; }
    return 0;
}
"#;

#[test]
fn writer_errors_are_sticky_atomic_and_bounded() {
    let dir = probe_dir("errors");
    let inp = dir.join("in.bin");
    let outp = dir.join("out.bin");
    std::fs::write(&inp, [1u8, 2, 3, 4, 5]).unwrap();
    let src = ERROR_TEMPLATE
        .replace("__IN__", &sting_path(&inp))
        .replace("__OUT__", &sting_path(&outp));
    // The decoder enshrines the bmp module for the arbitrary-record check.
    let src = format!("mod bmp;\n{src}");
    let (code, stdout, stderr) = build_and_run(&dir, &src);
    let out = std::fs::read(&outp).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(stdout.is_empty(), "stdout:\n{stdout}");
    assert!(stderr.is_empty(), "stderr:\n{stderr}");
    assert_eq!(code, Some(0), "writer probe failure code");
    assert_eq!(out, vec![3, 0, 9, 0, 255]);
}

#[cfg(feature = "cranelift")]
#[test]
fn writer_compiles_without_cranelift_support_claim() {
    // The writer is ordinary Sting over `Buf`; Cranelift still rejects `Buf`.
    let dir = probe_dir("clif");
    let src_path = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(
        &src_path,
        "mod binary;\nfn main() -> i32 { let mut w: binary::Writer = binary::writer(4); return binary::writer_len(&w); }\n",
    )
    .unwrap();
    let out = Command::new(sting_bin())
        .arg("--backend=cranelift")
        .arg(&src_path)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("cranelift backend does not yet support"), "{stderr}");
    assert!(!exe.exists());
}
