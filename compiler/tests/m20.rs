//! One extra request header on GET and POST. Local 127.0.0.1 only.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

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
        "sting-m20-{}-{}-{kind}-{name}",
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

fn accept_capture(
    listener: TcpListener,
    reply: &'static [u8],
    slot: Arc<Mutex<Vec<u8>>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        listener.set_nonblocking(false).expect("blocking accept");
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(peer.ip().is_loopback());
        let raw = read_http_request(&mut stream);
        *slot.lock().unwrap() = raw;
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

fn header_lines(raw: &[u8]) -> Vec<String> {
    let i = header_end(raw).unwrap_or(raw.len());
    let headers = std::str::from_utf8(&raw[..i]).unwrap_or("");
    headers.split("\r\n").map(|s| s.to_string()).collect()
}

#[test]
fn return_42_still_exits_42() {
    assert_eq!(compile_and_run("examples/return_42.sting"), 42);
}

#[test]
fn http_get_header_x_sting_yes_is_observed() {
    let (listener, port) = serve_once();
    let src = write_src(
        "get_hdr",
        &format!(
            "fn main() -> i32 {{ return http_get_header(\"127.0.0.1\", {port}, \"/\", \"X-Sting\", \"yes\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "get_hdr").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_get_header:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let slot = Arc::new(Mutex::new(Vec::new()));
    let handle = accept_capture(
        listener,
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        slot.clone(),
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let raw = slot.lock().unwrap().clone();
    let lines = header_lines(&raw);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        lines.iter().any(|l| l == "X-Sting: yes"),
        "expected header line X-Sting: yes, got {lines:?}\nraw:\n{}",
        String::from_utf8_lossy(&raw)
    );
    assert_eq!(code, 200, "http_get_header stderr:\n{stderr}");
}

#[test]
fn http_post_header_x_sting_yes_is_observed() {
    let (listener, port) = serve_once();
    let src = write_src(
        "post_hdr",
        &format!(
            "fn main() -> i32 {{ return http_post_header(\"127.0.0.1\", {port}, \"/submit\", \"ping\", \"X-Sting\", \"yes\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "post_hdr").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_post_header:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let slot = Arc::new(Mutex::new(Vec::new()));
    let handle = accept_capture(
        listener,
        b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        slot.clone(),
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let raw = slot.lock().unwrap().clone();
    let lines = header_lines(&raw);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        lines.iter().any(|l| l == "X-Sting: yes"),
        "expected header line X-Sting: yes, got {lines:?}\nraw:\n{}",
        String::from_utf8_lossy(&raw)
    );
    assert_eq!(code, 201, "http_post_header stderr:\n{stderr}");
}

#[test]
fn header_value_with_crlf_is_rejected_before_send() {
    let (listener, port) = serve_once();
    let src = write_src(
        "hdr_crlf",
        &format!(
            "fn main() -> i32 {{ return http_get_header(\"127.0.0.1\", {port}, \"/\", \"X-Test\", \"abc\\r\\nX-Inject: 1\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "hdr_crlf").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "decoded \\r\\n must compile (string escapes); sting failed:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let slot: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
    let stop = Arc::new(AtomicBool::new(false));
    let slot2 = slot.clone();
    let stop2 = stop.clone();
    let handle = thread::spawn(move || {
        listener.set_nonblocking(true).expect("nonblocking accept");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            match listener.accept() {
                Ok((mut stream, peer)) => {
                    assert!(peer.ip().is_loopback());
                    let raw = read_http_request(&mut stream);
                    *slot2.lock().unwrap() = Some(raw);
                    return;
                }
                Err(_) => {
                    if stop2.load(Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    });
    let run = Command::new(&out).output().expect("run");
    stop.store(true, Ordering::SeqCst);
    handle.join().expect("listener thread");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let seen = slot.lock().unwrap().clone();
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        seen.is_none(),
        "CR/LF header must not send a request; captured:\n{}",
        String::from_utf8_lossy(seen.as_deref().unwrap_or(&[]))
    );
    assert_ne!(code, 0, "injection must not succeed; stderr:\n{stderr}");
    assert_ne!(code, 200, "must not return a status after injection; stderr:\n{stderr}");
    assert!(
        stderr.contains("invalid http header"),
        "expected invalid http header, got:\n{stderr}"
    );
}

#[test]
fn http_get_without_extra_header_still_200() {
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

#[test]
fn http_post_without_extra_header_still_201() {
    let (listener, port) = serve_once();
    let src = write_src(
        "post_201",
        &format!(
            "fn main() -> i32 {{ return http_post(\"127.0.0.1\", {port}, \"/submit\", \"ping\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "post_201").with_extension("exe");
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
