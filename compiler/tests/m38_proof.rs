//! M38 / M4 proof checker tests.
//!
//! Covers the replayable exact-integer proof fragment in `sting::proof`:
//! valid identities, inequalities with explicit assumptions, false claims
//! refuted by checked counterexamples, tampered and malformed certificates,
//! type mismatches, budget/timeout as Unknown, determinism, the BMP padding
//! polynomial identity (PLAN.md section 5 item 5), the fixtures under
//! `examples/proofs/`, and the `sting proof` CLI.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use sting::proof::{
    certify_source, check_proof_source, CheckResult, Counterexample, Limits, Outcome,
};

const PLACEHOLDER: &str =
    "certificate: 0000000000000000000000000000000000000000000000000000000000000000";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn proofs_dir() -> PathBuf {
    repo_root().join("examples/proofs")
}

fn read_fixture(name: &str) -> String {
    let path = proofs_dir().join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read fixture {}: {e}", path.display()))
}

fn check(src: &str) -> CheckResult {
    check_proof_source(src, Limits::default())
}

fn check_with(src: &str, limits: Limits) -> CheckResult {
    check_proof_source(src, limits)
}

fn assert_outcome(result: &CheckResult, expected: Outcome, what: &str) {
    assert_eq!(
        result.outcome,
        expected,
        "{what}: expected {:?}, got {:?} (status {}, reason: {})",
        expected,
        result.outcome,
        result.status(),
        result.reason
    );
    assert!(!result.reason.is_empty(), "{what}: reason must not be empty");
}

/// Uncertified source: header + assumptions + placeholder certificate + steps.
fn build(proposition: &str, types: &str, assumptions: &[&str], steps: &[&str]) -> String {
    let mut s = String::new();
    s.push_str(&format!("proposition: {proposition}\n"));
    s.push_str(&format!("types: {types}\n"));
    for a in assumptions {
        s.push_str(&format!("assumption {a}\n"));
    }
    s.push_str(PLACEHOLDER);
    s.push('\n');
    s.push_str("steps:\n");
    for st in steps {
        s.push_str(&format!("  {st}\n"));
    }
    s
}

/// Build a source and fill in its correct SHA-256 binding.
fn certified(proposition: &str, types: &str, assumptions: &[&str], steps: &[&str]) -> String {
    let body = build(proposition, types, assumptions, steps);
    fill_certificate(&body)
}

fn fill_certificate(body: &str) -> String {
    let hash = certify_source(body).expect("certify_source on well-formed certificate");
    assert_eq!(hash.len(), 64, "binding hash must be 64 hex digits");
    assert!(
        hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "binding hash must be lowercase hex: {hash}"
    );
    let out = body.replacen(PLACEHOLDER, &format!("certificate: {hash}"), 1);
    assert_ne!(out, body, "placeholder certificate line must be replaced");
    out
}

fn expect_invalid(src: &str, needle: &str) {
    let r = check(src);
    assert_eq!(
        r.outcome,
        Outcome::InvalidCertificate,
        "expected invalid-certificate, got {}: {}",
        r.status(),
        r.reason
    );
    assert!(
        r.counterexample.is_none(),
        "an invalid certificate must never report a counterexample: {}",
        r.reason
    );
    assert!(
        r.reason.contains(needle),
        "reason {:?} should mention {needle:?}",
        r.reason
    );
}

fn assignment(pairs: &[(&str, i128)]) -> Counterexample {
    Counterexample {
        assignment: pairs.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
    }
}

fn balanced_sum(doublings: u32) -> String {
    let mut e = String::from("1");
    for _ in 0..doublings {
        e = format!("({e} + {e})");
    }
    e
}

// ===========================================================================
// Valid proofs
// ===========================================================================

#[test]
fn valid_identity_fixture_is_proved() {
    let src = read_fixture("identity_add_zero.proof");
    let r = check(&src);
    assert_outcome(&r, Outcome::Proved, "identity_add_zero.proof");
    assert_eq!(r.status(), "proved");
    assert_eq!(r.steps_checked, 1);
    assert!(r.counterexample.is_none());
    assert_eq!(r.proposition.as_deref(), Some("x + 0 = x"));
    assert!(r.assumptions.is_empty());
    assert_eq!(r.certificate.as_deref().map(str::len), Some(64));
    // Trusted components are always reported.
    assert!(!r.trusted.is_empty());
    assert!(r.trusted.iter().any(|t| t.contains("proof.rs")));
    assert!(r.trusted.iter().any(|t| t.contains("i128")));
}

#[test]
fn valid_polynomial_identities_are_proved_by_normalize() {
    let cases: &[(&str, &str)] = &[
        ("x + 0 = x", "x: int"),
        ("0 + x = x", "x: int"),
        ("(x + y) - y = x", "x: int, y: int"),
        ("x - x = 0", "x: int"),
        ("(x + 1) * (x - 1) = x * x - 1", "x: int"),
        ("(x + y) * (x - y) = x * x - y * y", "x: int, y: int"),
        ("x * (y + z) = x * y + x * z", "x: int, y: int, z: int"),
        ("-(x - y) = y - x", "x: int, y: int"),
        ("-(-x) = x", "x: int"),
        ("(x + y + z) * (x + y + z) = x*x + y*y + z*z + 2*x*y + 2*x*z + 2*y*z", "x: int, y: int, z: int"),
        ("x * (y + z) - x * y = x * z", "x: int, y: int, z: int"),
        // Literals, unary minus and precedence.
        ("2 * -3 + 7 = 1", ""),
        ("-(2 + 3) * 4 = -20", ""),
    ];
    for (prop, types) in cases {
        let src = certified(prop, types, &[], &[&format!("s1: {prop} by normalize")]);
        let r = check(&src);
        assert_outcome(&r, Outcome::Proved, prop);
        assert_eq!(r.steps_checked, 1);
    }
}

#[test]
fn valid_identity_sub_cancel_fixture_is_proved() {
    let r = check(&read_fixture("identity_sub_cancel.proof"));
    assert_outcome(&r, Outcome::Proved, "identity_sub_cancel.proof");
}

#[test]
fn valid_inequality_with_assumption_and_mono_fixture_is_proved() {
    let src = read_fixture("inequality_mono.proof");
    let r = check(&src);
    assert_outcome(&r, Outcome::Proved, "inequality_mono.proof");
    assert_eq!(r.steps_checked, 6);
    assert_eq!(
        r.assumptions,
        vec!["h1: x <= y".to_string(), "h2: y <= z".to_string()]
    );
    // The report lists assumptions and trusted components with the result.
    let report = r.render_report();
    assert!(report.starts_with("status: proved\n"), "{report}");
    assert!(report.contains("assumptions: h1: x <= y; h2: y <= z"), "{report}");
    assert!(report.contains("trusted: "), "{report}");
    assert!(report.contains("counterexample: none"), "{report}");
}

#[test]
fn valid_mono_rule_derives_simple_inequalities() {
    let src = certified(
        "x + 1 <= y + 1",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: 1 <= 1 by refl", "s2: x + 1 <= y + 1 by add_mono h s1"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "add_mono x<=y");

    // Order of premises matters: the non-strict constant must be first.
    // add_mono with (1 <= 1) then (x <= y) still yields 1 + x <= 1 + y,
    // which is a different syntactic fact from x + 1 <= y + 1.
    let src = certified(
        "1 + x <= 1 + y",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: 1 <= 1 by refl", "s2: 1 + x <= 1 + y by add_mono s1 h"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "add_mono 1+x");
}

#[test]
fn valid_sub_neg_trans_sym_weaken_rules() {
    // sub_mono: x <= y and a <= b imply x - b <= y - a.
    let src = certified(
        "x - b <= y - a",
        "x: int, y: int, a: int, b: int",
        &["h1: x <= y", "h2: a <= b"],
        &["s1: x - b <= y - a by sub_mono h1 h2"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "sub_mono weak");

    // sub_mono with a strict premise is strict.
    let src = certified(
        "x - b < y - a",
        "x: int, y: int, a: int, b: int",
        &["h1: x < y", "h2: a <= b"],
        &["s1: x - b < y - a by sub_mono h1 h2"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "sub_mono strict");

    // neg_mono: x <= y implies -y <= -x.
    let src = certified(
        "-y <= -x",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: -y <= -x by neg_mono h"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "neg_mono");
    // `>=` is the same internal fact as `<=` with swapped sides.
    let src = certified(
        "-x >= -y",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: -x >= -y by neg_mono h"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "neg_mono with >=");

    // trans with mixed relations: x <= y and y < z imply x < z.
    let src = certified(
        "x < z",
        "x: int, y: int, z: int",
        &["h1: x <= y", "h2: y < z"],
        &["s1: x < z by trans h1 h2"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "trans mixed");

    // trans through an equality derived with sym.
    let src = certified(
        "z = x + 1",
        "x: int, y: int, z: int",
        &["h1: y = x + 1", "h2: z = y"],
        &["s1: x + 1 = y by sym h1", "s2: y = z by sym h2", "s3: x + 1 = z by trans s1 s2", "s4: z = x + 1 by sym s3"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "sym + trans");

    // weaken: x < y implies x <= y.
    let src = certified(
        "x <= y",
        "x: int, y: int",
        &["h: x < y"],
        &["s1: x <= y by weaken h"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "weaken");

    // ne_of_lt: x < y implies x != y.
    let src = certified(
        "x != y",
        "x: int, y: int",
        &["h: x < y"],
        &["s1: x != y by ne_of_lt h"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "ne_of_lt forward");
    let src = certified(
        "y != x",
        "x: int, y: int",
        &["h: x < y"],
        &["s1: y != x by ne_of_lt h"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "ne_of_lt reversed");
}

#[test]
fn valid_mul_mono_with_nonnegative_scale() {
    let src = certified(
        "x * c <= y * c",
        "x: int, y: int, c: int",
        &["h0: 0 <= c", "h1: x <= y"],
        &["s1: x * c <= y * c by mul_mono h0 h1"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "mul_mono 0 <= c");

    let src = certified(
        "x * c <= y * c",
        "x: int, y: int, c: int",
        &["h0: 0 < c", "h1: x <= y"],
        &["s1: x * c <= y * c by mul_mono h0 h1"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "mul_mono 0 < c, x <= y");

    let src = certified(
        "x * c < y * c",
        "x: int, y: int, c: int",
        &["h0: 0 <= c", "h1: x < y"],
        &["s1: x * c < y * c by mul_mono h0 h1"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "mul_mono strict");

    // Scaling by a sum of squares is nonnegative: 0 < 2*2 + 1.
    let src = certified(
        "x * (2 * 2 + 1) <= y * (2 * 2 + 1)",
        "x: int, y: int",
        &["h1: x <= y"],
        &[
            "s1: 0 < 2 * 2 + 1 by eval",
            "s2: x * (2 * 2 + 1) <= y * (2 * 2 + 1) by mul_mono s1 h1",
        ],
    );
    assert_outcome(&check(&src), Outcome::Proved, "mul_mono compound scale");
}

#[test]
fn valid_ground_facts_via_eval() {
    let cases: &[&str] = &[
        "2 + 3 * 4 = 14",
        "-2 < -1",
        "0 <= 0",
        "7 != 8",
        "0 > -5",
        "(100 - 100) * 123456789 = 0",
        "2 >= 2",
        "2 > 1",
    ];
    for fact in cases {
        let src = certified(fact, "", &[], &[&format!("s1: {fact} by eval")]);
        let r = check(&src);
        assert_outcome(&r, Outcome::Proved, fact);
    }
}

#[test]
fn valid_linear_inequality_uses_normalization_bridge_and_eval() {
    // x < x + 1:  refl gives x <= x, eval gives 0 < 1, add_mono gives
    // x + 0 < x + 1, and normalize/sym bridges x = x + 0.
    let src = certified(
        "x < x + 1",
        "x: int",
        &[],
        &[
            "s1: x <= x by refl",
            "s2: 0 < 1 by eval",
            "s3: x + 0 < x + 1 by add_mono s1 s2",
            "s4: x = x + 0 by normalize",
            "s5: x < x + 1 by trans s4 s3",
        ],
    );
    let r = check(&src);
    assert_outcome(&r, Outcome::Proved, "x < x + 1");
    assert_eq!(r.steps_checked, 5);
}

#[test]
fn valid_polynomial_disequality_with_constant_difference() {
    for prop in ["x + 1 != x", "x * x + 1 != x * x", "0 != 1", "(x + y) * (x + y) + 1 != (x + y) * (x + y)"] {
        let src = certified(prop, "x: int, y: int", &[], &[&format!("s1: {prop} by normalize")]);
        let r = check(&src);
        assert_outcome(&r, Outcome::Proved, prop);
    }
}

#[test]
fn uppercase_certificate_hex_is_accepted() {
    let good = certified("x + 0 = x", "x: int", &[], &["s1: x + 0 = x by normalize"]);
    let hash = certify_source(&good).unwrap();
    let upper = good.replacen(&hash, &hash.to_uppercase(), 1);
    assert_ne!(upper, good);
    assert_outcome(&check(&upper), Outcome::Proved, "uppercase certificate");
}

#[test]
fn certificate_line_is_optional_only_for_certify_source() {
    let body = "proposition: x + 0 = x\ntypes: x: int\nsteps:\n  s1: x + 0 = x by normalize\n";
    let hash = certify_source(body).expect("certify_source accepts a file without certificate line");
    let with_cert = format!(
        "proposition: x + 0 = x\ntypes: x: int\ncertificate: {hash}\nsteps:\n  s1: x + 0 = x by normalize\n"
    );
    assert_outcome(&check(&with_cert), Outcome::Proved, "certified without placeholder");
    // Without the certificate line, checking is invalid (never proved).
    expect_invalid(body, "certificate");
}

// ===========================================================================
// BMP padding polynomial identity (PLAN.md section 5 item 5)
// ===========================================================================

#[test]
fn bmp_padding_identities_are_proved_for_all_four_residues() {
    let expected = [
        ("bmp_pad_r0.proof", 9usize),
        ("bmp_pad_r1.proof", 11),
        ("bmp_pad_r2.proof", 11),
        ("bmp_pad_r3.proof", 11),
    ];
    for (name, steps) in expected {
        let r = check(&read_fixture(name));
        assert_outcome(&r, Outcome::Proved, name);
        assert_eq!(r.steps_checked, steps, "{name}");
        let assumptions = r.assumptions.join("; ");
        assert!(assumptions.contains("h_n: n = 4 * q + r"), "{name}: {assumptions}");
    }
    // Residue 0 pads to 4q; residues 1..3 pad to 4(q + 1).
    let r0 = check(&read_fixture("bmp_pad_r0.proof"));
    assert_eq!(r0.proposition.as_deref(), Some("n + pad = 4 * q"));
    for name in ["bmp_pad_r1.proof", "bmp_pad_r2.proof", "bmp_pad_r3.proof"] {
        let r = check(&read_fixture(name));
        assert_eq!(r.proposition.as_deref(), Some("n + pad = 4 * (q + 1)"), "{name}");
    }
}

#[test]
fn bmp_wrong_padding_is_disproved_by_checked_counterexample() {
    let r = check(&read_fixture("bmp_pad_r1_bad_padding.proof"));
    assert_outcome(&r, Outcome::Disproved, "bmp_pad_r1_bad_padding.proof");
    assert_eq!(r.status(), "disproved");
    let cx = r.counterexample.as_ref().expect("disproved must carry a witness");
    // n = 1, pad = 1, q = 0, r = 1: assumptions hold (1 = 4*0 + 1, r = 1,
    // pad = 1) and the proposition fails (1 + 1 = 2 != 4*(0 + 1) = 4).
    assert_eq!(*cx, assignment(&[("n", 1), ("pad", 1), ("q", 0), ("r", 1)]));
    // Re-evaluate the witness independently: n = 4q + r, r = 1, pad = 1,
    // n + pad = 2, 4(q + 1) = 4.
    let (n, pad, q, r_) = (1i128, 1i128, 0i128, 1i128);
    assert_eq!(n, 4 * q + r_);
    assert_eq!(r_, 1);
    assert_eq!(pad, 1);
    assert_ne!(n + pad, 4 * (q + 1));
}

#[test]
fn bmp_padding_wrong_pad_value_for_r2_is_also_disproved() {
    // Same structure as r1_bad_padding but with r = 2 and pad = 3 (the r = 1
    // padding swapped in). Under q = 0: n = 2, n + pad = 5 != 4.
    let src = certified(
        "n + pad = 4*(q + 1)",
        "q: int, r: int, n: int, pad: int",
        &["h_n: n = 4*q + r", "h_r: r = 2", "h_pad: pad = 3"],
        &[
            "s1: 4*q = 4*q by refl",
            "s2: 4*q + r = 4*q + 2 by add_mono s1 h_r",
            "s3: n = 4*q + r by given h_n",
            "s4: n = 4*q + 2 by trans s3 s2",
            "s5: pad = 3 by given h_pad",
            "s6: n + pad = (4*q + 2) + 3 by add_mono s4 s5",
        ],
    );
    let r = check(&src);
    assert_outcome(&r, Outcome::Disproved, "r=2 with pad=3");
    let cx = r.counterexample.clone().expect("witness");
    assert_eq!(cx, assignment(&[("n", 2), ("pad", 3), ("q", 0), ("r", 2)]));
}

// ===========================================================================
// Disproved: checked counterexamples
// ===========================================================================

#[test]
fn false_claim_fixture_is_disproved_not_proved() {
    let r = check(&read_fixture("false_add_one.proof"));
    assert_outcome(&r, Outcome::Disproved, "false_add_one.proof");
    assert_eq!(r.status(), "disproved");
    assert_eq!(r.counterexample, Some(assignment(&[("x", 0)])));
    assert_eq!(r.steps_checked, 1, "the one valid step was replayed before refutation");
    assert!(r.reason.contains("counterexample"), "{}", r.reason);
    let report = r.render_report();
    assert!(report.starts_with("status: disproved\n"), "{report}");
    assert!(report.contains("counterexample: x = 0"), "{report}");
}

#[test]
fn false_claim_with_bogus_normalize_step_is_invalid_not_disproved() {
    // A certificate that tries to justify a false equality with `normalize`
    // is an invalid certificate. An invalid certificate must never be
    // reported as Disproved, even though the proposition is in fact false.
    let src = certified(
        "x + 1 = x",
        "x: int",
        &[],
        &["s1: x + 1 = x by normalize"],
    );
    let r = check(&src);
    assert_outcome(&r, Outcome::InvalidCertificate, "bogus normalize on false claim");
    assert!(r.counterexample.is_none());
    assert!(r.reason.contains("normalize"), "{}", r.reason);
    assert!(!r.reason.contains("certificate mismatch"), "{}", r.reason);
}

#[test]
fn false_ground_claim_is_disproved_with_empty_witness() {
    // No steps at all: valid certificate, proposition not derived, ground
    // counterexample is the empty assignment.
    let src = certified("2 + 2 = 5", "", &[], &[]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Disproved, "2 + 2 = 5");
    assert_eq!(r.counterexample, Some(assignment(&[])));
    assert_eq!(r.steps_checked, 0);

    // With an unrelated valid step the outcome is the same.
    let src = certified("2 + 2 = 5", "", &[], &["s1: 2 + 2 = 4 by eval"]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Disproved, "2 + 2 = 5 with valid step");
    assert_eq!(r.counterexample, Some(assignment(&[])));
}

#[test]
fn true_ground_claim_without_derivation_is_unknown_not_proved() {
    let src = certified("2 + 2 = 4", "", &[], &[]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "2 + 2 = 4 underived");
    assert!(r.counterexample.is_none());
    assert!(r.reason.contains("1 trial"), "{}", r.reason);
}

#[test]
fn false_claim_under_assumption_needs_witness_that_satisfies_assumption() {
    // h: x = 5, claim x = 6. The witness must be x = 5 (assumption true,
    // claim false); x = 0 does not satisfy the assumption.
    let src = certified("x = 6", "x: int", &["h: x = 5"], &["s1: x = 5 by given h"]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Disproved, "x=6 under h: x=5");
    assert_eq!(r.counterexample, Some(assignment(&[("x", 5)])));
    assert_eq!(r.steps_checked, 1);

    // h: x = 5, claim x = 0 is also false under the assumption; witness x = 5.
    let src = certified("x = 0", "x: int", &["h: x = 5"], &["s1: x = 5 by given h"]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Disproved, "x=0 under h: x=5");
    assert_eq!(r.counterexample, Some(assignment(&[("x", 5)])));
}

#[test]
fn wrong_assumption_fixture_is_disproved() {
    let r = check(&read_fixture("wrong_assumption.proof"));
    assert_outcome(&r, Outcome::Disproved, "wrong_assumption.proof");
    assert_eq!(r.counterexample, Some(assignment(&[("x", 0), ("y", -1)])));
    let cx = r.counterexample.as_ref().unwrap();
    let get = |name: &str| cx.assignment.iter().find(|(n, _)| n == name).unwrap().1;
    let (x, y) = (get("x"), get("y"));
    assert!(y <= x, "assumption h: y <= x must hold for the witness");
    assert!(!(x + 1 <= y + 1), "proposition must be false for the witness");
}

#[test]
fn true_but_underivable_obligation_is_unknown_without_counterexample() {
    // x*x + 1 > 0 is true for every integer, but no rule derives it. The
    // bounded search finds no counterexample, so the obligation is Unknown.
    let src = certified("x * x + 1 > 0", "x: int", &[], &["s1: x = x by refl"]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "x*x + 1 > 0 underived");
    assert!(r.counterexample.is_none());
    assert!(r.reason.contains("no counterexample was found"), "{}", r.reason);
    assert!(r.reason.contains("17 trial(s)"), "{}", r.reason);
}

#[test]
fn counterexample_search_budget_zero_yields_unknown_not_disproved() {
    let src = read_fixture("false_add_one.proof");
    let limits = Limits {
        max_counterexample_trials: 0,
        ..Limits::default()
    };
    let r = check_with(&src, limits);
    assert_outcome(&r, Outcome::Unknown, "0 counterexample trials");
    assert!(r.counterexample.is_none());
    assert!(r.reason.contains("0 trial(s)"), "{}", r.reason);
}

// ===========================================================================
// InvalidCertificate: tampering, structure, types and rule soundness
// ===========================================================================

#[test]
fn tampered_fixture_is_rejected_by_certificate_binding() {
    let r = check(&read_fixture("tampered_identity.proof"));
    assert_outcome(&r, Outcome::InvalidCertificate, "tampered_identity.proof");
    assert!(r.counterexample.is_none());
    assert!(r.reason.contains("certificate mismatch"), "{}", r.reason);
    // The fixture's stored certificate line is the hash of the untampered identity.
    assert!(
        read_fixture("tampered_identity.proof")
            .contains(&certify_source(&read_fixture("identity_add_zero.proof")).unwrap()),
        "tampered fixture must carry the original identity certificate"
    );
    assert!(r.certificate.is_some());
}

#[test]
fn tampering_with_proposition_assumption_or_step_without_rebinding_fails() {
    let good = read_fixture("inequality_mono.proof");
    assert_outcome(&check(&good), Outcome::Proved, "original inequality_mono");

    let edits: &[(&str, &str, &str)] = &[
        ("proposition", "proposition: x + 1 <= z + 1", "proposition: x + 2 <= z + 1"),
        ("assumption fact", "assumption h1: x <= y", "assumption h1: x <= x"),
        ("assumption id", "assumption h2: y <= z", "assumption h9: y <= z"),
        ("extra assumption", "certificate:", "assumption h3: x <= z\ncertificate:"),
        ("removed assumption", "assumption h2: y <= z\n", ""),
        ("types", "types: x: int, y: int, z: int", "types: x: int, y: int, z: int, w: int"),
        ("step fact", "s3: x + 1 <= y + 1 by add_mono s2 s1", "s3: x + 1 <= y + 2 by add_mono s2 s1"),
        ("step rule", "s3: x + 1 <= y + 1 by add_mono s2 s1", "s3: x + 1 <= y + 1 by sub_mono s2 s1"),
        ("step premise", "s3: x + 1 <= y + 1 by add_mono s2 s1", "s3: x + 1 <= y + 1 by add_mono s2 s5"),
        ("step id", "s3: x + 1 <= y + 1 by add_mono s2 s1", "s7: x + 1 <= y + 1 by add_mono s2 s1"),
        ("step order", "  s1: 1 <= 1 by refl\n  s2: x <= y by given h1\n", "  s2: x <= y by given h1\n  s1: 1 <= 1 by refl\n"),
    ];
    for (what, from, to) in edits {
        let tampered = good.replacen(from, to, 1);
        assert_ne!(tampered, good, "test bug: edit {what} did not apply");
        let r = check(&tampered);
        assert_eq!(
            r.outcome,
            Outcome::InvalidCertificate,
            "tampering with {what} must be invalid-certificate, got {}: {}",
            r.status(),
            r.reason
        );
    }
}

#[test]
fn every_single_byte_mutation_of_a_certified_file_is_rejected() {
    // Replace any non-whitespace byte of a certified proof with any of several
    // non-whitespace mutants. Every mutation must be rejected (never Proved,
    // never Disproved) and must not panic.
    let good = certified(
        "x + 1 <= y + 1",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: 1 <= 1 by refl", "s2: x + 1 <= y + 1 by add_mono h s1"],
    );
    assert_outcome(&check(&good), Outcome::Proved, "baseline before mutation");
    let mutants = ['0', '1', '7', 'x', 'z', '+', '-', '=', '<', ';', '#', '_'];
    let mut tested = 0usize;
    for (idx, original) in good.char_indices() {
        if original.is_whitespace() {
            continue;
        }
        for m in mutants {
            if m == original {
                continue;
            }
            let mut changed = String::with_capacity(good.len() + 1);
            changed.push_str(&good[..idx]);
            changed.push(m);
            changed.push_str(&good[idx + original.len_utf8()..]);
            let r = check(&changed);
            assert_ne!(
                r.outcome,
                Outcome::Proved,
                "mutation at byte {idx} ({original:?} -> {m:?}) was accepted as Proved:\n{changed}"
            );
            assert_ne!(
                r.outcome,
                Outcome::Disproved,
                "mutation at byte {idx} ({original:?} -> {m:?}) mapped to Disproved:\n{changed}"
            );
            tested += 1;
        }
    }
    assert!(tested > 1000, "expected over a thousand mutations, tested {tested}");
}

#[test]
fn one_hex_digit_change_in_certificate_is_rejected() {
    let good = certified("x + 0 = x", "x: int", &[], &["s1: x + 0 = x by normalize"]);
    let hash = certify_source(&good).unwrap();
    for pos in [0usize, 1, 31, 62, 63] {
        let mut digits: Vec<char> = hash.chars().collect();
        digits[pos] = if digits[pos] == '0' { '1' } else { '0' };
        let other: String = digits.iter().collect();
        let tampered = good.replacen(&hash, &other, 1);
        let r = check(&tampered);
        assert_eq!(r.outcome, Outcome::InvalidCertificate, "digit {pos}");
        assert!(r.reason.contains("certificate mismatch"), "{}", r.reason);
    }
    // Truncated, non-hex and missing certificate values are malformed.
    for bad in [
        format!("certificate: {}", &hash[..63]),
        format!("certificate: {}", &hash[..32]),
        format!("certificate: {hash}0"),
        "certificate: not-a-hash".to_string(),
        "certificate: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz".to_string(),
        "certificate:".to_string(),
    ] {
        let src = good.replacen(&format!("certificate: {hash}"), &bad, 1);
        expect_invalid(&src, "certificate");
    }
}

#[test]
fn editing_a_step_and_recomputing_the_certificate_still_fails_replay() {
    // The binding hash is not a signature: an attacker can recompute it, but
    // the step is then checked on its merits and rejected.
    let body = build(
        "x + 0 = x",
        "x: int",
        &[],
        &["s1: x + 1 = x by normalize"],
    );
    let recertified = fill_certificate(&body);
    expect_invalid(&recertified, "`normalize` rejected");
    // Also with a rule that is unknown, with a valid hash.
    let body = build("x + 0 = x", "x: int", &[], &["s1: x + 0 = x by magic"]);
    expect_invalid(&fill_certificate(&body), "unknown rule `magic`");
}

#[test]
fn unknown_rule_fixture_and_unknown_rules_are_rejected() {
    let r = check(&read_fixture("invalid_unknown_rule.proof"));
    assert_outcome(&r, Outcome::InvalidCertificate, "invalid_unknown_rule.proof");
    assert!(r.reason.contains("unknown rule `magic`"), "{}", r.reason);
    for rule in ["smt", "ring", "omega", "linarith", "add", "Normalize", "refl!", "normalise"] {
        let step = format!("s1: x + 0 = x by {rule}");
        let src = certified("x + 0 = x", "x: int", &[], &[&step]);
        expect_invalid(&src, "unknown rule");
    }
    // A `by` with no rule name is malformed.
    let src = "proposition: x + 0 = x\ntypes: x: int\nsteps:\n  s1: x + 0 = x by\n";
    expect_invalid(src, "expected `<fact> by <rule> [premises]`");
}

#[test]
fn undeclared_assumption_and_bad_given_steps_are_rejected() {
    let r = check(&read_fixture("invalid_undeclared_assumption.proof"));
    assert_outcome(&r, Outcome::InvalidCertificate, "invalid_undeclared_assumption.proof");
    assert!(r.reason.contains("h9"), "{}", r.reason);
    assert!(r.reason.contains("not one"), "{}", r.reason);

    // `given` must name a declared assumption, not a step.
    let src = certified(
        "x = x",
        "x: int",
        &[],
        &["s1: x = x by refl", "s2: x = x by given s1"],
    );
    expect_invalid(&src, "declared assumption");

    // `given h` must conclude exactly the assumption's fact.
    let src = certified(
        "y <= x",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: y <= x by given h"],
    );
    expect_invalid(&src, "does not match the stated fact");

    // Premises may not refer to a later step or an undeclared id.
    let src = certified(
        "x <= y",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: x <= y by trans s2 h", "s2: x <= y by given h"],
    );
    expect_invalid(&src, "declared later");
    let src = certified(
        "x <= y",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: x <= y by trans h nope"],
    );
    expect_invalid(&src, "undeclared premise or assumption id `nope`");
    let src = certified(
        "x <= y",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: x <= y by trans h s1"],
    );
    expect_invalid(&src, "declared later");
}

#[test]
fn malformed_files_and_steps_are_rejected() {
    let r = check(&read_fixture("invalid_malformed_step.proof"));
    assert_outcome(&r, Outcome::InvalidCertificate, "invalid_malformed_step.proof");
    assert!(r.reason.contains("expected `<fact> by <rule>"), "{}", r.reason);

    // Syntax-level failures are rejected before any binding is consulted.
    let syntax_cases: &[(&str, &str)] = &[
        ("", "missing `proposition:`"),
        ("types: x: int\nsteps:\n", "missing `proposition:`"),
        ("proposition: x = x\ntypes: x: int\n", "missing `steps:`"),
        ("proposition: x / 2 = 1\ntypes: x: int\nsteps:\n", "unexpected character `/`"),
        ("proposition: x + = 1\ntypes: x: int\nsteps:\n", "expected an expression"),
        ("proposition: x = x y\ntypes: x: int\nsteps:\n", "unexpected identifier `y`"),
        ("proposition: x = x\nproposition: x = x\ntypes: x: int\nsteps:\n", "duplicate `proposition:`"),
        ("proposition: x = x\ntypes: x: int\ntypes: x: int\nsteps:\n", "duplicate `types:`"),
        ("proposition: x = x\ntypes: x: int\nsteps:\nsteps:\n", "duplicate `steps:`"),
        ("proposition: x = x\ntypes: x: int\nsteps:\n  s1 x = x by refl\n", "expected `<step-id>"),
        ("proposition: x = x\ntypes: x: int\nsteps:\n  : x = x by refl\n", "not a valid identifier"),
        ("proposition: x = x\ntypes: x: int\nsteps:\n  by: x = x by refl\n", "reserved"),
        ("proposition: x = x\ntypes: x: 1nt\nsteps:\n  s1: x = x by refl\n", "malformed type"),
        ("proposition: x = x\ntypes: 1x: int\nsteps:\n  s1: x = x by refl\n", "not a valid identifier"),
        ("proposition: x = x\ntypes: x\nsteps:\n", "expected `name: type`"),
        ("proposition: x = x\nbogus: 1\nsteps:\n", "unexpected header line"),
        ("proposition: x = x\ntypes: x: int\nsteps:\n  s1: x = x by\n", "expected `<fact> by <rule>"),
        ("proposition: x = x\ntypes: x: int\nsteps:\n  s1: x = x by refl\n  bad line\n", "expected `<step-id>"),
    ];
    for (src, needle) in syntax_cases {
        let r = check(src);
        assert_eq!(
            r.outcome,
            Outcome::InvalidCertificate,
            "source {src:?} should be invalid-certificate, got {}: {}",
            r.status(),
            r.reason
        );
        assert!(
            r.reason.contains(needle),
            "source {src:?}: reason {:?} should mention {needle:?}",
            r.reason
        );
    }

    // Structure-level failures need a correctly bound certificate so that the
    // rejection is proven to come from validation, not from the hash.
    let structural_cases: &[(&str, &str, &[&str], &[&str], &str)] = &[
        ("x = x", "x: int", &[], &["s1: x = x by refl", "s1: x = x by refl"], "duplicate id"),
        ("x = x", "x: int", &["s1: x = x"], &["s1: x = x by given s1"], "duplicate id"),
        ("x = x", "x: int", &[], &["s1: x = x by refl extra"], "expects 0 premise"),
        ("x + 0 = x", "x: int", &[], &["s1: x + 0 = x by normalize s9"], "expects 0 premise"),
        ("x = x", "x: int", &[], &["s1: x = x by trans"], "expects 2 premise"),
        ("x = x", "x: int", &["h: x = x"], &["s1: x = x by refl", "s2: x = x by sym s1 s1"], "expects 1 premise"),
    ];
    for (prop, types, assumptions, steps, needle) in structural_cases {
        let src = certified(prop, types, assumptions, steps);
        expect_invalid(&src, needle);
    }
    assert!(certify_source("proposition: x = x\nsteps:\n  s1: x = x by refl\n  bad\n").is_err());
}

#[test]
fn type_mismatch_and_undeclared_variables_are_rejected() {
    let r = check(&read_fixture("invalid_type.proof"));
    assert_outcome(&r, Outcome::InvalidCertificate, "invalid_type.proof");
    assert!(r.reason.contains("type mismatch"), "{}", r.reason);
    assert!(r.reason.contains("i32"), "{}", r.reason);

    // Even with a freshly computed binding, non-`int` types are rejected:
    // an equality over unbounded integers cannot justify machine integers.
    for ty in ["i32", "i64", "u8", "usize", "nat", "bool", "Int"] {
        let src = certified("x + 0 = x", &format!("x: {ty}"), &[], &["s1: x + 0 = x by normalize"]);
        expect_invalid(&src, "type mismatch");
    }
    // A mix of valid and invalid declarations is rejected.
    let src = certified(
        "x + y = y + x",
        "x: int, y: i64",
        &[],
        &["s1: x + y = y + x by normalize"],
    );
    expect_invalid(&src, "type mismatch");
    // Duplicate type declarations are rejected.
    let src = certified("x + 0 = x", "x: int, x: int", &[], &["s1: x + 0 = x by normalize"]);
    expect_invalid(&src, "duplicate type declaration");

    // Undeclared variables in the proposition, an assumption or a step.
    let src = certified("y + 0 = y", "x: int", &[], &["s1: y + 0 = y by normalize"]);
    expect_invalid(&src, "undeclared variable `y`");
    let src = certified(
        "x + 0 = x",
        "x: int",
        &["h: x <= y"],
        &["s1: x + 0 = x by normalize"],
    );
    expect_invalid(&src, "undeclared variable `y` in assumption `h`");
    let src = certified(
        "x + 0 = x",
        "x: int",
        &[],
        &["s1: x + 0 = x by normalize", "s2: y = y by refl"],
    );
    expect_invalid(&src, "undeclared variable `y` in step `s2`");
    // No types line at all means no declared variables (binding is valid).
    let src = certified("x = x", "", &[], &["s1: x = x by refl"]);
    expect_invalid(&src, "undeclared variable `x` in the proposition");
    let src = certified("2 + 2 = 4", "", &[], &["s1: 2 + 2 = 4 by eval"]);
    assert_outcome(&check(&src), Outcome::Proved, "empty types with ground fact");
}

#[test]
fn steps_not_justified_by_their_rule_are_rejected() {
    // Each case has a valid binding hash; rejection must come from replay.
    let cases: &[(&str, &str, &[&str], &[&str], &str)] = &[
        ("x = x + 1", "x: int", &[], &["s1: x = x + 1 by refl"], "refl"),
        ("x != x", "x: int", &[], &["s1: x != x by refl"], "refl"),
        ("x < x", "x: int", &[], &["s1: x < x by refl"], "refl"),
        ("x + 0 = x", "x: int", &[], &["s1: x + 0 = x by normalize", "s2: x = x + 1 by sym s1"], "sym"),
        (
            "x + 1 <= y + 1",
            "x: int, y: int",
            &["h: x <= y"],
            &["s1: 1 <= 1 by refl", "s2: y + 1 <= x + 1 by add_mono h s1"],
            "add_mono",
        ),
        (
            "x + 1 <= y + 1",
            "x: int, y: int",
            &["h: x <= y"],
            &["s1: x + 1 <= y + 1 by add_mono h h"],
            "add_mono",
        ),
        (
            "x + 1 <= z + 1",
            "x: int, y: int, z: int",
            &["h1: x <= y", "h2: y <= z"],
            &["s1: x + 1 <= z + 1 by trans h1 h2"],
            "trans",
        ),
        (
            "x != y",
            "x: int, y: int",
            &["h: x <= y"],
            &["s1: x != y by ne_of_lt h"],
            "ne_of_lt",
        ),
        (
            "x <= y",
            "x: int, y: int",
            &["h: x <= y"],
            &["s1: x <= y by weaken h"],
            "weaken",
        ),
        (
            "x * c <= y * c",
            "x: int, y: int, c: int",
            &["h0: c <= 0", "h1: x <= y"],
            &["s1: x * c <= y * c by mul_mono h0 h1"],
            "mul_mono",
        ),
        (
            "x * c < y * c",
            "x: int, y: int, c: int",
            &["h0: 0 <= c", "h1: x <= y"],
            &["s1: x * c < y * c by mul_mono h0 h1"],
            "mul_mono",
        ),
        ("x + 0 <= x", "x: int", &[], &["s1: x + 0 <= x by normalize"], "normalize"),
        ("x + 0 < x", "x: int", &[], &["s1: x + 0 < x by normalize"], "normalize"),
        ("x + 1 = x", "x: int", &[], &["s1: x + 1 = x by normalize"], "normalize"),
        // `x*x != x` is not universally true (it fails at x = 0 and x = 1), so
        // normalize must refuse to prove a non-constant disequality.
        ("x * x != x", "x: int", &[], &["s1: x * x != x by normalize"], "constant"),
        ("x != y", "x: int, y: int", &[], &["s1: x != y by normalize"], "constant"),
        ("x * 0 != 0", "x: int", &[], &["s1: x * 0 != 0 by normalize"], "same polynomial"),
        ("2 + 2 = 5", "", &[], &["s1: 2 + 2 = 5 by eval"], "eval"),
        ("x + 0 = x", "x: int", &[], &["s1: x + 0 = x by eval"], "ground"),
        ("2 + 2 = 4", "", &[], &["s1: 2 + 2 = 5 by eval"], "eval"),
        ("x + 1 <= y + 1", "x: int, y: int", &["h: x <= y"], &["s1: x + 1 <= y + 1 by sym h"], "sym"),
        ("x <= y", "x: int, y: int", &["h: x <= y"], &["s1: x <= y by trans h h"], "do not chain"),
        ("x <= y", "x: int, y: int", &["h: x < y", "g: y <= x"], &["s1: x <= y by trans h g"], "trans"),
    ];
    for (prop, types, assumptions, steps, needle) in cases {
        let src = certified(prop, types, assumptions, steps);
        let r = check(&src);
        assert_eq!(
            r.outcome,
            Outcome::InvalidCertificate,
            "proposition {prop:?} steps {steps:?} should be invalid-certificate, got {}: {}",
            r.status(),
            r.reason
        );
        if !needle.is_empty() {
            assert!(
                r.reason.contains(needle),
                "proposition {prop:?} steps {steps:?}: reason {:?} should mention {needle:?}",
                r.reason
            );
        }
        assert!(!r.reason.contains("certificate mismatch"), "{}", r.reason);
    }
}

#[test]
fn weaker_conclusion_is_not_the_goal_and_true_obligation_is_unknown() {
    // The only step derives x <= y, but the proposition is the strict x < y.
    // The final step is not the proposition, so the certificate is not
    // accepted. Because h: x < y entails x < y, no counterexample exists and
    // the obligation stays Unknown (never Proved).
    let src = certified(
        "x < y",
        "x: int, y: int",
        &["h: x < y"],
        &["s1: x <= y by weaken h"],
    );
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "x < y with only x <= y derived");
    assert!(r.counterexample.is_none());
    assert!(r.steps_checked == 1);
}

#[test]
fn goal_must_be_the_final_step_not_merely_derived_somewhere() {
    // h: x <= y. Step s1 derives the goal x <= y; step s2 adds an unrelated
    // valid fact. Only the final step is checked against the proposition.
    let src = certified(
        "x <= y",
        "x: int, y: int",
        &["h: x <= y"],
        &["s1: x <= y by given h", "s2: y = y by refl"],
    );
    let r = check(&src);
    // No assignment satisfies h and falsifies x <= y, so no counterexample
    // exists: Unknown, never Proved.
    assert_outcome(&r, Outcome::Unknown, "goal derived early but not final");
    assert_eq!(r.steps_checked, 2);
}

#[test]
fn timeout_zero_reports_unknown_for_every_kind_of_obligation() {
    let zero = Limits {
        timeout: Duration::from_nanos(0),
        ..Limits::default()
    };
    for name in [
        "identity_add_zero.proof",
        "false_add_one.proof",
        "tampered_identity.proof",
        "unknown_poly_blowup.proof",
    ] {
        let r = check_with(&read_fixture(name), zero);
        // Invalid certificates are rejected before any budget is spent; all
        // other outcomes must become Unknown on a zero timeout.
        if name == "tampered_identity.proof" {
            assert_outcome(&r, Outcome::InvalidCertificate, name);
        } else {
            assert_outcome(&r, Outcome::Unknown, name);
            assert!(r.counterexample.is_none(), "{name}");
            assert!(r.steps_checked <= 1, "{name}: {}", r.steps_checked);
        }
    }
    // A false ground claim under zero timeout is not Disproved either.
    let src = certified("2 + 2 = 5", "", &[], &[]);
    let r = check_with(&src, zero);
    assert_outcome(&r, Outcome::Unknown, "ground false claim, zero timeout");
    assert!(r.reason.contains("timeout"), "{}", r.reason);
}

#[test]
fn step_budget_exceeded_is_unknown_and_exact_budget_proves() {
    let src = read_fixture("bmp_pad_r1.proof");
    let r = check_with(
        &src,
        Limits {
            max_steps: 10,
            ..Limits::default()
        },
    );
    assert_outcome(&r, Outcome::Unknown, "11-step proof with budget 10");
    assert_eq!(r.steps_checked, 0);
    assert!(r.reason.contains("step budget exceeded"), "{}", r.reason);
    assert!(r.counterexample.is_none());

    let r = check_with(
        &src,
        Limits {
            max_steps: 11,
            ..Limits::default()
        },
    );
    assert_outcome(&r, Outcome::Proved, "11-step proof with budget 11");

    let r = check_with(
        &src,
        Limits {
            max_steps: 0,
            ..Limits::default()
        },
    );
    assert_outcome(&r, Outcome::Unknown, "budget 0");
}

#[test]
fn expression_node_limit_yields_unknown_and_raising_it_proves() {
    // A balanced sum of 4096 ones has 8191 AST nodes per side and evaluates
    // exactly to 4096. It is tiny to normalize, so only the node limit stops
    // the default check.
    let expr = balanced_sum(12);
    let prop = format!("{expr} = 4096");
    let src = certified(&prop, "", &[], &[&format!("s1: {prop} by normalize")]);

    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "8191-node expression, default limit");
    assert!(r.reason.contains("expression node limit exceeded"), "{}", r.reason);
    assert!(r.reason.contains("8192"), "{}", r.reason);
    assert!(r.counterexample.is_none());

    let r = check_with(
        &src,
        Limits {
            max_expr_nodes: 20_000,
            ..Limits::default()
        },
    );
    assert_outcome(&r, Outcome::Proved, "8191-node expression, raised limit");

    let r = check_with(
        &src,
        Limits {
            max_expr_nodes: 100,
            ..Limits::default()
        },
    );
    assert_outcome(&r, Outcome::Unknown, "tiny node limit");
}

#[test]
fn polynomial_term_blowup_returns_unknown_quickly_and_is_never_proved() {
    let src = read_fixture("unknown_poly_blowup.proof");
    let started = std::time::Instant::now();
    let r = check(&src);
    let elapsed = started.elapsed();
    assert_outcome(&r, Outcome::Unknown, "unknown_poly_blowup.proof");
    assert!(r.reason.contains("polynomial term limit exceeded"), "{}", r.reason);
    assert!(r.counterexample.is_none());
    assert!(
        elapsed < Duration::from_secs(5),
        "blowup fixture must not hang; took {elapsed:?}"
    );

    // The identity is genuinely true: with a raised term limit it is Proved.
    let r = check_with(
        &src,
        Limits {
            max_poly_terms: 5000,
            ..Limits::default()
        },
    );
    assert_outcome(&r, Outcome::Proved, "blowup fixture with raised term limit");
}

#[test]
fn deliberately_huge_tampered_proof_returns_unknown_not_proved() {
    // A valid certificate for a 64-fold product of an 8-term sum: the normal
    // form would have C(64 + 7, 7) monomials. It must stop at the limit.
    let sum = "(a + b + c + d + e + f + g + h)";
    let product = std::iter::repeat(sum).take(64).collect::<Vec<_>>().join(" * ");
    let prop = format!("{product} = {product}");
    let src = certified(&prop, "a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int", &[], &[&format!("s1: {prop} by normalize")]);
    let started = std::time::Instant::now();
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "huge product");
    assert!(r.reason.contains("polynomial term limit exceeded"), "{}", r.reason);
    assert!(started.elapsed() < Duration::from_secs(5));

    // Now tamper one byte without recomputing the certificate: rejected as
    // invalid, not proved and not disproved, even though it is large.
    let tampered = src.replacen("by normalize", "by refl", 1);
    assert_ne!(tampered, src);
    let r = check(&tampered);
    assert_outcome(&r, Outcome::InvalidCertificate, "tampered huge proof");
    assert!(r.reason.contains("certificate mismatch"), "{}", r.reason);
}

#[test]
fn huge_literals_outside_i128_range_are_unknown_never_wrapped() {
    let r = check(&read_fixture("unknown_huge_literal.proof"));
    assert_outcome(&r, Outcome::Unknown, "unknown_huge_literal.proof");
    assert!(r.reason.contains("i128 range"), "{}", r.reason);
    assert!(r.counterexample.is_none());

    // A false-looking claim with an out-of-range literal must not be
    // "disproved" by wrapping the literal: the search cannot evaluate it.
    let src = certified(
        "170141183460469231731687303715884105728 = 0",
        "",
        &[],
        &[],
    );
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "big literal ground claim");
    assert!(r.counterexample.is_none());
    assert!(r.reason.contains("counterexample search"), "{}", r.reason);

    // Unary minus of 2^127 is also out of range for i128.
    let src = certified(
        "-170141183460469231731687303715884105728 = 0",
        "",
        &[],
        &["s1: -170141183460469231731687303715884105728 = 0 by normalize"],
    );
    assert_outcome(&check(&src), Outcome::Unknown, "negated big literal");

    // i128::MAX itself is representable: this identity is proved.
    let src = certified(
        "170141183460469231731687303715884105727 + 0 = 170141183460469231731687303715884105727",
        "",
        &[],
        &["s1: 170141183460469231731687303715884105727 + 0 = 170141183460469231731687303715884105727 by normalize"],
    );
    assert_outcome(&check(&src), Outcome::Proved, "i128::MAX identity");
}

#[test]
fn checked_arithmetic_overflow_is_unknown_not_wrapped() {
    let max = "170141183460469231731687303715884105727";
    // Coefficient overflow during normalization: MAX*x + MAX*x.
    let prop = format!("({max} * x) + ({max} * x) = 0");
    let src = certified(&prop, "x: int", &[], &[&format!("s1: {prop} by normalize")]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "coefficient overflow in normalize");
    assert!(r.reason.contains("overflow"), "{}", r.reason);
    assert!(r.counterexample.is_none());

    // Evaluation overflow inside the `eval` rule: MAX + 1.
    let fact = format!("{max} + 1 = 0");
    let src = certified(&fact, "", &[], &[&format!("s1: {fact} by eval")]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "overflow in eval");
    assert!(r.reason.contains("overflow"), "{}", r.reason);

    // Evaluation overflow during normalization: MAX * MAX.
    let fact = format!("{max} * {max} = 1");
    let src = certified(&fact, "", &[], &[&format!("s1: {fact} by normalize")]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Unknown, "literal product overflow");
    assert!(r.reason.contains("overflow"), "{}", r.reason);

    // Counterexample trials that overflow are skipped, not misread. The claim
    // x * MAX = 0 has the counterexample x = 1, which is evaluated exactly.
    let prop = format!("x * {max} = 0");
    let src = certified(&prop, "x: int", &[], &["s1: x = x by refl"]);
    let r = check(&src);
    assert_outcome(&r, Outcome::Disproved, "x * MAX = 0");
    assert_eq!(r.counterexample, Some(assignment(&[("x", 1)])));
}

#[test]
fn deterministic_results_across_repeated_checks() {
    let sources = [
        ("proved", read_fixture("identity_add_zero.proof")),
        ("inequality", read_fixture("inequality_mono.proof")),
        ("bmp", read_fixture("bmp_pad_r2.proof")),
        ("disproved", read_fixture("false_add_one.proof")),
        ("bmp-bad", read_fixture("bmp_pad_r1_bad_padding.proof")),
        ("invalid", read_fixture("tampered_identity.proof")),
        ("unknown", read_fixture("unknown_poly_blowup.proof")),
        ("huge", read_fixture("unknown_huge_literal.proof")),
    ];
    for (what, src) in &sources {
        let first = check(src);
        for round in 1..5 {
            let again = check(src);
            assert_eq!(&again, &first, "{what}: round {round} differed");
            assert_eq!(again.status(), first.status(), "{what}");
        }
    }
    // Binding hash computation is deterministic too.
    let h1 = certify_source(&read_fixture("inequality_mono.proof")).unwrap();
    let h2 = certify_source(&read_fixture("inequality_mono.proof")).unwrap();
    assert_eq!(h1, h2);
    let r = check(&read_fixture("inequality_mono.proof"));
    assert_eq!(r.certificate.as_deref(), Some(h1.as_str()));
}

#[test]
fn outcome_status_strings_display_and_exit_codes_are_stable() {
    assert_eq!(Outcome::Proved.as_str(), "proved");
    assert_eq!(Outcome::Disproved.as_str(), "disproved");
    assert_eq!(Outcome::Unknown.as_str(), "unknown");
    assert_eq!(Outcome::InvalidCertificate.as_str(), "invalid-certificate");
    assert_eq!(Outcome::Proved.to_string(), "proved");
    assert_eq!(Outcome::Disproved.to_string(), "disproved");
    assert_eq!(Outcome::Unknown.to_string(), "unknown");
    assert_eq!(Outcome::InvalidCertificate.to_string(), "invalid-certificate");
    assert_eq!(Outcome::Proved.exit_code(), 0);
    assert_eq!(Outcome::InvalidCertificate.exit_code(), 2);
    assert_eq!(Outcome::Disproved.exit_code(), 3);
    assert_eq!(Outcome::Unknown.exit_code(), 4);

    let proved = check(&read_fixture("identity_add_zero.proof"));
    let disproved = check(&read_fixture("false_add_one.proof"));
    let invalid = check(&read_fixture("tampered_identity.proof"));
    let unknown = check(&read_fixture("unknown_huge_literal.proof"));
    assert_eq!(proved.status(), "proved");
    assert_eq!(disproved.status(), "disproved");
    assert_eq!(invalid.status(), "invalid-certificate");
    assert_eq!(unknown.status(), "unknown");
    assert!(proved.to_string().starts_with("proved: "));
    assert!(disproved.to_string().starts_with("disproved: "));
    assert!(invalid.to_string().starts_with("invalid-certificate: "));
    assert!(unknown.to_string().starts_with("unknown: "));
    assert_eq!(proved.steps_checked, 1);
    assert_eq!(disproved.steps_checked, 1);
    assert_eq!(invalid.steps_checked, 0);
    assert_eq!(unknown.steps_checked, 0);
    assert!(proved.counterexample.is_none());
    assert!(invalid.counterexample.is_none());
    assert!(unknown.counterexample.is_none());
    assert!(disproved.counterexample.is_some());
}

// ===========================================================================
// Fixture inventory: every file under examples/proofs has a pinned outcome
// ===========================================================================

#[test]
fn all_proof_fixtures_have_expected_outcomes() {
    let expected: &[(&str, Outcome)] = &[
        ("bmp_pad_r0.proof", Outcome::Proved),
        ("bmp_pad_r1.proof", Outcome::Proved),
        ("bmp_pad_r1_bad_padding.proof", Outcome::Disproved),
        ("bmp_pad_r2.proof", Outcome::Proved),
        ("bmp_pad_r3.proof", Outcome::Proved),
        ("false_add_one.proof", Outcome::Disproved),
        ("identity_add_zero.proof", Outcome::Proved),
        ("identity_sub_cancel.proof", Outcome::Proved),
        ("inequality_mono.proof", Outcome::Proved),
        ("invalid_malformed_step.proof", Outcome::InvalidCertificate),
        ("invalid_type.proof", Outcome::InvalidCertificate),
        ("invalid_undeclared_assumption.proof", Outcome::InvalidCertificate),
        ("invalid_unknown_rule.proof", Outcome::InvalidCertificate),
        ("tampered_identity.proof", Outcome::InvalidCertificate),
        ("unknown_huge_literal.proof", Outcome::Unknown),
        ("unknown_poly_blowup.proof", Outcome::Unknown),
        ("wrong_assumption.proof", Outcome::Disproved),
    ];
    let mut seen: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(proofs_dir()).expect("examples/proofs must exist") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("proof") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (_, want) = expected
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("fixture {name} is not in the expected-outcome table"));
        let src = std::fs::read_to_string(&path).unwrap();
        let r = check(&src);
        assert_eq!(
            r.outcome, *want,
            "fixture {name}: expected {want:?}, got {}: {}",
            r.status(),
            r.reason
        );
        seen.push(name);
    }
    for (name, _) in expected {
        assert!(seen.iter().any(|s| s == name), "missing fixture {name}");
    }
    assert!(seen.len() >= 17, "fixture inventory shrank: {seen:?}");
}

// ===========================================================================
// CLI: `sting proof <file.proof> [--budget N] [--timeout-ms N] [--certify]`
// ===========================================================================

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn run_sting(args: &[&str]) -> std::process::Output {
    Command::new(sting_bin())
        .args(args)
        .output()
        .expect("failed to run sting binary")
}

fn run_proof(args: &[&str]) -> std::process::Output {
    let mut full = vec!["proof"];
    full.extend_from_slice(args);
    run_sting(&full)
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn fixture_arg(name: &str) -> String {
    proofs_dir().join(name).display().to_string()
}

#[test]
fn cli_proved_fixture_exits_zero_with_status_line() {
    let out = run_proof(&[&fixture_arg("identity_add_zero.proof")]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: proved\n"), "{text}");
    assert!(text.contains("reason: "), "{text}");
    assert!(text.contains("proposition: x + 0 = x"), "{text}");
    assert!(text.contains("assumptions: none"), "{text}");
    assert!(text.contains("counterexample: none"), "{text}");
    assert!(text.contains("steps-checked: 1"), "{text}");
    assert!(text.contains("trusted: "), "{text}");
    assert!(text.contains("certificate: "), "{text}");
}

#[test]
fn cli_disproved_fixture_exits_3_and_prints_counterexample() {
    let out = run_proof(&[&fixture_arg("false_add_one.proof")]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(3), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: disproved\n"), "{text}");
    assert!(text.contains("counterexample: x = 0"), "{text}");
}

#[test]
fn cli_invalid_fixture_exits_2() {
    let out = run_proof(&[&fixture_arg("tampered_identity.proof")]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(2), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: invalid-certificate\n"), "{text}");
    assert!(text.contains("certificate mismatch"), "{text}");
}

#[test]
fn cli_unknown_fixture_and_budget_override_exit_4() {
    // Default limits: polynomial term blowup -> unknown.
    let out = run_proof(&[&fixture_arg("unknown_poly_blowup.proof")]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(4), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: unknown\n"), "{text}");
    assert!(text.contains("polynomial term limit"), "{text}");

    // `--budget 10` is below the 11 steps of bmp_pad_r1 -> unknown ...
    let out = run_proof(&[&fixture_arg("bmp_pad_r1.proof"), "--budget", "10"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(4), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: unknown\n"), "{text}");
    assert!(text.contains("step budget exceeded"), "{text}");

    // ... while `--budget=11` (or no flag) proves it.
    let out = run_proof(&[&fixture_arg("bmp_pad_r1.proof"), "--budget=11"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: proved\n"), "{text}");

    let out = run_proof(&[&fixture_arg("bmp_pad_r1.proof")]);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr(&out));
}

#[test]
fn cli_timeout_zero_is_unknown_exit_4() {
    let out = run_proof(&[&fixture_arg("identity_add_zero.proof"), "--timeout-ms", "0"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(4), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: unknown\n"), "{text}");
    assert!(text.contains("timeout"), "{text}");
}

#[test]
fn cli_certify_round_trip_on_a_temporary_file() {
    let dir = std::env::temp_dir();
    let base = format!("sting-m38-proof-cli-{}", std::process::id());
    let uncertified = dir.join(format!("{base}-plain.proof"));
    let certified_path = dir.join(format!("{base}-certified.proof"));
    let body = "proposition: (x + y) - y = x\ntypes: x: int, y: int\nsteps:\n  s1: (x + y) - y = x by normalize\n";
    std::fs::write(&uncertified, body).unwrap();

    // Without a certificate line the file is invalid.
    let out = run_proof(&[&uncertified.display().to_string()]);
    assert_eq!(out.status.code(), Some(2), "stdout:\n{}", stdout(&out));
    assert!(stdout(&out).starts_with("status: invalid-certificate\n"));

    // `--certify` prints the binding hash and exits 0.
    let out = run_proof(&["--certify", &uncertified.display().to_string()]);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr(&out));
    let hash = stdout(&out).trim().to_string();
    assert_eq!(hash.len(), 64, "{hash:?}");
    assert_eq!(hash, certify_source(body).unwrap());

    // Inserting the printed hash yields a file the CLI proves.
    let with_cert = body.replacen(
        "steps:\n",
        &format!("certificate: {hash}\nsteps:\n"),
        1,
    );
    std::fs::write(&certified_path, with_cert).unwrap();
    let out = run_proof(&[&certified_path.display().to_string()]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{text}\nstderr:\n{}", stderr(&out));
    assert!(text.starts_with("status: proved\n"), "{text}");

    let _ = std::fs::remove_file(&uncertified);
    let _ = std::fs::remove_file(&certified_path);
}

#[test]
fn cli_usage_and_io_errors_exit_1() {
    // `--help` prints proof usage and succeeds.
    let out = run_proof(&["--help"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0));
    assert!(text.contains("sting proof"), "{text}");
    assert!(text.contains("--budget"), "{text}");
    assert!(text.contains("proved"), "{text}");

    // Missing file, unknown flag, bad budget and unreadable path all exit 1
    // with a diagnostic on stderr, never a status line on stdout.
    let missing_path = std::env::temp_dir().join(format!("sting-m38-does-not-exist-{}.proof", std::process::id()));
    let missing_path_s = missing_path.display().to_string();
    let bad_budget_file = fixture_arg("identity_add_zero.proof");
    let id_fixture = fixture_arg("identity_add_zero.proof");
    let cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["--frobnicate"],
        vec![&id_fixture, "--budget"],
        vec![&id_fixture, "--budget", "many"],
        vec![&id_fixture, "--timeout-ms", "soon"],
        vec![&missing_path_s],
        vec![&id_fixture, &bad_budget_file],
    ];
    for args in cases {
        let out = run_proof(&args);
        assert_eq!(
            out.status.code(),
            Some(1),
            "args {args:?}: stdout:\n{}\nstderr:\n{}",
            stdout(&out),
            stderr(&out)
        );
        assert!(stdout(&out).is_empty(), "args {args:?}: unexpected stdout: {}", stdout(&out));
        assert!(stderr(&out).contains("error:") || stderr(&out).contains("Usage:"), "args {args:?}: {}", stderr(&out));
    }
}
