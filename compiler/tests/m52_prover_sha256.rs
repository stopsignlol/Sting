//! M52: pure-Sting proof checker SHA-256 certificate binding.
//!
//! Compiles `tools/math_proof/sting_prover.sting` with the Sting compiler and
//! verifies that its pure-Sting SHA-256/canonical-binding implementation
//! agrees with Rust `sting::proof` across every fixture, rejects tampering,
//! and accepts a freshly Rust-certified proof (including uppercase hex).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use sting::proof::{certify_source, check_proof_source, Limits, Outcome};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "sting-m52-{}-{n}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn build_prover(tag: &str) -> (PathBuf, PathBuf) {
    let dir = work_dir(tag);
    let src = repo_root().join("tools/math_proof/sting_prover.sting");
    let exe = dir.join("sting_prover.exe");
    let built = Command::new(sting_bin())
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting on sting_prover.sting");
    assert!(
        built.status.success(),
        "sting_prover compile failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    (dir, exe)
}

fn run_prover(exe: &Path, proof_path: &Path) -> Output {
    Command::new(exe)
        .arg(proof_path)
        .output()
        .expect("run compiled sting_prover")
}

fn run_prover_src(exe: &Path, dir: &Path, name: &str, src: &str) -> Output {
    let p = dir.join(name);
    std::fs::write(&p, src).unwrap();
    run_prover(exe, &p)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn prover_matches_rust_statuses_on_all_fixtures() {
    let (dir, exe) = build_prover("fixtures");
    let proofs_dir = repo_root().join("examples/proofs");
    let mut entries: Vec<(String, PathBuf)> = std::fs::read_dir(&proofs_dir)
        .expect("read examples/proofs")
        .filter_map(|e| {
            let p = e.ok()?.path();
            if p.extension().and_then(|x| x.to_str()) == Some("proof") {
                Some((p.file_name().unwrap().to_string_lossy().into_owned(), p))
            } else {
                None
            }
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        entries.len() >= 17,
        "expected at least 17 proof fixtures, found {}",
        entries.len()
    );

    let mut proved = 0usize;
    let mut invalid = 0usize;
    let mut unknown_or_disproved = 0usize;
    for (name, path) in &entries {
        let src = std::fs::read_to_string(path).unwrap();
        let rust = check_proof_source(&src, Limits::default());
        let expected_exit = match rust.outcome {
            Outcome::Proved => 0,
            Outcome::InvalidCertificate => 2,
            Outcome::Disproved => 3,
            Outcome::Unknown => 4,
        };
        let out = run_prover(&exe, path);
        let stdout = text(&out.stdout);
        let stderr = text(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(expected_exit),
            "{name}: exit mismatch (rust outcome {:?})\nstdout:\n{stdout}\nstderr:\n{stderr}",
            rust.outcome
        );
        match rust.outcome {
            Outcome::Proved => {
                proved += 1;
                assert!(
                    stdout.contains("status: proved"),
                    "{name}: missing proved status\n{stdout}"
                );
                assert!(
                    stdout.contains("certificate-sha256: verified "),
                    "{name}: proved fixture must report verified hash\n{stdout}"
                );
            }
            Outcome::InvalidCertificate => {
                invalid += 1;
                assert!(
                    stdout.contains("status: invalid-certificate"),
                    "{name}: missing invalid status\n{stdout}"
                );
            }
            Outcome::Disproved => {
                unknown_or_disproved += 1;
                assert!(
                    stdout.contains("status: disproved"),
                    "{name}: missing disproved status\n{stdout}"
                );
                assert!(
                    stdout.contains("certificate-sha256: verified "),
                    "{name}: valid-binding fixture must report verified hash\n{stdout}"
                );
            }
            Outcome::Unknown => {
                unknown_or_disproved += 1;
                assert!(
                    stdout.contains("status: unknown"),
                    "{name}: missing unknown status\n{stdout}"
                );
                assert!(
                    stdout.contains("certificate-sha256: verified "),
                    "{name}: valid-binding fixture must report verified hash\n{stdout}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(proved, 7, "expected 7 proved fixtures");
    assert_eq!(invalid, 5, "expected 5 invalid-certificate fixtures");
    assert_eq!(
        unknown_or_disproved, 5,
        "expected 5 unknown/disproved fixtures"
    );
}

#[test]
fn prover_rejects_tampered_certificate() {
    let (dir, exe) = build_prover("tamper");
    let good_path = repo_root().join("examples/proofs/identity_add_zero.proof");
    let good = std::fs::read_to_string(&good_path).unwrap();

    // Flip one hex digit in the certificate without changing the proof body.
    let cert_line = "certificate: e9ce07bb17dbbde9920dfd879f3b04b7f127343fbf3c8cad01c26e99391eb86e";
    assert!(good.contains(cert_line));
    let flipped = good.replace(
        cert_line,
        "certificate: f9ce07bb17dbbde9920dfd879f3b04b7f127343fbf3c8cad01c26e99391eb86e",
    );
    let out = run_prover_src(&exe, &dir, "flipped.proof", &flipped);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "flipped certificate must exit 2\n{stdout}");
    assert!(stdout.contains("status: invalid-certificate"), "{stdout}");
    assert!(
        stdout.contains("certificate mismatch"),
        "reason must mention certificate mismatch\n{stdout}"
    );
    assert!(
        stdout.contains("certificate-sha256: mismatch (computed "),
        "must report computed hash\n{stdout}"
    );
    assert_eq!(
        check_proof_source(&flipped, Limits::default()).outcome,
        Outcome::InvalidCertificate
    );

    // Tamper the proposition's sort key/step body without recomputing hash.
    let body_tampered = good.replace(
        "s1: x + 0 = x by normalize",
        "s1: x + 1 = x by normalize",
    );
    assert!(body_tampered != good);
    let out2 = run_prover_src(&exe, &dir, "body_tampered.proof", &body_tampered);
    let stdout2 = text(&out2.stdout);
    assert_eq!(out2.status.code(), Some(2), "{stdout2}");
    assert!(stdout2.contains("certificate mismatch"), "{stdout2}");

    // Malformed certificate (non-hex) must also be rejected.
    let malformed = good.replace(cert_line, "certificate: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz");
    let out3 = run_prover_src(&exe, &dir, "malformed_cert.proof", &malformed);
    assert_eq!(out3.status.code(), Some(2), "{}", text(&out3.stdout));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prover_accepts_rust_certified_proof_and_uppercase_hex() {
    let (dir, exe) = build_prover("accept");
    let src = "proposition: x + 0 = x\ntypes: x: int\ncertificate: -\nsteps:\n  s1: x + 0 = x by normalize\n";
    let hash = certify_source(src).expect("Rust certify_source");
    let certified = src.replace("certificate: -", &format!("certificate: {hash}"));
    let out = run_prover_src(&exe, &dir, "fresh.proof", &certified);
    let stdout = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "fresh proof must be proved\n{stdout}");
    assert!(stdout.contains("status: proved"), "{stdout}");
    assert!(
        stdout.contains(&format!("certificate-sha256: verified {hash}")),
        "must report verified computed hash\n{stdout}"
    );

    // Uppercase hex certificate is accepted (case-insensitive comparison), and
    // extra whitespace/canonicalization differences do not change the binding.
    let upper = src.replace(
        "certificate: -",
        &format!("certificate: {}", hash.to_uppercase()),
    );
    let out_upper = run_prover_src(
        &exe,
        &dir,
        "upper.proof",
        &format!("# leading comment\n{}\n# trailing comment\n", upper),
    );
    assert_eq!(
        out_upper.status.code(),
        Some(0),
        "uppercase certificate/comment must be accepted\n{}",
        text(&out_upper.stdout)
    );
    assert!(text(&out_upper.stdout).contains("status: proved"));

    // A recomputed certificate over a different valid fact must bind the new
    // content. Use a second identity fixture.
    let second = "proposition: x + y = y + x\ntypes: x: int, y: int\ncertificate: -\nsteps:\n  s1: x + y = y + x by normalize\n";
    let hash2 = certify_source(second).expect("Rust certify_source second");
    let certified2 = second.replace("certificate: -", &format!("certificate: {hash2}"));
    let out2 = run_prover_src(&exe, &dir, "second.proof", &certified2);
    assert_eq!(
        out2.status.code(),
        Some(0),
        "second certified proof must be proved\n{}",
        text(&out2.stdout)
    );
    assert!(text(&out2.stdout).contains(&format!("certificate-sha256: verified {hash2}")));

    let _ = std::fs::remove_dir_all(&dir);
}
