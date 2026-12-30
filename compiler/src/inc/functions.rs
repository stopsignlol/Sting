//! Opt-in Unix C object reuse. STING_FUNC_CACHE names a trusted, private
//! directory outside the source tree. Never link an object from the project
//! merely because a file with the expected name happens to exist there.
use crate::{ast::Program, codegen, link, proof::sha256_hex, OptLevel};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Unit<'a> {
    signature: String,
    body: &'a str,
    calls: BTreeSet<&'a str>,
}

// Use exact signatures supplied by the typed program. Only the emitter
// writes unindented closing braces. Reject unfamiliar syntax conservatively,
// including string literals, global state, foreign calls and runtime handles.
fn split<'a>(program: &Program, c: &'a str) -> Option<(String, BTreeMap<String, Unit<'a>>)> {
    let signatures = codegen::scalar_signatures(program);
    let mut units = BTreeMap::new();
    let helpers = codegen::c_identifiers(codegen::RT_ARITH);
    let mut offsets = BTreeMap::new();
    let mut offset = 0;
    for line in c.split_inclusive('\n') {
        if let Some(head) = line.strip_suffix(" {\n") {
            if let Some(head) = head.strip_prefix("static ") {
                offsets.insert(head, offset);
            }
        }
        offset += line.len();
    }
    for (name, sig) in &signatures {
        let Some(&start) = offsets.get(sig.as_str()) else {
            continue;
        };
        let def = &c[start + "static ".len()..];
        let body = &def[..def.find("\n}\n")? + 3];
        if body.contains(['"', '\'', '#', '\\']) {
            continue;
        }
        let mut calls = BTreeSet::new();
        let safe = codegen::c_identifiers(body).into_iter().all(|id| {
            if signatures.contains_key(id) {
                calls.insert(id);
                return true;
            }
            id.starts_with("v_")
                || id.as_bytes()[0].is_ascii_digit()
                || (id.starts_with("sting_rt_") && helpers.contains(id))
                || matches!(
                    id,
                    "if" | "else"
                        | "return"
                        | "for"
                        | "while"
                        | "do"
                        | "continue"
                        | "break"
                        | "const"
                        | "void"
                        | "int32_t"
                        | "int64_t"
                        | "uint32_t"
                        | "uint64_t"
                        | "INT32_MIN"
                        | "INT64_MIN"
                        | "INT64_C"
                        | "UINT64_C"
                        | "UINT32_C"
                )
        });
        if safe {
            units.insert(
                name.clone(),
                Unit {
                    signature: sig.clone(),
                    body,
                    calls,
                },
            );
        }
    }
    // Close over direct dependencies, including mutually recursive groups.
    loop {
        let before = units.len();
        let available: BTreeSet<_> = units.keys().cloned().collect();
        units.retain(|_, u| u.calls.iter().all(|f| available.contains(*f)));
        if units.len() == before {
            break;
        }
    }
    if units.is_empty() {
        return None;
    }
    let mut edits = Vec::new();
    for u in units.values() {
        let start = offsets[u.signature.as_str()];
        edits.push((start, start + "static ".len() + u.body.len()));
        let proto = format!("\nstatic {};\n", u.signature);
        let pos = c.find(&proto)? + 1;
        edits.push((pos, pos + "static ".len()));
    }
    edits.sort_unstable();
    let mut main = String::new();
    let mut last = 0;
    for (a, b) in edits {
        main.push_str(c.get(last..a)?);
        last = b;
    }
    main.push_str(c.get(last..)?);
    Some((main, units))
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(cache: &Path) -> Option<Scratch> {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    if !cache.is_absolute() {
        return None;
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(cache)
        .ok()?;
    let meta = fs::symlink_metadata(cache).ok()?;
    if !meta.is_dir() || meta.mode() & 0o022 != 0 {
        return None;
    }
    let dir = cache.join(format!(
        ".build-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
    let dir = Scratch(dir);
    if fs::metadata(&dir.0).ok()?.uid() != meta.uid() {
        return None;
    }
    Some(dir)
}

// Preprocess once for the whole batch, including system headers and target
// macros. A change in an unrelated body does not affect a function's key.
pub(crate) fn try_build(program: &Program, c: &str, out: &Path, opt: OptLevel) -> Option<()> {
    let cache = PathBuf::from(std::env::var_os("STING_FUNC_CACHE")?);
    let (main, units) = split(program, c)?;
    let scratch = scratch(&cache)?;
    let temp = &scratch.0;
    let cc = link::find_unix_cc().ok()?;
    let flag = opt.cc_flag();
    let mut identity =
        format!("scalar-v1\n{}\n{cc}\n{flag}\n", super::compiler_identity()).into_bytes();
    for arg in ["--version", "-dumpmachine"] {
        let info = Command::new(cc).arg(arg).output().ok()?;
        if !info.status.success() {
            return None;
        }
        identity.extend(info.stdout);
    }
    let mut source = format!(
        "#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n{}\n",
        codegen::RT_ARITH
    );
    const MARK: &str = "#pragma sting_function_boundary\n";
    for u in units.values() {
        source.push_str(MARK);
        for f in &u.calls {
            source.push_str(&units[*f].signature);
            source.push_str(";\n");
        }
        source.push_str(u.body);
    }
    let input = temp.join("units.c");
    fs::write(&input, source).ok()?;
    let pp = Command::new(cc)
        .args(["-std=c11", flag, "-E", "-P"])
        .arg(&input)
        .output()
        .ok()?;
    if !pp.status.success() {
        return None;
    }
    let mut pieces = std::str::from_utf8(&pp.stdout).ok()?.split(MARK);
    let header = pieces.next()?;
    identity.extend_from_slice(header.as_bytes());
    let prefix = sha256_hex(&identity);
    let mut objects = Vec::new();
    let mut hits = 0;
    for (idx, name) in units.keys().enumerate() {
        let body = pieces.next()?;
        if !body.contains(name) {
            return None;
        }
        let key = sha256_hex(format!("{prefix}\n{body}").as_bytes());
        let obj = cache.join(format!("{key}.o"));
        let checksum = obj.with_extension("sha256");
        let current = temp.join(format!("{idx}.o"));
        // Snapshot verified bytes for this link so concurrent publication
        // cannot change the input between verification and invocation.
        let hit = fs::read(&obj).ok().filter(|bytes| {
            !bytes.is_empty() && fs::read_to_string(&checksum).ok() == Some(sha256_hex(bytes))
        });
        if let Some(bytes) = hit {
            fs::write(&current, bytes).ok()?;
            hits += 1;
        } else {
            let unit = temp.join("unit.i");
            fs::write(&unit, format!("{header}{body}")).ok()?;
            let built = Command::new(cc)
                .args(["-std=c11", flag, "-c", "-Wall", "-Wextra", "-Werror"])
                .arg(&unit)
                .arg("-o")
                .arg(&current)
                .output()
                .ok()?;
            if !built.status.success() {
                return None;
            }
            let bytes = fs::read(&current).ok()?;
            let publish = temp.join("publish.o");
            let digest = temp.join("publish.sha256");
            fs::write(&publish, &bytes).ok()?;
            fs::write(&digest, sha256_hex(&bytes)).ok()?;
            fs::rename(publish, obj).ok()?;
            fs::rename(digest, checksum).ok()?;
        }
        objects.push(current);
    }
    if pieces.next().is_some() {
        return None;
    }
    link::compile_c_to_exe_with_objs_opt(&main, out, &objects, opt).ok()?;
    if std::env::var_os("STING_CACHE_STATS").is_some() {
        eprintln!(
            "function cache: {hits} hits, {} compiled",
            objects.len() - hits
        );
    }
    Some(())
}
