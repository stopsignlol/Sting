//! M106: OR-patterns (`Pat::Or`), `match` guards (`MatchArm.guard`),
//! compiler-inferred lifetimes for reference-returning functions/methods,
//! and `CompileError.fix` / JSON `"fix"` / `sting fix` / LSP `codeAction`.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m106_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check(src: &str) -> Result<sting::ast::Program, String> {
    sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())
}

fn build_and_run_san(tag: &str, src: &str, san: bool) -> (i32, String) {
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
    if san && cfg!(unix) {
        gcc.args(["-fsanitize=address,undefined", "-fsanitize-address-use-after-scope"]);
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
fn match_or_patterns_and_guards() {
    let src = r#"
enum Color {
    Red,
    Green,
    Blue,
    Black,
}

fn is_warm(c: Color) -> i32 {
    return match c {
        Color::Red | Color::Blue => 1,
        Color::Green | Color::Black => 0,
    };
}

fn classify_int(n: i32) -> i32 {
    return match n {
        0 | 1 | 2 => 10,
        _ if n > 100 => 20,
        3 | 4 => 30,
        _ => 40,
    };
}

fn is_pos(x: i32) -> bool {
    return x > 0;
}

fn classify_opt(o: Option<i32>) -> i32 {
    return match o {
        Option::Some(x) if is_pos(x) => x * 2,
        Option::Some(x) if x == 0 => 0,
        Option::Some(_) => -1,
        Option::None => -2,
    };
}

fn guard_with_drop(o: Option<i32>) -> i32 {
    return match o {
        Option::Some(x) if x > 5 => {
            let mut s: String = String::from("ok");
            s.push_str("!");
            if s.len() != 3 { return -9; }
            x
        },
        _ => 0,
    };
}

fn main() -> i32 {
    if is_warm(Color::Red) != 1 { return 1; }
    if is_warm(Color::Blue) != 1 { return 2; }
    if is_warm(Color::Green) != 0 { return 3; }
    if is_warm(Color::Black) != 0 { return 4; }
    if classify_int(0) != 10 { return 5; }
    if classify_int(2) != 10 { return 6; }
    if classify_int(150) != 20 { return 7; }
    if classify_int(4) != 30 { return 8; }
    if classify_int(9) != 40 { return 9; }
    if classify_opt(Option::Some(7)) != 14 { return 10; }
    if classify_opt(Option::Some(0)) != 0 { return 11; }
    if classify_opt(Option::Some(-3)) != -1 { return 12; }
    if classify_opt(Option::None) != -2 { return 13; }
    if guard_with_drop(Option::Some(8)) != 8 { return 14; }
    if guard_with_drop(Option::Some(2)) != 0 { return 15; }
    return 0;
}
"#;
    let (code, err) = build_and_run_san("or_guards", src, true);
    assert_eq!(code, 0, "stderr: {err}");

    // `fmt` round-trip.
    let formatted = sting::fmt::format_source("t.sting", src, None).expect("fmt ok");
    assert!(formatted.contains("Color::Red | Color::Blue"), "fmt lost OR-pat");
    assert!(formatted.contains(" if is_pos(x) =>"), "fmt lost guard");
    let formatted2 = sting::fmt::format_source("t.sting", &formatted, None).expect("fmt idem");
    assert_eq!(formatted, formatted2);
}

#[test]
fn match_or_and_guard_rejections() {
    // Binding inside OR-pattern rejected.
    assert!(check("fn f(o: Option<i32>) -> i32 { return match o { Option::Some(x) | Option::None => 0, }; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Duplicate int in OR-pattern rejected.
    assert!(check("fn f(n: i32) -> i32 { return match n { 1 | 1 => 0, _ => 1 }; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Duplicate variant in OR-pattern rejected.
    assert!(check("enum C { A, B }\nfn f(c: C) -> i32 { return match c { C::A | C::A => 0, C::B => 1 }; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Wildcard inside OR-pattern rejected.
    assert!(check("fn f(n: i32) -> i32 { return match n { 1 | _ => 0, _ => 1 }; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Guarded arm MUST NOT count toward exhaustiveness!
    assert!(check("enum C { A, B }\nfn f(c: C) -> i32 { return match c { C::A if true => 0, C::B => 1 }; }\nfn main() -> i32 { return 0; }\n").is_err());
    assert!(check("fn f(n: i32) -> i32 { return match n { _ if n > 0 => 1 }; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Non-bool/i32 guard rejected.
    assert!(check("fn f(n: i32) -> i32 { return match n { _ if \"no\" => 1, _ => 0 }; }\nfn main() -> i32 { return 0; }\n").is_err());
}

#[test]
fn inferred_lifetimes_ref_returns_and_methods() {
    let src = r#"
copy struct Pair {
    x: i32,
    y: i32,
}

impl Pair {
    fn first(&self) -> &i32 {
        return &self.x;
    }

    fn first_mut(&mut self) -> &mut i32 {
        return &mut self.x;
    }
}

fn pick_x(p: &Pair) -> &i32 {
    return &p.x;
}

fn pick_via_local(p: &Pair) -> &i32 {
    let r: &i32 = &(*p).x;
    return r;
}

fn pick_branch(p: &Pair, first: bool) -> &i32 {
    let r: &i32 = if first { &p.x } else { &p.y };
    return r;
}

fn pick_x_mut(p: &mut Pair) -> &mut i32 {
    return &mut p.x;
}

fn downgrade(p: &mut Pair) -> &i32 {
    return &p.x;
}

fn main() -> i32 {
    let mut p: Pair = Pair { x: 10, y: 20 };
    if *pick_x(&p) != 10 { return 1; }
    if *pick_via_local(&p) != 10 { return 2; }
    if *pick_branch(&p, true) != 10 { return 3; }
    if *pick_branch(&p, false) != 20 { return 4; }
    if *p.first() != 10 { return 5; }
    if *downgrade(&mut p) != 10 { return 6; }

    // Chained with M105 `*r = expr`.
    *pick_x_mut(&mut p) = 99;
    if p.x != 99 { return 7; }
    *p.first_mut() = 77;
    if p.x != 77 { return 8; }

    return 0;
}
"#;
    let (code, err) = build_and_run_san("inferred_lifetimes", src, true);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn inferred_lifetimes_rejections() {
    // Dangling `&local`.
    assert!(check("fn f(p: &i32) -> &i32 { let x: i32 = 1; return &x; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Dangling `&by_val_param`.
    assert!(check("fn f(p: &i32, q: i32) -> &i32 { return &q; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Cannot upgrade `&T` -> `&mut U`.
    assert!(check("copy struct P { x: i32 }\nfn f(p: &P) -> &mut i32 { return &mut p.x; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Ambiguous multiple reference parameters.
    assert!(check("fn f(a: &i32, b: &i32) -> &i32 { return a; }\nfn main() -> i32 { return 0; }\n").is_err());
    // No reference parameter.
    assert!(check("fn f(a: i32) -> &i32 { return &a; }\nfn main() -> i32 { return 0; }\n").is_err());
    // Caller mutation while returned reference is live.
    assert!(
        check(
            "copy struct P { x: i32, y: i32 }\nfn pick(p: &P) -> &i32 { return &p.x; }\nfn main() -> i32 { let mut p: P = P { x: 1, y: 2 }; let r: &i32 = pick(&p); p.y = 3; return *r; }\n"
        )
        .is_err()
    );
    // Caller mutation while returned `&mut` method ref is live.
    assert!(
        check(
            "copy struct P { x: i32, y: i32 }\nimpl P { fn fm(&mut self) -> &mut i32 { return &mut self.x; } }\nfn main() -> i32 { let mut p: P = P { x: 1, y: 2 }; let r: &mut i32 = p.fm(); p.y = 3; return *r; }\n"
        )
        .is_err()
    );
}

#[test]
fn diag_fix_json_cli_and_lsp_code_action() {
    // 1. JSON `"fix"` emitted when fixable, omitted when not.
    let bad_mut = "fn main() -> i32 { let x: i32 = 1; x = 2; return x; }\n";
    let err = sting::check_source_in("t.sting", bad_mut, None).expect_err("should fail");
    let json = err.render_json();
    assert!(json.contains("\"fix\":{"), "expected JSON fix field: {json}");
    assert!(json.contains("\"mut \""), "expected mut replacement: {json}");

    // 2. End-to-end `sting fix --dry-run` and `sting fix` (let mut + param mut + needs() + needs(fs)).
    let dir = temp_dir("fix_cli");
    let fpath = dir.join("fixme.sting");
    let src = "fn bump(x: i32) -> i32 needs() {\n    x = x + 1;\n    return x;\n}\nfn helper() needs(fs) {\n    println(\"h\");\n}\nfn main() -> i32 needs() {\n    let v: i32 = bump(1);\n    v = v + 1;\n    println(\"ok\");\n    return v;\n}\n";
    fs::write(&fpath, src).unwrap();

    let bin = env!("CARGO_BIN_EXE_sting");
    let dry = Command::new(bin)
        .args(["fix", "--dry-run", fpath.to_str().unwrap()])
        .output()
        .expect("run sting fix --dry-run");
    assert!(
        dry.status.success(),
        "dry-run failed:\n{}\n{}",
        String::from_utf8_lossy(&dry.stdout),
        String::from_utf8_lossy(&dry.stderr)
    );
    assert_eq!(fs::read_to_string(&fpath).unwrap(), src, "dry-run must not modify file");

    let real = Command::new(bin)
        .args(["fix", fpath.to_str().unwrap()])
        .output()
        .expect("run sting fix");
    assert!(
        real.status.success(),
        "sting fix failed:\n{}\n{}",
        String::from_utf8_lossy(&real.stdout),
        String::from_utf8_lossy(&real.stderr)
    );
    let fixed = fs::read_to_string(&fpath).unwrap();
    assert!(fixed.contains("mut x: i32"), "expected mut param:\n{fixed}");
    assert!(fixed.contains("let mut v: i32"), "expected let mut v:\n{fixed}");
    assert!(fixed.contains("needs(fs, io)"), "expected needs(fs, io):\n{fixed}");
    assert!(fixed.contains("needs(io)"), "expected needs(io):\n{fixed}");
    sting::check_source_in("fixme.sting", &fixed, None).expect("fixed file must type-check");

    // 3. LSP `codeActionProvider: true` + `textDocument/codeAction`.
    let uri = format!("file:///{}", fpath.to_string_lossy().replace('\\', "/"));
    let lsp_src = "fn main() -> i32 { let x: i32 = 1; x = 2; return x; }\n";
    let msgs = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"sting","version":1,"text":{}}}}}}}"#,
            sting::diag::json_string(&uri),
            sting::diag::json_string(lsp_src)
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":{}}}}}}}"#,
            sting::diag::json_string(&uri)
        ),
        r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"exit","params":null}"#.to_string(),
    ];
    let mut input = Vec::new();
    for m in &msgs {
        write!(input, "Content-Length: {}\r\n\r\n{}", m.len(), m).unwrap();
    }
    let mut child = Command::new(bin)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn sting lsp");
    child.stdin.as_mut().unwrap().write_all(&input).unwrap();
    let out = child.wait_with_output().expect("wait lsp");
    assert!(out.status.success(), "lsp exited {}", out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"codeActionProvider\":true"), "missing codeActionProvider:\n{stdout}");
    assert!(stdout.contains("\"kind\":\"quickfix\""), "missing quickfix action:\n{stdout}");
    assert!(stdout.contains("\"newText\":\"mut \""), "missing mut edit:\n{stdout}");

    let _ = fs::remove_dir_all(&dir);
}
