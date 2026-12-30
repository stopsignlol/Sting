use sting::{check_source, codegen, lsp, pco, pkg, proof::Limits};

#[test]
fn debug_expression_stack() {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let src = format!("fn main() -> i32 {{ return 0{}; }}", " + 1".repeat(32));
            check_source("stack.sting", &src).unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn keep_shared_body_checked_for_deferred_call() {
    let src = "fn helper(b: i32) -> i32 { 10 / b }
        fn main() -> i32 { let mut d = 2; defer { let _ = helper(d); }
            let _ = helper(d); d = 0; return 0; }";
    let program = check_source("mixed.sting", src).unwrap();
    let report = pco::analyze_program(&program, Limits::default());
    let c = codegen::emit_c_with_pco(&program, Some(&report));
    assert!(c.split("helper(").nth(2).unwrap().contains("sting_rt_div"));
}

#[test]
fn pco_keeps_boundary_and_mutation_traps() {
    for (body, site) in [
        ("pub fn f(a: i32, d: i32) -> i32 requires d != 0 { return a / d; }", "a / d"),
        ("pub fn f(a: i32) -> i32 requires 0 <= a { return a + 1; }", "a + 1"),
        ("pub fn f(mut d: i32) -> i32 requires d >= 1 { d = 0; return 3 / d; }", "3 / d"),
        ("pub fn f() -> i32 { let mut d = 0; while d < 2 { break; } return 3 / d; }", "3 / d"),
        ("pub fn f() -> i32 { let mut d = 2; let mut k = 0; while k < 2 { d = k; k += 1; } return 3 / d; }", "3 / d"),
    ] {
        let src = format!("{body}\nfn main() -> i32 {{ 0 }}");
        let program = check_source("bounds.sting", &src).unwrap();
        let report = pco::analyze_program(&program, Limits::default());
        let i = src.find(site).unwrap() as u32;
        assert!(!report.verified_arith.contains(&(i, i + site.len() as u32)), "{src}");
    }
}

#[test]
fn conditional_assignment_does_not_launder_effects() {
    let src = "fn pure(f: fn() -> i32, flag: bool) -> i32 needs() {
        let mut g = f; if flag { g = || 0; } return g();
    } fn main() -> i32 { return pure(|| { println(\"io\"); 1 }, false); }";
    let err = check_source("caps.sting", src).unwrap_err();
    assert!(
        err.message.contains("needs") || err.message.contains("ambient"),
        "{}",
        err.message
    );
}

#[test]
fn lsp_rejects_malformed_frames_and_json() {
    for payload in [
        r#""\ud800\u0000""#,
        r#""\udfff""#,
        r#""\ud800""#,
        "01",
        "\"\n\"",
    ] {
        let frame = format!("Content-Length: {}\r\n\r\n{payload}", payload.len());
        let mut output = Vec::new();
        lsp::run_io(frame.as_bytes(), &mut output);
        assert!(
            String::from_utf8(output).unwrap().contains("-32700"),
            "{payload}"
        );
    }
    for headers in [
        "Content-Length: 1\r\nContent-Length: 1\r\n".to_owned(),
        "X: a\r\n".repeat(12000) + "Content-Length: 1\r\n",
    ] {
        let frame = headers + "\r\n0";
        assert_eq!(lsp::run_io(frame.as_bytes(), Vec::new()), 1);
    }
}

#[test]
fn manifest_rejects_embedded_windows_prefixes() {
    for path in [
        "src/C:/main.sting",
        "./C:main.sting",
        "src/.. /main.sting",
        "main:stream.sting",
    ] {
        let manifest = format!("[package]\nname = \"app\"\nversion = \"1.0.0\"\nedition = \"2024\"\nentry = \"{path}\"\n");
        assert!(pkg::parse_manifest(&manifest).is_err(), "{path}");
    }
}

#[test]
fn os_helper_names_in_strings_do_not_enable_the_runtime() {
    let src = r#"fn main() -> i32 {
        println("escaped \" env_get( file_read_str( file_write_str(");
        return 0;
    }"#;
    let c = codegen::emit_c(&check_source("literal.sting", src).unwrap());
    assert!(!c.contains("static sting_Option_String env_get("));
    assert!(!c.contains("static sting_Result_String_i32 file_read_str("));
    assert!(!c.contains("static sting_Result_unit_i32 file_write_str("));
}

#[test]
fn no_by_value_aliasing_of_owned_vector_elements() {
    let src = r#"fn main() -> i32 {
        let mut v: Vec<String> = Vec::new();
        v.push(String::from("owned"));
        let alias = v.map(|s| s);
        return alias.len();
    }"#;
    assert!(check_source("vec.sting", src)
        .unwrap_err()
        .message
        .contains("Copy"));
}

#[test]
fn closure_cannot_return_a_reference_to_its_parameter() {
    let src = "fn main() -> i32 { let f = |x: i32| &x; return 0; }";
    assert!(check_source("dangling.sting", src).is_err());
}

#[test]
fn infer_generic_channel_and_secret_payloads() {
    let src = "fn one<T>(ch: Channel<T>) -> i32 { 1 }
        fn two<T>(s: &Secret<T>) -> i32 { 2 }
        fn main() -> i32 {
            let ch: Channel<i32> = Channel::new(1);
            let s: Secret<i64> = Secret::new(1);
            let n = one(ch) + two(&s);
            ch.free();
            return n - 3;
        }";
    check_source("infer.sting", src).unwrap();
}

#[cfg(unix)]
#[test]
fn package_entry_symlink_cannot_escape() {
    use std::{fs, os::unix::fs::symlink};
    let root = std::env::temp_dir().join(format!("sting-review-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let app = root.join("app");
    pkg::init_pkg(&app).unwrap();
    pkg::check_pkg(&app).unwrap();
    let entry = app.join("src/main.sting");
    let outside = root.join("outside.sting");
    fs::rename(&entry, &outside).unwrap();
    symlink(&outside, &entry).unwrap();
    assert!(pkg::check_pkg(&app)
        .unwrap_err()
        .contains("escapes package root"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn owned_elements_and_concurrent_runtime() {
    use std::{fs, process::Command};
    let dir = std::env::temp_dir().join(format!("sting-runtime-review-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let src = r#"fn request(port: i32) -> i32 {
        return http_get("127.0.0.1", port, "/test");
    }
    fn worker(c: Channel<i32>) -> i32 {
        for i in 0..200 { if !c.send(i) { return 1; } }
        return 0;
    }
    fn main() -> i32 {
        let mut text: Vec<String> = Vec::new();
        text.push(String::from("abc"));
        text.clear();
        text.push(String::from("def"));
        let mut keys: Vec<Secret<String>> = Vec::new();
        keys.push(Secret::new(String::from("secret")));
        let mut a = Arena::new(9);
        assert(a.push_u8(255) == 0);
        assert(a.push_i64_le(-9223372036854775808) == 1);
        assert(a.push_u8(0) == -1);
        assert(a.get_i64_le(1) == -9223372036854775808);
        let v = vec4i32::splat(2147483647);
        assert(v.add(vec4i32::splat(1)).lane(0) == -2147483647 - 1);
        let c: Channel<i32> = Channel::new(3);
        let h1 = spawn worker(c);
        let h2 = spawn worker(c);
        let mut sum = 0;
        for i in 0..400 { sum += c.recv().unwrap(); }
        assert(join(h1) == 0);
        assert(join(h2) == 0);
        c.close();
        c.free();
        assert(sum == 39800);
        let l = http_listen(0, 32);
        let port = http_listen_port(l);
        let r1 = spawn request(port);
        let r2 = spawn request(port);
        let r3 = spawn request(port);
        assert(http_serve_concurrent(l, 3, 2, "ok") == 3);
        assert(join(r1) == 200);
        assert(join(r2) == 200);
        assert(join(r3) == 200);
        assert(http_listener_close(l) == 0);
        return 0;
    }"#;
    let c = codegen::emit_c(&check_source("runtime.sting", src).unwrap());
    fs::write(dir.join("review.c"), c).unwrap();
    let mut gcc = Command::new("gcc");
    gcc.current_dir(&dir).args([
        "-std=c11",
        "-O2",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-fstrict-aliasing",
        "-pthread",
        "review.c",
        "-o",
        "review",
    ]);
    if let Ok(san) = std::env::var("STING_REVIEW_SANITIZERS") {
        gcc.args(["-fno-omit-frame-pointer", "-no-pie"])
            .arg(format!("-fsanitize={san}"));
    }
    assert!(gcc.status().unwrap().success());
    assert!(Command::new(dir.join("review")).status().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pco_file_offsets_do_not_authorize_another_module() {
    let prefix = "mod other;\npub fn safe(x: i32) -> i32 requires x > 0 { return ";
    let src = format!("{prefix}1 / x; }} fn main() -> i32 {{ return other::raw(0); }}");
    let child = format!(
        "{:width$}1 / x; }}",
        "pub fn raw(x: i32) -> i32 { return ",
        width = prefix.len()
    );
    assert_eq!(src.find("1 / x"), child.find("1 / x"));
    let dir = std::env::temp_dir().join(format!("sting-pco-span-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("other.sting"), child).unwrap();
    let program = sting::check_source_in("root.sting", &src, Some(&dir)).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    let report = pco::analyze_program(&program, Limits::default());
    assert!(!report.verified_arith.is_empty());
    let c = codegen::emit_c_with_pco(&program, Some(&report));
    let raw = c
        .split("sting_other_raw(int32_t v_x) {")
        .nth(1)
        .unwrap()
        .split("\n}")
        .next()
        .unwrap();
    assert!(raw.contains("sting_rt_div"), "{raw}");
}
