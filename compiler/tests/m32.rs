#![cfg(feature = "cranelift")]
//! Cranelift `http_post` / `http_post_byte`. C remains the default. 127.0.0.1 only.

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
        "sting-m32-{}-{}-{kind}-{name}",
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
        *slot.lock().unwrap() = parse_observed(&raw);
        stream.write_all(reply).expect("write reply");
    })
}

fn run_post(
    src: &Path,
    out: &Path,
    listener: TcpListener,
    reply: &'static [u8],
) -> (i32, String, Observed) {
    let slot = Arc::new(Mutex::new(Observed::default()));
    let handle = accept_post(listener, reply, slot.clone());
    let run = Command::new(out).output().expect("run");
    handle.join().expect("listener thread");
    let seen = slot.lock().unwrap().clone();
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    let _ = src;
    (code, stderr, seen)
}

#[test]
fn cranelift_http_post_201_matches_c_and_observes_body() {
    let reply: &'static [u8] =
        b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

    let (listener_c, port) = serve_once();
    let src = write_src(
        "post_c",
        &format!(
            "fn main() -> i32 {{ return http_post(\"127.0.0.1\", {port}, \"/submit\", \"wxyz\"); }}\n"
        ),
    );
    let c_exe = tmp_name("exe", "post_c").with_extension("exe");
    compile_ok(&src, &c_exe, None);
    let (c, c_err, seen_c) = run_post(&src, &c_exe, listener_c, reply);

    let (listener_clif, port2) = serve_once();
    let src2 = write_src(
        "post_clif",
        &format!(
            "fn main() -> i32 {{ return http_post(\"127.0.0.1\", {port2}, \"/submit\", \"wxyz\"); }}\n"
        ),
    );
    let clif_exe = tmp_name("exe", "post_clif").with_extension("exe");
    compile_ok(&src2, &clif_exe, Some("cranelift"));
    let (clif, clif_err, seen_clif) = run_post(&src2, &clif_exe, listener_clif, reply);

    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&src2);
    let _ = std::fs::remove_file(&c_exe);
    let _ = std::fs::remove_file(&clif_exe);

    assert_eq!(seen_c.method, "POST", "C observed {seen_c:?}");
    assert_eq!(seen_c.path, "/submit", "C observed {seen_c:?}");
    assert_eq!(seen_c.content_length, Some(4), "C observed {seen_c:?}");
    assert_eq!(seen_c.body, b"wxyz", "C observed {seen_c:?}");
    assert_eq!(seen_clif.method, "POST", "cranelift observed {seen_clif:?}");
    assert_eq!(seen_clif.path, "/submit", "cranelift observed {seen_clif:?}");
    assert_eq!(
        seen_clif.content_length,
        Some(4),
        "cranelift observed {seen_clif:?}"
    );
    assert_eq!(seen_clif.body, b"wxyz", "cranelift observed {seen_clif:?}");
    assert_eq!(c, 201, "C http_post stderr:\n{c_err}");
    assert_eq!(clif, 201, "cranelift http_post stderr:\n{clif_err}");
}

#[test]
fn cranelift_http_post_byte_matches_c() {
    let reply: &'static [u8] =
        b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\nK";

    let (listener_c, port) = serve_once();
    let src = write_src(
        "post_byte_c",
        &format!(
            "fn main() -> i32 {{ return http_post_byte(\"127.0.0.1\", {port}, \"/submit\", \"wxyz\", 0); }}\n"
        ),
    );
    let c_exe = tmp_name("exe", "post_byte_c").with_extension("exe");
    compile_ok(&src, &c_exe, None);
    let (c, c_err, seen_c) = run_post(&src, &c_exe, listener_c, reply);

    let (listener_clif, port2) = serve_once();
    let src2 = write_src(
        "post_byte_clif",
        &format!(
            "fn main() -> i32 {{ return http_post_byte(\"127.0.0.1\", {port2}, \"/submit\", \"wxyz\", 0); }}\n"
        ),
    );
    let clif_exe = tmp_name("exe", "post_byte_clif").with_extension("exe");
    compile_ok(&src2, &clif_exe, Some("cranelift"));
    let (clif, clif_err, seen_clif) = run_post(&src2, &clif_exe, listener_clif, reply);

    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&src2);
    let _ = std::fs::remove_file(&c_exe);
    let _ = std::fs::remove_file(&clif_exe);

    assert_eq!(seen_c.method, "POST");
    assert_eq!(seen_c.body, b"wxyz");
    assert_eq!(seen_clif.method, "POST");
    assert_eq!(seen_clif.body, b"wxyz");
    assert_eq!(c, clif, "C {c} vs cranelift {clif}; C:{c_err} clif:{clif_err}");
    assert_eq!(c, 75, "body[0]='K'=75; C:{c_err} clif:{clif_err}");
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

#[test]
fn cranelift_rejects_spawn_no_exe() {
    let src = write_src(
        "spawn",
        "fn work() -> i32 { return 1; }\nfn main() -> i32 { return spawn work(); }\n",
    );
    let out = tmp_name("exe", "spawn").with_extension("exe");
    let output = compile_backend(&src, &out, "cranelift");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&src);
    assert!(!output.status.success(), "spawn must fail: {stderr}");
    assert!(
        stderr.contains("cranelift backend does not yet support"),
        "{stderr}"
    );
    assert!(!out.exists(), "must not write an exe");
}
