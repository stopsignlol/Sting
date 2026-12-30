//! M99: OS/Clock/FS ergonomics (`Capability::Clock`, `time_*`, `sleep_ms`,
//! `env_get`, `file_{read,write}_str`) + race-free bounded concurrent loopback
//! HTTP/1.1 server (M5S `http_serve_concurrent`).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m99_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check(src: &str) -> Result<sting::ast::Program, String> {
    sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())
}

fn build_and_run(tag: &str, src: &str) -> (i32, String) {
    let dir = temp_dir(tag);
    let prog = sting::check_source_in("test.sting", src, Some(&dir)).expect("check failed");
    let c_src = sting::codegen::emit_c(&prog);
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, &c_src).expect("write prog.c");

    let mut gcc = Command::new("gcc");
    gcc.args([
        "-std=c11",
        "-O2",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-Wno-unused-function",
    ]);
    if cfg!(not(windows)) && c_src.contains("pthread.h") {
        gcc.arg("-pthread");
    }
    gcc.arg(&c_path).arg("-o").arg(&bin_path);
    let out = gcc.output().expect("run gcc");
    assert!(
        out.status.success(),
        "gcc failed for {tag}:\n{}\n--- C ---\n{c_src}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&bin_path).output().expect("run binary");
    let code = run.status.code().unwrap_or(-1);
    let err = String::from_utf8_lossy(&run.stderr).to_string();
    let _ = fs::remove_dir_all(&dir);
    (code, err)
}

#[test]
fn clock_env_file_str_and_capabilities() {
    let dir = temp_dir("os_fs");
    let target = dir.join("hello.txt");
    let missing = dir.join("does_not_exist.txt");
    let target_s = target.to_str().unwrap().replace('\\', "/");
    let missing_s = missing.to_str().unwrap().replace('\\', "/");

    let src = format!(
        r#"
fn main() -> i32 needs(clock, proc, fs) {{
    let now: i64 = time_now_ms();
    if now <= 0 {{ return 1; }}
    let t0: i64 = time_mono_ns();
    sleep_ms(10);
    let t1: i64 = time_mono_ns();
    if t1 < t0 {{ return 2; }}

    let p = env_get("PATH");
    if p.is_none() {{ return 3; }}
    let miss = env_get("STING_DEFINITELY_UNSET_VAR_M99");
    if !miss.is_none() {{ return 4; }}

    if let Result::Err(_) = file_write_str("{target_s}", "sting-m99-ok") {{ return 5; }}
    let rd = file_read_str("{target_s}");
    if let Result::Ok(s) = rd {{
        if !str_eq(s.as_str(), "sting-m99-ok") {{ return 6; }}
    }} else {{
        return 7;
    }}
    let bad = file_read_str("{missing_s}");
    if !bad.is_err() {{ return 8; }}
    return 0;
}}
"#
    );
    let (code, err) = build_and_run("os_clock_fs", &src);
    assert_eq!(code, 0, "stderr: {err}");
    let _ = fs::remove_dir_all(&dir);

    // Capability rejections.
    assert!(check("fn main() -> i32 needs() { let _t = time_now_ms(); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 needs() { let _t = time_mono_ns(); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 needs() { sleep_ms(1); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 needs() { let _e = env_get(\"PATH\"); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 needs() { let _r = file_read_str(\"a\"); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 needs() { let _r = file_write_str(\"a\", \"b\"); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 needs(net) { return http_serve_concurrent(1, 2, 2, \"ok\"); }\n").is_err());
    assert!(check("fn main() -> i32 needs(concurrency) { return http_serve_concurrent(1, 2, 2, \"ok\"); }\n").is_err());
}

#[test]
fn http_serve_concurrent_clients_and_413() {
    let src = r#"
fn client_ok(port: i32) -> i32 needs(net) {
    let st = http_get("127.0.0.1", port, "/ping");
    if st != 200 { return -1; }
    return 1;
}

fn client_oversize(port: i32) -> i32 needs(net) {
    let st = http_post("127.0.0.1", port, "/big", "0123456789abcdef0123456789abcdef");
    if st != 413 { return -1; }
    return 1;
}

fn main() -> i32 needs(net, concurrency) {
    // body_limit = 16 bytes -> 32-byte POST must get 413!
    let l = http_listen(0, 16);
    if l <= 0 { return 1; }
    let port = http_listen_port(l);
    if port <= 0 { return 2; }

    let c1 = spawn client_ok(port);
    let c2 = spawn client_ok(port);
    let c3 = spawn client_ok(port);
    let c4 = spawn client_oversize(port);

    // 4 total connections accepted (3 OK + 1 rejected 413).
    let handled = http_serve_concurrent(l, 4, 4, "pong");
    if join(c1) != 1 { return 10; }
    if join(c2) != 1 { return 11; }
    if join(c3) != 1 { return 12; }
    if join(c4) != 1 { return 13; }
    if http_listener_close(l) != 0 { return 14; }
    if handled != 3 { return 15; }
    return 0;
}
"#;
    let (code, err) = build_and_run("http_m5s", src);
    assert_eq!(code, 0, "stderr: {err}");
}
