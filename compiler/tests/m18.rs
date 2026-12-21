//! Smallest HTTP/1.1 POST. Local 127.0.0.1 only. Not TLS, HTTP/2, cookies, or redirects.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

static SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default)]
struct Observed {
    method: String,
    path: String,
    content_length: Option<usize>,
    body: Vec<u8>,
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m18-{}-{}-{kind}-{name}",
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

fn parse_content_length(headers: &str) -> Option<usize> {
    for line in headers.split("\r\n") {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("content-length:") {
            return rest.trim().parse().ok();
        }
    }
    None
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
                if let Some(i) = header_end(&buf) {
                    let headers = std::str::from_utf8(&buf[..i]).unwrap_or("");
                    let cl = parse_content_length(headers).unwrap_or(0);
                    if buf.len() >= i + 4 + cl {
                        buf.truncate(i + 4 + cl);
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    buf
}

fn parse_observed(raw: &[u8]) -> Observed {
    let Some(i) = header_end(raw) else {
        return Observed {
            method: String::new(),
            path: String::new(),
            content_length: None,
            body: raw.to_vec(),
        };
    };
    let headers = std::str::from_utf8(&raw[..i]).unwrap_or("");
    let mut lines = headers.split("\r\n");
    let req = lines.next().unwrap_or("");
    let mut parts = req.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let content_length = parse_content_length(headers);
    let body = raw[i + 4..].to_vec();
    Observed {
        method,
        path,
        content_length,
        body,
    }
}

fn accept_post(
    listener: TcpListener,
    reply: &'static [u8],
    slot: Arc<Mutex<Observed>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        listener.set_nonblocking(false).expect("blocking accept");
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(
            peer.ip().is_loopback(),
            "peer was {}, not loopback",
            peer.ip()
        );
        let raw = read_http_request(&mut stream);
        let seen = parse_observed(&raw);
        *slot.lock().unwrap() = seen;
        stream.write_all(reply).expect("write reply");
    })
}

fn accept_and_write(listener: TcpListener, reply: &'static [u8]) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        listener.set_nonblocking(false).expect("blocking accept");
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(peer.ip().is_loopback());
        let mut buf = [0u8; 1024];
        let n = stream.read(&mut buf).unwrap_or(0);
        assert!(n > 0, "expected request bytes");
        stream.write_all(reply).expect("write reply");
    })
}

#[test]
fn return_42_still_exits_42() {
    assert_eq!(compile_and_run("examples/return_42.sting"), 42);
}

#[test]
fn http_get_local_200_still_works() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_get_200",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port}, \"/\"); }}\n"),
    );
    let out = tmp_name("exe", "http_get_200").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_get 200:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let run = Command::new(&out).output().expect("run http");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 200, "http_get stderr:\n{stderr}");
}

#[test]
fn http_post_local_201_observes_method_and_body() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_post",
        &format!(
            "fn main() -> i32 {{ return http_post(\"127.0.0.1\", {port}, \"/submit\", \"ping\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "http_post").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_post:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let slot = Arc::new(Mutex::new(Observed::default()));
    let handle = accept_post(
        listener,
        b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        slot.clone(),
    );
    let run = Command::new(&out).output().expect("run http_post");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let seen = slot.lock().unwrap().clone();
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(seen.method, "POST", "observed {seen:?}");
    assert_eq!(seen.path, "/submit", "observed {seen:?}");
    assert_eq!(seen.content_length, Some(4), "observed {seen:?}");
    assert_eq!(seen.body, b"ping", "observed {seen:?}");
    assert_eq!(code, 201, "http_post stderr:\n{stderr}");
}

#[test]
fn http_post_non_http_reply_exits_nonzero() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_post_junk",
        &format!(
            "fn main() -> i32 {{ return http_post(\"127.0.0.1\", {port}, \"/\", \"x\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "http_post_junk").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on non-HTTP POST program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let slot = Arc::new(Mutex::new(Observed::default()));
    let handle = accept_post(listener, b"hello", slot);
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "non-HTTP must not succeed; stderr:\n{stderr}");
    assert_ne!(code, 200, "must not invent status 200; stderr:\n{stderr}");
    assert!(
        stderr.contains("not an HTTP response"),
        "expected non-HTTP message, got:\n{stderr}"
    );
}

#[test]
fn http_post_connection_refused_exits_nonzero() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port() as i32;
    drop(listener);
    thread::sleep(Duration::from_millis(20));
    let src = write_src(
        "http_post_refused",
        &format!(
            "fn main() -> i32 {{ return http_post(\"127.0.0.1\", {port}, \"/\", \"x\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "http_post_refused").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on POST refused program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "connection refused must not succeed; stderr:\n{stderr}");
    assert_ne!(code, 200, "must not invent status 200; stderr:\n{stderr}");
    assert!(
        stderr.contains("connection refused"),
        "expected refused message, got:\n{stderr}"
    );
}
