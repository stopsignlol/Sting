//! Zero-dependency offline package CLI (`sting pkg {init,check,lock,verify}`).
//!
//! Aligned with `tools/sting_pkg/sting_pkg.sting`: strict TOML-subset manifest
//! validation, safe normalized relative paths (no `..` escapes or absolute paths),
//! deterministic `sting.lock` v1 generation, and FIPS 180-4 SHA-256 verification
//! reusing `crate::proof::sha256_hex`. Zero network calls, zero shell exec.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::proof::sha256_hex;

const DEFAULT_ENTRY: &str = "src/main.sting";

/// CLI entrypoint for `sting pkg ...`.
pub fn run_cli(args: &[String]) -> i32 {
    let usage = "Usage:\n  sting pkg init [dir]\n  sting pkg check [dir]\n  sting pkg lock [dir]\n  sting pkg verify [dir]\n  sting pkg build [dir]\n  sting pkg run [dir]\n  sting pkg test [--changed] [dir]\n";
    let Some(sub) = args.first().map(String::as_str) else {
        eprint!("{usage}");
        return 1;
    };
    if matches!(sub, "-h" | "--help" | "help") {
        print!("{usage}");
        return 0;
    }
    let mut changed = false;
    let mut dir_arg: Option<&str> = None;
    for a in &args[1..] {
        if a == "--changed" && sub == "test" {
            changed = true;
        } else if dir_arg.is_none() {
            dir_arg = Some(a.as_str());
        } else {
            eprintln!("error: unexpected extra argument `{a}`");
            return 1;
        }
    }
    let dir = Path::new(dir_arg.unwrap_or("."));
    match sub {
        "build" => return build_pkg_cli(dir),
        "run" => return run_or_test_pkg_cli(dir, false, false),
        "test" => return run_or_test_pkg_cli(dir, true, changed),
        _ => {}
    }
    let res = match sub {
        "init" => init_pkg(dir).map(|_| println!("initialized {}", dir.display())),
        "check" => check_pkg(dir).map(|m| println!("ok: {} {} (edition {})", m.name, m.version, m.edition)),
        "lock" => lock_pkg(dir).map(|p| println!("locked {}", p.display())),
        "verify" => verify_pkg(dir).map(|m| println!("verified {} {}", m.name, m.version)),
        other => {
            eprintln!("error: unknown `pkg` subcommand `{other}`\n{usage}");
            return 1;
        }
    };
    match res {
        Ok(()) => 0,
        Err(msg) => {
            eprintln!("error: {msg}");
            1
        }
    }
}

fn exe_suffix() -> &'static str {
    if cfg!(windows) { ".exe" } else { "" }
}

fn build_pkg_cli(dir: &Path) -> i32 {
    let m = match check_pkg(dir) {
        Ok(m) => m,
        Err(msg) => {
            eprintln!("error: {msg}");
            return 1;
        }
    };
    let entry_path = join_rel(dir, &m.entry);
    let out_exe = dir.join(format!("{}{}", m.name, exe_suffix()));
    match crate::compile_file(&entry_path, &out_exe) {
        Ok(_) => {
            println!("built {}", out_exe.display());
            0
        }
        Err(err) => {
            err.emit();
            if out_exe.exists() {
                let _ = fs::remove_file(&out_exe);
            }
            1
        }
    }
}

fn run_or_test_pkg_cli(dir: &Path, is_test: bool, changed: bool) -> i32 {
    let m = match check_pkg(dir) {
        Ok(m) => m,
        Err(msg) => {
            eprintln!("error: {msg}");
            return 1;
        }
    };
    let entry_path = join_rel(dir, &m.entry);
    let out_exe = std::env::temp_dir().join(format!("sting-pkg-{}{}", m.name, exe_suffix()));
    let key = crate::cache_key(crate::Backend::C, crate::OptLevel::Default, false);
    if is_test && changed {
        if matches!(crate::inc::try_reuse_test_pass(&entry_path, &out_exe, &key), Ok(true)) {
            println!("cached pass: {}", m.name);
            return 0;
        }
    }
    if let Err(err) = crate::compile_file(&entry_path, &out_exe) {
        if is_test {
            crate::inc::remove_test_pass(&out_exe);
        }
        err.emit();
        if out_exe.exists() {
            let _ = fs::remove_file(&out_exe);
        }
        return 1;
    }
    let run_path = out_exe.canonicalize().unwrap_or_else(|_| out_exe.clone());
    let status = match std::process::Command::new(&run_path).status() {
        Ok(s) => s,
        Err(e) => {
            if is_test {
                crate::inc::remove_test_pass(&out_exe);
            }
            eprintln!("error: cannot run {}: {e}", out_exe.display());
            return 1;
        }
    };
    let code = status.code().unwrap_or(1);
    if is_test {
        if code == 0 {
            let files = crate::inc::recorded_files(&out_exe)
                .unwrap_or_else(|| vec![entry_path.clone()]);
            let _ = crate::inc::store_test_pass(&entry_path, &out_exe, &files, &key);
            println!("test ok: {}", m.name);
        } else {
            crate::inc::remove_test_pass(&out_exe);
            eprintln!("error: test `{}` failed with exit code {code}", m.name);
        }
    }
    code
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub edition: u32,
    pub entry: String,
    pub deps: BTreeMap<String, DepSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepSpec {
    Constraint(String),
    Path(String),
    PathVersion { path: String, version: String },
}

impl DepSpec {
    fn lock_str(&self) -> String {
        match self {
            DepSpec::Constraint(c) => c.clone(),
            DepSpec::Path(p) => format!("path:{p}"),
            DepSpec::PathVersion { path, version } => format!("path:{path}@{version}"),
        }
    }

    fn path_and_version(&self) -> Option<(&str, Option<&str>)> {
        match self {
            DepSpec::Path(p) => Some((p.as_str(), None)),
            DepSpec::PathVersion { path, version } => Some((path.as_str(), Some(version.as_str()))),
            DepSpec::Constraint(_) => None,
        }
    }
}

pub fn init_pkg(dir: &Path) -> Result<(), String> {
    let manifest_path = dir.join("sting.toml");
    if manifest_path.exists() {
        return Err(format!("refusing to overwrite existing {}", manifest_path.display()));
    }
    let src_dir = dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| format!("create {}: {e}", src_dir.display()))?;

    let raw_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("app");
    let pkg_name = sanitize_pkg_name(raw_name);
    let manifest = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"0.1.0\"\nedition = \"2025\"\nentry = \"{DEFAULT_ENTRY}\"\n"
    );
    fs::write(&manifest_path, manifest.as_bytes())
        .map_err(|e| format!("write {}: {e}", manifest_path.display()))?;

    let entry_path = dir.join(DEFAULT_ENTRY);
    if !entry_path.exists() {
        let hello = "fn main() -> i32 {\n    return 0;\n}\n";
        fs::write(&entry_path, hello.as_bytes())
            .map_err(|e| format!("write {}: {e}", entry_path.display()))?;
    }
    Ok(())
}

pub fn check_pkg(dir: &Path) -> Result<Manifest, String> {
    let (m, _, _) = resolve_graph(dir)?;
    Ok(m)
}

fn confined_path(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let canon = path.canonicalize().map_err(|e| format!("resolve {}: {e}", path.display()))?;
    if !canon.starts_with(root) {
        return Err(format!("path escapes package root: {}", path.display()));
    }
    Ok(canon)
}

fn read_metadata_file(path: &Path) -> Result<String, String> {
    use std::io::Read;
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut data = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_string(&mut data))
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    if data.len() as u64 > LIMIT {
        return Err(format!("{} exceeds 4 MiB", path.display()));
    }
    Ok(data)
}

fn resolve_graph(dir: &Path) -> Result<(Manifest, Vec<String>, BTreeMap<String, String>), String> {
    let manifest_path = dir.join("sting.toml");
    let root_canon = dir.canonicalize().map_err(|e| format!("resolve {}: {e}", dir.display()))?;
    let raw = read_metadata_file(&confined_path(&root_canon, &manifest_path)?)?;
    let m = parse_manifest(&raw)?;
    let entry_path = join_rel(dir, &m.entry);
    if !entry_path.is_file() {
        return Err(format!("missing entry file `{}`", m.entry));
    }

    confined_path(&root_canon, &entry_path)?;
    let mut visiting: Vec<(PathBuf, String)> = vec![(root_canon.clone(), m.name.clone())];
    let mut visited: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    let mut build_order: Vec<String> = Vec::new();
    let mut extra_files: BTreeMap<String, String> = BTreeMap::new();
    let mut has_dir_dep = false;

    fn walk(
        cur_dir: &Path,
        cur_m: &Manifest,
        visiting: &mut Vec<(PathBuf, String)>,
        visited: &mut std::collections::BTreeSet<PathBuf>,
        build_order: &mut Vec<String>,
        extra_files: &mut BTreeMap<String, String>,
        has_dir_dep: &mut bool,
    ) -> Result<(), String> {
        if visiting.len() > 64 {
            return Err("dependency graph exceeds 64 levels".into());
        }
        let root = visiting[0].0.clone();
        for (dep_name, spec) in &cur_m.deps {
            let Some((rel, ver_req)) = spec.path_and_version() else {
                continue;
            };
            let p = join_rel(cur_dir, rel);
            if p.is_dir() {
                let child_manifest = p.join("sting.toml");
                if !child_manifest.is_file() {
                    return Err(format!(
                        "path dependency `{dep_name}` directory `{rel}` is missing `sting.toml`"
                    ));
                }
                *has_dir_dep = true;
                let canon = confined_path(&root, &p)?;
                if let Some(pos) = visiting.iter().position(|(vp, _)| vp == &canon) {
                    let mut chain: Vec<&str> = visiting[pos..].iter().map(|(_, n)| n.as_str()).collect();
                    chain.push(dep_name.as_str());
                    return Err(format!("dependency cycle detected: {}", chain.join(" -> ")));
                }
                let c_raw = read_metadata_file(&confined_path(&root, &child_manifest)?)?;
                let cm = parse_manifest(&c_raw)?;
                if let Some(req) = ver_req {
                    if !semver_matches(&cm.version, req)? {
                        return Err(format!(
                            "version mismatch for path dependency `{dep_name}`: requires `{req}`, found `{}`",
                            cm.version
                        ));
                    }
                }
                let c_entry = join_rel(&p, &cm.entry);
                if !c_entry.is_file() {
                    return Err(format!(
                        "path dependency `{dep_name}` missing entry file `{}`",
                        cm.entry
                    ));
                }
                confined_path(&root, &c_entry)?;
                extra_files.insert(format!("dep-pkg:{}", cm.name), sha256_hex(c_raw.as_bytes()));
                if !visited.contains(&canon) {
                    visiting.push((canon.clone(), cm.name.clone()));
                    walk(&p, &cm, visiting, visited, build_order, extra_files, has_dir_dep)?;
                    visiting.pop();
                    visited.insert(canon);
                    build_order.push(cm.name.clone());
                }
            } else if !p.is_file() {
                return Err(format!("path dependency `{dep_name}` target `{rel}` does not exist"));
            } else {
                confined_path(&root, &p)?;
            }
        }
        Ok(())
    }

    walk(
        dir,
        &m,
        &mut visiting,
        &mut visited,
        &mut build_order,
        &mut extra_files,
        &mut has_dir_dep,
    )?;
    if has_dir_dep {
        build_order.push(m.name.clone());
    } else {
        extra_files.clear();
    }
    Ok((m, build_order, extra_files))
}

pub fn lock_pkg(dir: &Path) -> Result<PathBuf, String> {
    let (m, lock_text) = compute_lock(dir)?;
    let _ = m;
    let lock_path = dir.join("sting.lock");
    if lock_path.is_symlink() {
        return Err("sting.lock must not be a symlink".into());
    }
    fs::write(&lock_path, lock_text.as_bytes())
        .map_err(|e| format!("write {}: {e}", lock_path.display()))?;
    Ok(lock_path)
}

pub fn verify_pkg(dir: &Path) -> Result<Manifest, String> {
    let (m, expected) = compute_lock(dir)?;
    let lock_path = dir.join("sting.lock");
    if lock_path.is_symlink() {
        return Err("sting.lock must not be a symlink".into());
    }
    let raw = read_metadata_file(&lock_path)?;
    let normalized = raw.replace("\r\n", "\n");
    validate_lock_syntax(&normalized)?;
    if normalized != expected {
        return Err(first_lock_diff(&expected, &normalized));
    }
    Ok(m)
}

fn compute_lock(dir: &Path) -> Result<(Manifest, String), String> {
    let (m, build_order, extra_files) = resolve_graph(dir)?;
    let manifest_bytes = fs::read(dir.join("sting.toml"))
        .map_err(|e| format!("read sting.toml: {e}"))?;
    let entry_bytes = fs::read(join_rel(dir, &m.entry))
        .map_err(|e| format!("read {}: {e}", m.entry))?;

    let mut files: BTreeMap<String, String> = BTreeMap::new();
    files.insert("manifest:sting.toml".into(), sha256_hex(&manifest_bytes));
    files.insert(format!("entry:{}", m.entry), sha256_hex(&entry_bytes));
    for (k, v) in extra_files {
        files.insert(k, v);
    }

    let mut deps: BTreeMap<String, String> = BTreeMap::new();
    for (dep_name, spec) in &m.deps {
        deps.insert(dep_name.clone(), spec.lock_str());
        match spec {
            DepSpec::Constraint(c) => {
                let d = format!("{dep_name}={c}");
                files.insert(format!("dep:{dep_name}"), sha256_hex(d.as_bytes()));
            }
            DepSpec::Path(rel) | DepSpec::PathVersion { path: rel, .. } => {
                let p = join_rel(dir, rel);
                let target = if p.is_dir() { p.join("sting.toml") } else { p };
                let bytes = fs::read(&target)
                    .map_err(|e| format!("read dep `{dep_name}` ({rel}): {e}"))?;
                files.insert(format!("dep-path:{dep_name}:{rel}"), sha256_hex(&bytes));
            }
        }
    }

    let mut out = String::new();
    out.push_str("version = 1\n");
    out.push_str(&format!("package = \"{}\"\n", m.name));
    out.push_str(&format!("pkg_version = \"{}\"\n", m.version));
    out.push_str(&format!("edition = \"{}\"\n", m.edition));
    if !build_order.is_empty() {
        let list = build_order
            .iter()
            .map(|s| format!("\"{s}\""))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("build_order = [{list}]\n"));
    }
    out.push('\n');
    out.push_str("[deps]\n");
    for (k, v) in &deps {
        out.push_str(&format!("{k} = \"{v}\"\n"));
    }
    out.push_str("\n[files]\n");
    for (k, v) in &files {
        out.push_str(&format!("{k} = \"{v}\"\n"));
    }
    Ok((m, out))
}

fn validate_lock_syntax(text: &str) -> Result<(), String> {
    if text.contains('\0') || text.contains('\r') {
        return Err("lockfile contains invalid control characters".into());
    }
    let mut section = "";
    let mut saw_version = false;
    for (idx, raw_line) in text.lines().enumerate() {
        let ln = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') {
                return Err(format!("sting.lock:{ln}: unclosed section header"));
            }
            let s = &line[1..line.len() - 1];
            match s {
                "deps" | "files" => section = s,
                _ => return Err(format!("sting.lock:{ln}: unknown section `[{s}]`")),
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("sting.lock:{ln}: expected `key = value`"));
        };
        let key = k.trim();
        let val = v.trim();
        if section.is_empty() {
            if key == "version" {
                if val != "1" {
                    return Err(format!("sting.lock:{ln}: unsupported lockfile version `{val}`"));
                }
                saw_version = true;
            }
        } else if section == "files" {
            let hex = parse_toml_string(val)
                .map_err(|e| format!("sting.lock:{ln}: {e}"))?;
            if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("sting.lock:{ln}: invalid SHA-256 digest for `{key}`"));
            }
        }
    }
    if !saw_version {
        return Err("sting.lock: missing `version = 1`".into());
    }
    Ok(())
}

fn first_lock_diff(expected: &str, actual: &str) -> String {
    let el: Vec<&str> = expected.lines().collect();
    let al: Vec<&str> = actual.lines().collect();
    let n = el.len().max(al.len());
    for i in 0..n {
        match (el.get(i), al.get(i)) {
            (Some(e), Some(a)) if e != a => {
                return format!(
                    "lockfile verification failed at line {}: expected `{e}`, found `{a}`",
                    i + 1
                );
            }
            (Some(e), None) => {
                return format!("lockfile verification failed: missing entry `{e}`");
            }
            (None, Some(a)) => {
                return format!("lockfile verification failed: unexpected entry `{a}`");
            }
            _ => {}
        }
    }
    "lockfile verification failed: contents differ".into()
}

pub fn parse_manifest(raw: &str) -> Result<Manifest, String> {
    if raw.is_empty() {
        return Err("manifest `sting.toml` is empty".into());
    }
    let text = raw.replace("\r\n", "\n");
    for b in text.bytes() {
        if b == 0 || b == b'\r' || (b < 0x20 && b != b'\n' && b != b'\t') {
            return Err("manifest contains invalid control character".into());
        }
    }

    let mut section = "";
    let mut saw_package = false;
    let mut saw_deps = false;
    let mut pkg_map: BTreeMap<String, String> = BTreeMap::new();
    let mut deps_map: BTreeMap<String, DepSpec> = BTreeMap::new();

    for (idx, raw_line) in text.lines().enumerate() {
        let ln = idx + 1;
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') {
                return Err(format!("sting.toml:{ln}: unclosed section header"));
            }
            let name = line[1..line.len() - 1].trim();
            match name {
                "package" => {
                    if saw_package {
                        return Err(format!("sting.toml:{ln}: duplicate `[package]` section"));
                    }
                    saw_package = true;
                    section = "package";
                }
                "dependencies" => {
                    if saw_deps {
                        return Err(format!("sting.toml:{ln}: duplicate `[dependencies]` section"));
                    }
                    saw_deps = true;
                    section = "dependencies";
                }
                other => return Err(format!("sting.toml:{ln}: unknown section `[{other}]`")),
            }
            continue;
        }
        if section.is_empty() {
            return Err(format!("sting.toml:{ln}: key outside section"));
        }
        let Some((k_raw, v_raw)) = line.split_once('=') else {
            return Err(format!("sting.toml:{ln}: expected `key = value`"));
        };
        let key = k_raw.trim();
        let val = v_raw.trim();
        if key.is_empty() {
            return Err(format!("sting.toml:{ln}: empty key"));
        }

        if section == "package" {
            if pkg_map.contains_key(key) {
                return Err(format!("sting.toml:{ln}: duplicate key `{key}` in `[package]`"));
            }
            let s = parse_toml_string(val).map_err(|e| format!("sting.toml:{ln}: {e}"))?;
            pkg_map.insert(key.to_string(), s);
        } else {
            validate_pkg_name(key).map_err(|e| format!("sting.toml:{ln}: {e}"))?;
            if deps_map.contains_key(key) {
                return Err(format!(
                    "sting.toml:{ln}: duplicate dependency `{key}`"
                ));
            }
            let spec = if val.starts_with('{') {
                parse_path_dep_table(val).map_err(|e| format!("sting.toml:{ln}: {e}"))?
            } else {
                let s = parse_toml_string(val).map_err(|e| format!("sting.toml:{ln}: {e}"))?;
                if let Some(p) = s.strip_prefix("path:") {
                    let norm = validate_safe_rel_path(p)
                        .map_err(|e| format!("sting.toml:{ln}: {e}"))?;
                    DepSpec::Path(norm)
                } else {
                    validate_constraint(&s).map_err(|e| format!("sting.toml:{ln}: {e}"))?;
                    DepSpec::Constraint(s)
                }
            };
            deps_map.insert(key.to_string(), spec);
        }
    }

    if !saw_package {
        return Err("sting.toml: missing `[package]` section".into());
    }
    for k in pkg_map.keys() {
        if !matches!(k.as_str(), "name" | "version" | "edition" | "entry") {
            return Err(format!("sting.toml: unknown `[package]` field `{k}`"));
        }
    }

    let name = pkg_map
        .get("name")
        .ok_or_else(|| "sting.toml: missing `[package].name`".to_string())?
        .clone();
    validate_pkg_name(&name)?;

    let version = pkg_map
        .get("version")
        .ok_or_else(|| "sting.toml: missing `[package].version`".to_string())?
        .clone();
    validate_semver(&version)?;

    let edition_s = pkg_map
        .get("edition")
        .ok_or_else(|| "sting.toml: missing `[package].edition`".to_string())?;
    let edition = edition_s
        .parse::<u32>()
        .map_err(|_| format!("invalid edition `{edition_s}`; expected 2024..=2030"))?;
    if !(2024..=2030).contains(&edition) {
        return Err(format!("unsupported edition `{edition}`; expected 2024..=2030"));
    }

    let entry = match pkg_map.get("entry") {
        Some(e) => validate_entry_path(e)?,
        None => DEFAULT_ENTRY.to_string(),
    };

    Ok(Manifest {
        name,
        version,
        edition,
        entry,
        deps: deps_map,
    })
}

fn parse_path_dep_table(val: &str) -> Result<DepSpec, String> {
    if !val.ends_with('}') {
        return Err("unclosed inline table".into());
    }
    let inner = val[1..val.len() - 1].trim();
    let mut path_opt: Option<String> = None;
    let mut ver_opt: Option<String> = None;
    for part in inner.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let Some((k, v)) = p.split_once('=') else {
            return Err("expected `{ path = \"...\" }`".into());
        };
        match k.trim() {
            "path" => {
                if path_opt.is_some() {
                    return Err("duplicate `path` field in dependency table".into());
                }
                let s = parse_toml_string(v.trim())?;
                path_opt = Some(validate_safe_rel_path(&s)?);
            }
            "version" => {
                if ver_opt.is_some() {
                    return Err("duplicate `version` field in dependency table".into());
                }
                let s = parse_toml_string(v.trim())?;
                validate_constraint(&s)?;
                ver_opt = Some(s);
            }
            other => {
                return Err(format!("unsupported dependency table field `{other}`"));
            }
        }
    }
    let path = path_opt.ok_or_else(|| "dependency table missing `path` field".to_string())?;
    Ok(match ver_opt {
        Some(version) => DepSpec::PathVersion { path, version },
        None => DepSpec::Path(path),
    })
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut esc = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'#' {
            return &line[..i];
        }
    }
    line
}

fn parse_toml_string(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' {
        return Err("expected quoted string".into());
    }
    let mut out = String::new();
    let mut i = 1;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            if i + 1 != bytes.len() {
                return Err("trailing characters after string".into());
            }
            return Ok(out);
        }
        if b == b'\\' {
            i += 1;
            let Some(&esc) = bytes.get(i) else {
                return Err("unterminated escape".into());
            };
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'n' => out.push('\n'),
                b't' => out.push('\t'),
                _ => return Err(format!("invalid escape `\\{}`", esc as char)),
            }
            i += 1;
        } else if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else {
            let rest = &s[i..];
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    Err("unterminated string".into())
}

fn sanitize_pkg_name(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        let lc = c.to_ascii_lowercase();
        if lc.is_ascii_lowercase() || lc.is_ascii_digit() || lc == '-' || lc == '_' {
            if out.is_empty() && (lc == '-' || lc == '_') {
                continue;
            }
            out.push(lc);
        }
    }
    if out.is_empty() {
        "app".into()
    } else if out.len() > 64 {
        out[..64].to_string()
    } else {
        out
    }
}

fn validate_pkg_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 {
        return Err(format!("invalid package name `{name}`"));
    }
    let bytes = name.as_bytes();
    if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
        return Err(format!("package name `{name}` must start with [a-z0-9]"));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
    {
        return Err(format!(
            "package name `{name}` must contain only [a-z0-9_-]"
        ));
    }
    Ok(())
}

fn parse_semver(v: &str) -> Result<(u32, u32, u32), String> {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() != 3 {
        return Err(format!("invalid semver `{v}`; expected MAJOR.MINOR.PATCH"));
    }
    let mut nums = [0u32; 3];
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("invalid semver `{v}`"));
        }
        if p.len() > 1 && p.starts_with('0') {
            return Err(format!("invalid semver `{v}`; leading zero not allowed"));
        }
        nums[i] = p
            .parse::<u32>()
            .map_err(|_| format!("invalid semver `{v}`; component overflow"))?;
    }
    Ok((nums[0], nums[1], nums[2]))
}

fn validate_semver(v: &str) -> Result<(), String> {
    parse_semver(v).map(|_| ())
}

fn semver_matches(version: &str, constraint: &str) -> Result<bool, String> {
    let v = parse_semver(version)?;
    if let Some(r) = constraint.strip_prefix(">=") {
        Ok(v >= parse_semver(r)?)
    } else if let Some(r) = constraint.strip_prefix('<') {
        Ok(v < parse_semver(r)?)
    } else if let Some(r) = constraint.strip_prefix('=') {
        Ok(v == parse_semver(r)?)
    } else if let Some(r) = constraint.strip_prefix('~') {
        let req = parse_semver(r)?;
        Ok(v.0 == req.0 && v.1 == req.1 && v.2 >= req.2)
    } else if let Some(r) = constraint.strip_prefix('^') {
        let req = parse_semver(r)?;
        if req.0 > 0 {
            Ok(v.0 == req.0 && v >= req)
        } else if req.1 > 0 {
            Ok(v.0 == 0 && v.1 == req.1 && v >= req)
        } else {
            Ok(v == req)
        }
    } else {
        Ok(v == parse_semver(constraint)?)
    }
}

fn validate_constraint(c: &str) -> Result<(), String> {
    let ver = if let Some(r) = c.strip_prefix(">=") {
        r
    } else if let Some(r) = c.strip_prefix('^') {
        r
    } else if let Some(r) = c.strip_prefix('~') {
        r
    } else if let Some(r) = c.strip_prefix('<') {
        r
    } else if let Some(r) = c.strip_prefix('=') {
        r
    } else {
        c
    };
    validate_semver(ver).map_err(|_| format!("invalid version constraint `{c}`"))
}

fn validate_safe_rel_path(p: &str) -> Result<String, String> {
    if p.is_empty() {
        return Err("path must not be empty".into());
    }
    if p.bytes().any(|b| b == 0 || b < 0x20 || b == b'\\') {
        return Err(format!("unsafe path `{p}`"));
    }
    if p.starts_with('/') {
        return Err(format!("absolute path `{p}` is not allowed"));
    }
    let bytes = p.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!("drive-qualified path `{p}` is not allowed"));
    }
    let mut segs = Vec::new();
    for seg in p.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(format!("parent traversal `..` in path `{p}` is not allowed"));
        }
        // PathBuf::push resets the prefix on Windows even for a drive
        // qualifier hidden in a later component, e.g. src/C:/main.sting.
        if seg.contains(':') || seg.ends_with([' ', '.']) || seg.contains('"') {
            return Err(format!("unsafe path component in `{p}`"));
        }
        segs.push(seg);
    }
    if segs.is_empty() {
        return Err(format!("invalid path `{p}`"));
    }
    Ok(segs.join("/"))
}

fn validate_entry_path(p: &str) -> Result<String, String> {
    let norm = validate_safe_rel_path(p)?;
    if !norm.ends_with(".sting") {
        return Err(format!("entry path `{p}` must end with `.sting`"));
    }
    Ok(norm)
}

fn join_rel(dir: &Path, rel: &str) -> PathBuf {
    let mut out = dir.to_path_buf();
    for seg in rel.split('/') {
        out.push(seg);
    }
    out
}
