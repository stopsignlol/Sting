use sting::{check_source, codegen, fmt};

#[test]
fn c_repr_is_explicit_and_checked() {
    for src in [
        "#[repr(C, align(3))] struct S { a: i32 }",
        "#[repr(C, align(32))] struct S { a: i32 }",
        "#[repr(C)] struct S { v: String }",
        "#[repr(C)] struct S<T> { v: T }",
        "#[repr(C)] struct Empty {}",
        "#[repr(C)] fn extra() {}",
        "#[repr(C, packed)] struct S { a: i32 }",
        "#[unknown] struct S { a: i32 }",
    ] {
        assert!(
            check_source("bad.sting", &format!("{src} fn main() -> i32 {{0}}")).is_err(),
            "{src}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn c_layout_and_calling_convention() {
    let src = r#"
#[repr(C, align(1))]
copy struct Natural { a: i32 }
#[repr(C, align(16))]
copy struct Pair { a: i32, b: i64 }
#[repr(C)]
copy struct Outer { tag: i32, pair: Pair }
extern "C" fn transform(x: Outer) -> Outer;
fn main() -> i32 {
    assert(alignof::<Natural>() == 4);
    assert(sizeof::<Pair>() == 16);
    assert(alignof::<Pair>() == 16);
    assert(sizeof::<Outer>() == 32);
    let v = transform(Outer { tag: 7, pair: Pair { a: 9, b: 12 } });
    assert(v.pair.b == 28);
    return 0;
}
"#;
    let formatted = fmt::format_source("ffi.sting", src, None).unwrap();
    assert!(formatted.contains("#[repr(C, align(16))]"));
    let c = codegen::emit_c(&check_source("ffi.sting", &formatted).unwrap());
    let dir = std::env::temp_dir().join(format!("sting-layout-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("app.c"), c).unwrap();
    std::fs::write(
        dir.join("abi.c"),
        r#"#include <stdint.h>
typedef struct { _Alignas(16) int32_t a; int64_t b; } Pair;
typedef struct { int32_t tag; Pair pair; } Outer;
Outer transform(Outer x) { x.pair.b += x.tag + x.pair.a; return x; }
"#,
    )
    .unwrap();
    assert!(std::process::Command::new("gcc")
        .current_dir(&dir)
        .args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "app.c", "abi.c", "-o", "app"])
        .status()
        .unwrap()
        .success());
    assert!(std::process::Command::new(dir.join("app"))
        .status()
        .unwrap()
        .success());
    std::fs::remove_dir_all(dir).unwrap();
}
