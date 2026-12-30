//! Zero-dependency Markdown API reference generator (`sting doc`).
//!
//! Parses a Sting source file (and inline modules) and emits deterministic
//! Markdown documenting structs, enums, traits, inherent impls, functions,
//! and module declarations. Rejects unparseable input with a diagnostic.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::ast::{
    Function, ImplDef, Item, ModDef, Param, StructDef, TraitDef, TypeKind, VariantPayload,
};
use crate::diag::CompileError;

/// CLI entrypoint for `sting doc <input.sting> [-o <out.md>]`.
pub fn run_cli(args: &[String]) -> i32 {
    let usage = "Usage:\n  sting doc <input.sting> [-o <out.md>]\n";
    let mut input: Option<&str> = None;
    let mut output: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print!("{usage}");
                return 0;
            }
            "-o" => {
                let Some(p) = args.get(i + 1) else {
                    eprintln!("error: `-o` requires an output path");
                    return 1;
                };
                output = Some(p.as_str());
                i += 2;
            }
            other if other.starts_with('-') => {
                eprintln!("error: unknown flag `{other}`\n{usage}");
                return 1;
            }
            other => {
                if input.is_some() {
                    eprintln!("error: unexpected extra argument `{other}`");
                    return 1;
                }
                input = Some(other);
                i += 1;
            }
        }
    }
    let Some(input) = input else {
        eprint!("{usage}");
        return 1;
    };
    let in_path = Path::new(input);
    let src = match fs::read_to_string(in_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {}: {e}", in_path.display());
            return 1;
        }
    };
    let md = match generate_markdown(input, &src, in_path.parent()) {
        Ok(m) => m,
        Err(err) => {
            err.emit();
            return 1;
        }
    };
    if let Some(out) = output {
        if let Err(e) = fs::write(out, md.as_bytes()) {
            eprintln!("error: {out}: {e}");
            return 1;
        }
    } else {
        print!("{md}");
    }
    0
}

/// Parse `src` and render a Markdown API reference (parse-only, no type-check).
pub fn generate_markdown(
    file: &str,
    src: &str,
    dir: Option<&Path>,
) -> Result<String, CompileError> {
    let (_, prog) = crate::parse_source_in(file, src, dir)?;
    let title = Path::new(file)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(file);
    let mut out = String::new();
    let _ = writeln!(out, "# `{title}`\n");
    render_items(&prog.items, 2, &mut out);
    Ok(out)
}

fn render_items(items: &[Item], level: usize, out: &mut String) {
    let h = "#".repeat(level.min(6));
    for item in items {
        match item {
            Item::Struct(s) => render_struct(s, &h, out),
            Item::Enum(e) => {
                let vis = if e.vis_pub { "pub " } else { "" };
                let _ = writeln!(out, "{h} `{vis}enum {}`\n", e.name);
                for v in &e.variants {
                    match &v.payload {
                        VariantPayload::Unit => {
                            let _ = writeln!(out, "- `{}`", v.name);
                        }
                        VariantPayload::Tuple(ts) => {
                            let ps = ts
                                .iter()
                                .map(|t| fmt_type(&t.kind))
                                .collect::<Vec<_>>()
                                .join(", ");
                            let _ = writeln!(out, "- `{}({ps})`", v.name);
                        }
                        VariantPayload::Struct(fs) => {
                            let ps = fs
                                .iter()
                                .map(|f| format!("{}: {}", f.name, fmt_type(&f.ty.kind)))
                                .collect::<Vec<_>>()
                                .join(", ");
                            let _ = writeln!(out, "- `{} {{ {ps} }}`", v.name);
                        }
                    }
                }
                out.push('\n');
            }
            Item::Trait(t) => render_trait(t, &h, out),
            Item::Impl(im) => render_impl(im, &h, out),
            Item::Fn(f) => {
                let _ = writeln!(out, "{h} `{}`\n", fmt_fn_sig(f));
            }
            Item::Mod(m) => render_mod(m, level, out),
            Item::Const(c) => {
                let vis = if c.vis_pub { "pub " } else { "" };
                let _ = writeln!(out, "{h} `{vis}const {}: {}`\n", c.name, fmt_type(&c.ty.kind));
            }
            Item::Use(_) => {}
        }
    }
}

fn render_struct(s: &StructDef, h: &str, out: &mut String) {
    let vis = if s.vis_pub { "pub " } else { "" };
    let copy = if s.is_copy { "copy " } else { "" };
    let tps = fmt_type_params(&s.type_params);
    let _ = writeln!(out, "{h} `{vis}{copy}struct {}{tps}`\n", s.name);
    for f in &s.fields {
        let _ = writeln!(out, "- `{}: {}`", f.name, fmt_type(&f.ty.kind));
    }
    if !s.fields.is_empty() {
        out.push('\n');
    }
}

fn render_trait(t: &TraitDef, h: &str, out: &mut String) {
    let vis = if t.vis_pub { "pub " } else { "" };
    let _ = writeln!(out, "{h} `{vis}trait {}`\n", t.name);
    for m in &t.methods {
        let ps = m
            .params
            .iter()
            .map(|p| {
                if p.name == "self" {
                    match &p.ty.kind {
                        TypeKind::Ref { mutable: true, .. } => "&mut self".to_string(),
                        TypeKind::Ref { mutable: false, .. } => "&self".to_string(),
                        _ => "self".to_string(),
                    }
                } else {
                    format!("{}: {}", p.name, fmt_type(&p.ty.kind))
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let ret = fmt_type(&m.ret.kind);
        let _ = writeln!(out, "- `fn {}({ps}) -> {ret}`", m.name);
    }
    out.push('\n');
}

fn render_impl(im: &ImplDef, h: &str, out: &mut String) {
    let target = fmt_type(&im.for_ty.kind);
    if im.trait_name.is_empty() {
        let _ = writeln!(out, "{h} `impl {target}`\n");
    } else {
        let _ = writeln!(out, "{h} `impl {} for {target}`\n", im.trait_name);
    }
    for m in &im.methods {
        let _ = writeln!(out, "- `{}`", fmt_fn_sig(m));
    }
    if !im.methods.is_empty() {
        out.push('\n');
    }
}

fn render_mod(m: &ModDef, level: usize, out: &mut String) {
    let h = "#".repeat(level.min(6));
    let vis = if m.vis_pub { "pub " } else { "" };
    let _ = writeln!(out, "{h} `{vis}mod {}`\n", m.name);
    if m.file.is_none() && !m.items.is_empty() {
        render_items(&m.items, level + 1, out);
    }
}

fn fmt_fn_sig(f: &Function) -> String {
    let vis = if f.vis_pub { "pub " } else { "" };
    let ext = if f.extern_c { "extern \"C\" " } else { "" };
    let tps = fmt_type_params(&f.type_params);
    let ps = f
        .params
        .iter()
        .map(fmt_param)
        .collect::<Vec<_>>()
        .join(", ");
    let ret = fmt_type(&f.ret.kind);
    let needs = match &f.needs {
        Some(caps) => {
            let list = caps.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(", ");
            format!(" needs({list})")
        }
        None => String::new(),
    };
    format!("{vis}{ext}fn {}{tps}({ps}) -> {ret}{needs}", f.name)
}

fn fmt_param(p: &Param) -> String {
    if p.name == "self" {
        match &p.ty.kind {
            TypeKind::Ref { mutable: true, .. } => "&mut self".into(),
            TypeKind::Ref { mutable: false, .. } => "&self".into(),
            _ => "self".into(),
        }
    } else {
        let m = if p.mutable { "mut " } else { "" };
        format!("{m}{}: {}", p.name, fmt_type(&p.ty.kind))
    }
}

fn fmt_type_params(tps: &[String]) -> String {
    if tps.is_empty() {
        String::new()
    } else {
        format!("<{}>", tps.join(", "))
    }
}

fn fmt_type(tk: &TypeKind) -> String {
    match tk {
        TypeKind::I32 => "i32".into(),
        TypeKind::I64 => "i64".into(),
        TypeKind::U32 => "u32".into(),
        TypeKind::U64 => "u64".into(),
        TypeKind::F64 => "f64".into(),
        TypeKind::Bool => "bool".into(),
        TypeKind::Str => "str".into(),
        TypeKind::Buf => "Buf".into(),
        TypeKind::Tuple(elems) => {
            let ps = elems.iter().map(fmt_type).collect::<Vec<_>>().join(", ");
            format!("({ps})")
        }
        TypeKind::Unit => "()".into(),
        TypeKind::Infer => "_".into(),
        TypeKind::SelfType => "Self".into(),
        TypeKind::Named(p) => p.join(),
        TypeKind::App { path, args } => {
            let as_ = args.iter().map(fmt_type).collect::<Vec<_>>().join(", ");
            format!("{}<{as_}>", path.join())
        }
        TypeKind::Ref { inner, mutable } => {
            if *mutable {
                format!("&mut {}", fmt_type(inner))
            } else {
                format!("&{}", fmt_type(inner))
            }
        }
        TypeKind::Array { elem, len } => format!("[{}; {len}]", fmt_type(elem)),
        TypeKind::Slice { elem } => format!("&[{}]", fmt_type(elem)),
        TypeKind::Fn { params, ret } => {
            let ps = params.iter().map(fmt_type).collect::<Vec<_>>().join(", ");
            format!("fn({ps}) -> {}", fmt_type(ret))
        }
    }
}
