#![cfg(feature = "cranelift")]
//! Cranelift `http_get_header` / `http_post_header`. C remains the default. 127.0.0.1 only.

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
        "sting-m33-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn compile_backend(src: &Path, out: &Path, backend: &str) -> std::process::Output {
    Command::new(sting_bin())
        .arg(format!("--backend={backend}"))
        .arg(src)
        .arg("-o")
        .arg(out)
        .output()
        .expect("failed to run sting")
}

fn compile_default(src: &Path, out: &Path) -> std::process::Output {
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

fn compile_ok(src: &Path, out: &Path, backend: Option<&str>) {
    let output = match backend {
        Some(b) => compile_backend(src, out, b),
        None => compile_default(src, out),
    };
    assert!(
        output.status.success(),
        "backend {backend:?} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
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

fn header_lines(raw: &[u8]) -> Vec<String> {
    let i = header_end(raw).unwrap_or(raw.len());
    let headers = std::str::from_utf8(&raw[..i]).unwrap_or("");
    headers.split("\r\n").map(|s| s.to_string()).collect()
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

fn run_capture(
    out: &Path,
    listener: TcpListener,
    reply: &'static [u8],
) -> (i32, String, Vec<u8>) {
    let slot = Arc::new(Mutex::new(Vec::new()));
    let handle = accept_capture(listener, reply, slot.clone());
    let run = Command::new(out).output().expect("run");
    handle.join().expect("listener thread");
    let raw = slot.lock().unwrap().clone();
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    (code, stderr, raw)
}

#[test]
fn cranelift_http_get_header_is_observed() {
    let reply: &'static [u8] =
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let (listener, port) = serve_once();
    let src = write_src(
        "get_hdr",
        &format!(
            "fn main() -> i32 {{ return http_get_header(\"127.0.0.1\", {port}, \"/\", \"X-Clif\", \"ok\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "get_hdr").with_extension("exe");
    compile_ok(&src, &out, Some("cranelift"));
    let (code, stderr, raw) = run_capture(&out, listener, reply);
    let lines = header_lines(&raw);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&out);
    assert!(
        lines.iter().any(|l| l == "X-Clif: ok"),
        "expected X-Clif: ok, got {lines:?}\nraw:\n{}",
        String::from_utf8_lossy(&raw)
    );
    assert_eq!(code, 200, "cranelift http_get_header stderr:\n{stderr}");
}

#[test]
fn cranelift_http_post_header_matches_c() {
    let reply: &'static [u8] =
        b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

    let (listener_c, port) = serve_once();
    let src = write_src(
        "post_hdr_c",
        &format!(
            "fn main() -> i32 {{ return http_post_header(\"127.0.0.1\", {port}, \"/submit\", \"wxyz\", \"X-Clif\", \"ok\"); }}\n"
        ),
    );
    let c_exe = tmp_name("exe", "post_hdr_c").with_extension("exe");
    compile_ok(&src, &c_exe, None);
    let (c, c_err, raw_c) = run_capture(&c_exe, listener_c, reply);

    let (listener_clif, port2) = serve_once();
    let src2 = write_src(
        "post_hdr_clif",
        &format!(
            "fn main() -> i32 {{ return http_post_header(\"127.0.0.1\", {port2}, \"/submit\", \"wxyz\", \"X-Clif\", \"ok\"); }}\n"
        ),
    );
    let clif_exe = tmp_name("exe", "post_hdr_clif").with_extension("exe");
    compile_ok(&src2, &clif_exe, Some("cranelift"));
    let (clif, clif_err, raw_clif) = run_capture(&clif_exe, listener_clif, reply);

    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&src2);
    let _ = std::fs::remove_file(&c_exe);
    let _ = std::fs::remove_file(&clif_exe);

    let lines_c = header_lines(&raw_c);
    let lines_clif = header_lines(&raw_clif);
    assert!(
        lines_c.iter().any(|l| l == "X-Clif: ok"),
        "C missing header {lines_c:?}"
    );
    assert!(
        lines_clif.iter().any(|l| l == "X-Clif: ok"),
        "cranelift missing header {lines_clif:?}"
    );
    assert_eq!(c, 201, "C stderr:\n{c_err}");
    assert_eq!(clif, 201, "cranelift stderr:\n{clif_err}");
}

#[test]
fn cranelift_header_crlf_rejected_before_send() {
    let (listener, port) = serve_once();
    let src = write_src(
        "inj",
        &format!(
            "fn main() -> i32 {{ return http_get_header(\"127.0.0.1\", {port}, \"/\", \"X-Test\", \"abc\\r\\nX-Inject: 1\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "inj").with_extension("exe");
    compile_ok(&src, &out, Some("cranelift"));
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
    assert_eq!(code, 1, "injection reject must exit 1; stderr:\n{stderr}");
    assert!(
        stderr.contains("invalid http header"),
        "expected invalid http header, got:\n{stderr}"
    );
}

#[test]
fn cranelift_return_42_still_exits_42() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_name("exe", "r42").with_extension("exe");
    compile_ok(&src, &out, Some("cranelift"));
    let code = Command::new(&out).status().unwrap().code().unwrap();
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 42);
}

#[test]
fn cranelift_rejects_traits_no_exe() {
    let src = repo_root().join("examples/trait_answer.sting");
    let out = tmp_name("exe", "trait").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "traits must fail: {stderr}");
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "{stderr}"
    );
    assert!(!out.exists(), "must not write an exe");
}
