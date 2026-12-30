// Place in compiler/tests/ in a disposable M79 tree. Inspect the proof report
// without executing a potentially miscompiled program. Each snippet has only
// one binary arithmetic expression, so any verified arithmetic site is suspect.
use sting::{check_source, pco, proof::Limits};

fn reject_unsound_proof(src: &str) {
    let program = check_source("defer_review.sting", src).expect("fixture must type check");
    let report = pco::analyze_program(&program, Limits::default());
    assert!(report.verified_arith.is_empty(), "unexpected check elimination: {:?}", report);
}

#[test]
fn deferred_assignment_must_not_refine_earlier_division() {
    reject_unsound_proof(r#"
fn main() -> i32 {
    let mut d: i32 = 0;
    defer { d = 2; }
    let result = 12 / d;
    return result;
}
"#);
}

#[test]
fn delayed_division_must_not_use_registration_time_value() {
    reject_unsound_proof(r#"
fn main() -> i32 {
    let mut d: i32 = 2;
    defer { print_i32(12 / d); }
    d = 0;
    return 0;
}
"#);
}

#[test]
fn constant_divisor_positive_control() {
    let program = check_source("control.sting", "fn main() -> i32 { let d: i32 = 2; return 12 / d; }").unwrap();
    assert_eq!(pco::analyze_program(&program, Limits::default()).verified_arith.len(), 1);
}
