//! M5S slice: bounded loopback-only HTTP/1.1 server builtins.
//!
//! Covers request parsing, binary bodies, header lookup, admission limits
//! (413/431), malformed input (400/501/505), sequential handling, timeout,
//! clean shutdown, and absence of unsupported Cranelift fallback.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m42-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn compile(src: &Path, exe: &Path, backend: Option<&str>) -> std::process::Output {
    let mut cmd = Command::new(sting_bin());
    if let Some(b) = backend {
        cmd.arg(format!("--backend={b}"));
    }
    cmd.arg(src).arg("-o").arg(exe).output().expect("run sting")
}

const SERVER_TEMPLATE: &str = r#"
fn write_port(path: str, port: i32) -> i32 {
    let b: Buf = buf_new(2);
    if buf_len(b) < 0 { return -1; }
    let hi: i32 = port / 256;
    let lo: i32 = port - hi * 256;
    if buf_push(b, lo) != 0 { return -2; }
    if buf_push(b, hi) != 0 { return -2; }
    let rc: i32 = buf_write_file(path, b);
    if buf_free(b) != 0 { return -3; }
    return rc;
}

fn echo_len(c: i32, n: i32) -> i32 {
    let b: Buf = buf_new(2);
    if buf_len(b) < 0 { return -1; }
    let hi: i32 = n / 256;
    let lo: i32 = n - hi * 256;
    if buf_push(b, lo) != 0 { return -2; }
    if buf_push(b, hi) != 0 { return -2; }
    let rc: i32 = http_respond(c, 200, "application/octet-stream", b);
    if buf_free(b) != 0 { return -3; }
    return rc;
}

fn main() -> i32 {
    let l: i32 = http_listen(0, 64);
    if l <= 0 { return 10; }
    let p: i32 = http_listen_port(l);
    if write_port("__PORT__", p) != 0 { return 11; }
    let mut done: i32 = 0;
    while done < 100 {
        let c: i32 = http_accept(l, 5000);
        if c == 0 { return 12; }
        if c < 0 {
            done = done + 1;
        } else {
            let method: str = http_req_method(c);
            let path: str = http_req_path(c);
            if str_eq(path, "/hello") == 1 {
                if str_eq(http_req_header(c, "X-Test"), "ok") != 1 {
                    if http_respond_text(c, 400, "text/plain", "header") != 0 { return 13; }
                } else {
                    if http_respond_text(c, 200, "text/plain", "hello") != 0 { return 14; }
                }
            } else if str_eq(path, "/echo") == 1 {
                if str_eq(method, "POST") != 1 {
                    if http_respond_text(c, 405, "text/plain", "method") != 0 { return 15; }
                } else {
                    let body: Buf = http_req_body(c);
                    if buf_len(body) < 0 { return 16; }
                    if http_respond(c, 200, "application/octet-stream", body) != 0 { return 17; }
                    if buf_free(body) != 0 { return 18; }
                }
            } else if str_eq(path, "/len") == 1 {
                let n: i32 = http_req_body_len(c);
                if n < 0 { return 19; }
                if echo_len(c, n) != 0 { return 20; }
            } else if str_eq(path, "/peek") == 1 {
                let n: i32 = http_req_body_len(c);
                if n < 1 {
                    if http_respond_text(c, 400, "text/plain", "peek") != 0 { return 23; }
                } else {
                    let b0: i32 = http_req_body_byte(c, 0);
                    if b0 < 0 { return 24; }
                    if b0 == 65 {
                        if http_respond_text(c, 200, "text/plain", "A") != 0 { return 25; }
                    } else {
                        if http_respond_text(c, 200, "text/plain", "other") != 0 { return 26; }
                    }
                }
            } else if str_eq(path, "/quit") == 1 {
                if http_respond_text(c, 204, "text/plain", "") != 0 { return 21; }
                if http_listener_close(l) != 0 { return 22; }
                return 0;
            } else {
                if http_respond_text(c, 404, "text/plain", "not found") != 0 { return 27; }
            }
            done = done + 1;
        }
    }
    if http_listener_close(l) != 0 { return 28; }
    return 29;
}
"#;

struct Server {
    child: Option<Child>,
    port: u16,
    dir: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn start_server(tag: &str) -> Server {
    let dir = tmp_name("srv", tag);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    let port_file = dir.join("port.bin");
    let text = SERVER_TEMPLATE.replace("__PORT__", &sting_path(&port_file));
    std::fs::write(&src, text).unwrap();
    let out = compile(&src, &exe, None);
    assert!(
        out.status.success(),
        "server compile failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let child = Command::new(&exe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn server");
    let mut srv = Server {
        child: Some(child),
        port: 0,
        dir,
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(bytes) = std::fs::read(&port_file) {
            if bytes.len() == 2 {
                srv.port = u16::from_le_bytes([bytes[0], bytes[1]]);
                break;
            }
        }
        if let Some(c) = srv.child.as_mut() {
            if let Ok(Some(status)) = c.try_wait() {
                panic!("server exited before reporting port: {status:?}");
            }
        }
        assert!(Instant::now() < deadline, "server did not write its port");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(srv.port > 0, "ephemeral port must be assigned");
    srv
}

struct RawResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn exchange(port: u16, raw: &[u8]) -> RawResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect server");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    // A rejected oversize request may close the connection while we are still
    // writing; that is expected, so ignore the write error and read the reply.
    let _ = stream.write_all(raw);
    let _ = stream.flush();
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let sep = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no header terminator in response: {:?}", String::from_utf8_lossy(&buf)));
    let head = String::from_utf8_lossy(&buf[..sep]).into_owned();
    let body = buf[sep + 4..].to_vec();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or("");
    assert!(version.starts_with("HTTP/1."), "bad status line: {status_line:?}");
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad status line: {status_line:?}"));
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    RawResponse {
        status,
        headers,
        body,
    }
}

fn get(path: &str) -> Vec<u8> {
    format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").into_bytes()
}

fn post(path: &str, body: &[u8]) -> Vec<u8> {
    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    req.extend_from_slice(body);
    req
}

fn stop_server(mut srv: Server) {
    let res = exchange(srv.port, &get("/quit"));
    assert_eq!(res.status, 204);
    assert!(res.body.is_empty());
    let mut child = srv.child.take().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait().unwrap() {
            Some(status) => {
                assert_eq!(status.code(), Some(0), "server must exit cleanly after /quit");
                break;
            }
            None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            None => {
                let _ = child.kill();
                panic!("server did not exit after /quit");
            }
        }
    }
    // Listener must be closed after shutdown.
    assert!(
        TcpStream::connect(("127.0.0.1", srv.port)).is_err(),
        "listener still accepting after shutdown"
    );
}

#[test]
fn server_serves_routes_binary_bodies_and_headers() {
    let srv = start_server("routes");
    let port = srv.port;

    // Header lookup + GET body.
    let req = b"GET /hello HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Test:  ok \r\nConnection: close\r\n\r\n";
    let res = exchange(port, req);
    assert_eq!(res.status, 200);
    assert_eq!(res.body, b"hello");
    assert_eq!(res.header("Content-Length"), Some("5"));
    assert_eq!(res.header("Content-Type"), Some("text/plain"));
    assert_eq!(res.header("Connection"), Some("close"));

    // Missing required header gets the route's 400.
    let res = exchange(port, &get("/hello"));
    assert_eq!(res.status, 400);
    assert_eq!(res.body, b"header");

    // Binary POST echo preserves NUL, 0xFF and ordering byte for byte.
    let payload = [0u8, 1, 2, 255, 254, 65, 0, 13, 10, 127];
    let res = exchange(port, &post("/echo", &payload));
    assert_eq!(res.status, 200);
    assert_eq!(res.header("Content-Type"), Some("application/octet-stream"));
    assert_eq!(res.body, payload);
    assert_eq!(
        res.header("Content-Length"),
        Some(payload.len().to_string().as_str())
    );

    // Method is routed, not assumed.
    let res = exchange(port, &get("/echo"));
    assert_eq!(res.status, 405);
    assert_eq!(res.body, b"method");

    // Content-Length parsed across a split write (headers and body separately).
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream
        .write_all(b"POST /len HTTP/1.1\r\nHost: x\r\nContent-Length: 10\r\n\r\n12345")
        .unwrap();
    stream.flush().unwrap();
    std::thread::sleep(Duration::from_millis(50));
    stream.write_all(b"67890").unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let sep = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&buf[..sep]).into_owned();
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    assert_eq!(&buf[sep + 4..], &[10, 0], "little-endian u16 body length");

    // Body byte accessor.
    let res = exchange(port, &post("/peek", b"ABC"));
    assert_eq!(res.status, 200);
    assert_eq!(res.body, b"A");
    let res = exchange(port, &post("/peek", b"ZBC"));
    assert_eq!(res.status, 200);
    assert_eq!(res.body, b"other");
    let res = exchange(port, &post("/peek", b""));
    assert_eq!(res.status, 400);

    // Unknown route.
    let res = exchange(port, &get("/missing"));
    assert_eq!(res.status, 404);
    assert_eq!(res.body, b"not found");

    stop_server(srv);
}

#[test]
fn server_enforces_admission_limits_and_rejects_malformed_input() {
    let srv = start_server("limits");
    let port = srv.port;

    // Body limit is 64 bytes: Content-Length 65 is rejected before allocation.
    let res = exchange(port, &post("/echo", &[7u8; 65]));
    assert_eq!(res.status, 413, "oversize body must be 413");
    assert_eq!(res.body, b"body too large");

    // Exactly at the limit is accepted.
    let res = exchange(port, &post("/echo", &[7u8; 64]));
    assert_eq!(res.status, 200);
    assert_eq!(res.body, vec![7u8; 64]);

    // Oversize request head (> 16 KiB) is rejected with 431, not buffered forever.
    let mut huge = b"GET /hello HTTP/1.1\r\nHost: x\r\nX-Big: ".to_vec();
    huge.extend(std::iter::repeat(b'a').take(17000));
    huge.extend_from_slice(b"\r\n\r\n");
    let res = exchange(port, &huge);
    assert_eq!(res.status, 431, "oversize head must be 431");

    // Malformed request line and header.
    let res = exchange(port, b"BAD\r\n\r\n");
    assert_eq!(res.status, 400);
    let res = exchange(port, b"GET /hello HTTP/1.1\r\nNoColonHere\r\n\r\n");
    assert_eq!(res.status, 400);
    let res = exchange(port, b"GET /hello HTTP/1.1\r\nBad Name: x\r\n\r\n");
    assert_eq!(res.status, 400);
    let res = exchange(port, b"GET /hello HTTP/1.1\r\nContent-Length: 1x\r\n\r\n");
    assert_eq!(res.status, 400);
    let res = exchange(
        port,
        b"GET /hello HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 3\r\n\r\n",
    );
    assert_eq!(res.status, 400);

    // Unsupported transfer encoding and HTTP version.
    let res = exchange(
        port,
        b"POST /echo HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
    );
    assert_eq!(res.status, 501);
    let res = exchange(port, b"GET /hello HTTP/2.0\r\n\r\n");
    assert_eq!(res.status, 505);

    // The server is still healthy and serving after all rejected requests.
    let res = exchange(
        port,
        b"GET /hello HTTP/1.1\r\nHost: x\r\nX-Test: ok\r\n\r\n",
    );
    assert_eq!(res.status, 200);
    assert_eq!(res.body, b"hello");

    stop_server(srv);
}

const API_PROBE: &str = r#"fn main() -> i32 {
    if str_len("abc") != 3 { return 1; }
    if str_byte("abc", 0) != 97 { return 2; }
    if str_byte("abc", 2) != 99 { return 3; }
    if str_byte("abc", 3) != -3 { return 4; }
    if str_byte("abc", -1) != -3 { return 5; }
    if str_eq("abc", "abc") != 1 { return 6; }
    if str_eq("abc", "abd") != 0 { return 7; }
    if str_eq("abc", "abcd") != 0 { return 8; }
    if str_starts_with("/images/42", "/images/") != 1 { return 9; }
    if str_starts_with("/images/42", "/image") != 1 { return 10; }
    if str_starts_with("/images/42", "/other") != 0 { return 11; }

    if http_listen(70000, 10) != -1 { return 12; }
    if http_listen(0, -1) != -1 { return 13; }
    if http_listen(0, 20000000) != -1 { return 14; }
    if http_listen_port(99) != -1 { return 15; }
    if http_listener_close(99) != -1 { return 16; }
    if http_accept(99, 0) != -1 { return 17; }
    if str_eq(http_req_method(99), "") != 1 { return 18; }
    if str_eq(http_req_path(99), "") != 1 { return 19; }
    if str_eq(http_req_header(99, "X"), "") != 1 { return 20; }
    if http_req_body_len(99) != -1 { return 21; }
    if http_req_body_byte(99, 0) != -1 { return 22; }
    if buf_len(http_req_body(99)) != -1 { return 23; }
    if http_req_close(99) != -1 { return 24; }
    if http_respond_text(99, 200, "text/plain", "x") != -1 { return 25; }
    if http_respond(99, 200, "text/plain", buf_new(1)) != -1 { return 26; }

    let l: i32 = http_listen(0, 8);
    if l <= 0 { return 27; }
    let p: i32 = http_listen_port(l);
    if p <= 0 { return 28; }
    // No client: timeout returns 0, not an error and not a connection.
    if http_accept(l, 40) != 0 { return 29; }
    if http_listener_close(l) != 0 { return 30; }
    if http_listener_close(l) != -1 { return 31; }
    return 0;
}
"#;

#[test]
fn server_api_handles_are_checked_and_accept_times_out_with_zero() {
    let dir = tmp_name("api", "probe");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&src, API_PROBE).unwrap();
    let out = compile(&src, &exe, None);
    assert!(
        out.status.success(),
        "compile failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    let err = String::from_utf8_lossy(&run.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.stdout.is_empty(), "stdout: {}", String::from_utf8_lossy(&run.stdout));
    assert_eq!(run.status.code(), Some(0), "probe failed:\n{err}");
}

#[cfg(feature = "cranelift")]
#[test]
fn cranelift_rejects_http_server_builtins_without_writing_exe() {
    let dir = tmp_name("clif", "server");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.sting");
    let exe = dir.join("main.exe");
    std::fs::write(&src, "fn main() -> i32 { return http_listen(0, 64); }\n").unwrap();
    let out = compile(&src, &exe, Some("cranelift"));
    let err = String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success(), "{err}");
    assert!(
        err.contains("cranelift backend does not yet support"),
        "{err}"
    );
    assert!(!exe.exists(), "no executable on rejected Cranelift compile");
}
