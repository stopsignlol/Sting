//! M97: Track 4 bump region allocator `Arena` (non-Copy, RAII auto-Drop,
//! zero 64-slot limit) + `sting lsp` `hover` & `definition` navigation.

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m97_{tag}_{pid}_{n}"));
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
fn arena_roundtrip_reset_many_and_oob() {
    let src = r#"
struct Holder {
    buf: Arena,
}

fn check_read(a: &Arena, o0: i32, o1: i32, o2: i32, o3: i32, o4: i32) -> bool needs() {
    if a.get_u8(o0) != 171 { return false; }
    if a.get_i32_le(o1) != -123456 { return false; }
    if a.get_u32_le(o2) != 4294967295 { return false; }
    if a.get_i64_le(o3) != 9876543210123 { return false; }
    let s = a.slice_str(o4, 5);
    if s.len() != 5 { return false; }
    if !str_eq(s.as_str(), "sting") { return false; }
    return true;
}

fn main() -> i32 needs() {
    let mut a: Arena = Arena::new(64);
    if a.cap() != 64 || a.used() != 0 || a.remaining() != 64 { return 1; }

    let o0 = a.push_u8(171);
    let o1 = a.push_i32_le(-123456);
    let o2 = a.push_u32_le(4294967295);
    let o3 = a.push_i64_le(9876543210123);
    let o4 = a.push_str("sting");
    if o0 != 0 || o1 != 1 || o2 != 5 || o3 != 9 || o4 != 17 { return 2; }
    if a.used() != 22 || a.remaining() != 42 { return 3; }
    if !check_read(&a, o0, o1, o2, o3, o4) { return 4; }

    // Full-arena push returns -1 cleanly (no panic, no partial write).
    if a.push_str("01234567890123456789012345678901234567890123456789") != -1 { return 5; }
    if a.used() != 22 { return 6; }

    // O(1) reset reuse loop (200 iterations, zero growth).
    let mut i: i32 = 0;
    while i < 200 {
        a.reset();
        if a.used() != 0 { return 7; }
        let p = a.push_i32_le(i);
        if p != 0 || a.get_i32_le(p) != i { return 8; }
        i = i + 1;
    }

    // 100 simultaneous arenas prove zero 64-slot global limit (auto-dropped).
    let mut v: Vec<Arena> = Vec::new();
    let mut j: i32 = 0;
    while j < 100 {
        let mut x: Arena = Arena::new(16);
        let q = x.push_i32_le(j);
        if q != 0 { return 9; }
        v.push(x);
        j = j + 1;
    }
    if v.len() != 100 { return 10; }
    while !v.is_empty() {
        if let Option::Some(x) = v.pop() {
            let mut ax: Arena = x;
            if ax.cap() != 16 { return 13; }
            ax.free();
        }
    }
    // Verify struct containing Arena compiles & auto-drops cleanly.
    let mut h = Holder { buf: Arena::new(16) };
    if h.buf.push_u8(7) != 0 { return 11; }
    if h.buf.get_u8(0) != 7 { return 12; }
    a.free();
    a.free(); // idempotent
    return 0;
}
"#;
    let (code, err) = build_and_run("arena_ok", src);
    assert_eq!(code, 0, "stderr: {err}");

    // Out-of-bounds read traps cleanly.
    let oob_src = r#"
fn main() -> i32 {
    let mut a: Arena = Arena::new(8);
    if a.push_u8(42) != 0 { return 1; }
    return a.get_i32_le(0);
}
"#;
    let (oc, oerr) = build_and_run("arena_oob", oob_src);
    assert_ne!(oc, 0, "OOB must trap");
    assert!(oerr.contains("arena index out of bounds"), "unexpected stderr: {oerr}");
}

#[test]
fn arena_rejections() {
    // Non-Copy move check (double use after move).
    assert!(check("fn take(a: Arena) -> i32 { return a.cap(); }\nfn main() -> i32 { let a = Arena::new(8); let _x = take(a); return a.cap(); }\n").is_err());
    // Mutating method on immutable Arena rejected.
    assert!(check("fn main() -> i32 { let a = Arena::new(8); return a.push_u8(1); }\n").is_err());
    // Mutating method on &Arena rejected.
    assert!(check("fn f(a: &Arena) -> i32 { return a.push_u8(1); }\nfn main() -> i32 { let a = Arena::new(8); return f(&a); }\n").is_err());
    // Explicit freestanding & Cranelift rejection.
    let src = "fn main() -> i32 { let mut a: Arena = Arena::new(8); a.free(); return 0; }\n";
    let prog = check(src).expect("check ok");
    assert!(sting::check::check_freestanding("test.sting", src, &prog).is_err());
    #[cfg(feature = "cranelift")]
    {
        let dir = temp_dir("arena_cl");
        assert!(sting::cranelift::compile_to_exe(&prog, "test.sting", src, &dir.join("o.exe")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}

fn lsp_frame(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

#[test]
fn lsp_hover_and_definition() {
    let doc_src = "copy struct Vec2 {\n    x: i32,\n    y: i32,\n}\nfn helper(a: i32, v: Vec2) -> i32 needs(io) {\n    return a + v.x;\n}\nfn main() -> i32 {\n    let p = Vec2 { x: 1, y: 2 };\n    return helper(3, p);\n}\n";
    let doc_json = sting::diag::json_string(doc_src);
    let mut input = String::new();
    input.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}"));
    input.push_str(&lsp_frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///test.sting\",\"languageId\":\"sting\",\"version\":1,\"text\":{doc_json}}}}}}}"
    )));
    // Hover on `helper` call at line 9, char 13 (`    return helper(3, p);`).
    input.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/hover\",\"params\":{\"textDocument\":{\"uri\":\"file:///test.sting\"},\"position\":{\"line\":9,\"character\":13}}}"));
    // Definition on `Vec2` at line 8, char 13 (`    let p = Vec2 { ...`).
    input.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"textDocument/definition\",\"params\":{\"textDocument\":{\"uri\":\"file:///test.sting\"},\"position\":{\"line\":8,\"character\":13}}}"));
    // Unknown identifier -> null (never crash).
    input.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"textDocument/hover\",\"params\":{\"textDocument\":{\"uri\":\"file:///test.sting\"},\"position\":{\"line\":0,\"character\":0}}}"));
    input.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"shutdown\",\"params\":null}"));
    input.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"));

    let mut out = Vec::new();
    let rc = sting::lsp::run_io(input.as_bytes(), &mut out);
    assert_eq!(rc, 0);
    let text = String::from_utf8(out).expect("utf8 lsp output");
    assert!(text.contains("\"hoverProvider\":true"), "{text}");
    assert!(text.contains("\"definitionProvider\":true"), "{text}");
    assert!(text.contains("fn helper(a: i32, v: Vec2) -> i32 needs(io)"), "missing hover sig:\n{text}");
    assert!(text.contains("\"id\":3,\"result\":{\"uri\":\"file:///test.sting\",\"range\":{\"start\":{\"line\":0,\"character\":12}"), "missing Vec2 def:\n{text}");
    assert!(text.contains("\"id\":4,\"result\":null"), "expected null hover:\n{text}");
}
