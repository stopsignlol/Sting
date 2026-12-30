//! M87: First-class closures (`|...| body`, zero-alloc stack env, fat pointer,
//! contextual param-type inference, Copy-only captures, escape rejections,
//! Cranelift/freestanding explicit rejections, and fmt round-trip).

use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("sting_m87_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn compile_c(src: &str) -> Result<String, String> {
    let prog = sting::check_source_in("test.sting", src, None).map_err(|e| e.to_string())?;
    Ok(sting::codegen::emit_c(&prog))
}

fn build_and_run(tag: &str, src: &str, strict: bool) -> (i32, String, String) {
    let dir = temp_dir(tag);
    let c_src = {
        let prog = sting::check_source_in("test.sting", src, Some(&dir)).expect("check_source_in failed");
        sting::codegen::emit_c(&prog)
    };
    let c_path = dir.join("prog.c");
    let bin_path = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    fs::write(&c_path, &c_src).expect("write prog.c");

    let mut gcc = Command::new("gcc");
    gcc.arg("-std=c11").arg("-Wall").arg("-Wextra").arg("-Wno-unused-function");
    if strict {
        gcc.arg("-Werror");
    }
    gcc.arg(&c_path).arg("-o").arg(&bin_path);
    let gcc_out = gcc.output().expect("run gcc");
    assert!(
        gcc_out.status.success(),
        "gcc failed for {tag}:\n{}\n--- C ---\n{c_src}",
        String::from_utf8_lossy(&gcc_out.stderr)
    );

    let run = Command::new(&bin_path).output().expect("run binary");
    let code = run.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    let _ = fs::remove_dir_all(&dir);
    (code, stdout, stderr)
}

#[test]
fn non_capturing_closures_and_higher_order() {
    let src = r#"
fn apply(x: i32, f: fn(i32) -> i32) -> i32 {
    return f(x);
}

fn apply2(a: i32, b: i32, f: fn(i32, i32) -> i32) -> i32 {
    return f(a, b);
}

fn call_zero(f: fn() -> i32) -> i32 {
    return f();
}

fn make_adder() -> fn(i32) -> i32 {
    return |x| x + 10;
}

fn main() -> i32 {
    let z = || 7;
    let inc: fn(i32) -> i32 = |x| x + 1;
    let add = |a: i32, b: i32| -> i32 {
        let s: i32 = a + b;
        return s;
    };
    let r1 = call_zero(z);
    let r2 = apply(5, inc);
    let r3 = apply(5, |x| x * 2);
    let r4 = apply2(3, 4, add);
    let f = make_adder();
    let r5 = f(12);
    let unused_p = |x: i32| 42;
    let r6 = unused_p(99);
    let unit_cl: fn(i32) -> () = |x| {
        let y: i32 = x + 1;
        if y < 0 { return; }
    };
    unit_cl(1);
    if r1 != 7 { return 1; }
    if r2 != 6 { return 2; }
    if r3 != 10 { return 3; }
    if r4 != 7 { return 4; }
    if r5 != 22 { return 5; }
    if r6 != 42 { return 6; }
    return 0;
}
"#;
    let c_src = compile_c(src).expect("should compile");
    assert!(c_src.contains("((void *)0)"), "expected ((void *)0) for non-capturing closure env");
    assert!(!c_src.contains("NULL"), "non-capturing closure should not require NULL");
    let (code, _out, err) = build_and_run("non_cap", src, true);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn capturing_closures_and_loop_snapshots() {
    let src = r#"
fn apply(x: i32, f: fn(i32) -> i32) -> i32 {
    return f(x);
}

fn main() -> i32 {
    let k: i32 = 10;
    let add_k = |x: i32| x + k;
    let twice = add_k(1) + add_k(2);
    if twice != 23 { return 1; }

    let r = apply(5, |x| x + k);
    if r != 15 { return 2; }

    let mut acc: i32 = 0;
    let mut i: i32 = 1;
    while i <= 4 {
        let snap: i32 = i;
        let f = |x: i32| x * snap;
        acc = acc + f(10);
        i = i + 1;
    }
    if acc != 100 { return 3; }

    // Nested closures: 1-level capture of outer closure param + 2-level capture of fn local.
    let base: i32 = 100;
    let outer = |a: i32| -> i32 {
        let inner = |b: i32| a + b + base;
        return inner(5);
    };
    if outer(7) != 112 { return 4; }

    // Block tail expression returning a value without explicit return type.
    let tail_add = |x: i32| {
        let t: i32 = x + base;
        t
    };
    if tail_add(2) != 102 { return 6; }

    // Calling a captured outer closure variable from inside an inner closure.
    let call_add_k = |y: i32| add_k(y) + 1;
    if call_add_k(4) != 15 { return 5; }

    return 0;
}
"#;
    let (code, _out, err) = build_and_run("cap", src, true);
    assert_eq!(code, 0, "stderr: {err}");
}

#[test]
fn closure_fmt_idempotent() {
    let src = r#"
fn apply(x: i32, f: fn(i32) -> i32) -> i32 {
    return f(x);
}

fn main() -> i32 {
    let z = || 1;
    let f: fn(i32) -> i32 = |x| x + 1;
    let g = |a: i32, b: i32| -> i32 {
        return a + b;
    };
    let h = apply(z(), f);
    return h + g(2, 3);
}
"#;
    let f1 = sting::fmt::format_source("test.sting", src, None).expect("fmt 1");
    let f2 = sting::fmt::format_source("test.sting", &f1, None).expect("fmt 2");
    assert_eq!(f1, f2, "fmt must be idempotent on closures and fn types");
}

#[test]
fn closure_rejections() {
    // 1. Returning a capturing closure.
    let ret_cap = r#"
fn bad() -> fn(i32) -> i32 {
    let k: i32 = 1;
    return |x| x + k;
}
fn main() -> i32 { return 0; }
"#;
    assert!(compile_c(ret_cap).is_err(), "returning capturing closure must fail");

    // 2. Returning a fn parameter (could hold capturing closure).
    let ret_param = r#"
fn id(f: fn(i32) -> i32) -> fn(i32) -> i32 {
    return f;
}
fn main() -> i32 { return 0; }
"#;
    assert!(compile_c(ret_param).is_err(), "returning fn parameter must fail");

    // 3. Storing capturing closure in a struct.
    let in_struct = r#"
struct Holder { f: fn(i32) -> i32 }
fn main() -> i32 {
    let k: i32 = 2;
    let h = Holder { f: |x| x + k };
    return 0;
}
"#;
    assert!(compile_c(in_struct).is_err(), "storing capturing closure in struct must fail");

    // 4. Storing capturing closure in an array.
    let in_arr = r#"
fn main() -> i32 {
    let k: i32 = 2;
    let arr: [fn(i32) -> i32; 1] = [|x| x + k];
    return 0;
}
"#;
    assert!(compile_c(in_arr).is_err(), "storing capturing closure in array must fail");

    // 5. Storing capturing closure in Vec.
    let in_vec = r#"
fn main() -> i32 {
    let k: i32 = 2;
    let mut v: Vec<fn(i32) -> i32> = Vec::new();
    v.push(|x| x + k);
    return 0;
}
"#;
    assert!(compile_c(in_vec).is_err(), "storing capturing closure in Vec must fail");

    // 6. Storing capturing closure in Option.
    let in_opt = r#"
fn main() -> i32 {
    let k: i32 = 2;
    let o: Option<fn(i32) -> i32> = Option::Some(|x| x + k);
    return 0;
}
"#;
    assert!(compile_c(in_opt).is_err(), "storing capturing closure in Option must fail");

    // 7. Assigning capturing closure to outer-scope variable.
    let outer_assign = r#"
fn main() -> i32 {
    let mut f: fn(i32) -> i32 = |x| x;
    if 1 == 1 {
        let k: i32 = 5;
        f = |x| x + k;
    }
    return f(1);
}
"#;
    assert!(compile_c(outer_assign).is_err(), "assigning capturing closure to outer var must fail");

    // 8. Capturing non-Copy String.
    let cap_str = r#"
fn main() -> i32 {
    let s: String = String::from_str("hi");
    let f = |x: i32| {
        let _len: i32 = s.len();
        return x;
    };
    return f(1);
}
"#;
    assert!(compile_c(cap_str).is_err(), "capturing non-Copy String must fail");

    // 9. Unannotated closure parameter without contextual type.
    let unannot = r#"
fn main() -> i32 {
    let f = |x| x + 1;
    return f(1);
}
"#;
    assert!(compile_c(unannot).is_err(), "unannotated param without context must fail");

    // 10. Arity mismatch.
    let arity = r#"
fn apply(x: i32, f: fn(i32) -> i32) -> i32 { return f(x); }
fn main() -> i32 {
    return apply(1, |x, y| x + y);
}
"#;
    assert!(compile_c(arity).is_err(), "closure arity mismatch must fail");

    // 11. `move` keyword rejected.
    let move_kw = r#"
fn main() -> i32 {
    let f = move |x: i32| x + 1;
    return f(1);
}
"#;
    assert!(compile_c(move_kw).is_err(), "move closure must fail");

    // 12. Freestanding explicitly rejects closures / fn types.
    let free_src = r#"
fn main() -> i32 {
    let f: fn(i32) -> i32 = |x| x + 1;
    return f(1);
}
"#;
    let prog = sting::check_source_in("test.sting", free_src, None).expect("hosted check ok");
    assert!(
        sting::check::check_freestanding("test.sting", free_src, &prog).is_err(),
        "freestanding must reject closures"
    );

    // 13. Cranelift explicitly rejects closures.
    #[cfg(feature = "cranelift")]
    {
        let dir2 = temp_dir("cl");
        let prog2 = sting::check_source_in("test.sting", free_src, Some(&dir2)).expect("hosted check ok");
        let out_exe = dir2.join("out.exe");
        assert!(
            sting::cranelift::compile_to_exe(&prog2, "test.sting", free_src, &out_exe).is_err(),
            "cranelift must reject closures"
        );
        let _ = fs::remove_dir_all(&dir2);
    }

    // 14. Fresh capturing closures cannot escape `if`/`match`/inner `Block` scopes (dangling env UB).
    let if_cap = r#"
fn main() -> i32 {
    let k: i32 = 3;
    let f: fn(i32) -> i32 = if k > 0 { |x| x + k } else { |x| x - k };
    return f(1);
}
"#;
    assert!(compile_c(if_cap).is_err(), "fresh capturing closure in if branch must fail");

    let match_cap = r#"
fn main() -> i32 {
    let o: Option<i32> = Option::Some(5);
    let f: fn(i32) -> i32 = match o {
        Option::Some(v) => |x| x + v,
        Option::None => |x| x,
    };
    return f(1);
}
"#;
    assert!(compile_c(match_cap).is_err(), "fresh capturing closure in match arm must fail");

    let blk_cap = r#"
fn main() -> i32 {
    let f: fn(i32) -> i32 = {
        let k: i32 = 5;
        |x| x + k
    };
    return f(1);
}
"#;
    assert!(compile_c(blk_cap).is_err(), "fresh capturing closure in block tail must fail");

    // 15. Returning a capturing inner closure from an outer closure must fail.
    let nested_ret_cap = r#"
fn main() -> i32 {
    let outer = |a: i32| {
        let inner = |b: i32| a + b;
        inner
    };
    let g = outer(2);
    return g(3);
}
"#;
    assert!(compile_c(nested_ret_cap).is_err(), "closure returning capturing inner closure must fail");
}
