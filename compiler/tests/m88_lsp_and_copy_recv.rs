//! M88: Seed bugfixes (`#162` `&CopyStruct` calling by-value `self` method,
//! `#176` closure tails inside `if let` / blocks) and zero-dependency `sting lsp`.

use std::fs;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m88_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run(tag: &str, src: &str) -> (i32, String) {
    let dir = temp_dir(tag);
    let prog = sting::check_source_in("test.sting", src, Some(&dir)).expect("check failed");
    let c_src = sting::codegen::emit_c(&prog);
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, &c_src).expect("write prog.c");

    let gcc = Command::new("gcc")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function"])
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

fn lsp_frame(json: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{}", json.len(), json)
}

fn read_lsp_frame<R: BufRead>(r: &mut R) -> String {
    let mut len = 0usize;
    let mut line = String::new();
    loop {
        line.clear();
        let n = r.read_line(&mut line).expect("read header");
        assert!(n > 0, "unexpected EOF reading LSP frame header");
        let t = line.trim_end_matches(&['\r', '\n'][..]);
        if t.is_empty() {
            break;
        }
        if let Some((k, v)) = t.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().expect("parse Content-Length");
            }
        }
    }
    let mut buf = vec![0u8; len];
    std::io::Read::read_exact(r, &mut buf).expect("read body");
    String::from_utf8(buf).expect("utf8 body")
}

#[test]
fn copy_struct_by_value_self_on_ref_and_mut_ref() {
    let src = r#"
copy struct Point {
    x: i32,
    y: i32,
}

impl Point {
    fn sum(self) -> i32 {
        return self.x + self.y;
    }

    fn bump(&mut self, dx: i32) {
        self.x = self.x + dx;
    }
}

fn read_ref(p: &Point) -> i32 {
    let direct: i32 = p.sum();
    let hoisted: i32 = if p.sum() > 0 { p.sum() } else { 0 };
    if direct != hoisted {
        return -1;
    }
    return direct;
}

fn read_mut_ref(p: &mut Point) -> i32 {
    p.bump(3);
    return p.sum();
}

fn main() -> i32 {
    let mut pt = Point { x: 10, y: 5 };
    if read_ref(&pt) != 15 { return 1; }
    if read_mut_ref(&mut pt) != 18 { return 2; }
    if pt.sum() != 18 { return 3; }
    return 0;
}
"#;
    let (code, err) = build_and_run("copy_recv", src);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn if_let_closure_tail_parses_and_runs() {
    let src = r#"
fn apply(x: i32, f: fn(i32) -> i32) -> i32 {
    return f(x);
}

fn main() -> i32 {
    let o: Option<i32> = Option::Some(1);
    let f: fn(i32) -> i32 = if let Option::Some(_v) = o {
        |x| x + 10
    } else {
        |x| x - 10
    };
    if apply(5, f) != 15 { return 1; }
    return 0;
}
"#;
    let (code, err) = build_and_run("if_let_cl", src);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn sting_lsp_end_to_end_stdio() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let mut child = Command::new(bin)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sting lsp");

    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    // 1. initialize
    stdin
        .write_all(
            lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}")
                .as_bytes(),
        )
        .unwrap();
    stdin.flush().unwrap();
    let init = read_lsp_frame(&mut stdout);
    assert!(init.contains("\"textDocumentSync\":1"), "{init}");
    assert!(init.contains("\"documentFormattingProvider\":true"), "{init}");
    assert!(init.contains("\"documentSymbolProvider\":true"), "{init}");

    // 2. initialized
    stdin
        .write_all(
            lsp_frame("{\"jsonrpc\":\"2.0\",\"method\":\"initialized\",\"params\":{}}").as_bytes(),
        )
        .unwrap();
    stdin.flush().unwrap();

    // 3. didOpen with type error -> publishDiagnostics has error at 0-based line/char.
    let bad_src = "fn main() -> i32 {\n    return missing_var;\n}\n";
    let open_msg = format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///tmp/t.sting\",\"languageId\":\"sting\",\"version\":1,\"text\":{}}}}}}}",
        sting::diag::json_string(bad_src)
    );
    stdin.write_all(lsp_frame(&open_msg).as_bytes()).unwrap();
    stdin.flush().unwrap();
    let diag_err = read_lsp_frame(&mut stdout);
    assert!(diag_err.contains("textDocument/publishDiagnostics"), "{diag_err}");
    assert!(diag_err.contains("\"line\":1"), "{diag_err}");
    assert!(diag_err.contains("\"severity\":1"), "{diag_err}");
    assert!(diag_err.contains("missing_var"), "{diag_err}");

    // 4. didChange to valid unformatted code -> empty diagnostics.
    let good_src = "struct Point{x:i32,y:i32}\nenum Color{Red,Blue}\nimpl Point{fn sum(self)->i32{return self.x+self.y;}}\nfn main()->i32{let p=Point{x:1,y:2};return p.sum();}\n";
    let change_msg = format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didChange\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///tmp/t.sting\",\"version\":2}},\"contentChanges\":[{{\"text\":{}}}]}}}}",
        sting::diag::json_string(good_src)
    );
    stdin.write_all(lsp_frame(&change_msg).as_bytes()).unwrap();
    stdin.flush().unwrap();
    let diag_ok = read_lsp_frame(&mut stdout);
    assert!(diag_ok.contains("\"diagnostics\":[]"), "{diag_ok}");

    // 5. documentSymbol -> Point, Color, Point::sum, main.
    stdin
        .write_all(
            lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/documentSymbol\",\"params\":{\"textDocument\":{\"uri\":\"file:///tmp/t.sting\"}}}")
                .as_bytes(),
        )
        .unwrap();
    stdin.flush().unwrap();
    let syms = read_lsp_frame(&mut stdout);
    assert!(syms.contains("\"Point\""), "{syms}");
    assert!(syms.contains("\"Color\""), "{syms}");
    assert!(syms.contains("\"Point::sum\""), "{syms}");
    assert!(syms.contains("\"main\""), "{syms}");

    // 6. formatting -> returns TextEdit matching fmt::format_source.
    stdin
        .write_all(
            lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"textDocument/formatting\",\"params\":{\"textDocument\":{\"uri\":\"file:///tmp/t.sting\"}}}")
                .as_bytes(),
        )
        .unwrap();
    stdin.flush().unwrap();
    let fmt_resp = read_lsp_frame(&mut stdout);
    assert!(fmt_resp.contains("\"newText\":"), "{fmt_resp}");
    assert!(fmt_resp.contains("struct Point"), "{fmt_resp}");

    // 7. malformed JSON -> -32700 error, server stays alive.
    stdin.write_all(lsp_frame("{not valid json").as_bytes()).unwrap();
    stdin.flush().unwrap();
    let parse_err = read_lsp_frame(&mut stdout);
    assert!(parse_err.contains("-32700"), "{parse_err}");

    // 8. shutdown + exit -> exit 0.
    stdin
        .write_all(
            lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"shutdown\",\"params\":null}")
                .as_bytes(),
        )
        .unwrap();
    stdin
        .write_all(lsp_frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\",\"params\":null}").as_bytes())
        .unwrap();
    stdin.flush().unwrap();
    let shut = read_lsp_frame(&mut stdout);
    assert!(shut.contains("\"id\":4") && shut.contains("\"result\":null"), "{shut}");

    let status = child.wait().expect("wait lsp");
    assert_eq!(status.code(), Some(0));
}

#[test]
fn lsp_unit_edge_cases() {
    // Missing shutdown before exit -> rc 1.
    let input = lsp_frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}");
    let mut out = Vec::new();
    let rc = sting::lsp::run_io(Cursor::new(input.as_bytes()), &mut out);
    assert_eq!(rc, 1);

    // Oversized Content-Length rejected cleanly without panic.
    let huge = "Content-Length: 999999999\r\n\r\n";
    let mut out2 = Vec::new();
    let rc2 = sting::lsp::run_io(Cursor::new(huge.as_bytes()), &mut out2);
    assert_eq!(rc2, 1);
    let text2 = String::from_utf8(out2).unwrap();
    assert!(text2.contains("-32700"), "{text2}");

    // Formatting on syntax error returns null without crashing; didClose clears diagnostics.
    let bad = "fn main( {\n";
    let mut seq = String::new();
    seq.push_str(&lsp_frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///tmp/b.sting\",\"text\":{}}}}}}}",
        sting::diag::json_string(bad)
    )));
    seq.push_str(&lsp_frame(
        "{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"textDocument/formatting\",\"params\":{\"textDocument\":{\"uri\":\"file:///tmp/b.sting\"}}}",
    ));
    seq.push_str(&lsp_frame(
        "{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didClose\",\"params\":{\"textDocument\":{\"uri\":\"file:///tmp/b.sting\"}}}",
    ));
    seq.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":10,\"method\":\"shutdown\"}"));
    seq.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"));

    let mut out3 = Vec::new();
    let rc3 = sting::lsp::run_io(Cursor::new(seq.as_bytes()), &mut out3);
    assert_eq!(rc3, 0);
    let mut r = BufReader::new(Cursor::new(out3));
    let _d = read_lsp_frame(&mut r);
    let fmt_null = read_lsp_frame(&mut r);
    assert!(fmt_null.contains("\"id\":9") && fmt_null.contains("\"result\":null"), "{fmt_null}");
    let cleared = read_lsp_frame(&mut r);
    assert!(cleared.contains("\"diagnostics\":[]"), "{cleared}");
    let _s = read_lsp_frame(&mut r);
}
