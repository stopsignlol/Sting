//! Runtime index checks, user-written `str`, hostname DNS (localhost only).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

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
        "sting-m13-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn compile(src: &Path, out: &Path) -> std::process::Output {
    Command::new(sting_bin())
        .arg(src)
        .arg("-o")
        .arg(out)
        .output()
        .expect("failed to run sting")
}

fn write_src(name: &str, src: &str) -> PathBuf {
    let p = tmp_name("src", name).with_extension("sting");
    std::fs::write(&p, src).unwrap();
    p
}

fn has_line_col(stderr: &str) -> bool {
    stderr.lines().any(|line| {
        let line = line.trim();
        line.contains("-->") && line.matches(':').count() >= 2
    })
}

fn assert_sting_error(src: &Path, name: &str, needle: &str) {
    let out = tmp_name("exe", name).with_extension("exe");
    if out.exists() {
        let _ = std::fs::remove_file(&out);
    }
    let output = compile(src, &out);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "expected sting error for {name}, got success. stderr:\n{stderr}"
    );
    assert!(stderr.contains("error:"), "{stderr}");
    assert!(has_line_col(&stderr), "{stderr}");
    assert!(
        stderr.contains(needle),
        "expected `{needle}` in {name}:\n{stderr}"
    );
    assert!(!stderr.contains("cl.exe"), "leaked to cl.exe:\n{stderr}");
    assert!(!out.exists(), "must not emit an exe for {name}");
}

fn compile_and_run(rel: &str) -> i32 {
    let src = repo_root().join(rel);
    let out = tmp_name("exe", "run").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on {rel}:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out).status().unwrap().code().unwrap();
    let _ = std::fs::remove_file(&out);
    code
}

#[test]
fn return_42_still_exits_42() {
    assert_eq!(compile_and_run("examples/return_42.sting"), 42);
}

#[test]
fn constant_index_oob_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/const_index_oob.sting");
    assert_sting_error(&src, "const_index_oob", "out of bounds");
}

#[test]
fn runtime_array_index_oob_aborts() {
    let src = repo_root().join("examples/index_oob.sting");
    let out = tmp_name("exe", "index_oob").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on index_oob:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "oob index must abort; stderr:\n{stderr}");
    assert!(
        stderr.contains("index out of bounds"),
        "expected bounds message, got:\n{stderr}"
    );
}

#[test]
fn runtime_slice_index_oob_aborts() {
    let src = write_src(
        "slice_oob",
        "fn take(xs: [i32], i: i32) -> i32 { return xs[i]; } fn main() -> i32 { let a: [i32; 2] = [1, 2]; return take(a, 2); }\n",
    );
    let out = tmp_name("exe", "slice_oob").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on slice oob:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "slice oob must abort; stderr:\n{stderr}");
    assert!(
        stderr.contains("index out of bounds"),
        "expected bounds message, got:\n{stderr}"
    );
}

#[test]
fn runtime_array_index_ok() {
    let src = write_src(
        "index_ok",
        "fn main() -> i32 { let a: [i32; 2] = [7, 9]; let i: i32 = 1; return a[i]; }\n",
    );
    let out = tmp_name("exe", "index_ok").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on index_ok:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out).status().unwrap().code().unwrap();
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    assert_eq!(code, 9);
}

#[test]
fn str_let_param_return_exits_11() {
    assert_eq!(compile_and_run("examples/str_hi.sting"), 11);
}

#[test]
fn str_where_i32_required_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/string_as_i32.sting");
    assert_sting_error(&src, "string_as_i32", "str");
}

#[test]
fn http_get_byte_hi_still_72() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port() as i32;
    let src = write_src(
        "http_hi",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port}, \"/\", 0); }}\n"
        ),
    );
    let out = tmp_name("exe", "http_hi").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_get_byte:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = thread::spawn(move || {
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(peer.ip().is_loopback());
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nHi!")
            .unwrap();
    });
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().unwrap();
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 72, "http_get_byte Hi! [0] stderr:\n{stderr}");
}

#[test]
fn localhost_hostname_http_get() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port() as i32;
    let src = write_src(
        "http_localname",
        &format!("fn main() -> i32 {{ return http_get(\"localhost\", {port}, \"/\"); }}\n"),
    );
    let out = tmp_name("exe", "http_localname").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on localhost http_get:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = thread::spawn(move || {
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(
            peer.ip().is_loopback(),
            "peer was {}, not loopback",
            peer.ip()
        );
        let mut buf = [0u8; 1024];
        let n = stream.read(&mut buf).unwrap_or(0);
        assert!(n > 0);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().unwrap();
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 200, "localhost http_get stderr:\n{stderr}");
}

#[test]
fn unresolved_hostname_is_runtime_error() {
    let src = write_src(
        "dns_fail",
        "fn main() -> i32 { return tcp_ask(\"this.host.does.not.resolve.invalid\", 1, \"hi\"); }\n",
    );
    let out = tmp_name("exe", "dns_fail").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on dns_fail:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "unresolved host must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("host not found") || stderr.contains("invalid tcp host"),
        "expected resolve error, got:\n{stderr}"
    );
}
