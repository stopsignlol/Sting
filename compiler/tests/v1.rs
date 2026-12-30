use sting::check_source;
#[test]
fn bool_comparisons() {
    for op in ["==","!=","<","<=",">",">="] {
        let src = format!("fn f(x:i32)->bool {{ x {op} 0 }} fn main()->i32 {{ f(1) as i32 }}");
        check_source("bool.sting",&src).unwrap();
        assert!(check_source("bool.sting",&src.replace("->bool","->i32")).is_err());
    }
}
#[test]
fn protect_comments() {
    let file=std::env::temp_dir().join(format!("comment-{}.sting",std::process::id()));
    for text in ["// hello\nfn main()->i32{0}", "fn main()->i32{/* hello */0}"] {
        std::fs::write(&file,text).unwrap();
        assert!(sting::fmt::format_file(&file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(),text);
        sting::fmt::format_file_with_options(&file,true).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("hello"));
    }
    std::fs::remove_file(file).unwrap();
}

#[test]
fn literal_match_loop_and_interpolation() {
    let src = r#"type N = i32;
fn run(x: N) -> String needs() {
    let n: i64 = 42;
    let u: u64 = 9;
    let s = "ok";
    let owned = String::from("abc");
    loop { if x > 0 { break; } return String::from("bad"); }
    return f"{{{x}:{n}:{u}:{s}:{owned}}}";
}
fn main() -> i32 {
    let msg = run(7);
    let s = msg.as_str();
    let ok = match s { "{7:42:9:ok:abc}" => str_contains(s,"abc"), _ => false };
    return match ok { true => 0, false => 1 };
}"#;
    let d=std::env::temp_dir().join(format!("v1-{}",std::process::id()));
    std::fs::create_dir(&d).unwrap();
    let exe=d.join("run.exe");
    let c=sting::codegen::emit_c(&check_source("literal.sting",src).unwrap());
    sting::link::compile_c_to_exe(&c,&exe).unwrap();
    assert!(std::process::Command::new(exe).status().unwrap().success());
    std::fs::remove_dir_all(d).unwrap();
    for bad in ["match true {true => 1}", "match \"ok\" {\"ok\" => 1}", "match false {1 => 2, _ => 0}", "f\"{x\""] {
        assert!(check_source("bad.sting",&format!("fn main()->i32 {{ let a = {bad}; 0 }}")).is_err());
    }
}

#[test]
fn standard_modules_from_an_unrelated_directory() {
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stdlib").canonicalize().unwrap();
    let d=std::env::temp_dir().join(format!("std-{}",std::process::id()));
    std::fs::create_dir(&d).unwrap();
    let mut src=String::new();
    for entry in std::fs::read_dir(&root).unwrap() {
        let p=entry.unwrap().path();
        let stem=p.file_stem().unwrap().to_str().unwrap();
        if p.extension().is_some_and(|x|x=="sting") && !stem.ends_with("_test") {
            src.push_str(&format!("mod std::{stem};\n"));
        }
    }
    for code in [src+"fn main()->i32 { std::hex::err_invalid_char() - 1 }",
                 "use std::hex::err_invalid_char; fn main()->i32 {err_invalid_char()-1}".into()] {
        std::fs::write(d.join("main.sting"),code).unwrap();
        assert!(std::process::Command::new(env!("CARGO_BIN_EXE_sting")).current_dir(&d)
            .env("STING_STD_PATH",&root).args(["check","main.sting"]).status().unwrap().success());
    }
    std::fs::remove_dir_all(d).unwrap();
}
