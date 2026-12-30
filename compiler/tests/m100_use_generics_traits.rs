//! M100: Core language completeness — `use` imports, turbofish-free generic
//! function inference, and multi-method traits with `self`/`&self`/`&mut self`
//! and extra parameters.

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m100_{tag}_{pid}_{n}"));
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

    let gcc = Command::new("gcc")
        .args([
            "-std=c11",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-Wno-unused-function",
        ])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("run gcc");
    assert!(
        gcc.status.success(),
        "gcc failed for {tag}:\n{}\n--- C ---\n{c_src}",
        String::from_utf8_lossy(&gcc.stderr)
    );
    let run = Command::new(&bin_path).output().expect("run binary");
    let code = run.status.code().unwrap_or(-1);
    let err = String::from_utf8_lossy(&run.stderr).to_string();
    let _ = fs::remove_dir_all(&dir);
    (code, err)
}

#[test]
fn use_imports_turbofish_free_generics_and_multi_method_traits() {
    let src = r#"
mod math {
    pub const BASE: i32 = 10;
    pub copy struct Acc {
        val: i32,
    }
    pub enum Mode {
        Fast,
        Slow,
    }
    pub fn twice(x: i32) -> i32 {
        return x * 2;
    }
    pub fn hidden() -> i32 {
        return 99;
    }
}

use math::twice;
use math::{BASE, Acc, Mode};
use math::twice as dbl;

copy struct Pair<A, B> {
    first: A,
    second: B,
}

fn id<T>(x: T) -> T {
    return x;
}

fn first_of<A, B>(a: A, b: B) -> A {
    let p = Pair::<A, B> { first: a, second: b };
    return p.first;
}

trait Counter {
    fn get(&self) -> i32;
    fn add(&mut self, delta: i32) -> i32;
    fn scaled(self, k: i32) -> i32;
}

impl Counter for Acc {
    fn get(&self) -> i32 {
        return self.val;
    }
    fn add(&mut self, delta: i32) -> i32 {
        self.val = self.val + delta;
        return self.val;
    }
    fn scaled(self, k: i32) -> i32 {
        return self.val * k;
    }
}

fn read_counter<T: Counter>(c: T) -> i32 {
    return c.scaled(3);
}

fn main() -> i32 {
    if twice(BASE) != 20 { return 1; }
    if dbl(5) != 10 { return 2; }
    let m: Mode = Mode::Fast;
    match m {
        Mode::Fast => {},
        Mode::Slow => return 3,
    }

    // Turbofish-free generic inference (and explicit turbofish still works).
    if id(42) != 42 { return 4; }
    if id::<i32>(7) != 7 { return 5; }
    if first_of(12, "hi") != 12 { return 6; }

    // Multi-method trait with &self, &mut self, and self + extra params.
    let mut a = Acc { val: 5 };
    if a.get() != 5 { return 7; }
    if a.add(7) != 12 { return 8; }
    if read_counter(a) != 36 { return 9; }
    if a.scaled(2) != 24 { return 10; }
    return 0;
}
"#;
    let (code, err) = build_and_run("m100_ok", src);
    assert_eq!(code, 0, "stderr: {err}");

    // fmt round-trip & doc compatibility.
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2);
    let md = sting::doc::generate_markdown("test.sting", src, None).expect("doc ok");
    assert!(md.contains("trait Counter") && md.contains("fn add(&mut self, delta: i32) -> i32"), "{md}");
}

#[test]
fn m100_rejections() {
    // Private import rejected.
    assert!(check("mod m { fn priv_fn() -> i32 { return 1; } }\nuse m::priv_fn;\nfn main() -> i32 { return 0; }\n").is_err());
    // Missing import target rejected.
    assert!(check("mod m { pub fn ok() -> i32 { return 1; } }\nuse m::nope;\nfn main() -> i32 { return 0; }\n").is_err());
    // Import collision rejected.
    assert!(check("mod m { pub fn f() -> i32 { return 1; } }\nuse m::f;\nfn f() -> i32 { return 2; }\nfn main() -> i32 { return f(); }\n").is_err());
    // Uninferred generic type param rejected with hint.
    let err = check("fn make<T>() -> i32 { return 0; }\nfn main() -> i32 { return make(); }\n").unwrap_err();
    assert!(err.contains("missing type argument") && err.contains("::<"), "{err}");
    // Conflicting inferred generic type params rejected.
    assert!(check("fn same<T>(a: T, b: T) -> T { return a; }\nfn main() -> i32 { return same(1, \"x\"); }\n").is_err());
    // Trait missing method rejected.
    assert!(check("trait T { fn a(&self) -> i32; fn b(&self) -> i32; }\ncopy struct S { x: i32 }\nimpl T for S { fn a(&self) -> i32 { return self.x; } }\nfn main() -> i32 { return 0; }\n").is_err());
    // Trait mismatched receiver rejected.
    assert!(check("trait T { fn a(&mut self) -> i32; }\ncopy struct S { x: i32 }\nimpl T for S { fn a(&self) -> i32 { return self.x; } }\nfn main() -> i32 { return 0; }\n").is_err());
    // Trait `&mut self` on immutable value rejected.
    assert!(check("trait T { fn bump(&mut self) -> i32; }\ncopy struct S { x: i32 }\nimpl T for S { fn bump(&mut self) -> i32 { self.x = self.x + 1; return self.x; } }\nfn main() -> i32 { let s = S { x: 0 }; return s.bump(); }\n").is_err());
    // Cranelift explicitly rejects `use`.
    #[cfg(feature = "cranelift")]
    {
        let dir = temp_dir("m100_cl");
        let usrc = "mod m { pub fn f() -> i32 { return 1; } }\nuse m::f;\nfn main() -> i32 { return f(); }\n";
        let up = check(usrc).expect("check ok");
        assert!(sting::cranelift::compile_to_exe(&up, "test.sting", usrc, &dir.join("o.exe")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
