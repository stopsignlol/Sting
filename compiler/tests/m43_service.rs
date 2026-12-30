//! M7 first integrated application: loopback BMP metadata service.
//!
//! Exercises the real `examples/bmp_service.sting` with two fixture principals,
//! owner-scoped reads, cross-tenant 404 equivalence, malformed images, body
//! limits, bounded store capacity, and clean shutdown.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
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
        "sting-m43-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn w16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn w32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

/// Independent reference BMP builder (same fixture family as m36/m37).
fn reference_bmp(width: usize, height: usize) -> Vec<u8> {
    assert!(width > 0 && height > 0);
    let stride = ((width * 3 + 3) / 4) * 4;
    let pixel_bytes = stride * height;
    let file_len = 54 + pixel_bytes;
    let mut b = vec![0u8; file_len];
    b[0] = b'B';
    b[1] = b'M';
    w32(&mut b, 2, file_len as u32);
    w32(&mut b, 10, 54);
    w32(&mut b, 14, 40);
    w32(&mut b, 18, width as u32);
    w32(&mut b, 22, height as u32);
    w16(&mut b, 26, 1);
    w16(&mut b, 28, 24);
    w32(&mut b, 30, 0);
    w32(&mut b, 34, pixel_bytes as u32);
    w32(&mut b, 38, 2835);
    w32(&mut b, 42, 2835);
    for (i, slot) in b[54..].iter_mut().enumerate() {
        *slot = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    b
}

struct Service {
    child: Option<Child>,
    port: u16,
    dir: PathBuf,
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn start_service() -> Service {
    let dir = tmp_name("svc", "bmp");
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["binary.sting", "bmp.sting", "bmp_service.sting"] {
        std::fs::copy(repo_root().join("examples").join(f), dir.join(f))
            .unwrap_or_else(|e| panic!("copy {f}: {e}"));
    }
    let port_file = dir.join("port.bin");
    let src_path = dir.join("bmp_service.sting");
    let text = std::fs::read_to_string(&src_path)
        .unwrap()
        .replace("__PORT__", &sting_path(&port_file));
    std::fs::write(&src_path, text).unwrap();
    let exe = dir.join("svc.exe");
    let out = Command::new(sting_bin())
        .arg(&src_path)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(
        out.status.success(),
        "service compile failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let child = Command::new(&exe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn service");
    let mut svc = Service {
        child: Some(child),
        port: 0,
        dir,
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(bytes) = std::fs::read(&port_file) {
            if bytes.len() == 2 {
                svc.port = u16::from_le_bytes([bytes[0], bytes[1]]);
                break;
            }
        }
        if let Some(c) = svc.child.as_mut() {
            if let Ok(Some(status)) = c.try_wait() {
                panic!("service exited before reporting port: {status:?}");
            }
        }
        assert!(Instant::now() < deadline, "service did not write port file");
        std::thread::sleep(Duration::from_millis(20));
    }
    svc
}

struct Reply {
    status: u16,
    body: Vec<u8>,
}

fn exchange(port: u16, raw: &[u8]) -> Reply {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect service");
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
    let _ = stream.write_all(raw);
    let _ = stream.flush();
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let sep = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no HTTP head in {:?}", String::from_utf8_lossy(&buf)));
    let head = String::from_utf8_lossy(&buf[..sep]).into_owned();
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad status line: {head:?}"));
    Reply {
        status,
        body: buf[sep + 4..].to_vec(),
    }
}

fn get_auth(path: &str, token: Option<&str>) -> Vec<u8> {
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
    req.into_bytes()
}

fn post_image(token: Option<&str>, body: &[u8]) -> Vec<u8> {
    let mut req = format!(
        "POST /images HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
    let mut bytes = req.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn stop(mut svc: Service) {
    let res = exchange(svc.port, &get_auth("/quit", None));
    assert_eq!(res.status, 204);
    let mut child = svc.child.take().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait().unwrap() {
            Some(status) => {
                assert_eq!(status.code(), Some(0), "service must exit 0 after /quit");
                break;
            }
            None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            None => {
                let _ = child.kill();
                panic!("service did not exit after /quit");
            }
        }
    }
    assert!(
        TcpStream::connect(("127.0.0.1", svc.port)).is_err(),
        "listener must be closed after shutdown"
    );
}

#[test]
fn service_enforces_identity_ownership_and_validation() {
    let svc = start_service();
    let port = svc.port;

    // Public health check.
    let r = exchange(port, &get_auth("/health", None));
    assert_eq!(r.status, 200);
    assert_eq!(r.body, b"ok");

    // Missing or invalid identity fails closed; body/path cannot choose tenant.
    for tok in [None, Some("wrong"), Some("tok-alice-extra"), Some("")] {
        let r = exchange(port, &post_image(tok, &reference_bmp(3, 2)));
        assert_eq!(r.status, 401, "token {tok:?}: {:?}", r.body);
        assert_eq!(r.body, b"unauthorized");
        let r = exchange(port, &get_auth("/images/1", tok));
        assert_eq!(r.status, 401, "GET token {tok:?}");
    }

    // Malformed/truncated images never create a record.
    let bad = exchange(port, &post_image(Some("tok-alice"), &[1u8, 2, 3]));
    assert_eq!(bad.status, 400);
    assert_eq!(bad.body, b"invalid bmp");
    let mut trunc = reference_bmp(3, 2);
    trunc.pop();
    let bad = exchange(port, &post_image(Some("tok-alice"), &trunc));
    assert_eq!(bad.status, 400);
    assert_eq!(bad.body, b"invalid bmp");

    // Alice creates image 1 (3x2: stride 12, 24 pixel bytes, offset 54).
    let r = exchange(port, &post_image(Some("tok-alice"), &reference_bmp(3, 2)));
    assert_eq!(r.status, 201, "{:?}", String::from_utf8_lossy(&r.body));
    assert_eq!(r.body, b"1");
    // Bob creates image 2 (4x3: stride 12, 36 pixel bytes, offset 54).
    let r = exchange(port, &post_image(Some("tok-bob"), &reference_bmp(4, 3)));
    assert_eq!(r.status, 201);
    assert_eq!(r.body, b"2");

    // Owner reads exact metadata.
    let r = exchange(port, &get_auth("/images/1", Some("tok-alice")));
    assert_eq!(r.status, 200);
    assert_eq!(
        String::from_utf8_lossy(&r.body),
        "width=3 height=2 stride=12 pixels=24 offset=54\n"
    );
    let r = exchange(port, &get_auth("/images/2", Some("tok-bob")));
    assert_eq!(r.status, 200);
    assert_eq!(
        String::from_utf8_lossy(&r.body),
        "width=4 height=3 stride=12 pixels=36 offset=54\n"
    );

    // Cross-tenant read and missing record are indistinguishable 404s.
    let cross = exchange(port, &get_auth("/images/2", Some("tok-alice")));
    let missing = exchange(port, &get_auth("/images/99", Some("tok-alice")));
    assert_eq!(cross.status, 404);
    assert_eq!(missing.status, 404);
    assert_eq!(cross.body, missing.body);
    assert_eq!(cross.body, b"not found");
    let cross = exchange(port, &get_auth("/images/1", Some("tok-bob")));
    assert_eq!(cross.status, 404);

    // Wrong methods are rejected without touching records.
    let r = exchange(port, &get_auth("/images", Some("tok-alice")));
    assert_eq!(r.status, 405);
    let mut post_item = post_image(Some("tok-alice"), b"x");
    post_item = String::from_utf8(post_item)
        .unwrap()
        .replace("POST /images ", "POST /images/1 ")
        .into_bytes();
    let r = exchange(port, &post_item);
    assert_eq!(r.status, 405);
    let r = exchange(
        port,
        b"DELETE /images/1 HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer tok-alice\r\n\r\n",
    );
    assert_eq!(r.status, 405);

    // Capacity is bounded at four records; the fifth valid create gets 503.
    for (w, h) in [(1usize, 1usize), (5usize, 1usize)] {
        let r = exchange(port, &post_image(Some("tok-alice"), &reference_bmp(w, h)));
        assert_eq!(r.status, 201);
    }
    let full = exchange(port, &post_image(Some("tok-alice"), &reference_bmp(2, 2)));
    assert_eq!(full.status, 503);
    assert_eq!(full.body, b"store full");
    // Existing records still read after a rejected create.
    let r = exchange(port, &get_auth("/images/3", Some("tok-alice")));
    assert_eq!(r.status, 200);
    assert_eq!(
        String::from_utf8_lossy(&r.body),
        "width=1 height=1 stride=4 pixels=4 offset=54\n"
    );

    // Runtime admission limit (1 MiB): Content-Length above it returns 413
    // before any body byte is read, and the service stays healthy.
    let oversized = b"POST /images HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer tok-alice\r\nContent-Length: 1048577\r\n\r\n";
    let r = exchange(port, oversized);
    assert_eq!(r.status, 413);
    let r = exchange(port, &get_auth("/health", None));
    assert_eq!(r.status, 200);
    assert_eq!(r.body, b"ok");

    stop(svc);
}
