#![cfg(target_os = "linux")]

use std::{fs, path::Path, process::Command};

fn build(root: &Path, src: &str, level: &str, rc: i32, stats: &str) {
    fs::write(root.join("test.sting"), src).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sting"))
        .current_dir(root)
        .env("STING_FUNC_CACHE", root.join("objects"))
        .env("STING_CACHE_STATS", "1")
        .args([level, "test.sting", "-o", "test"])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && log.contains(stats), "{log}");
    assert_eq!(
        Command::new(root.join("test")).status().unwrap().code(),
        Some(rc)
    );
}

#[test]
fn object_reuse_tracks_edits_dependencies_and_corruption() {
    let root = std::env::temp_dir().join(format!("sting-objects-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let src = "fn twice(x: i32) -> i32 { return x * 2; }
               fn calc(x: i32) -> i32 { return twice(x) + 1; }
               fn main() -> i32 { return calc(5); }";
    build(&root, src, "--release", 11, "0 hits, 2 compiled");
    let edit = src.replace("* 2", "* 3");
    build(&root, &edit, "--release", 16, "1 hits, 1 compiled");
    build(
        &root,
        &edit.replace("(5)", "(6)"),
        "--release",
        19,
        "2 hits, 0 compiled",
    );
    build(&root, src, "--debug", 11, "0 hits, 2 compiled");
    for entry in fs::read_dir(root.join("objects")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "o") {
            fs::write(path, b"damaged").unwrap();
        }
    }
    build(&root, src, "--release", 11, "0 hits, 2 compiled");
    let state = "fn n() -> i32 { return arg_count(); }
        fn m() -> i32 { return n(); }
        fn plus(x: i32) -> i32 { return x + 10; }
        fn main() -> i32 { return plus(m()); }";
    build(&root, state, "--release", 11, "0 hits, 1 compiled");
    fs::remove_dir_all(root).unwrap();
}
