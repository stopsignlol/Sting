//! First M3/M2 vertical slice: checked little-endian reader and 24-bit BMP
//! metadata decoder written in Sting on top of bounded `Buf`.
//!
//! These are metadata/safety tests, not a claim that the decoder is verified.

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
        "sting-m36-{}-{}-{kind}-{name}",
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
    let examples = repo_root().join("examples");
    std::fs::copy(examples.join("binary.sting"), dir.join("binary.sting")).unwrap();
    std::fs::copy(examples.join("bmp.sting"), dir.join("bmp.sting")).unwrap();
    dir
}

fn compile_source(src: &Path, out: &Path) -> std::process::Output {
    Command::new(sting_bin())
        .arg(src)
        .arg("-o")
        .arg(out)
        .output()
        .expect("run sting")
}

fn build_and_run(dir: &Path, main_src: &str) -> (Option<i32>, String, String) {
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&src, main_src).unwrap();
    let compiled = compile_source(&src, &exe);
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

/// Independent fixture builder. Header: 14-byte BITMAPFILEHEADER plus 40-byte
/// BITMAPINFOHEADER, 24 bpp, BI_RGB, bottom-up.
fn build_bmp(width: i32, height: i32) -> Vec<u8> {
    assert!(width > 0 && height > 0);
    let w = width as usize;
    let h = height as usize;
    let stride = ((w * 3 + 3) / 4) * 4;
    let pixel_bytes = stride * h;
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
    for (i, slot) in b[54..].iter_mut().enumerate() {
        *slot = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    b
}

fn expected_report(width: usize, height: usize) -> Vec<u8> {
    let stride = ((width * 3 + 3) / 4) * 4;
    let pixel_bytes = stride * height;
    let fields = [width as u32, height as u32, stride as u32, pixel_bytes as u32, 54];
    let mut out = Vec::with_capacity(20);
    for v in fields {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

const REPORT_TEMPLATE: &str = r#"mod bmp;

fn push_u32_le(b: Buf, v: i32) -> i32 {
    let b0: i32 = v / 16777216;
    let r0: i32 = v - b0 * 16777216;
    let b1: i32 = r0 / 65536;
    let r1: i32 = r0 - b1 * 65536;
    let b2: i32 = r1 / 256;
    let b3: i32 = r1 - b2 * 256;
    if buf_push(b, b3) != 0 { return 90; }
    if buf_push(b, b2) != 0 { return 91; }
    if buf_push(b, b1) != 0 { return 92; }
    if buf_push(b, b0) != 0 { return 93; }
    return 0;
}

fn main() -> i32 {
    let input: Buf = buf_from_file("__IN__", __LIMIT__);
    let info: bmp::BmpInfo = bmp::decode(input);
    if info.status != 0 { return 100 + info.status; }
    let out: Buf = buf_new(20);
    if push_u32_le(out, info.width) != 0 { return 80; }
    if push_u32_le(out, info.height) != 0 { return 81; }
    if push_u32_le(out, info.stride) != 0 { return 82; }
    if push_u32_le(out, info.pixel_bytes) != 0 { return 83; }
    if push_u32_le(out, info.pixel_offset) != 0 { return 84; }
    if buf_write_file("__OUT__", out) != 0 { return 85; }
    if buf_free(out) != 0 { return 86; }
    if buf_free(input) != 0 { return 87; }
    return 0;
}
"#;

fn run_report(tag: &str, fixture: &[u8], limit: usize) -> (Option<i32>, Vec<u8>, String) {
    let dir = probe_dir(tag);
    let inp = dir.join("in.bmp");
    let outp = dir.join("report.bin");
    std::fs::write(&inp, fixture).unwrap();
    let main_src = REPORT_TEMPLATE
        .replace("__IN__", &sting_path(&inp))
        .replace("__OUT__", &sting_path(&outp))
        .replace("__LIMIT__", &limit.to_string());
    let (code, stdout, stderr) = build_and_run(&dir, &main_src);
    let report = std::fs::read(&outp).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(stdout.is_empty(), "stdout:\n{stdout}");
    assert!(stderr.is_empty(), "stderr:\n{stderr}");
    (code, report, stderr)
}

#[test]
fn valid_3x2_bmp_reports_matches_independent_reference() {
    let fixture = build_bmp(3, 2);
    assert_eq!(fixture.len(), 78);
    let (code, report, _) = run_report("valid3x2", &fixture, fixture.len());
    assert_eq!(code, Some(0));
    assert_eq!(report, expected_report(3, 2));
    let fields: Vec<u32> = report
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    assert_eq!(fields, vec![3, 2, 12, 24, 54]);
}

#[test]
fn valid_padding_widths_one_through_four_have_expected_strides() {
    let expected_strides = [4usize, 8, 12, 12];
    for (i, width) in [1usize, 2, 3, 4].into_iter().enumerate() {
        let fixture = build_bmp(width as i32, 2);
        let (code, report, _) = run_report(&format!("pad{width}"), &fixture, fixture.len());
        assert_eq!(code, Some(0), "width {width}");
        assert_eq!(report, expected_report(width, 2), "width {width}");
        let stride = u32::from_le_bytes([report[8], report[9], report[10], report[11]]);
        assert_eq!(stride as usize, expected_strides[i], "width {width}");
    }
}

#[test]
fn truncation_at_every_24bit_header_and_pixel_boundary_is_status_2() {
    let fixture = build_bmp(3, 2);
    let dir = probe_dir("trunc");
    let mut calls = String::new();
    for cut in 0..fixture.len() {
        let path = dir.join(format!("cut_{cut}.bin"));
        std::fs::write(&path, &fixture[..cut]).unwrap();
        calls.push_str(&format!(
            "    let rc_{cut}: i32 = check(\"{}\", {cut});\n    if rc_{cut} != 0 {{ return rc_{cut}; }}\n",
            sting_path(&path)
        ));
    }
    let main_src = r#"mod bmp;

fn check(path: str, tag: i32) -> i32 {
    let b: Buf = buf_from_file(path, 1000);
    let info: bmp::BmpInfo = bmp::decode(b);
    let got: i32 = info.status;
    if buf_len(b) >= 0 { buf_free(b); }
    if got != 2 { return 1000 + tag * 100 + got; }
    return 0;
}

fn main() -> i32 {
__CALLS__
    return 0;
}
"#
    .replace("__CALLS__", &calls);
    let (code, stdout, stderr) = build_and_run(&dir, &main_src);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(
        code,
        Some(0),
        "truncation case failure code: {code:?} (see 1000 + tag*100 + status)"
    );
}

#[test]
fn malformed_and_unsupported_headers_return_documented_statuses() {
    let base = build_bmp(3, 2);
    let mut cases: Vec<(String, Vec<u8>, i32)> = Vec::new();
    let mut add = |name: &str, want: i32, f: &dyn Fn(&mut Vec<u8>)| {
        let mut b = base.clone();
        f(&mut b);
        cases.push((name.to_string(), b, want));
    };

    add("bad_signature", 1, &|b| b[0] = b'C');
    add("dib_not_40", 4, &|b| w32(b, 14, 108));
    add("width_zero", 4, &|b| w32(b, 18, 0));
    add("width_negative", 4, &|b| w32(b, 18, 0xFFFF_FFFE));
    add("height_zero", 4, &|b| w32(b, 22, 0));
    add("height_negative", 4, &|b| w32(b, 22, 0xFFFF_FFFE));
    add("planes_two", 4, &|b| w16(b, 26, 2));
    add("bpp_32", 4, &|b| w16(b, 28, 32));
    add("compression_rle", 4, &|b| w32(b, 30, 1));
    add("compression_all_ones", 4, &|b| w32(b, 30, 0xFFFF_FFFF));
    add("width_over_limit", 5, &|b| w32(b, 18, 100_000_001));
    add("height_over_limit", 5, &|b| w32(b, 22, 100_000_001));
    add("width_i32_max", 5, &|b| w32(b, 18, 0x7FFF_FFFF));
    add("offset_below_header", 7, &|b| w32(b, 10, 53));
    add("offset_past_file", 7, &|b| w32(b, 10, 79));
    add("offset_all_ones", 7, &|b| w32(b, 10, 0xFFFF_FFFF));
    add("offset_plus_range_past_file", 2, &|b| w32(b, 10, 55));
    add("declared_all_ones", 3, &|b| w32(b, 2, 0xFFFF_FFFF));
    add("declared_below_header", 3, &|b| w32(b, 2, 53));
    add("declared_above_actual", 2, &|b| w32(b, 2, 79));
    add("declared_100", 2, &|b| w32(b, 2, 100));
    add("declared_70", 8, &|b| w32(b, 2, 70));
    add("declared_54", 8, &|b| w32(b, 2, 54));
    add("declared_77", 8, &|b| w32(b, 2, 77));
    add("declared_60", 8, &|b| w32(b, 2, 60));

    let dir = probe_dir("malformed");
    let mut calls = String::new();
    for (tag, (name, bytes, want)) in cases.iter().enumerate() {
        let path = dir.join(format!("case_{tag}.bmp"));
        std::fs::write(&path, bytes).unwrap();
        calls.push_str(&format!(
            "    let r_{tag}: i32 = check(\"{}\", {}, {tag});\n    if r_{tag} != 0 {{ return r_{tag}; }}\n",
            sting_path(&path),
            want
        ));
        let _ = name;
    }
    let missing = dir.join("missing.bmp");
    let missing_tag = cases.len();
    calls.push_str(&format!(
        "    let r_missing: i32 = check(\"{}\", 6, {missing_tag});\n    if r_missing != 0 {{ return r_missing; }}\n",
        sting_path(&missing)
    ));

    let main_src = r#"mod bmp;

fn check(path: str, want: i32, tag: i32) -> i32 {
    let b: Buf = buf_from_file(path, 10000);
    let info: bmp::BmpInfo = bmp::decode(b);
    let got: i32 = info.status;
    if buf_len(b) >= 0 { buf_free(b); }
    if got != want { return 1000 + tag * 100 + got; }
    return 0;
}

fn main() -> i32 {
__CALLS__
    return 0;
}
"#
    .replace("__CALLS__", &calls);
    let (code, stdout, stderr) = build_and_run(&dir, &main_src);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");
    if code != Some(0) {
        if let Some(c) = code {
            if c >= 1000 {
                let tag = ((c - 1000) / 100) as usize;
                let got = (c - 1000) % 100;
                let (name, _, want) = &cases[tag];
                panic!("case `{name}`: expected status {want}, got {got}");
            }
        }
        panic!("malformed probe failed with code {code:?}");
    }
}

const CURSOR_TEMPLATE: &str = r#"mod binary;

fn main() -> i32 {
    let b: Buf = buf_from_file("__IN__", 64);
    if buf_len(b) != 12 { return 90; }
    let mut c: binary::Cursor = binary::cursor(b, 0, 12);
    if binary::remaining(&c) != 12 { return 91; }
    let a: binary::U32 = binary::read_u32_le(&mut c);
    if a.lo != 513 { return 92; }
    if a.hi != 1027 { return 93; }
    if binary::u32_as_i32(a) != 67305985 { return 94; }
    let neg: binary::U32 = binary::read_u32_le(&mut c);
    if binary::u32_as_i32(neg) != -3 { return 95; }
    let high: binary::U32 = binary::read_u32_le(&mut c);
    if high.lo != 0 { return 96; }
    if high.hi != 32768 { return 97; }
    if binary::u32_as_i32(high) != -3 { return 98; }
    if binary::read_u8(&mut c) != -2 { return 99; }
    if binary::position(&c) != 12 { return 100; }
    let mut short: binary::Cursor = binary::cursor(b, 0, 2);
    let too_big: binary::U32 = binary::read_u32_le(&mut short);
    if too_big.lo != -2 { return 101; }
    if binary::position(&short) != 0 { return 102; }
    if binary::read_u16_le(&mut short) != 513 { return 103; }
    if binary::remaining(&short) != 0 { return 104; }
    let bad: binary::Cursor = binary::cursor(b, 5, 4);
    if binary::failed(&bad) != 1 { return 105; }
    if binary::remaining(&bad) != -2 { return 106; }
    return 0;
}
"#;

#[test]
fn checked_cursor_reports_bounds_and_wide_values() {
    let dir = probe_dir("cursor");
    let inp = dir.join("cursor.bin");
    std::fs::write(
        &inp,
        [1u8, 2, 3, 4, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x80],
    )
    .unwrap();
    let main_src = CURSOR_TEMPLATE.replace("__IN__", &sting_path(&inp));
    let (code, stdout, stderr) = build_and_run(&dir, &main_src);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(code, Some(0));
}
