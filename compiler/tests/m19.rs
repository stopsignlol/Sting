//! `http_post_byte`: same POST as `http_post`, one response-body byte.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;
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
        "sting-m19-{}-{}-{kind}-{name}",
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

fn serve_once() -> (TcpListener, i32) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
    let addr = listener.local_addr().unwrap();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    (listener, addr.port() as i32)
}

fn header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn read_http_request(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("read timeout");
    let mut buf = Vec::new();
    let mut tmp = [0u8; 512];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if header_end(&buf).is_some() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    buf
}

fn accept_and_write(listener: TcpListener, reply: &'static [u8]) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        listener.set_nonblocking(false).expect("blocking accept");
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(peer.ip().is_loopback());
        let raw = read_http_request(&mut stream);
        assert!(!raw.is_empty(), "expected request bytes");
        stream.write_all(reply).expect("write reply");
    })
}

#[test]
fn return_42_still_exits_42() {
    assert_eq!(compile_and_run("examples/return_42.sting"), 42);
}

#[test]
fn http_post_byte_ok_index_0_exits_79() {
    let (listener, port) = serve_once();
    let src = write_src(
        "post_byte_ok",
        &format!(
            "fn main() -> i32 {{ return http_post_byte(\"127.0.0.1\", {port}, \"/submit\", \"ping\", 0); }}\n"
        ),
    );
    let out = tmp_name("exe", "post_byte_ok").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_post_byte:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 201 Created\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK",
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 79, "http_post_byte OK[0] stderr:\n{stderr}");
}

#[test]
fn http_post_byte_past_body_exits_1() {
    let (listener, port) = serve_once();
    let src = write_src(
        "post_byte_oob",
        &format!(
            "fn main() -> i32 {{ return http_post_byte(\"127.0.0.1\", {port}, \"/submit\", \"ping\", 2); }}\n"
        ),
    );
    let out = tmp_name("exe", "post_byte_oob").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_post_byte oob:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 201 Created\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK",
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 1, "past-body must exit 1; stderr:\n{stderr}");
    assert_ne!(code, 0);
    assert!(
        stderr.contains("http body index out of range"),
        "expected range error, got:\n{stderr}"
    );
}

#[test]
fn http_post_still_returns_status() {
    let (listener, port) = serve_once();
    let src = write_src(
        "post_status",
        &format!(
            "fn main() -> i32 {{ return http_post(\"127.0.0.1\", {port}, \"/submit\", \"ping\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "post_status").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_post:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 201, "http_post stderr:\n{stderr}");
}

#[test]
fn http_get_local_200_still_works() {
    let (listener, port) = serve_once();
    let src = write_src(
        "get_200",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port}, \"/\"); }}\n"),
    );
    let out = tmp_name("exe", "get_200").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_get:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 200, "http_get stderr:\n{stderr}");
}
