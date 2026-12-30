use sting::{check_source, codegen};

#[test]
fn no_implicit_tls_or_worker_capture() {
    let c = codegen::emit_c(
        &check_source(
            "plain.sting",
            r#"
        fn main() -> i32 { println("https_get("); 0 }
    "#,
        )
        .unwrap(),
    );
    assert!(!c.contains("<openssl/ssl.h>"));
    for src in [
        r#"fn main() -> i32 needs() { https_get("localhost", 443, "/") }"#,
        r#"fn main() -> i32 { let x = "x"; http_serve_concurrent(1, 1, 1, |m, p| x) }"#,
        r#"fn main() -> i32 { http_serve_concurrent(1, 1, 1, |m, p| { println(p); "a" }) }"#,
        r#"fn main() -> i32 { http_serve_concurrent(1, 1, 1, |m| m) }"#,
        r#"fn main() -> i32 { let p = http_path("/").unwrap(); http_header_name(p); 0 }"#,
    ] {
        assert!(check_source("bad.sting", src).is_err(), "{src}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn route_dispatch_and_validated_views() {
    let src = r#"
    fn one(port: i32) -> i32 { http_get_byte("127.0.0.1", port, "/one", 0) }
    fn two(port: i32) -> i32 { http_get_byte("127.0.0.1", port, "/two", 0) }
    fn main() -> i32 {
        assert(http_path("//host").is_none());
        assert(http_path("abc").is_none());
        assert(http_path("/%A").is_none());
        assert(http_path("/bad\r\n").is_none());
        assert(http_header("HoST", "x").is_none());
        assert(http_header("Content-Length", "2").is_none());
        assert(http_header("Bad Name", "x").is_none());
        assert(http_header("Good", "y\nx: bad").is_none());
        let p: HttpPath = http_path("/one?q=%20").unwrap();
        let h: HttpHeader = http_header("X-Test", "abc").unwrap();
        assert(str_eq(http_path_str(p), "/one?q=%20"));
        assert(str_eq(http_header_name(h), "X-Test"));
        assert(str_eq(http_header_value(h), "abc"));
        let l = http_listen(0, 32);
        let port = http_listen_port(l);
        let a = spawn one(port);
        let b = spawn two(port);
        let served = http_serve_concurrent(l, 2, 2, |m, path| {
            if str_eq(m, "GET") && str_eq(path, "/one") { "A" } else { "B" }
        });
        assert(join(a) == 65);
        assert(join(b) == 66);
        assert(http_listener_close(l) == 0);
        return served - 2;
    }"#;
    let c = codegen::emit_c(&check_source("routes.sting", src).unwrap());
    assert!(!c.contains("<openssl/ssl.h>"));
    let dir = std::env::temp_dir().join(format!("sting-routes-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("routes.c"), c).unwrap();
    let mut gcc = std::process::Command::new("gcc");
    gcc.current_dir(&dir).args([
        "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-pthread", "routes.c", "-o", "routes",
    ]);
    if let Ok(san) = std::env::var("STING_REVIEW_SANITIZERS") {
        gcc.args(["-no-pie", "-fno-omit-frame-pointer"])
            .arg(format!("-fsanitize={san}"));
    }
    assert!(gcc.status().unwrap().success());
    assert!(std::process::Command::new(dir.join("routes"))
        .status()
        .unwrap()
        .success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn optional_tls_client() {
    // The TLS fixture is opt-in on machines without OpenSSL development headers.
    if std::env::var_os("STING_TEST_TLS").is_none()
        && !std::path::Path::new("/usr/include/openssl/ssl.h").exists()
    {
        return;
    }
    let src = r#"fn main() -> i32 needs(net) {
        return https_get("localhost", 443, "/");
    }"#;
    let c = codegen::emit_c(&check_source("tls.sting", src).unwrap());
    let mut gcc = std::process::Command::new("gcc")
        .args([
            "-std=c11",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-x",
            "c",
            "-",
            "-o",
            "/dev/null",
            "-lssl",
            "-lcrypto",
        ])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut gcc.stdin.take().unwrap(), c.as_bytes()).unwrap();
    assert!(gcc.wait().unwrap().success());
    assert!(std::process::Command::new("python3")
        .arg("tests/https_fixture.py")
        .arg(env!("CARGO_BIN_EXE_sting"))
        .status()
        .unwrap()
        .success());
}
