// M80: PCO soundness regressions.
//
// Every negative case below was confirmed on the pristine M79 baseline to emit
// a `sting-proof/1` certificate for an expression whose divisor or index can be
// out of range at run time, which `codegen::emit_binop_at` turns into a raw C
// operator and therefore removes the checked-arithmetic trap.
//
// Each case has exactly one binary arithmetic expression, so any verified
// arithmetic site is by definition unsound for that fixture. The positive
// controls assert the corresponding safe optimizations are still performed.
//
// These tests inspect the proof report only. They never execute the fixtures,
// because a miscompiled fixture would abort the harness instead of reporting.

use sting::{check_source, pco, proof::Limits};

/// Fail if any check-elimination certificate was emitted for this fixture.
fn reject_unsound_proof(tag: &str, src: &str) {
    let program = match check_source("m80_negative.sting", src) {
        Ok(p) => p,
        // A fixture the checker rejects proves nothing about the optimizer.
        Err(e) => panic!("{tag}: fixture must type check, got: {}", e.message.lines().next().unwrap_or("")),
    };
    let report = pco::analyze_program(&program, Limits::default());
    assert!(
        report.verified_arith.is_empty(),
        "{tag}: unsound check elimination: {:?}",
        report
    );
    assert!(
        report.verified_index.is_empty(),
        "{tag}: unsound index elimination: {:?}",
        report
    );
}

/// Require exactly `want` verified arithmetic sites for a sound fixture.
fn expect_proofs(tag: &str, src: &str, want: usize) {
    let program = check_source("m80_control.sting", src)
        .unwrap_or_else(|e| panic!("{tag}: fixture must type check, got: {}", e.message.lines().next().unwrap_or("")));
    let report = pco::analyze_program(&program, Limits::default());
    assert_eq!(
        report.verified_arith.len(),
        want,
        "{tag}: expected {want} verified arithmetic site(s), got {:?}",
        report
    );
}

// ---------------------------------------------------------------------------
// Defer: the confirmed M79 defects.
// ---------------------------------------------------------------------------

#[test]
fn deferred_assignment_must_not_refine_earlier_division() {
    reject_unsound_proof(
        "defer_assign_before_div",
        r#"
fn main() -> i32 {
    let mut d: i32 = 0;
    defer { d = 2; }
    let result = 12 / d;
    return result;
}
"#,
    );
}

#[test]
fn delayed_division_must_not_use_registration_time_value() {
    reject_unsound_proof(
        "div_in_defer_after_assign",
        r#"
fn main() -> i32 {
    let mut d: i32 = 2;
    defer { print_i32(12 / d); }
    d = 0;
    return 0;
}
"#,
    );
}

#[test]
fn deferred_index_must_not_use_registration_time_value() {
    // M80 addition: the same staleness applies to bounds checks, not just
    // arithmetic. On M79 this eliminated `sting_check_index` and the program
    // read out of bounds instead of trapping.
    reject_unsound_proof(
        "index_in_defer_after_assign",
        r#"
fn main() -> i32 {
    let a: [i32; 3] = [1, 2, 3];
    let mut i: i32 = 0;
    defer { print_i32(a[i]); }
    i = 3;
    return 0;
}
"#,
    );
}

#[test]
fn deferred_call_must_not_narrow_callee_summary() {
    // M80 addition: a call inside a defer runs at scope exit, so its arguments
    // must not narrow the callee's interprocedural summary. On M79 the deferred
    // call site fed `helper` a `b == 2` summary and the callee's `10 / b` was
    // certified even though the deferred call passes `b == 0`.
    reject_unsound_proof(
        "defer_call_feeds_summary",
        r#"
fn helper(b: i32) -> i32 {
    10 / b
}

fn main() -> i32 {
    let mut d: i32 = 2;
    defer { let _ = helper(d); }
    d = 0;
    return 0;
}
"#,
    );
}

// ---------------------------------------------------------------------------
// Match: statements and arm block expressions.
// ---------------------------------------------------------------------------

#[test]
fn match_arm_block_assignment_must_invalidate_interval() {
    reject_unsound_proof(
        "match_expr_arm_block_assign",
        r#"
fn main() -> i32 {
    let mut d: i32 = 2;
    let k: i32 = 0;
    let _ = match k { 0 => { d = 0; 1 }, _ => 1 };
    let y = 12 / d;
    return y;
}
"#,
    );
}

#[test]
fn match_statement_arm_assignment_must_invalidate_interval() {
    reject_unsound_proof(
        "match_stmt_arm_block_assign",
        r#"
fn main() -> i32 {
    let mut d: i32 = 2;
    let k: i32 = 0;
    match k { 0 => { d = 0; }, _ => {} };
    let y = 12 / d;
    return y;
}
"#,
    );
}

// ---------------------------------------------------------------------------
// Positive controls: safe optimizations must be preserved.
// ---------------------------------------------------------------------------

#[test]
fn constant_divisor_positive_control() {
    expect_proofs(
        "const_divisor",
        "fn main() -> i32 { let d: i32 = 2; return 12 / d; }",
        1,
    );
}

#[test]
fn if_statement_assignment_still_merges_and_proves() {
    // `if` without an early return joins both branches, so `d` stays exact when
    // both paths agree. This must keep proving.
    expect_proofs(
        "if_stmt_merge",
        r#"
fn main() -> i32 {
    let mut d: i32 = 2;
    let k: i32 = 0;
    if k == 0 { d = 5; }
    return 12 / d;
}
"#,
        1,
    );
}

#[test]
fn loop_body_mutation_still_widens_and_proves_lower_bound() {
    // The loop widens `d` to TOP but keeps the non-negative lower bound, so the
    // `k + 1` add is still proved. Confirms the match/block fixes did not
    // blanket-disable proofs. The `12 / d` after the loop must NOT be proved,
    // because the loop body assigns `d = 0`.
    let src = r#"
fn main() -> i32 {
    let mut d: i32 = 2;
    let mut k: i32 = 0;
    while k < 2 { d = 0; k = k + 1; }
    return 12 / d;
}
"#;
    let program = check_source("m80_control.sting", src).unwrap();
    let report = pco::analyze_program(&program, Limits::default());
    let div_at = src.find("12 / d").expect("fixture contains the division") as u32;
    assert!(
        !report.verified_arith.contains(&(div_at, div_at + "12 / d".len() as u32)),
        "the `12 / d` after a mutating loop must not be proved: {:?}",
        report
    );
    // The loop increment `k + 1` stays proved: `k` keeps its `>= 0` lower bound.
    let add_at = src.find("k + 1").expect("fixture contains the increment") as u32;
    assert!(
        report.verified_arith.contains(&(add_at, add_at + "k + 1".len() as u32)),
        "the `k + 1` increment should still be proved: {:?}",
        report
    );
}

#[test]
fn plain_call_site_still_feeds_summary() {
    // A non-deferred call site with a constant argument must still narrow the
    // callee summary; the defer fix must not disable interprocedural proofs.
    expect_proofs(
        "plain_call_summary",
        r#"
fn helper(b: i32) -> i32 {
    10 / b
}

fn main() -> i32 {
    let _ = helper(2);
    return 0;
}
"#,
        1,
    );
}

#[test]
fn deferred_and_plain_call_site_keeps_plain_proof() {
    // Mixing a deferred and a plain call must not let the deferred site widen the
    // summary beyond what the plain site justifies, and the plain proof stands.
    expect_proofs(
        "mixed_call_sites",
        r#"
fn helper(b: i32) -> i32 {
    10 / b
}

fn main() -> i32 {
    let mut d: i32 = 2;
    defer { let _ = helper(d); }
    let _ = helper(d);
    d = 0;
    return 0;
}
"#,
        1,
    );
}

// ---------------------------------------------------------------------------
// unwrap_or: eager, exactly once (M80 semantics fix).
// ---------------------------------------------------------------------------

#[test]
fn unwrap_or_evaluates_default_eagerly_and_once() {
    // Build the candidate binary and observe side effects. This is the only
    // test here that compiles and runs a program, because the property under
    // test is observable behavior rather than a proof decision.
    let cases: &[(&str, &str, &str, i32)] = &[
        (
            "opt_some",
            r#"
fn tick(n: i32) -> i32 {
    print_str("T");
    return n;
}
fn main() -> i32 {
    let o: Option<i32> = Some(5);
    let v = o.unwrap_or(tick(9));
    print_i32(v);
    return 0;
}
"#,
            "T5",
            0,
        ),
        (
            "opt_none",
            r#"
fn tick(n: i32) -> i32 {
    print_str("T");
    return n;
}
fn main() -> i32 {
    let o: Option<i32> = None;
    let v = o.unwrap_or(tick(9));
    print_i32(v);
    return 0;
}
"#,
            "T9",
            0,
        ),
        (
            "res_ok",
            r#"
fn tick(n: i32) -> i32 {
    print_str("T");
    return n;
}
fn main() -> i32 {
    let r: Result<i32, i32> = Ok(5);
    let v = r.unwrap_or(tick(9));
    print_i32(v);
    return 0;
}
"#,
            "T5",
            0,
        ),
        (
            "res_err",
            r#"
fn tick(n: i32) -> i32 {
    print_str("T");
    return n;
}
fn main() -> i32 {
    let r: Result<i32, i32> = Err(3);
    let v = r.unwrap_or(tick(9));
    print_i32(v);
    return 0;
}
"#,
            "T9",
            0,
        ),
        (
            "opt_some_hoisted_default",
            r#"
fn tick(n: i32) -> i32 {
    print_str("T");
    return n;
}
fn main() -> i32 {
    let o: Option<i32> = Some(5);
    let v = o.unwrap_or(if 1 == 1 { tick(9) } else { tick(8) });
    print_i32(v);
    return 0;
}
"#,
            "T5",
            0,
        ),
        (
            "opt_none_nested_default",
            r#"
fn tick(n: i32) -> i32 {
    print_str("T");
    return n;
}
fn main() -> i32 {
    let o: Option<i32> = None;
    let v = o.unwrap_or(tick(3) + tick(4) * 2);
    print_i32(v);
    return 0;
}
"#,
            "TT11",
            0,
        ),
        (
            "opt_some_match_default",
            r#"
fn tick(n: i32) -> i32 {
    print_str("T");
    return n;
}
fn main() -> i32 {
    let o: Option<i32> = Some(5);
    let k: i32 = 0;
    let v = o.unwrap_or(match k { 0 => { tick(9) }, _ => { tick(8) } });
    print_i32(v);
    return 0;
}
"#,
            "T5",
            0,
        ),
    ];

    for (tag, src, want_out, want_rc) in cases {
        let (out, rc) = build_and_run(tag, src);
        assert_eq!(
            (&out.as_str(), rc),
            (&want_out.to_string().as_str(), *want_rc),
            "{tag}: expected stdout {want_out:?} exit {want_rc}, got {out:?} exit {rc}"
        );
    }
}

// ---------------------------------------------------------------------------
// Harness.
// ---------------------------------------------------------------------------

fn build_and_run(tag: &str, src: &str) -> (String, i32) {
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);

    let dir = std::env::temp_dir().join(format!(
        "sting-m80-{}-{}-{tag}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("main.sting");
    let exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    std::fs::write(&input, src).unwrap();

    let built = Command::new(env!("CARGO_BIN_EXE_sting"))
        .arg("--release")
        .arg(&input)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("sting build");
    assert!(
        built.status.success(),
        "{tag}: build failed:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = Command::new(&exe).output().expect("run");
    let out = String::from_utf8_lossy(&run.stdout).trim().to_string();
    let rc = run.status.code().unwrap_or(-1);
    let _ = std::fs::remove_dir_all(&dir);
    (out, rc)
}
