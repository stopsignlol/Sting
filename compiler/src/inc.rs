use std::fs;
use std::path::{Path, PathBuf};

use crate::diag::{io_error, json_string, CompileError};

#[cfg(unix)]
pub(crate) mod functions;

/// Format for whole-program reuse. Function objects have an independent key.
/// v3 includes the pinned runtime source as well as the running compiler
/// binary, so a runtime-only rebuild cannot reuse a stale executable.
pub const FORMAT: &str = "whole-source-v3";

fn compiler_id() -> String {
    use std::sync::OnceLock;
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| {
        let ver = env!("CARGO_PKG_VERSION");
        let fp = std::env::current_exe()
            .ok()
            .and_then(|p| fast_exe_fingerprint(&p).ok())
            .unwrap_or_else(|| "unknown".into());
        let rt = format!("rt:{:016x}", crate::codegen::runtime_source_hash());
        format!("{ver}:{FORMAT}:{fp}:{rt}")
    })
    .clone()
}

/// Fingerprint of the process that is compiling (sting.exe, or the test
/// binary that links the compiler lib). Changes when that binary's bytes change.
pub fn compiler_identity() -> String {
    compiler_id()
}

fn sidecar_path(out_exe: &Path) -> PathBuf {
    let mut p = out_exe.as_os_str().to_os_string();
    p.push(".sting-inc");
    PathBuf::from(p)
}

fn test_sidecar_path(out_exe: &Path) -> PathBuf {
    let mut p = out_exe.as_os_str().to_os_string();
    p.push(".sting-test-ok");
    PathBuf::from(p)
}

fn fnv1a64(data: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in data {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn file_fingerprint(path: &Path) -> Result<String, CompileError> {
    let bytes = fs::read(path).map_err(|e| io_error(path, e))?;
    Ok(format!("{}:{:016x}", bytes.len(), fnv1a64(&bytes)))
}

/// Fast fingerprint for the running compiler binary. Avoids reading and
/// hashing the entire multi-MiB executable on every warm cache check by
/// hashing length, modification time, and up to 64 KiB each from head and tail.
pub fn fast_exe_fingerprint(path: &Path) -> Result<String, CompileError> {
    use std::io::{Read, Seek, SeekFrom};
    const CHUNK: u64 = 64 * 1024;
    let meta = fs::metadata(path).map_err(|e| io_error(path, e))?;
    let len = meta.len();
    let (mtime_secs, mtime_nanos) = match meta.modified().and_then(|t| {
        t.duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))
    }) {
        Ok(d) => (d.as_secs(), d.subsec_nanos()),
        Err(_) => (0, 0),
    };
    let mut f = fs::File::open(path).map_err(|e| io_error(path, e))?;
    let mut h = 0xcbf29ce484222325u64;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    feed(&len.to_le_bytes());
    feed(&mtime_secs.to_le_bytes());
    feed(&mtime_nanos.to_le_bytes());
    let head_len = (CHUNK as usize).min(len as usize);
    let mut buf = vec![0u8; head_len];
    if head_len > 0 {
        f.read_exact(&mut buf).map_err(|e| io_error(path, e))?;
        feed(&buf);
    }
    if len > CHUNK {
        let tail_len = (CHUNK as usize).min((len - CHUNK) as usize);
        f.seek(SeekFrom::End(-(tail_len as i64)))
            .map_err(|e| io_error(path, e))?;
        buf.resize(tail_len, 0);
        f.read_exact(&mut buf).map_err(|e| io_error(path, e))?;
        feed(&buf);
    }
    Ok(format!("fast:{len}:{mtime_secs}.{mtime_nanos:09}:{h:016x}"))
}

fn canon(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Reuse `out_exe` if it exists and the sidecar still matches: compiler id,
/// backend, crate-root path, and FNV-1a of every recorded source file's bytes.
/// A C-built exe is not reused for `--backend=cranelift`, and vice versa.
pub fn try_reuse(root: &Path, out_exe: &Path, backend: &str) -> Result<bool, CompileError> {
    try_reuse_at(root, out_exe, &sidecar_path(out_exe), backend)
}

/// True when `<out_exe>.sting-test-ok` proves this exact program (including all
/// imported `mod` files, compiler identity, backend/opt flags, and built exe)
/// already exited 0.
pub fn try_reuse_test_pass(
    root: &Path,
    out_exe: &Path,
    backend: &str,
) -> Result<bool, CompileError> {
    try_reuse_at(root, out_exe, &test_sidecar_path(out_exe), backend)
}

fn try_reuse_at(
    root: &Path,
    out_exe: &Path,
    side: &Path,
    backend: &str,
) -> Result<bool, CompileError> {
    if !out_exe.exists() {
        return Ok(false);
    }
    let text = match fs::read_to_string(side) {
        Ok(t) => t,
        Err(_) => return Ok(false),
    };
    let rec = match parse_sidecar(&text) {
        Some(r) => r,
        None => return Ok(false),
    };
    if rec.compiler != compiler_id() {
        return Ok(false);
    }
    if rec.backend != backend {
        return Ok(false);
    }
    if rec.root != canon(root).to_string_lossy() {
        return Ok(false);
    }
    // The executable itself must still be the one that was built. A sidecar
    // without this field is treated as stale (rebuild), never trusted.
    match &rec.exe {
        Some(want) if file_fingerprint(out_exe).ok().as_deref() == Some(want.as_str()) => {}
        _ => {
            let _ = fs::remove_file(side);
            return Ok(false);
        }
    }
    for (path, want) in &rec.files {
        let p = Path::new(path);
        if !p.exists() {
            return Ok(false);
        }
        if &file_fingerprint(p)? != want {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn store(root: &Path, out_exe: &Path, files: &[PathBuf], backend: &str) -> Result<(), CompileError> {
    let body = write_sidecar_json(root, out_exe, files, backend)?;
    let side = sidecar_path(out_exe);
    fs::write(&side, body.as_bytes()).map_err(|e| io_error(&side, e))?;
    Ok(())
}

/// Record a passing test run in `<out_exe>.sting-test-ok`.
pub fn store_test_pass(
    root: &Path,
    out_exe: &Path,
    files: &[PathBuf],
    backend: &str,
) -> Result<(), CompileError> {
    let body = write_sidecar_json(root, out_exe, files, backend)?;
    let side = test_sidecar_path(out_exe);
    fs::write(&side, body.as_bytes()).map_err(|e| io_error(&side, e))?;
    Ok(())
}

/// Remove any stale `<out_exe>.sting-test-ok` after a failed compile or test run.
pub fn remove_test_pass(out_exe: &Path) {
    let _ = fs::remove_file(test_sidecar_path(out_exe));
}

/// Read the list of recorded source/`mod` paths from `<out_exe>.sting-inc`.
pub fn recorded_files(out_exe: &Path) -> Option<Vec<PathBuf>> {
    let text = fs::read_to_string(sidecar_path(out_exe)).ok()?;
    let rec = parse_sidecar(&text)?;
    Some(rec.files.into_iter().map(|(p, _)| PathBuf::from(p)).collect())
}

fn write_sidecar_json(root: &Path, out_exe: &Path, files: &[PathBuf], backend: &str) -> Result<String, CompileError> {
    let mut files_json = Vec::new();
    let mut seen = Vec::new();
    for f in files {
        let path = canon(f);
        let key = path.to_string_lossy().to_string();
        if seen.iter().any(|s: &String| s == &key) {
            continue;
        }
        seen.push(key.clone());
        let fp = file_fingerprint(&path)?;
        files_json.push(format!(
            "    {{\"path\":{},\"fp\":{}}}",
            json_string(&key),
            json_string(&fp)
        ));
    }
    let exe_fp = file_fingerprint(out_exe)?;
    Ok(format!(
        "{{\n  \"format\": {},\n  \"compiler\": {},\n  \"backend\": {},\n  \"root\": {},\n  \"exe\": {},\n  \"files\": [\n{}\n  ]\n}}\n",
        json_string(FORMAT),
        json_string(&compiler_id()),
        json_string(backend),
        json_string(&canon(root).to_string_lossy()),
        json_string(&exe_fp),
        files_json.join(",\n")
    ))
}

struct Record {
    compiler: String,
    backend: String,
    root: String,
    exe: Option<String>,
    files: Vec<(String, String)>,
}

fn parse_sidecar(text: &str) -> Option<Record> {
    // Tiny extractor; the sidecar is written by `store` only.
    let format = json_field(text, "format")?;
    if format != FORMAT {
        return None;
    }
    let compiler = json_field(text, "compiler")?;
    // Missing field: old sidecars were C-only.
    let backend = json_field(text, "backend").unwrap_or_else(|| "c".into());
    let root = json_field(text, "root")?;
    let exe = json_field(text, "exe");
    let mut files = Vec::new();
    let mut rest = text;
    while let Some(idx) = rest.find("\"path\"") {
        rest = &rest[idx + 6..];
        let path = json_colon_string(rest)?;
        let fp_at = rest.find("\"fp\"")?;
        let fp = json_colon_string(&rest[fp_at + 4..])?;
        files.push((path, fp));
        if let Some(end) = rest.find('}') {
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    if files.is_empty() {
        return None;
    }
    Some(Record {
        compiler,
        backend,
        root,
        exe,
        files,
    })
}

fn json_field(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let idx = text.find(&pat)?;
    json_colon_string(&text[idx + pat.len()..])
}

fn json_colon_string(s: &str) -> Option<String> {
    let s = s.trim_start();
    let s = s.strip_prefix(':')?.trim_start();
    let s = s.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_changes_with_bytes() {
        let dir = std::env::temp_dir().join(format!("sting-inc-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let a = dir.join("a.sting");
        fs::write(&a, b"fn main() -> i32 { return 1; }\n").unwrap();
        let h1 = file_fingerprint(&a).unwrap();
        fs::write(&a, b"fn main() -> i32 { return 2; }\n").unwrap();
        let h2 = file_fingerprint(&a).unwrap();
        assert_ne!(h1, h2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compiler_id_includes_running_binary() {
        let id = compiler_id();
        let exe = std::env::current_exe().unwrap();
        let fp = fast_exe_fingerprint(&exe).unwrap();
        assert!(id.contains(&fp), "compiler id {id} must include exe fp {fp}");
        assert!(id.contains(FORMAT), "{id}");
    }

    #[test]
    fn compiler_id_includes_runtime_source() {
        let id = compiler_id();
        let rt = format!("{:016x}", crate::codegen::runtime_source_hash());
        assert!(id.contains(&rt), "compiler id {id} must include runtime hash {rt}");
    }
}
