#![cfg(feature = "cranelift")]
//! Cranelift `http_get` / `http_get_byte`. C remains the default. 127.0.0.1 only.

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
        "sting-m31-{}-{}-{kind}-{name}",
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

fn accept_and_write(listener: TcpListener, reply: &'static [u8]) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        listener.set_nonblocking(false).expect("blocking accept");
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(
            peer.ip().is_loopback(),
            "peer was {}, not loopback",
            peer.ip()
        );
        let mut buf = [0u8; 1024];
        let n = stream.read(&mut buf).unwrap_or(0);
        assert!(n > 0, "expected request bytes");
        stream.write_all(reply).expect("write reply");
    })
}

fn run_against(_src: &Path, out: &Path, listener: TcpListener, reply: &'static [u8]) -> (i32, String) {
    let handle = accept_and_write(listener, reply);
    let run = Command::new(out).output().expect("run");
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    (code, stderr)
}

#[test]
fn cranelift_http_get_200_matches_c() {
    let (listener_c, port) = serve_once();
    let src = write_src(
        "http_200",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port}, \"/\"); }}\n"),
    );
    let c_exe = tmp_name("exe", "http_200_c").with_extension("exe");
    let clif_exe = tmp_name("exe", "http_200_clif").with_extension("exe");
    compile_ok(&src, &c_exe, None);
    compile_ok(&src, &clif_exe, Some("cranelift"));

    let (c, c_err) = run_against(
        &src,
        &c_exe,
        listener_c,
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let (listener_clif, port2) = serve_once();
    let src2 = write_src(
        "http_200b",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port2}, \"/\"); }}\n"),
    );
    let clif_exe2 = tmp_name("exe", "http_200_clif2").with_extension("exe");
    compile_ok(&src2, &clif_exe2, Some("cranelift"));
    let (clif, clif_err) = run_against(
        &src2,
        &clif_exe2,
        listener_clif,
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&src2);
    let _ = std::fs::remove_file(&c_exe);
    let _ = std::fs::remove_file(&clif_exe);
    let _ = std::fs::remove_file(&clif_exe2);
    assert_eq!(c, 200, "C http_get stderr:\n{c_err}");
    assert_eq!(clif, 200, "cranelift http_get stderr:\n{clif_err}");
}

#[test]
fn cranelift_http_get_byte_matches_c() {
    let reply: &'static [u8] =
        b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\nY";
    let (listener_c, port) = serve_once();
    let src = write_src(
        "http_byte",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port}, \"/\", 0); }}\n"
        ),
    );
    let c_exe = tmp_name("exe", "http_byte_c").with_extension("exe");
    compile_ok(&src, &c_exe, None);
    let (c, c_err) = run_against(&src, &c_exe, listener_c, reply);

    let (listener_clif, port2) = serve_once();
    let src2 = write_src(
        "http_byte2",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port2}, \"/\", 0); }}\n"
        ),
    );
    let clif_exe = tmp_name("exe", "http_byte_clif").with_extension("exe");
    compile_ok(&src2, &clif_exe, Some("cranelift"));
    let (clif, clif_err) = run_against(&src2, &clif_exe, listener_clif, reply);

    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&src2);
    let _ = std::fs::remove_file(&c_exe);
    let _ = std::fs::remove_file(&clif_exe);
    assert_eq!(c, clif, "C {c} vs cranelift {clif}; C:{c_err} clif:{clif_err}");
    assert_eq!(c, 89, "body[0]='Y'=89; C:{c_err} clif:{clif_err}");
}

#[test]
fn cranelift_http_get_byte_chunked_matches_c() {
    let reply: &'static [u8] =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n1\r\nY\r\n0\r\n\r\n";
    let (listener_c, port) = serve_once();
    let src = write_src(
        "chunk_c",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port}, \"/\", 0); }}\n"
        ),
    );
    let c_exe = tmp_name("exe", "chunk_c").with_extension("exe");
    compile_ok(&src, &c_exe, None);
    let (c, c_err) = run_against(&src, &c_exe, listener_c, reply);

    let (listener_clif, port2) = serve_once();
    let src2 = write_src(
        "chunk_clif",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port2}, \"/\", 0); }}\n"
        ),
    );
    let clif_exe = tmp_name("exe", "chunk_clif").with_extension("exe");
    compile_ok(&src2, &clif_exe, Some("cranelift"));
    let (clif, clif_err) = run_against(&src2, &clif_exe, listener_clif, reply);

    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&src2);
    let _ = std::fs::remove_file(&c_exe);
    let _ = std::fs::remove_file(&clif_exe);
    assert_eq!(c, clif, "C {c} vs cranelift {clif}; C:{c_err} clif:{clif_err}");
    assert_eq!(c, 89);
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
