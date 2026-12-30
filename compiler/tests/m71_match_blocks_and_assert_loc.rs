//! M71: `match` arm `return expr` and `{ stmt*; tail }` block expressions
//! (pure ISO C11, works with pattern bindings, `defer`, auto-Drop), and
//! exact `file:line:col` locations in `assert(cond)` failure diagnostics.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

struct WorkDir(PathBuf);

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn compile_and_run(tag: &str, src: &str) -> std::process::Output {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("sting-m71-{}-{n}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let work = WorkDir(d);
    let input = work.0.join("main.sting");
    let exe = work.0.join("main.exe");
    std::fs::write(&input, src).unwrap();
    let built = Command::new(sting_bin())
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(
        built.status.success(),
        "{tag}: compile failed\nstderr:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Command::new(&exe).output().expect("run binary")
}

#[test]
fn match_return_and_block_arms() {
    let out = compile_and_run(
        "match_arms",
        r#"
struct Rat { num: i64, den: i64 }

fn maybe_double(x: Option<i32>) -> Option<i32> {
    let v = match x {
        None => return None,
        Some(n) => {
            let doubled = n * 2;
            doubled + 1
        }
    };
    Some(v)
}

fn main() -> i32 {
    let a = match maybe_double(Some(10)) { Some(r) => r, None => return 1 };
    assert(a == 21);
    let b = match maybe_double(None) { Some(_) => return 2, None => 99 };
    assert(b == 99);
    let c = match Some(Rat { num: 3, den: 4 }) {
        Some(r) => {
            let sum = r.num + r.den;
            sum
        }
        None => return 3,
    };
    assert(c == 7);
    0
}
"#,
    );
    assert!(
        out.status.success(),
        "exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn assert_prints_file_line_col() {
    let out = compile_and_run(
        "assert_loc",
        "fn main() -> i32 {\n    let x = 1;\n    assert(x == 2);\n    0\n}\n",
    );
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("error: assertion failed at ") && err.contains("main.sting:3:5"),
        "expected file:line:col in stderr, got: {err:?}"
    );
}
