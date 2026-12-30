use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::{check_source, codegen, pco, proof::Limits};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn build_and_run_pco(tag: &str, src: &str, use_pco: bool) -> (String, i32) {
    let dir = std::env::temp_dir().join(format!(
        "sting-m75-{}-{}-{tag}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("main.sting");
    let exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    std::fs::write(&input, src).unwrap();

    let prog = check_source("main.sting", src).expect("check");
    let c = if use_pco {
        let rep = pco::analyze_program(&prog, Limits::default());
        codegen::emit_c_with_pco(&prog, Some(&rep))
    } else {
        codegen::emit_c(&prog)
    };

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sting"));
    cmd.arg("--release");
    if use_pco {
        cmd.arg("--experimental-pco");
    }
    cmd.arg(&input).arg("-o").arg(&exe);
    let built = cmd.output().expect("sting build");
    assert!(
        built.status.success(),
        "sting build failed:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let out = Command::new(&exe).output().expect("run");
    let _ = std::fs::remove_dir_all(&dir);
    (c, out.status.code().unwrap_or(-1))
}

#[test]
fn pco_eliminates_proved_checks_and_keeps_collatz_checked() {
    let src = r#"
fn collatz_steps(n: i32) -> i32 {
    let mut v = n;
    let mut steps = 0;
    while v > 1 {
        if v % 2 == 0 {
            v = v / 2;
        } else {
            v = 3 * v + 1;
        }
        steps = steps + 1;
    }
    steps
}

fn sum_arr() -> i32 {
    let a: [i32; 5] = [10, 20, 30, 40, 50];
    let mut s = 0;
    for i in 0..5 {
        s = s + a[i];
    }
    s
}

fn main() -> i32 {
    assert(collatz_steps(27) == 111);
    assert(sum_arr() == 150);
    0
}
"#;
    let prog = check_source("pco.sting", src).unwrap();
    let rep = pco::analyze_program(&prog, Limits::default());
    assert!(rep.certs_proved >= 4, "expected >=4 proved certs, got {:?}", rep);
    assert_eq!(rep.certs_rejected, 0, "unexpected rejected certs: {:?}", rep);

    let (c_default, rc_def) = build_and_run_pco("def", src, false);
    let (c_pco, rc_pco) = build_and_run_pco("pco", src, true);
    assert_eq!(rc_def, 0);
    assert_eq!(rc_pco, 0);

    // Default codegen keeps every check.
    assert!(c_default.contains("sting_rt_rem("));
    assert!(c_default.contains("sting_rt_div("));
    assert!(c_default.contains("sting_check_index("));

    // PCO removes proved constant div/rem by 2 and proved `for i in 0..5 { a[i] }`.
    let collatz_c = c_pco
        .split("int32_t sting_collatz_steps(int32_t v_n) {")
        .nth(1)
        .unwrap()
        .split("static int32_t sting_sum_arr")
        .next()
        .unwrap();
    assert!(!collatz_c.contains("sting_rt_rem("), "div/rem by 2 should be proved:\n{collatz_c}");
    assert!(!collatz_c.contains("sting_rt_div("), "div by 2 should be proved:\n{collatz_c}");
    // Soundness sentinel: `3 * v + 1` MUST stay checked!
    assert!(collatz_c.contains("sting_rt_mul("), "3 * v must stay checked:\n{collatz_c}");
    assert!(collatz_c.contains("sting_rt_add("), "3 * v + 1 must stay checked:\n{collatz_c}");

    let sum_c = c_pco
        .split("int32_t sting_sum_arr(void) {")
        .nth(1)
        .unwrap()
        .split("static int32_t sting_main")
        .next()
        .unwrap();
    assert!(!sum_c.contains("sting_check_index("), "a[i] for i in 0..5 should be proved:\n{sum_c}");
}

#[test]
fn pco_tamper_and_budget_keep_traps() {
    let mut rep = pco::PcoReport::default();
    let tampered = "proposition: 0 != 2\ntypes:\ncertificate: 0000000000000000000000000000000000000000000000000000000000000000\nsteps:\n  s1: 0 != 2 by eval\n";
    let res = sting::proof::check_proof_source(tampered, Limits::default());
    assert_eq!(res.outcome, sting::proof::Outcome::InvalidCertificate);

    let budget_zero = Limits { max_steps: 0, ..Limits::default() };
    let draft = "proposition: 0 != 2\ntypes:\ncertificate: PLACEHOLDER\nsteps:\n  s1: 0 != 2 by eval\n";
    assert!(!pco::certify_and_verify(draft, budget_zero, &mut rep));
    assert_eq!(rep.certs_proved, 0);
    assert_eq!(rep.certs_rejected, 1);
}

#[test]
fn pco_adversarial_traps_still_trap() {
    let cases = [
        ("add_ovf", "fn main() -> i32 { let a = 2147483647; let b = 1; a + b }"),
        ("div_min", "fn main() -> i32 { let a: i32 = -2147483647 - 1; let b: i32 = -1; a / b }"),
        ("rem_zero", "fn main() -> i32 { let a = 5; let b = 0; a % b }"),
        ("idx_neg", "fn main() -> i32 { let a: [i32; 3] = [1, 2, 3]; let i = -1; a[i] }"),
        ("idx_oob", "fn main() -> i32 { let a: [i32; 3] = [1, 2, 3]; let i = 3; a[i] }"),
        (
            "nested_if_neg_div",
            "fn main() -> i32 { let mut d = 2; let mut k = 0; while k < 2 { if k == 1 { d = 0; } let _ = 10 % d; d = d + 1; k = k + 1; } 0 }",
        ),
        (
            "impl_calls_helper_zero",
            "copy struct C { n: i32 } impl C { fn go(&self) -> i32 { div_by(10, self.n) } } fn div_by(a: i32, b: i32) -> i32 { a / b } fn main() -> i32 { let _ = div_by(10, 2); let c = C { n: 0 }; c.go() }",
        ),
    ];
    for (tag, src) in cases {
        let (_, rc) = build_and_run_pco(tag, src, true);
        assert_eq!(rc, 1, "case {tag} must still trap with exit code 1");
    }
    let _ = PathBuf::new();
}
