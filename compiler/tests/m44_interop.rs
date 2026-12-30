//! M8 systems independence slice: C-callable Sting objects, freestanding
//! object with no host/CRT imports, and Sting calling a linked C object.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn tmp_name(kind: &str, name: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "sting-m44-{}-{}-{kind}-{name}",
        std::process::id(),
        n
    ))
}

fn tmp_dir(tag: &str) -> PathBuf {
    let d = tmp_name("dir", tag);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

struct CoffSymbol {
    name: String,
    section: i16,
    storage: u8,
}

/// Minimal COFF (Windows) / ELF64 (Unix) symbol-table reader: enough to list
/// defined external symbols and detect undefined external references.
#[cfg(windows)]
fn coff_symbols(bytes: &[u8]) -> Vec<CoffSymbol> {
    assert!(bytes.len() >= 20, "too short for a COFF header");
    let ptr_sym = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let num_sym = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let strtab = ptr_sym + num_sym * 18;
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < num_sym {
        let entry = &bytes[ptr_sym + i * 18..ptr_sym + (i + 1) * 18];
        let name = if entry[..4] == [0, 0, 0, 0] {
            let off = u32::from_le_bytes(entry[4..8].try_into().unwrap()) as usize;
            let s = &bytes[strtab + off..];
            let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
            String::from_utf8_lossy(&s[..end]).into_owned()
        } else {
            let end = entry[..8].iter().position(|&b| b == 0).unwrap_or(8);
            String::from_utf8_lossy(&entry[..end]).into_owned()
        };
        let section = i16::from_le_bytes(entry[12..14].try_into().unwrap());
        let storage = entry[16];
        let aux = entry[17] as usize;
        out.push(CoffSymbol {
            name,
            section,
            storage,
        });
        i += 1 + aux;
    }
    out
}

#[cfg(not(windows))]
fn coff_symbols(bytes: &[u8]) -> Vec<CoffSymbol> {
    assert!(bytes.len() >= 64 && &bytes[0..4] == b"\x7fELF", "expected ELF64 object");
    let e_shoff = u64::from_le_bytes(bytes[40..48].try_into().unwrap()) as usize;
    let e_shentsize = u16::from_le_bytes(bytes[58..60].try_into().unwrap()) as usize;
    let e_shnum = u16::from_le_bytes(bytes[60..62].try_into().unwrap()) as usize;
    let mut out = Vec::new();
    for s in 0..e_shnum {
        let sh = &bytes[e_shoff + s * e_shentsize..e_shoff + (s + 1) * e_shentsize];
        let sh_type = u32::from_le_bytes(sh[4..8].try_into().unwrap());
        if sh_type != 2 {
            // SHT_SYMTAB
            continue;
        }
        let sh_offset = u64::from_le_bytes(sh[24..32].try_into().unwrap()) as usize;
        let sh_size = u64::from_le_bytes(sh[32..40].try_into().unwrap()) as usize;
        let sh_link = u32::from_le_bytes(sh[40..44].try_into().unwrap()) as usize;
        let sh_entsize = u64::from_le_bytes(sh[56..64].try_into().unwrap()) as usize;
        let str_sh = &bytes[e_shoff + sh_link * e_shentsize..e_shoff + (sh_link + 1) * e_shentsize];
        let str_off = u64::from_le_bytes(str_sh[24..32].try_into().unwrap()) as usize;
        let count = sh_size / sh_entsize;
        for i in 0..count {
            let ent = &bytes[sh_offset + i * sh_entsize..sh_offset + (i + 1) * sh_entsize];
            let st_name = u32::from_le_bytes(ent[0..4].try_into().unwrap()) as usize;
            let st_info = ent[4];
            let st_shndx = u16::from_le_bytes(ent[6..8].try_into().unwrap());
            let bind = st_info >> 4; // 1 == STB_GLOBAL
            if bind != 1 {
                continue;
            }
            let raw = &bytes[str_off + st_name..];
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            let name = String::from_utf8_lossy(&raw[..end]).into_owned();
            out.push(CoffSymbol {
                name,
                section: st_shndx as i16,
                storage: 2,
            });
        }
    }
    out
}

fn undefined_externals(symbols: &[CoffSymbol]) -> Vec<&str> {
    symbols
        .iter()
        .filter(|s| s.section == 0 && s.storage == 2 && !s.name.is_empty())
        .map(|s| s.name.as_str())
        .collect()
}

fn run(exe: &Path) -> Option<i32> {
    Command::new(exe).output().expect("run exe").status.code()
}

const LIB_STING: &str = r#"pub fn add(a: i32, b: i32) -> i32 {
    return a + b;
}

pub fn gcd(a: i32, b: i32) -> i32 {
    let mut x: i32 = a;
    let mut y: i32 = b;
    while y != 0 {
        let r: i32 = x - (x / y) * y;
        x = y;
        y = r;
    }
    if x < 0 { return -x; }
    return x;
}

pub fn clamp_positive(v: i32) -> i32 {
    let mut n: i32 = v;
    if n < 0 {
        let neg: i32 = (n < 0 && n < -100) as i32;
        if neg == 1 { n = -100; }
        n = -n;
    }
    return n;
}
"#;

#[test]
fn freestanding_sting_object_has_no_host_imports_and_links_with_c_caller() {
    let dir = tmp_dir("free");
    let src = dir.join("lib.sting");
    let obj = dir.join("lib.obj");
    std::fs::write(&src, LIB_STING).unwrap();

    // No `main` is required for an object translation unit.
    let out = Command::new(sting_bin())
        .arg("obj")
        .arg("--freestanding")
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "freestanding obj failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let obj_bytes = std::fs::read(&obj).unwrap();
    let syms = coff_symbols(&obj_bytes);
    let undef = undefined_externals(&syms);
    assert!(
        undef.is_empty(),
        "freestanding object must have no undefined external references, found {undef:?}"
    );
    for want in ["sting_add", "sting_gcd", "sting_clamp_positive"] {
        assert!(
            syms.iter().any(|s| s.name == want && s.section > 0 && s.storage == 2),
            "missing defined external `{want}` in symbol table"
        );
    }
    assert!(
        !syms.iter().any(|s| s.name.contains("http_") || s.name.contains("buf_")),
        "hosted runtime leaked into freestanding object"
    );

    // C caller: calls Sting functions, checks results and returns a status.
    let caller_c = dir.join("caller.c");
    let caller_obj = dir.join("caller.obj");
    std::fs::write(
        &caller_c,
        r#"#include <stdint.h>
int32_t sting_add(int32_t a, int32_t b);
int32_t sting_gcd(int32_t a, int32_t b);
int32_t sting_clamp_positive(int32_t v);
int main(void) {
    if (sting_add(20, 22) != 42) return 1;
    if (sting_add(-10, 3) != -7) return 2;
    if (sting_gcd(84, 30) != 6) return 3;
    if (sting_gcd(17, 5) != 1) return 4;
    if (sting_clamp_positive(-250) != 100) return 5;
    if (sting_clamp_positive(7) != 7) return 6;
    return 0;
}
"#,
    )
    .unwrap();
    sting::link::compile_c_to_obj_file(
        &std::fs::read_to_string(&caller_c).unwrap(),
        &caller_obj,
    )
    .expect("compile C caller");
    let caller_bytes = std::fs::read(&caller_obj).unwrap();
    let exe = dir.join("c_calls_sting.exe");
    sting::link::link_objs_to_exe(&[&obj_bytes, &caller_bytes], &exe, false)
        .expect("link C caller with Sting object");
    assert_eq!(run(&exe), Some(0), "C caller observed wrong Sting results");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hosted_sting_object_exports_functions_and_links_with_c_caller() {
    let dir = tmp_dir("hosted");
    let src = dir.join("lib.sting");
    let obj = dir.join("lib.obj");
    std::fs::write(&src, LIB_STING).unwrap();
    let out = Command::new(sting_bin())
        .arg("obj")
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "hosted obj failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let obj_bytes = std::fs::read(&obj).unwrap();
    let syms = coff_symbols(&obj_bytes);
    assert!(syms
        .iter()
        .any(|s| s.name == "sting_add" && s.section > 0 && s.storage == 2));

    let caller_obj = dir.join("caller.obj");
    let caller_src = r#"#include <stdint.h>
int32_t sting_add(int32_t a, int32_t b);
int main(void) { return sting_add(3, 4) == 7 ? 0 : 9; }
"#;
    sting::link::compile_c_to_obj_file(caller_src, &caller_obj).expect("compile C caller");
    let caller_bytes = std::fs::read(&caller_obj).unwrap();
    let exe = dir.join("c_calls_hosted.exe");
    sting::link::link_objs_to_exe(&[&obj_bytes, &caller_bytes], &exe, true)
        .expect("link C caller with hosted Sting object");
    assert_eq!(run(&exe), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sting_calls_linked_c_object_and_cache_does_not_hide_changed_helper() {
    let dir = tmp_dir("sting-calls-c");
    let helper_c = dir.join("helper.c");
    let helper_obj = dir.join("helper.obj");
    let src = dir.join("main.sting");
    let exe = dir.join("app.exe");
    std::fs::write(
        &src,
        "extern \"C\" fn c_mul(a: i32, b: i32) -> i32;\nfn main() -> i32 { return c_mul(6, 7); }\n",
    )
    .unwrap();

    let build_and_run = |helper_body: &str| -> Option<i32> {
        std::fs::write(&helper_c, helper_body).unwrap();
        sting::link::compile_c_to_obj_file(helper_body, &helper_obj).expect("compile C helper");
        let out = Command::new(sting_bin())
            .arg("--link-obj")
            .arg(&helper_obj)
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "sting --link-obj failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("incremental: reused"),
            "linked builds must not reuse a cached exe"
        );
        run(&exe)
    };

    let first = "#include <stdint.h>\nint32_t c_mul(int32_t a, int32_t b) { return a * b; }\n";
    assert_eq!(build_and_run(first), Some(42));

    // Same Sting source bytes, changed C helper object: must relink and change.
    let second = "#include <stdint.h>\nint32_t c_mul(int32_t a, int32_t b) { return a * b + 1; }\n";
    assert_eq!(build_and_run(second), Some(43));

    // Missing helper object is a clean Sting error, no executable left behind.
    let missing = dir.join("missing.obj");
    let out = Command::new(sting_bin())
        .arg("--link-obj")
        .arg(&missing)
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(!out.status.success(), "missing helper object must fail");
    assert!(!exe.exists(), "failed link must remove/replace no exe");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn freestanding_rejects_hosted_constructs_without_writing_object() {
    let dir = tmp_dir("reject");
    let cases: [(&str, &str, &str); 5] = [
        (
            "builtin",
            "fn main() -> i32 { return http_listen(0, 64); }\n",
            "hosted builtins",
        ),
        (
            "extern",
            "extern \"C\" fn putchar(c: i32) -> i32;\nfn main() -> i32 { return putchar(65); }\n",
            "extern \"C\"",
        ),
        (
            "struct",
            "struct P { x: i32 }\nfn main() -> i32 { let p: P = P { x: 1 }; return p.x; }\n",
            "structs are not",
        ),
        (
            "contract",
            "fn f(x: i32) -> i32 requires x >= 0 { return x; }\nfn main() -> i32 { return f(1); }\n",
            "contracts are not",
        ),
        (
            "string",
            "fn main() -> i32 { let s: str = \"hi\"; return str_len(s); }\n",
            "only `i32` locals",
        ),
    ];
    for (name, src, want) in cases {
        let src_path = dir.join(format!("{name}.sting"));
        let obj = dir.join(format!("{name}.obj"));
        std::fs::write(&src_path, src).unwrap();
        let out = Command::new(sting_bin())
            .arg("obj")
            .arg("--freestanding")
            .arg(&src_path)
            .arg("-o")
            .arg(&obj)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{name} must be rejected: {err}");
        assert!(err.contains("freestanding object"), "{name}: {err}");
        assert!(err.contains(want), "{name}: expected `{want}` in:\n{err}");
        assert!(!obj.exists(), "{name}: no object on rejection");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
