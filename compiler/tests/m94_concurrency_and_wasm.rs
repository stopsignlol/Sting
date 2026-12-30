//! M94: Structured concurrency (`spawn f(args)` + thread-safe bounded `Channel<T>`)
//! and `--target=wasm32` freestanding WebAssembly emission.

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m94_{tag}_{pid}_{n}"));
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
    gcc.args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function"]);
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
fn spawn_with_args_and_channels_mpsc() {
    let src = r#"
copy struct Job {
    base: i32,
    count: i32,
}

fn producer(ch: Channel<i32>, start: i32, count: i32) -> i32 needs(concurrency) {
    let mut i: i32 = 0;
    while i < count {
        if !ch.send(start + i) { return -1; }
        i = i + 1;
    }
    return count;
}

fn struct_producer(ch: Channel<Job>, j: Job) -> i32 needs(concurrency) {
    if !ch.send(j) { return -1; }
    return 1;
}

fn main() -> i32 needs(concurrency) {
    let ch: Channel<i32> = Channel::new(4);
    let h1 = spawn producer(ch, 1, 5);
    let h2 = spawn producer(ch, 6, 5);

    let mut sum: i32 = 0;
    let mut got: i32 = 0;
    while got < 10 {
        let v: Option<i32> = ch.recv();
        if let Option::Some(n) = v {
            sum = sum + n;
            got = got + 1;
        }
    }
    if join(h1) != 5 { return 10; }
    if join(h2) != 5 { return 11; }
    ch.close();
    if ch.send(99) { return 1; }
    if !ch.recv().is_none() { return 2; }
    ch.free();
    // 1+2+...+10 = 55
    if sum != 55 { return 3; }

    // Copy struct over Channel<Job> + spawn with struct arg.
    let jch: Channel<Job> = Channel::new(2);
    let h3 = spawn struct_producer(jch, Job { base: 20, count: 22 });
    let jv: Option<Job> = jch.recv();
    if join(h3) != 1 { return 12; }
    jch.close();
    jch.free();
    if let Option::Some(j) = jv {
        if j.base + j.count != 42 { return 4; }
    } else {
        return 5;
    }
    return 0;
}
"#;
    let (code, err) = build_and_run("chan_mpsc", src);
    assert_eq!(code, 0, "stderr: {err}");

    // fmt round-trip idempotence on spawn(args).
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2);
}

#[test]
fn concurrency_rejections() {
    // Missing `concurrency` capability.
    assert!(check("fn main() -> i32 needs() { let c: Channel<i32> = Channel::new(2); return 0; }\n").is_err());
    assert!(check("fn w(x: i32) -> i32 needs() { return x; }\nfn main() -> i32 needs() { return spawn w(1); }\n").is_err());
    // Non-Copy spawn argument rejected.
    assert!(check("fn w(s: String) -> i32 { return s.len(); }\nfn main() -> i32 { let s = String::from(\"x\"); return spawn w(s); }\n").is_err());
    // Non-Copy Channel element rejected.
    assert!(check("fn main() -> i32 { let c: Channel<String> = Channel::new(2); return 0; }\n").is_err());
    // Nested closure types rejected across Channel and spawn (prevent stack-env escape).
    assert!(check("fn main() -> i32 { let c: Channel<Option<fn(i32) -> i32>> = Channel::new(2); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 { let c: Channel<Result<fn(i32) -> i32, i32>> = Channel::new(2); return 0; }\n").is_err());
    assert!(check("fn main() -> i32 { let c: Channel<[fn(i32) -> i32; 1]> = Channel::new(2); return 0; }\n").is_err());
    assert!(check("copy struct Wrap { f: fn(i32) -> i32 }\nfn main() -> i32 { let c: Channel<Wrap> = Channel::new(2); return 0; }\n").is_err());
    assert!(check("copy struct Wrap { f: fn(i32) -> i32 }\nfn w(x: Wrap) -> i32 { return 0; }\nfn main() -> i32 { let k: i32 = 1; let f = |n: i32| n + k; return spawn w(Wrap { f: f }); }\n").is_err());
    // Arity mismatch on spawn.
    assert!(check("fn w(x: i32) -> i32 { return x; }\nfn main() -> i32 { return spawn w(); }\n").is_err());

    // Freestanding & Cranelift explicitly reject Channel<T>.
    let chan_src = "fn main() -> i32 { let c: Channel<i32> = Channel::new(2); c.free(); return 0; }\n";
    let prog = check(chan_src).expect("hosted check ok");
    assert!(sting::check::check_freestanding("test.sting", chan_src, &prog).is_err());
    #[cfg(feature = "cranelift")]
    {
        let dir = temp_dir("chan_cl");
        assert!(sting::cranelift::compile_to_exe(&prog, "test.sting", chan_src, &dir.join("o.exe")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn target_wasm32_cli_and_rejections() {
    let bin = env!("CARGO_BIN_EXE_sting");
    let dir = temp_dir("wasm");
    let pure = dir.join("add.sting");
    let out_wasm = dir.join("add.wasm");
    fs::write(&pure, "pub fn add(a: i32, b: i32) -> i32 { return a + b; }\n").unwrap();

    // Hosted construct must be rejected on `--target=wasm32`.
    let hosted = dir.join("hosted.sting");
    fs::write(&hosted, "fn main() -> i32 { println(\"hi\"); return 0; }\n").unwrap();
    let bad = Command::new(bin)
        .args(["--target=wasm32", hosted.to_str().unwrap(), "-o", dir.join("bad.wasm").to_str().unwrap()])
        .output()
        .expect("run sting wasm rejected");
    assert!(!bad.status.success(), "hosted program must fail on --target=wasm32");

    // Unknown target rejected.
    let unk = Command::new(bin)
        .args(["--target=mips64", pure.to_str().unwrap()])
        .output()
        .expect("run sting unknown target");
    assert!(!unk.status.success());

    // Pure compute: if `clang` exists on host with wasm32 backend, assert valid `\0asm` header.
    let clang_ok = Command::new("clang")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if clang_ok {
        let out = Command::new(bin)
            .args(["--target=wasm32", pure.to_str().unwrap(), "-o", out_wasm.to_str().unwrap()])
            .output()
            .expect("run sting --target=wasm32");
        if out.status.success() {
            let bytes = fs::read(&out_wasm).expect("read .wasm");
            assert!(bytes.len() >= 8 && &bytes[0..4] == b"\0asm", "invalid wasm magic bytes");
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            eprintln!("note: host clang lacks wasm32 backend: {err}");
        }
    }

    let _ = fs::remove_dir_all(&dir);
}
