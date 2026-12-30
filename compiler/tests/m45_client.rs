//! M5 client slice: body-collecting HTTP client with a configurable response
//! body limit, truncation flag, and per-request body handles.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn tmp(tag: &str, name: &str) -> std::path::PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m45-{}-{}-{tag}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

#[derive(Clone)]
enum Reply {
    /// Full response bytes.
    Raw(Vec<u8>),
    /// Declared Content-Length but only the prefix sent, then close.
    Short {
        declared: usize,
        body: Vec<u8>,
    },
}

/// One-shot HTTP/1.1 test server. Ignores the request contents; records the
/// request line and returns `reply`. Serves `count` connections.
fn spawn_server(reply: Reply, count: usize) -> (u16, Arc<Mutex<Vec<String>>>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    let handle = thread::spawn(move || {
        for _ in 0..count {
            let (mut stream, _) = match listener.accept() {
                Ok(v) => v,
                Err(_) => break,
            };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            // Read until request head terminator.
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            log2.lock().unwrap().push(String::from_utf8_lossy(&buf).into_owned());
            match &reply {
                Reply::Raw(bytes) => {
                    let _ = stream.write_all(bytes);
                }
                Reply::Short { declared, body } => {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {declared}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(body);
                }
            }
            let _ = stream.flush();
            // Drop closes the connection.
            drop(stream);
        }
    });
    (port, log, handle)
}

fn run_program(tag: &str, main_body: &str, port: u16) -> (i32, String) {
    let dir = tmp(tag, "dir");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("probe.sting");
    let exe = dir.join("probe.exe");
    let source = format!(
        "fn main() -> i32 {{\n    let host: str = \"127.0.0.1\";\n    let port: i32 = {port};\n{main_body}\n}}\n"
    );
    std::fs::write(&src, &source).unwrap();
    let build = Command::new(sting_bin())
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile failed:\n{}\n{source}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    let code = run.status.code().unwrap_or(-99);
    let _ = std::fs::remove_dir_all(&dir);
    (code, stderr)
}

fn raw_response(status: u16, body: &[u8]) -> Reply {
    let mut bytes = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    bytes.extend_from_slice(body);
    Reply::Raw(bytes)
}

#[test]
fn body_roundtrip_within_limit_and_status_reported() {
    let body: Vec<u8> = (0u16..64).map(|i| (i * 3 + 5) as u8).collect();
    let (port, _log, server) = spawn_server(raw_response(200, &body), 1);
    let main_body = r#"    let st: i32 = http_get_body(host, port, "/blob");
    if st != 200 { return 10; }
    if http_client_status() != 200 { return 11; }
    if http_client_is_body_capped() != 0 { return 12; }
    let b: Buf = http_client_last_body();
    if buf_len(b) != 64 { return 14; }
    if buf_get(b, 0) != 5 { return 15; }
    if buf_get(b, 63) != 194 { return 16; }
    if buf_get(b, 64) != -3 { return 17; }
    if buf_get(b, -1) != -3 { return 18; }
    return 0;"#;
    let (code, err) = run_program("roundtrip", main_body, port);
    server.join().unwrap();
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn body_over_limit_is_truncated_and_flagged_capped() {
    // 100-byte body, 37-byte limit: handle holds 37 bytes, capped = 1.
    let body: Vec<u8> = (0..100u8).collect();
    let (port, _log, server) = spawn_server(raw_response(200, &body), 1);
    let main_body = r#"    if http_client_set_limit(37) != 0 { return 10; }
    if http_client_set_limit(-1) != -1 { return 11; }
    let st: i32 = http_get_body(host, port, "/big");
    if st != 200 { return 12; }
    if http_client_is_body_capped() != 1 { return 13; }
    let b: Buf = http_client_last_body();
    if buf_len(b) != 37 { return 14; }
    if buf_get(b, 0) != 0 { return 15; }
    if buf_get(b, 36) != 36 { return 16; }
    if buf_get(b, 37) != -3 { return 17; }
    return 0;"#;
    let (code, err) = run_program("truncate", main_body, port);
    server.join().unwrap();
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn exact_limit_is_not_capped_and_zero_limit_works() {
    let body = b"0123456789".to_vec();
    let (port, _log, server) = spawn_server(raw_response(200, &body), 1);
    let main_body = r#"    if http_client_set_limit(10) != 0 { return 10; }
    let st: i32 = http_get_body(host, port, "/ten");
    if st != 200 { return 11; }
    if http_client_is_body_capped() != 0 { return 12; }
    if buf_len(http_client_last_body()) != 10 { return 13; }
    if buf_get(http_client_last_body(), 9) != 57 { return 14; }
    return 0;"#;
    let (code, err) = run_program("exact-limit", main_body, port);
    server.join().unwrap();
    assert_eq!(code, 0, "stderr: {err}");

    let (port2, _log2, server2) = spawn_server(raw_response(200, &body), 1);
    let main_body2 = r#"    if http_client_set_limit(0) != 0 { return 20; }
    let st: i32 = http_get_body(host, port, "/ten");
    if st != 200 { return 21; }
    if http_client_is_body_capped() != 1 { return 22; }
    if buf_len(http_client_last_body()) != 0 { return 23; }
    return 0;"#;
    let (code2, err2) = run_program("zero-limit", main_body2, port2);
    server2.join().unwrap();
    assert_eq!(code2, 0, "stderr: {err2}");
}

#[test]
fn short_response_against_content_length_is_flagged() {
    let (port, _log, server) = spawn_server(
        Reply::Short {
            declared: 50,
            body: b"only-ten!!".to_vec(),
        },
        1,
    );
    let main_body = r#"    let st: i32 = http_get_body(host, port, "/short");
    if st != 200 { return 10; }
    if http_client_is_body_capped() != 1 { return 11; }
    if buf_len(http_client_last_body()) != 10 { return 12; }
    return 0;"#;
    let (code, err) = run_program("short", main_body, port);
    server.join().unwrap();
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn post_body_and_header_variant_and_second_request_replaces_handle() {
    let (port, log, server) = spawn_server(raw_response(200, b"reply"), 2);
    let main_body = r#"    let st: i32 = http_post_body(host, port, "/echo", "ping-body");
    if st != 200 { return 10; }
    let first: Buf = http_client_last_body();
    if buf_len(first) != 5 { return 12; }
    let st2: i32 = http_get_header_body(host, port, "/hdr", "X-Test", "yes");
    if st2 != 200 { return 13; }
    let second: Buf = http_client_last_body();
    if buf_len(second) != 5 { return 15; }
    if buf_get(second, 0) != 114 { return 16; }
    if http_client_clear() != 0 { return 17; }
    if http_client_status() != -1 { return 18; }
    if http_client_is_body_capped() != 0 { return 19; }
    return 0;"#;
    let (code, err) = run_program("post-header", main_body, port);
    server.join().unwrap();
    assert_eq!(code, 0, "stderr: {err}");
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 2);
    assert!(log[0].starts_with("POST /echo HTTP/1.1"), "request 1: {:?}", log[0]);
    assert!(log[0].contains("Content-Length: 9"), "request 1: {:?}", log[0]);
    assert!(log[0].ends_with("ping-body"), "request 1: {:?}", log[0]);
    assert!(log[1].starts_with("GET /hdr HTTP/1.1"), "request 2: {:?}", log[1]);
    assert!(log[1].contains("X-Test: yes"), "request 2: {:?}", log[1]);
}

#[test]
fn large_body_grows_beyond_64k_and_reports_full_length() {
    // 70,000 bytes: exercises heap growth past the initial small buffer.
    let body: Vec<u8> = (0..70000u32).map(|i| (i % 251) as u8).collect();
    let (port, _log, server) = spawn_server(raw_response(200, &body), 1);
    let main_body = r#"    if http_client_set_limit(100000) != 0 { return 10; }
    let st: i32 = http_get_body(host, port, "/large");
    if st != 200 { return 11; }
    if http_client_is_body_capped() != 0 { return 12; }
    let b: Buf = http_client_last_body();
    if buf_len(b) != 70000 { return 13; }
    if buf_get(b, 0) != 0 { return 14; }
    if buf_get(b, 69999) != 221 { return 15; }
    return 0;"#;
    let (code, err) = run_program("large", main_body, port);
    server.join().unwrap();
    assert_eq!(code, 0, "stderr: {err}");
}
