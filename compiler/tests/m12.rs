//! M12 slice: local file read, localhost TCP, HTTP/1.1 GET status, join-thread.
//! Not TLS, HTTP/2, std.net, or D4 automatic parallelism.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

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
        "sting-m12-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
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

#[test]
fn file_byte_reads_temp_file() {
    let data = tmp_name("data", "file").with_extension("bin");
    std::fs::write(&data, [65u8]).unwrap();
    let path = sting_path(&data);
    let src = write_src(
        "file_ok",
        &format!("fn main() -> i32 {{ return file_byte(\"{path}\", 0); }}\n"),
    );
    let out = tmp_name("exe", "file_ok").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on file_byte:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap()
        .code()
        .expect("exit code");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&data);
    assert_eq!(code, 65);
}

#[test]
fn missing_file_is_runtime_error() {
    let missing = tmp_name("missing", "no-such-file").with_extension("bin");
    if missing.exists() {
        let _ = std::fs::remove_file(&missing);
    }
    let path = sting_path(&missing);
    let src = write_src(
        "file_miss",
        &format!("fn main() -> i32 {{ return file_byte(\"{path}\", 0); }}\n"),
    );
    let out = tmp_name("exe", "file_miss").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed to compile missing-file program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "missing file must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("cannot open file"),
        "expected missing-file message, got:\n{stderr}"
    );
}

#[test]
fn tcp_ask_localhost_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
    let addr = listener.local_addr().unwrap();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    let port = addr.port() as i32;
    let src = write_src(
        "tcp_ok",
        &format!(
            "fn main() -> i32 {{ return tcp_ask(\"127.0.0.1\", {port}, \"hi\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "tcp_ok").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on tcp_ask:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = thread::spawn(move || {
        listener
            .set_nonblocking(false)
            .expect("blocking accept");
        let (mut stream, peer) = listener.accept().expect("accept");
        assert!(
            peer.ip().is_loopback(),
            "peer was {}, not loopback",
            peer.ip()
        );
        let mut buf = [0u8; 8];
        let n = stream.read(&mut buf).expect("read");
        assert!(n > 0, "expected payload from sting program");
        stream.write_all(&[77u8]).expect("write");
    });
    let run = Command::new(&out).output().expect("run tcp");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 77, "tcp_ask stderr:\n{stderr}");
}

#[test]
fn tcp_connection_refused_is_runtime_error() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port() as i32;
    drop(listener);
    thread::sleep(Duration::from_millis(20));
    let src = write_src(
        "tcp_refused",
        &format!(
            "fn main() -> i32 {{ return tcp_ask(\"127.0.0.1\", {port}, \"hi\"); }}\n"
        ),
    );
    let out = tmp_name("exe", "tcp_refused").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on tcp refused program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(
        code, 0,
        "connection refused must not succeed; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("connection refused"),
        "expected refused message, got:\n{stderr}"
    );
}

#[test]
fn thread_val_exits_9() {
    let src = repo_root().join("examples/thread_val.sting");
    let out = tmp_name("exe", "thread_val").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on thread_val:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out)
        .status()
        .unwrap()
        .code()
        .expect("exit code");
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 9);
}

#[test]
fn tcp_empty_host_is_runtime_error() {
    let src = write_src(
        "tcp_empty",
        "fn main() -> i32 { return tcp_ask(\"\", 1, \"hi\"); }\n",
    );
    let out = tmp_name("exe", "tcp_empty").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on empty-host program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "empty host must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("missing tcp host") || stderr.contains("invalid tcp host"),
        "expected missing/invalid host message, got:\n{stderr}"
    );
}

#[test]
fn tcp_invalid_host_is_runtime_error() {
    let src = write_src(
        "tcp_badhost",
        "fn main() -> i32 { return tcp_ask(\"not-a-host\", 1, \"hi\"); }\n",
    );
    let out = tmp_name("exe", "tcp_badhost").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on invalid-host program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "invalid host must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("invalid tcp host") || stderr.contains("host not found"),
        "expected invalid/unresolved host message, got:\n{stderr}"
    );
}

#[test]
fn tcp_two_arg_form_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/tcp_arity.sting");
    assert_sting_error(&src, "tcp_arity", "argument");
}

#[test]
fn spawn_with_args_is_rejected() {
    // M94 enables `spawn f(args...)` for `Copy` non-ref, non-closure args;
    // verify wrong arity is still rejected as a sting error.
    let src = write_src(
        "spawn_bad_arity",
        "fn foo(x: i32) -> i32 {\n    return x;\n}\n\nfn main() -> i32 {\n    return spawn foo(1, 2);\n}\n",
    );
    assert_sting_error(&src, "spawn", "spawn");
    let _ = std::fs::remove_file(&src);
}

#[test]
fn string_as_i32_is_sting_error() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fail/string_as_i32.sting");
    assert_sting_error(&src, "string_as_i32", "str");
}

fn serve_once() -> (TcpListener, i32) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
    let addr = listener.local_addr().unwrap();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    (listener, addr.port() as i32)
}

fn accept_and_write(listener: TcpListener, reply: &'static [u8]) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        listener
            .set_nonblocking(false)
            .expect("blocking accept");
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

#[test]
fn http_get_local_200() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_200",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port}, \"/\"); }}\n"),
    );
    let out = tmp_name("exe", "http_200").with_extension("exe");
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
fn http_get_local_404() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_404",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port}, \"/missing\"); }}\n"),
    );
    let out = tmp_name("exe", "http_404").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_get 404:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let run = Command::new(&out).output().expect("run http");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    #[cfg(windows)]
    assert_eq!(code, 404, "http_get 404 stderr:\n{stderr}");
    // POSIX process exit codes are truncated to the low 8 bits (404 & 0xff == 148).
    #[cfg(not(windows))]
    assert_eq!(code, 404 & 0xff, "http_get 404 stderr:\n{stderr}");
}

#[test]
fn http_non_http_response_is_error() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_junk",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port}, \"/\"); }}\n"),
    );
    let out = tmp_name("exe", "http_junk").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on non-HTTP program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(listener, b"hello");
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
fn http_get_byte_reads_body() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_body",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port}, \"/\", 0); }}\n"
        ),
    );
    let out = tmp_name("exe", "http_body").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_get_byte:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nHi!",
    );
    let run = Command::new(&out).output().expect("run http body");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(code, 72, "expected body[0]='H'=72, stderr:\n{stderr}");
    assert_ne!(code, 200, "must return body byte, not status");
}

#[test]
fn http_get_byte_past_body_is_error() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_body_oob",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port}, \"/\", 3); }}\n"
        ),
    );
    let out = tmp_name("exe", "http_body_oob").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http_get_byte oob:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let handle = accept_and_write(
        listener,
        b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nHi!",
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    handle.join().expect("listener thread");
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(code, 0, "out-of-range body index must not succeed; stderr:\n{stderr}");
    assert!(
        stderr.contains("http body index out of range"),
        "expected range error, got:\n{stderr}"
    );
}

#[test]
fn http_get_byte_empty_body_is_error() {
    let (listener, port) = serve_once();
    let src = write_src(
        "http_body_empty",
        &format!(
            "fn main() -> i32 {{ return http_get_byte(\"127.0.0.1\", {port}, \"/\", 0); }}\n"
        ),
    );
    let out = tmp_name("exe", "http_body_empty").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on empty-body program:\n{}",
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
    assert_ne!(code, 0, "empty body index 0 must not succeed; stderr:\n{stderr}");
    assert_ne!(code, 200, "must not invent a body or status; stderr:\n{stderr}");
    assert!(
        stderr.contains("http body index out of range"),
        "expected range error, got:\n{stderr}"
    );
}

#[test]
fn http_connection_refused_is_runtime_error() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port() as i32;
    drop(listener);
    thread::sleep(Duration::from_millis(20));
    let src = write_src(
        "http_refused",
        &format!("fn main() -> i32 {{ return http_get(\"127.0.0.1\", {port}, \"/\"); }}\n"),
    );
    let out = tmp_name("exe", "http_refused").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "sting failed on http refused program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&out).output().expect("run");
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&src);
    let code = run.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_ne!(
        code, 0,
        "connection refused must not succeed; stderr:\n{stderr}"
    );
    assert_ne!(code, 200, "must not invent status 200; stderr:\n{stderr}");
    assert!(
        stderr.contains("connection refused"),
        "expected refused message, got:\n{stderr}"
    );
}

#[test]
fn existing_examples_still_run() {
    let src = repo_root().join("examples/return_42.sting");
    let out = tmp_name("exe", "return_42").with_extension("exe");
    let compiled = compile(&src, &out);
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let code = Command::new(&out).status().unwrap().code().unwrap();
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, 42);
}
