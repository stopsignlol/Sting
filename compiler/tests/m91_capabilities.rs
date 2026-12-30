//! M91: Zero-cost compile-time capabilities `needs(...)`.
//!
//! Proves pure `needs()`, all 5 capabilities (`io`, `fs`, `net`, `proc`,
//! `concurrency`), transitive checking, inherent `impl` methods, closures
//! inside `needs(...)`, byte-identical emitted C (0 B runtime overhead),
//! `fmt` round-trip, `doc` rendering, and all negative rejections.

fn check(src: &str) -> Result<sting::ast::Program, String> {
    sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())
}

#[test]
fn capabilities_positive_and_zero_runtime_overhead() {
    let annotated = r#"
copy struct Calc {
    base: i32,
}

impl Calc {
    fn add(self, x: i32) -> i32 needs() {
        let f = |y: i32| y + self.base;
        return f(x);
    }
}

fn pure_double(x: i32) -> i32 needs() {
    let c = Calc { base: x };
    return c.add(x);
}

fn use_io(x: i32) -> i32 needs(io) {
    print_i32(pure_double(x));
    return pure_double(x);
}

fn use_fs() -> i32 needs(fs) {
    if file_exists("nope.txt") != 0 {
        return 1;
    }
    return 0;
}

fn use_net() -> i32 needs(net) {
    http_client_clear();
    return 0;
}

fn use_proc() -> i32 needs(proc) {
    return arg_count();
}

fn worker() -> i32 needs() {
    return 7;
}

fn use_concurrency() -> i32 needs(concurrency) {
    let h = spawn worker();
    return join(h);
}

fn use_combo() -> i32 needs(io, fs, net, proc, concurrency) {
    let a = use_io(1);
    let b = use_fs();
    let c = use_net();
    let d = use_proc();
    let e = use_concurrency();
    return a + b + c + d + e;
}

fn main() -> i32 {
    return use_combo();
}
"#;
    let prog_ann = check(annotated).expect("annotated program must check");
    let c_ann = sting::codegen::emit_c(&prog_ann);

    // Strip all `needs(...)` clauses and assert byte-identical C output (0 B runtime cost).
    let unannotated = annotated
        .replace(" needs(io, fs, net, proc, concurrency)", "")
        .replace(" needs(concurrency)", "")
        .replace(" needs(io)", "")
        .replace(" needs(fs)", "")
        .replace(" needs(net)", "")
        .replace(" needs(proc)", "")
        .replace(" needs()", "");
    let prog_un = check(&unannotated).expect("unannotated program must check");
    let c_un = sting::codegen::emit_c(&prog_un);
    assert_eq!(c_ann, c_un, "needs(...) must have zero runtime/codegen overhead");

    // Ambient (unannotated) caller can freely call both annotated and unannotated functions.
    let ambient = r#"
fn pure_fn(x: i32) -> i32 needs() { return x + 1; }
fn main() -> i32 {
    println("ambient ok");
    return pure_fn(1);
}
"#;
    assert!(check(ambient).is_ok());

    // `needs(...)` combined with `requires`/`ensures`.
    let with_contracts = r#"
fn inc(x: i32) -> i32 needs() requires x >= 0 ensures result > 0 {
    return x + 1;
}
fn main() -> i32 {
    return inc(2);
}
"#;
    assert!(check(with_contracts).is_ok());
}

#[test]
fn capabilities_fmt_and_doc() {
    let src = r#"
pub fn pure_add(a: i32, b: i32) -> i32 needs() {
    return a + b;
}

pub fn log_and_read(path: str) -> i32 needs(io, fs) {
    println(path);
    return file_exists(path);
}

fn main() -> i32 {
    return pure_add(1, 2) + log_and_read("x");
}
"#;
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2, "fmt must be idempotent on needs(...)");
    assert!(f1.contains("needs()"), "{f1}");
    assert!(f1.contains("needs(io, fs)"), "{f1}");

    let md = sting::doc::generate_markdown("cap.sting", src, None).expect("doc");
    assert!(md.contains("fn pure_add(a: i32, b: i32) -> i32 needs()"), "{md}");
    assert!(md.contains("fn log_and_read(path: str) -> i32 needs(io, fs)"), "{md}");
}

#[test]
fn capabilities_rejections() {
    let cases: [(&str, &str, &str); 11] = [
        (
            "pure calling println",
            "fn bad() -> i32 needs() { println(\"hi\"); return 0; }\nfn main() -> i32 { return 0; }\n",
            "io",
        ),
        (
            "pure calling fs",
            "fn bad() -> i32 needs() { return file_exists(\"x\"); }\nfn main() -> i32 { return 0; }\n",
            "fs",
        ),
        (
            "io calling net",
            "fn bad() -> i32 needs(io) { http_client_clear(); return 0; }\nfn main() -> i32 { return 0; }\n",
            "net",
        ),
        (
            "transitive missing cap",
            "fn leaf() -> i32 needs(fs) { return file_exists(\"x\"); }\nfn caller() -> i32 needs(io) { return leaf(); }\nfn main() -> i32 { return 0; }\n",
            "fs",
        ),
        (
            "ambient callee from pure caller",
            "fn helper() -> i32 { return 1; }\nfn pure_c() -> i32 needs() { return helper(); }\nfn main() -> i32 { return 0; }\n",
            "unannotated",
        ),
        (
            "closure smuggling println inside needs()",
            "fn bad() -> i32 needs() { let f = || { println(\"sneaky\"); return 1; }; return f(); }\nfn main() -> i32 { return 0; }\n",
            "io",
        ),
        (
            "extern C without proc",
            "extern \"C\" fn ext_f() -> i32;\nfn bad() -> i32 needs() { return ext_f(); }\nfn main() -> i32 { return 0; }\n",
            "proc",
        ),
        (
            "spawn without concurrency",
            "fn w() -> i32 needs() { return 1; }\nfn bad() -> i32 needs() { return spawn w(); }\nfn main() -> i32 { return 0; }\n",
            "concurrency",
        ),
        (
            "method missing cap",
            "copy struct S { v: i32 }\nimpl S { fn talk(self) -> i32 needs(io) { print_i32(self.v); return self.v; } }\nfn bad() -> i32 needs() { let s = S { v: 1 }; return s.talk(); }\nfn main() -> i32 { return 0; }\n",
            "io",
        ),
        (
            "unknown capability",
            "fn bad() -> i32 needs(time) { return 0; }\nfn main() -> i32 { return 0; }\n",
            "unknown capability",
        ),
        (
            "duplicate capability",
            "fn bad() -> i32 needs(io, io) { return 0; }\nfn main() -> i32 { return 0; }\n",
            "duplicate capability",
        ),
    ];

    for (label, src, expect) in cases {
        let err = check(src).expect_err(&format!("{label} must fail"));
        assert!(
            err.contains(expect),
            "{label}: expected `{expect}` in error:\n{err}"
        );
    }

    // `needs(...)` on `extern "C"` declaration must be rejected.
    let ext_needs = "extern \"C\" fn ext_f() -> i32 needs(proc);\nfn main() -> i32 { return 0; }\n";
    assert!(check(ext_needs).is_err());

    // `needs(...)` with ambient callee via `spawn` must be rejected.
    let spawn_amb = "fn w() -> i32 { return 1; }\nfn bad() -> i32 needs(concurrency) { return spawn w(); }\nfn main() -> i32 { return 0; }\n";
    assert!(check(spawn_amb).is_err());

    // Passing/calling an unannotated `fn` parameter inside `needs()` must be rejected (confused-deputy loophole).
    let fn_param_smuggle = "fn pure_call(f: fn() -> i32) -> i32 needs() { return f(); }\nfn main() -> i32 { return pure_call(|| { println(\"pwned\"); return 1; }); }\n";
    let err = check(fn_param_smuggle).expect_err("calling fn param inside needs() must fail");
    assert!(err.contains("unannotated"), "{err}");
}
