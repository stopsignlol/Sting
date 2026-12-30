//! M98: Top-level `[pub] const NAME: T = EXPR;`, integrated `sting bench`,
//! and `sting pkg` local dependency graph / SemVer / cycle resolver.

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m98_{tag}_{pid}_{n}"));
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
fn top_level_const_all_types_wire_fmt_doc_lsp_and_rejections() {
    let src = r#"
pub const N: i32 = 4;
const N2: i32 = N * 2;
const NEG_MIN: i32 = -2147483647 - 1;
const BIG_I64: i64 = 9000000000;
const MIN_I64: i64 = -9223372036854775807 - 1;
const MAX_U32: u32 = 4294967295;
const MAX_U64: u64 = 18446744073709551615;
const PI: f64 = 3.25;
const ENABLED: bool = true;
const GREETING: str = "hello";
const MAGIC: i32 = 42;

mod cfg {
    pub const LIMIT: i32 = 100;
}

wire TinyHdr {
    tag: u8 = MAGIC,
    val: u8,
}

fn sum_arr(a: [i32; N]) -> i32 {
    let mut s: i32 = 0;
    for i in 0..N {
        s = s + a[i];
    }
    return s;
}

fn main() -> i32 {
    let arr: [i32; N] = [1, 2, 3, 4];
    if sum_arr(arr) != 10 { return 1; }
    if N2 != 8 { return 2; }
    if NEG_MIN != -2147483647 - 1 { return 3; }
    if BIG_I64 != 9000000000 { return 4; }
    if MIN_I64 != -9223372036854775807 - 1 { return 5; }
    if MAX_U32 != 4294967295 { return 6; }
    if MAX_U64 != 18446744073709551615 { return 7; }
    if PI != 3.25 { return 8; }
    if !ENABLED { return 9; }
    if !str_eq(GREETING, "hello") { return 10; }
    if cfg::LIMIT != 100 { return 11; }
    if TinyHdr::wire_size() != 2 { return 12; }
    let b: Buf = buf_new(8);
    let h = TinyHdr { tag: 42, val: 9 };
    if let Result::Err(_) = h.encode(b) { return 13; }
    if let Result::Ok(d) = TinyHdr::decode(b, 0) {
        if d.val != 9 { return 14; }
    } else {
        return 15;
    }
    if b.free() != 0 { return 16; }
    return 0;
}
"#;
    let (code, err) = build_and_run("const_ok", src);
    assert_eq!(code, 0, "stderr: {err}");

    // fmt round-trip idempotence.
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2);

    // doc includes `const N: i32`.
    let md = sting::doc::generate_markdown("test.sting", src, None).expect("doc ok");
    assert!(md.contains("const N: i32"), "doc missing const:\n{md}");

    // lsp documentSymbol + hover + definition for `const`.
    let doc_src = "pub const LIMIT: i32 = 42;\nfn main() -> i32 { return LIMIT; }\n";
    let doc_json = sting::diag::json_string(doc_src);
    let frame = |b: &str| format!("Content-Length: {}\r\n\r\n{b}", b.len());
    let mut inp = String::new();
    inp.push_str(&frame("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}"));
    inp.push_str(&frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///c.sting\",\"languageId\":\"sting\",\"version\":1,\"text\":{doc_json}}}}}}}"
    )));
    inp.push_str(&frame("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/documentSymbol\",\"params\":{\"textDocument\":{\"uri\":\"file:///c.sting\"}}}"));
    inp.push_str(&frame("{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"textDocument/hover\",\"params\":{\"textDocument\":{\"uri\":\"file:///c.sting\"},\"position\":{\"line\":1,\"character\":27}}}"));
    inp.push_str(&frame("{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"textDocument/definition\",\"params\":{\"textDocument\":{\"uri\":\"file:///c.sting\"},\"position\":{\"line\":1,\"character\":27}}}"));
    inp.push_str(&frame("{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"shutdown\",\"params\":null}"));
    inp.push_str(&frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"));
    let mut out = Vec::new();
    assert_eq!(sting::lsp::run_io(inp.as_bytes(), &mut out), 0);
    let lout = String::from_utf8(out).unwrap();
    assert!(lout.contains("\"kind\":14"), "missing const symbol kind:\n{lout}");
    assert!(lout.contains("pub const LIMIT: i32"), "missing const hover:\n{lout}");
    assert!(lout.contains("\"id\":4,\"result\":{\"uri\":\"file:///c.sting\",\"range\":{\"start\":{\"line\":0,\"character\":10}"), "missing const def:\n{lout}");

    // Freestanding & wasm32 support top-level const.
    let fs_src = "pub const K: i32 = 21;\npub fn dbl() -> i32 { return K * 2; }\n";
    let (_, mut fprog) = sting::parse_source_in("test.sting", fs_src, None).expect("parse ok");
    sting::check::check_library("test.sting", fs_src, &mut fprog).expect("lib ok");
    sting::check::check_freestanding("test.sting", fs_src, &fprog).expect("freestanding ok");

    // Rejections: cycle, mutation, non-const call, non-scalar type, Cranelift.
    assert!(check("const A: i32 = B;\nconst B: i32 = A;\nfn main() -> i32 { return A; }\n").is_err());
    assert!(check("const C: i32 = 5;\nfn main() -> i32 { C = 6; return C; }\n").is_err());
    assert!(check("fn g() -> i32 { return 1; }\nconst X: i32 = g();\nfn main() -> i32 { return X; }\n").is_err());
    assert!(check("struct S { x: i32 }\nconst Y: S = S { x: 1 };\nfn main() -> i32 { return 0; }\n").is_err());
    #[cfg(feature = "cranelift")]
    {
        let dir = temp_dir("const_cl");
        let cprog = check("const K: i32 = 7;\nfn main() -> i32 { return K; }\n").expect("check ok");
        assert!(sting::cranelift::compile_to_exe(&cprog, "test.sting", "const K: i32 = 7;\nfn main() -> i32 { return K; }\n", &dir.join("o.exe")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn sting_bench_cli_human_json_and_failure() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let dir = temp_dir("bench");
    let ok_src = dir.join("work.sting");
    fs::write(
        &ok_src,
        "fn main() -> i32 {\n    let mut s: i32 = 0;\n    for i in 0..1000 { s = s + i; }\n    if s == 499500 { return 0; } else { return 1; }\n}\n",
    )
    .unwrap();

    let h = Command::new(bin)
        .args(["bench", "--iters", "5", "--warmup", "1", ok_src.to_str().unwrap()])
        .output()
        .expect("run sting bench");
    assert!(h.status.success(), "bench stderr: {}", String::from_utf8_lossy(&h.stderr));
    let hs = String::from_utf8_lossy(&h.stdout);
    assert!(hs.contains("min=") && hs.contains("median=") && hs.contains("iqr=") && hs.contains("max="), "{hs}");

    let j = Command::new(bin)
        .args(["bench", "--iters", "4", "--warmup", "1", "--json", ok_src.to_str().unwrap()])
        .output()
        .expect("run sting bench --json");
    assert!(j.status.success(), "bench json stderr: {}", String::from_utf8_lossy(&j.stderr));
    let js = String::from_utf8_lossy(&j.stdout);
    assert!(js.contains("\"iters\":4") && js.contains("\"median_ms\":") && js.contains("\"iqr_ms\":"), "{js}");

    let bad_src = dir.join("fail.sting");
    fs::write(&bad_src, "fn main() -> i32 { return 7; }\n").unwrap();
    let bad = Command::new(bin)
        .args(["bench", "--iters", "2", "--warmup", "0", bad_src.to_str().unwrap()])
        .output()
        .expect("run failing sting bench");
    assert!(!bad.status.success(), "bench must fail when binary exits non-zero");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sting_pkg_graph_semver_and_cycle_detection() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let run_pkg = |args: &[&str]| {
        let out = Command::new(bin).arg("pkg").args(args).output().expect("run sting pkg");
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };

    // Multi-package chain: app -> mid (^1.2.0) -> leaf (~0.4.1)
    let root = temp_dir("pkg_graph");
    let mid = root.join("deps/mid");
    let leaf = mid.join("deps/leaf");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(mid.join("src")).unwrap();
    fs::create_dir_all(leaf.join("src")).unwrap();
    fs::write(root.join("src/main.sting"), "fn main() -> i32 { return 0; }\n").unwrap();
    fs::write(mid.join("src/main.sting"), "pub fn m() -> i32 { return 1; }\n").unwrap();
    fs::write(leaf.join("src/main.sting"), "pub fn l() -> i32 { return 2; }\n").unwrap();

    fs::write(
        leaf.join("sting.toml"),
        "[package]\nname = \"leaf\"\nversion = \"0.4.3\"\nedition = \"2025\"\n",
    )
    .unwrap();
    fs::write(
        mid.join("sting.toml"),
        "[package]\nname = \"mid\"\nversion = \"1.2.5\"\nedition = \"2025\"\n\n[dependencies]\nleaf = { path = \"deps/leaf\", version = \"~0.4.1\" }\n",
    )
    .unwrap();
    fs::write(
        root.join("sting.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2025\"\n\n[dependencies]\nmid = { path = \"deps/mid\", version = \"^1.2.0\" }\n",
    )
    .unwrap();

    let rs = root.to_str().unwrap();
    let (rc, _, err) = run_pkg(&["check", rs]);
    assert_eq!(rc, 0, "check stderr: {err}");
    let (rc, _, err) = run_pkg(&["lock", rs]);
    assert_eq!(rc, 0, "lock stderr: {err}");
    let lock = fs::read_to_string(root.join("sting.lock")).unwrap();
    assert!(
        lock.contains("build_order = [\"leaf\", \"mid\", \"app\"]"),
        "expected topological build_order:\n{lock}"
    );
    assert_eq!(run_pkg(&["verify", rs]).0, 0);

    // SemVer mismatch rejected.
    fs::write(
        root.join("sting.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2025\"\n\n[dependencies]\nmid = { path = \"deps/mid\", version = \"^2.0.0\" }\n",
    )
    .unwrap();
    let (rc, _, err) = run_pkg(&["check", rs]);
    assert_ne!(rc, 0, "semver mismatch must fail");
    assert!(err.contains("version mismatch"), "unexpected err: {err}");

    // Cycle detection (2-package symlink cycle `cyc -> sub -> back -> cyc` on Unix).
    #[cfg(unix)]
    {
        let cyc = temp_dir("pkg_cycle");
        let sub = cyc.join("deps/sub");
        fs::create_dir_all(cyc.join("src")).unwrap();
        fs::create_dir_all(sub.join("src")).unwrap();
        fs::write(cyc.join("src/main.sting"), "fn main() -> i32 { return 0; }\n").unwrap();
        fs::write(sub.join("src/main.sting"), "pub fn s() -> i32 { return 0; }\n").unwrap();
        std::os::unix::fs::symlink(&cyc, sub.join("back")).unwrap();
        fs::write(
            cyc.join("sting.toml"),
            "[package]\nname = \"cyc\"\nversion = \"0.1.0\"\nedition = \"2025\"\n\n[dependencies]\nsub = { path = \"deps/sub\" }\n",
        )
        .unwrap();
        fs::write(
            sub.join("sting.toml"),
            "[package]\nname = \"sub\"\nversion = \"0.1.0\"\nedition = \"2025\"\n\n[dependencies]\nback = { path = \"back\" }\n",
        )
        .unwrap();
        let (rc, _, err) = run_pkg(&["check", cyc.to_str().unwrap()]);
        assert_ne!(rc, 0, "cycle must fail");
        assert!(err.contains("dependency cycle"), "unexpected err: {err}");
        let _ = fs::remove_dir_all(&cyc);
    }

    let _ = fs::remove_dir_all(&root);
}
