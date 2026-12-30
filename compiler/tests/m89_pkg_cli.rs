//! M89: `sting pkg {init,check,lock,verify}` offline CLI + `lsp.rs` hardening.

use std::fs;
use std::io::Cursor;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m89_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn run_pkg(args: &[&str]) -> (i32, String, String) {
    let bin = env!("CARGO_BIN_EXE_sting");
    let out = Command::new(bin)
        .arg("pkg")
        .args(args)
        .output()
        .expect("run sting pkg");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn pkg_init_check_lock_verify_and_tamper_detection() {
    let dir = temp_dir("flow");
    let d = dir.to_str().unwrap();

    // init
    let (rc, _out, err) = run_pkg(&["init", d]);
    assert_eq!(rc, 0, "init stderr: {err}");
    assert!(dir.join("sting.toml").is_file());
    assert!(dir.join("src/main.sting").is_file());

    // init refuses to overwrite existing manifest
    let (rc_dup, _, _) = run_pkg(&["init", d]);
    assert_ne!(rc_dup, 0, "init must refuse overwrite");

    // check
    let (rc, out, err) = run_pkg(&["check", d]);
    assert_eq!(rc, 0, "check stderr: {err}");
    assert!(out.contains("ok:"), "{out}");

    // lock is deterministic
    let (rc, _, err) = run_pkg(&["lock", d]);
    assert_eq!(rc, 0, "lock1 stderr: {err}");
    let lock1 = fs::read_to_string(dir.join("sting.lock")).unwrap();
    let (rc, _, err) = run_pkg(&["lock", d]);
    assert_eq!(rc, 0, "lock2 stderr: {err}");
    let lock2 = fs::read_to_string(dir.join("sting.lock")).unwrap();
    assert_eq!(lock1, lock2, "sting.lock must be byte-deterministic");
    assert!(lock1.contains("version = 1"), "{lock1}");
    assert!(lock1.contains("manifest:sting.toml = \""), "{lock1}");
    assert!(lock1.contains("entry:src/main.sting = \""), "{lock1}");

    // verify passes on clean tree
    let (rc, out, err) = run_pkg(&["verify", d]);
    assert_eq!(rc, 0, "verify stderr: {err}");
    assert!(out.contains("verified"), "{out}");

    // modifying source invalidates lock
    fs::write(dir.join("src/main.sting"), "fn main() -> i32 { return 7; }\n").unwrap();
    let (rc, _, err) = run_pkg(&["verify", d]);
    assert_ne!(rc, 0, "verify must fail after source change");
    assert!(err.contains("verification failed"), "{err}");

    // re-lock passes again
    assert_eq!(run_pkg(&["lock", d]).0, 0);
    assert_eq!(run_pkg(&["verify", d]).0, 0);

    // tampering lock digest fails verify
    let tampered = if let Some(idx) = lock1.find("manifest:sting.toml = \"") {
        let pos = idx + "manifest:sting.toml = \"".len();
        let orig = lock1.as_bytes()[pos] as char;
        let repl = if orig == '0' { "1" } else { "0" };
        format!("{}{}{}", &lock1[..pos], repl, &lock1[pos + 1..])
    } else {
        panic!("missing manifest digest in lockfile:\n{lock1}");
    };
    fs::write(dir.join("sting.lock"), tampered).unwrap();
    let (rc, _, err) = run_pkg(&["verify", d]);
    assert_ne!(rc, 0, "verify must fail on tampered lock");
    assert!(!err.is_empty());

    // invalid lock version rejected
    fs::write(dir.join("sting.lock"), "version = 99\n").unwrap();
    let (rc, _, err) = run_pkg(&["verify", d]);
    assert_ne!(rc, 0);
    assert!(err.contains("unsupported lockfile version"), "{err}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pkg_path_deps_and_manifest_rejections() {
    let dir = temp_dir("deps");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("vendor")).unwrap();
    fs::write(dir.join("src/main.sting"), "fn main() -> i32 { return 0; }\n").unwrap();
    fs::write(dir.join("vendor/helper.sting"), "pub fn h() -> i32 { return 1; }\n").unwrap();

    let good = r#"
[package]
name = "demo_app"
version = "1.2.3"
edition = "2025"
entry = "src/main.sting"

[dependencies]
zebra = "^2.0.0"
alpha = "path:vendor/helper.sting"
beta = { path = "vendor/helper.sting" }
"#;
    fs::write(dir.join("sting.toml"), good).unwrap();
    assert_eq!(run_pkg(&["check", dir.to_str().unwrap()]).0, 0);
    assert_eq!(run_pkg(&["lock", dir.to_str().unwrap()]).0, 0);
    let lock = fs::read_to_string(dir.join("sting.lock")).unwrap();
    // Sorted alphabetically: alpha before beta before zebra
    let ia = lock.find("alpha =").unwrap();
    let ib = lock.find("beta =").unwrap();
    let iz = lock.find("zebra =").unwrap();
    assert!(ia < ib && ib < iz, "deps must be sorted:\n{lock}");
    assert_eq!(run_pkg(&["verify", dir.to_str().unwrap()]).0, 0);

    // Rejections
    let bad_manifests = [
        // `..` traversal
        ("[package]\nname=\"a\"\nversion=\"0.1.0\"\nedition=\"2025\"\n[dependencies]\nd=\"path:../escape.sting\"\n", "traversal"),
        // absolute path
        ("[package]\nname=\"a\"\nversion=\"0.1.0\"\nedition=\"2025\"\n[dependencies]\nd=\"path:/etc/passwd\"\n", "absolute"),
        // duplicate key
        ("[package]\nname=\"a\"\nname=\"b\"\nversion=\"0.1.0\"\nedition=\"2025\"\n", "duplicate"),
        // invalid semver (leading zero)
        ("[package]\nname=\"a\"\nversion=\"01.2.3\"\nedition=\"2025\"\n", "semver"),
        // invalid edition
        ("[package]\nname=\"a\"\nversion=\"0.1.0\"\nedition=\"2018\"\n", "edition"),
        // invalid constraint
        ("[package]\nname=\"a\"\nversion=\"0.1.0\"\nedition=\"2025\"\n[dependencies]\nd=\">=bad\"\n", "constraint"),
        // unknown field
        ("[package]\nname=\"a\"\nversion=\"0.1.0\"\nedition=\"2025\"\nbogus=\"x\"\n", "unknown"),
        // non-.sting entry
        ("[package]\nname=\"a\"\nversion=\"0.1.0\"\nedition=\"2025\"\nentry=\"src/main.rs\"\n", ".sting"),
    ];
    for (src, label) in bad_manifests {
        assert!(
            sting::pkg::parse_manifest(src).is_err(),
            "expected manifest rejection for {label}:\n{src}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lsp_hardening_deep_json_and_long_header() {
    // 1. Deeply nested JSON (> MAX_JSON_DEPTH = 64) rejected cleanly without stack overflow.
    let deep = format!("{}{}", "[".repeat(100), "]".repeat(100));
    let frame = format!("Content-Length: {}\r\n\r\n{}", deep.len(), deep);
    let mut out = Vec::new();
    let rc = sting::lsp::run_io(Cursor::new(frame.as_bytes()), &mut out);
    assert_eq!(rc, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("-32700"), "{text}");
    assert!(text.contains("nesting depth"), "{text}");

    // 2. Overlong single header line (> MAX_HEADER_LINE = 8192) rejected cleanly.
    let long_hdr = format!("X-Junk: {}\r\n\r\n", "a".repeat(9000));
    let mut out2 = Vec::new();
    let rc2 = sting::lsp::run_io(Cursor::new(long_hdr.as_bytes()), &mut out2);
    assert_eq!(rc2, 1);
    let text2 = String::from_utf8(out2).unwrap();
    assert!(text2.contains("-32700"), "{text2}");
    assert!(text2.contains("header line"), "{text2}");
}
