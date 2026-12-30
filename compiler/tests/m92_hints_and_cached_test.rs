//! M92: Machine-readable auto-fix hints (`diag`/`check`/`lsp`) and
//! dependency-hash selective `sting test --changed` / `sting pkg test --changed`.

use std::fs;
use std::io::{BufRead, BufReader, Cursor};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m92_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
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
fn structured_hints_human_json_and_lsp() {
    // 1. Backwards compat: error with hint = None omits `"hint"` from JSON and `help:` from human.
    let no_hint = sting::check_source_in("t.sting", "fn main() -> i32 { return nope; }\n", None)
        .unwrap_err();
    assert!(no_hint.hint.is_none());
    let j0 = no_hint.render_json();
    assert!(!j0.contains("\"hint\""), "{j0}");
    let h0 = no_hint.render();
    assert!(!h0.contains("help:"), "{h0}");

    // 2. Missing capability hint in human + JSON.
    let cap_err = sting::check_source_in(
        "t.sting",
        "fn bad() -> i32 needs() { println(\"hi\"); return 0; }\nfn main() -> i32 { return 0; }\n",
        None,
    )
    .unwrap_err();
    assert!(cap_err.hint.is_some(), "{cap_err}");
    assert!(cap_err.render().contains("help:"), "{}", cap_err.render());
    assert!(cap_err.render_json().contains("\"hint\":"), "{}", cap_err.render_json());

    // 3. Immutable assignment hint.
    let imm_err = sting::check_source_in(
        "t.sting",
        "fn main() -> i32 { let x: i32 = 1; x = 2; return x; }\n",
        None,
    )
    .unwrap_err();
    assert!(imm_err.hint.as_deref().unwrap_or("").contains("let mut"), "{imm_err}");

    // 4. Mixed int operand hint.
    let mix_err = sting::check_source_in(
        "t.sting",
        "fn main() -> i32 { let a: i32 = 1; let b: i64 = 2; return if a == b { 1 } else { 0 }; }\n",
        None,
    )
    .unwrap_err();
    assert!(mix_err.hint.as_deref().unwrap_or("").contains("as "), "{mix_err}");

    // 5. Aliased `&mut` reborrow hint.
    let alias_err = sting::check_source_in(
        "t.sting",
        "fn f(a: &mut i32, b: &mut i32) -> i32 { return 0; }\nfn main() -> i32 { let mut x: i32 = 1; return f(&mut x, &mut x); }\n",
        None,
    )
    .unwrap_err();
    assert!(alias_err.hint.as_deref().unwrap_or("").contains("overlapping"), "{alias_err}");

    // 6. LSP publishDiagnostics appends `help:` hint.
    let bad_src = "fn main() -> i32 { let x: i32 = 1; x = 2; return x; }\n";
    let mut seq = String::new();
    seq.push_str(&lsp_frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///tmp/h.sting\",\"text\":{}}}}}}}",
        sting::diag::json_string(bad_src)
    )));
    seq.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"shutdown\"}"));
    seq.push_str(&lsp_frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"));

    let mut out = Vec::new();
    let rc = sting::lsp::run_io(Cursor::new(seq.as_bytes()), &mut out);
    assert_eq!(rc, 0);
    let mut r = BufReader::new(Cursor::new(out));
    let diag = read_lsp_frame(&mut r);
    assert!(diag.contains("help:"), "{diag}");
    assert!(diag.contains("let mut"), "{diag}");
}

#[test]
fn test_changed_skips_execution_invalidates_on_mod_and_clears_on_fail() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let dir = temp_dir("changed");
    let marker = dir.join("runs.log");
    let marker_str = marker.to_str().unwrap().replace('\\', "/");
    let helper = dir.join("helper.sting");
    let main_file = dir.join("main.sting");
    let out_exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });

    fs::write(&helper, "pub fn val() -> i32 { return 0; }\n").unwrap();
    fs::write(
        &main_file,
        format!(
            "mod helper;\nfn main() -> i32 {{\n    let _w = file_write(\"{marker_str}\", \"ran\");\n    return helper::val();\n}}\n"
        ),
    )
    .unwrap();

    // 1. Cold run compiles + executes + writes marker + `.sting-test-ok`.
    let r1 = Command::new(bin)
        .args([
            "test",
            "--changed",
            main_file.to_str().unwrap(),
            "-o",
            out_exe.to_str().unwrap(),
        ])
        .output()
        .expect("cold sting test --changed");
    assert!(r1.status.success(), "stderr: {}", String::from_utf8_lossy(&r1.stderr));
    assert!(marker.exists(), "cold run must execute binary");
    let _ = fs::remove_file(&marker);

    // 2. Warm run skips execution (marker MUST NOT be recreated!).
    let r2 = Command::new(bin)
        .args([
            "test",
            "--changed",
            main_file.to_str().unwrap(),
            "-o",
            out_exe.to_str().unwrap(),
        ])
        .output()
        .expect("warm sting test --changed");
    assert!(r2.status.success(), "stderr: {}", String::from_utf8_lossy(&r2.stderr));
    assert!(
        String::from_utf8_lossy(&r2.stdout).contains("cached pass:"),
        "stdout: {}",
        String::from_utf8_lossy(&r2.stdout)
    );
    assert!(!marker.exists(), "warm --changed run must skip executing the binary");

    // 3. Editing imported `mod` file invalidates cache and triggers re-run.
    fs::write(&helper, "pub fn val() -> i32 { return 0; } // changed\n").unwrap();
    let r3 = Command::new(bin)
        .args([
            "test",
            "--changed",
            main_file.to_str().unwrap(),
            "-o",
            out_exe.to_str().unwrap(),
        ])
        .output()
        .expect("invalidated sting test --changed");
    assert!(r3.status.success(), "stderr: {}", String::from_utf8_lossy(&r3.stderr));
    assert!(marker.exists(), "mod edit must invalidate cache and execute binary");
    let _ = fs::remove_file(&marker);

    // 4. Failing test exits non-zero and clears `.sting-test-ok`.
    fs::write(&helper, "pub fn val() -> i32 { return 2; }\n").unwrap();
    let r4 = Command::new(bin)
        .args([
            "test",
            "--changed",
            main_file.to_str().unwrap(),
            "-o",
            out_exe.to_str().unwrap(),
        ])
        .output()
        .expect("failing sting test --changed");
    assert_eq!(r4.status.code(), Some(2));
    let mut ok_sidecar = out_exe.as_os_str().to_os_string();
    ok_sidecar.push(".sting-test-ok");
    assert!(
        !std::path::PathBuf::from(&ok_sidecar).exists(),
        "failing test must clear .sting-test-ok"
    );

    // 5. `sting pkg test --changed` caches passing package run.
    let pkg_dir = dir.join("pkgapp");
    let pd = pkg_dir.to_str().unwrap();
    assert!(Command::new(bin).args(["pkg", "init", pd]).status().unwrap().success());
    let p1 = Command::new(bin).args(["pkg", "test", "--changed", pd]).output().unwrap();
    assert!(p1.status.success(), "stderr: {}", String::from_utf8_lossy(&p1.stderr));
    let p2 = Command::new(bin).args(["pkg", "test", "--changed", pd]).output().unwrap();
    assert!(p2.status.success(), "stderr: {}", String::from_utf8_lossy(&p2.stderr));
    assert!(
        String::from_utf8_lossy(&p2.stdout).contains("cached pass:"),
        "stdout: {}",
        String::from_utf8_lossy(&p2.stdout)
    );

    let _ = fs::remove_dir_all(&dir);
}
