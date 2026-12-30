//! M6 hardening: incremental cache recovery and invalidation.
//!
//! Every case compiles through the real CLI with the real MSVC path. The
//! "incremental: reused" note distinguishes a cache hit from a clean rebuild;
//! the executed program's exit code proves which bytes actually ran.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m40-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn sidecar(exe: &Path) -> PathBuf {
    let mut p = exe.as_os_str().to_os_string();
    p.push(".sting-inc");
    PathBuf::from(p)
}

struct Case {
    dir: PathBuf,
}

impl Case {
    fn new(tag: &str) -> Self {
        let dir = tmp_name("dir", tag);
        std::fs::create_dir_all(&dir).unwrap();
        Case { dir }
    }

    fn root(&self) -> PathBuf {
        self.dir.join("main.sting")
    }

    fn exe(&self) -> PathBuf {
        self.dir.join("main.exe")
    }

    fn write_root(&self, src: &str) {
        std::fs::write(self.root(), src).unwrap();
    }

    /// Compile with the real CLI. Returns (success, reused, stderr, elapsed_ms).
    fn compile(&self) -> (bool, bool, String, u128) {
        self.compile_backend(None)
    }

    fn compile_backend(&self, backend: Option<&str>) -> (bool, bool, String, u128) {
        let mut cmd = Command::new(sting_bin());
        if let Some(b) = backend {
            cmd.arg(format!("--backend={b}"));
        }
        cmd.arg(self.root()).arg("-o").arg(self.exe());
        let t0 = Instant::now();
        let out = cmd.output().expect("run sting");
        let ms = t0.elapsed().as_millis();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let reused = stderr.contains("incremental: reused");
        (out.status.success(), reused, stderr, ms)
    }

    fn run_code(&self) -> Option<i32> {
        Command::new(self.exe())
            .output()
            .expect("run built exe")
            .status
            .code()
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const MAIN_V1: &str = "mod util;\nfn main() -> i32 { return util::answer(); }\n";
const MAIN_V2: &str = "mod util;\nfn main() -> i32 { return util::answer() + 1; }\n";

#[test]
fn warm_reuse_and_source_edit_invalidation() {
    let c = Case::new("edit");
    std::fs::write(c.dir.join("util.sting"), "pub fn answer() -> i32 { return 40; }\n").unwrap();
    c.write_root(MAIN_V1);

    let (ok, reused, err, cold_ms) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "first compile cannot be reused: {err}");
    assert_eq!(c.run_code(), Some(40));

    // Unchanged rebuild is a real cache hit and the same executable runs.
    let exe_bytes = std::fs::read(c.exe()).unwrap();
    let (ok, reused, err, warm_ms) = c.compile();
    assert!(ok, "{err}");
    assert!(reused, "unchanged source should reuse: {err}");
    assert_eq!(std::fs::read(c.exe()).unwrap(), exe_bytes, "reuse must not rewrite the exe");
    assert_eq!(c.run_code(), Some(40));

    // Root edit invalidates.
    c.write_root(MAIN_V2);
    let (ok, reused, err, _) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "root edit must rebuild: {err}");
    assert_eq!(c.run_code(), Some(41));

    // Imported-module edit invalidates even though the root bytes are unchanged.
    std::fs::write(c.dir.join("util.sting"), "pub fn answer() -> i32 { return 50; }\n").unwrap();
    let (ok, reused, err, _) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "import edit must rebuild: {err}");
    assert_eq!(c.run_code(), Some(51));

    // Editing back to the previously cached content does not resurrect an old
    // executable: the sidecar records the latest source fingerprint only.
    c.write_root(MAIN_V1);
    let (ok, reused, err, _) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "{err}");
    assert_eq!(c.run_code(), Some(50));

    eprintln!("m40 cold={cold_ms}ms warm={warm_ms}ms");
    assert!(warm_ms < cold_ms, "warm {warm_ms}ms should beat cold {cold_ms}ms");
}

#[test]
fn corrupt_sidecar_is_discarded_and_rebuilt() {
    let c = Case::new("corrupt-sidecar");
    c.write_root("fn main() -> i32 { return 61; }\n");
    let (ok, _, err, _) = c.compile();
    assert!(ok, "{err}");

    for garbage in [
        "",
        "not json at all",
        "{ \"format\": \"whole-source-v9\" }",
        "{\"format\":\"whole-source-v3\",\"compiler\":\"bogus\"}",
        "{\"format\":\"whole-source-v3\",\"compiler\":\"",
    ] {
        std::fs::write(sidecar(&c.exe()), garbage).unwrap();
        let (ok, reused, err, _) = c.compile();
        assert!(ok, "garbage sidecar {garbage:?}: {err}");
        assert!(!reused, "corrupt sidecar must not be reused: {err}");
        assert_eq!(c.run_code(), Some(61));
    }
}

#[test]
fn tampered_or_missing_exe_never_reuses_stale_bytes() {
    let c = Case::new("tampered-exe");
    c.write_root("fn main() -> i32 { return 71; }\n");
    let (ok, _, err, _) = c.compile();
    assert!(ok, "{err}");
    assert_eq!(c.run_code(), Some(71));

    // Timestamp-preserving byte edit of the cached executable: the sidecar's
    // exe fingerprint must notice even though every source file is unchanged.
    let mut bytes = std::fs::read(c.exe()).unwrap();
    bytes[0] ^= 0xFF;
    std::fs::write(c.exe(), &bytes).unwrap();
    let (ok, reused, err, _) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "tampered exe must be rebuilt: {err}");
    assert_eq!(c.run_code(), Some(71));

    // A missing exe with a valid sidecar is a clean rebuild.
    std::fs::remove_file(c.exe()).unwrap();
    let (ok, reused, err, _) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "{err}");
    assert_eq!(c.run_code(), Some(71));

    // A sidecar without the exe field is an older cache shape; never trust it.
    let text = std::fs::read_to_string(sidecar(&c.exe())).unwrap();
    let stripped: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("\"exe\""))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(sidecar(&c.exe()), stripped).unwrap();
    let (ok, reused, err, _) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "old cache without exe fingerprint must rebuild: {err}");
}

#[test]
fn failed_edit_then_repair_and_deleted_module() {
    let c = Case::new("fail-repair");
    std::fs::write(c.dir.join("util.sting"), "pub fn answer() -> i32 { return 12; }\n").unwrap();
    c.write_root(MAIN_V1);
    let (ok, _, err, _) = c.compile();
    assert!(ok, "{err}");
    assert_eq!(c.run_code(), Some(12));

    // Invalid root edit: compile fails, old exe is removed, sidecar is stale.
    c.write_root("mod util;\nfn main() -> i32 { return util::missing(); }\n");
    let (ok, reused, err, _) = c.compile();
    assert!(!ok, "undefined callee must fail");
    assert!(!reused);
    assert!(err.contains("undefined function") || err.contains("error:"), "{err}");
    assert!(!c.exe().exists(), "failed compile must not leave an executable");

    // Repair with different behavior: must rebuild and run the new value.
    c.write_root("mod util;\nfn main() -> i32 { return util::answer() * 2; }\n");
    let (ok, reused, err, _) = c.compile();
    assert!(ok, "{err}");
    assert!(!reused, "{err}");
    assert_eq!(c.run_code(), Some(24));

    // A cached success followed by deleting an imported file must fail, not
    // reuse the executable that embedded the deleted module.
    std::fs::remove_file(c.dir.join("util.sting")).unwrap();
    let (ok, reused, err, _) = c.compile();
    assert!(!ok, "missing imported file must fail");
    assert!(!reused, "deleted module must not reuse cache: {err}");
    assert!(!c.exe().exists(), "failed compile must remove the stale exe");
}

#[test]
fn backend_and_output_path_are_part_of_cache_identity() {
    let c = Case::new("identity");
    c.write_root("fn main() -> i32 { return 33; }\n");
    let (ok, _, err, _) = c.compile_backend(Some("c"));
    assert!(ok, "{err}");
    let (ok, reused, err, _) = c.compile_backend(Some("c"));
    assert!(ok && reused, "{err}");
    if cfg!(feature = "cranelift") {
        let (ok, reused, err, _) = c.compile_backend(Some("cranelift"));
        assert!(ok, "{err}");
        assert!(!reused, "C cache must not be reused for cranelift: {err}");
        assert_eq!(c.run_code(), Some(33));
        let (ok, reused, err, _) = c.compile_backend(Some("c"));
        assert!(ok, "{err}");
        assert!(!reused, "cranelift cache must not be reused for C: {err}");
        assert_eq!(c.run_code(), Some(33));
    }

    // A second output path has no sidecar of its own and must build.
    let other = c.dir.join("other.exe");
    let out = Command::new(sting_bin())
        .arg(c.root())
        .arg("-o")
        .arg(&other)
        .output()
        .unwrap();
    assert!(out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("incremental: reused"), "new output path must build: {err}");
    assert_eq!(Command::new(&other).output().unwrap().status.code(), Some(33));
}
