use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::ast::{
    BinOp, Expr, ExprKind, Function, ImplDef, Item, MatchArm, MonoFn, Pat, PatForm, Path, Program,
    Stmt, StructDef, TraitDef, Ty, TypeKind, TypeRef, VariantPayload,
};
use crate::diag::CompileError;
use crate::span::Span;

struct FnSig {
    qual: Vec<String>,
    vis_pub: bool,
    params: Vec<Ty>,
    ret: Ty,
    span: Span,
    extern_c: bool,
    type_params: Vec<String>,
    bounds: Vec<Option<String>>,
    template: Option<Function>,
    param_names: Vec<String>,
    requires: Option<Expr>,
    ensures: Option<Expr>,
    const_body: Option<Expr>,
}

struct TraitInfo {
    qual: Vec<String>,
    vis_pub: bool,
    method_name: String,
    ret: Ty,
}

#[derive(Clone)]
struct ImplEntry {
    trait_qual: Vec<String>,
    method_name: String,
    self_ty: Ty,
    ret: Ty,
    path: Vec<String>,
}

struct StructInfo {
    qual: Vec<String>,
    vis_pub: bool,
    fields: Vec<(String, Ty, Span)>,
    type_params: Vec<String>,
    field_kinds: Vec<(String, TypeKind, Span)>,
}

#[derive(Clone)]
enum PayloadKind {
    Unit,
    Tuple(Vec<Ty>),
    Struct(Vec<(String, Ty)>),
}

#[derive(Clone)]
struct VariantInfo {
    name: String,
    discr: i32,
    payload: PayloadKind,
}

struct EnumInfo {
    variants: Vec<VariantInfo>,
    copy: bool,
}

struct Tables {
    fns: HashMap<String, FnSig>,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    mods: HashSet<String>,
    extern_c_names: HashMap<String, Span>,
    mono_fns: RefCell<Vec<MonoFn>>,
    seen_mono: RefCell<HashSet<String>>,
    mono_structs: RefCell<Vec<(Ty, Vec<(String, Ty)>)>>,
    traits: HashMap<String, TraitInfo>,
    impls: Vec<ImplEntry>,
    impl_methods: RefCell<Vec<MonoFn>>,
}

#[derive(Clone)]
struct Var {
    id: u32,
    mutable: bool,
    ty: Ty,
    moved: bool,
    moved_fields: HashSet<String>,
    scope_depth: u32,
    ref_lifetime: Option<u32>,
}

#[derive(Clone)]
struct Loan {
    target: u32,
    holder: Option<u32>,
    level: u32,
    mutable: bool,
}

#[derive(Clone)]
struct Place {
    var_id: u32,
    name: String,
    field: Option<String>,
    lifetime: u32,
}

struct ExprInfo {
    ty: Ty,
    place: Option<Place>,
    borrowed: Option<Place>,
    ref_from: Option<u32>,
}

impl ExprInfo {
    fn of(ty: Ty) -> Self {
        Self {
            ty,
            place: None,
            borrowed: None,
            ref_from: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Value,
    Read,
}

struct Cx<'a> {
    file: &'a str,
    src: &'a str,
    prefix: &'a [String],
    tables: &'a Tables,
    scopes: Vec<HashMap<String, Var>>,
    loans: Vec<Loan>,
    next_id: u32,
    temp_level: u32,
    loop_floors: Vec<u32>,
}

pub fn check(file: &str, src: &str, program: &mut Program) -> Result<(), CompileError> {
    let mut tables = Tables {
        fns: HashMap::new(),
        structs: HashMap::new(),
        enums: HashMap::new(),
        mods: HashSet::new(),
        extern_c_names: HashMap::new(),
        mono_fns: RefCell::new(Vec::new()),
        seen_mono: RefCell::new(HashSet::new()),
        mono_structs: RefCell::new(Vec::new()),
        traits: HashMap::new(),
        impls: Vec::new(),
        impl_methods: RefCell::new(Vec::new()),
    };
    register_builtins(&mut tables);
    register_names(file, src, &program.items, &[], &mut tables)?;
    fill_signatures(file, src, &program.items, &[], &mut tables)?;

    let main_key = "main".to_string();
    match tables.fns.get(&main_key) {
        None => {
            return Err(CompileError::at(
                file,
                src,
                Span::point(0),
                "missing `main`; a program must define `fn main() -> i32`",
            ));
        }
        Some(sig) if !sig.params.is_empty() => {
            return Err(CompileError::at(
                file,
                src,
                sig.span,
                "`main` must take no parameters",
            ));
        }
        Some(sig) if sig.ret != Ty::I32 => {
            return Err(CompileError::at(
                file,
                src,
                sig.span,
                "`main` must return `i32`",
            ));
        }
        Some(_) => {}
    }

    check_struct_cycles(file, src, &tables)?;
    check_items(file, src, &mut program.items, &[], &tables)?;
    program.mono_fns = tables.mono_fns.into_inner();
    program.mono_structs = tables.mono_structs.into_inner();
    program.impl_methods = tables.impl_methods.into_inner();
    Ok(())
}

fn check_struct_cycles(file: &str, src: &str, tables: &Tables) -> Result<(), CompileError> {
    for info in tables.structs.values() {
        for (fname, fty, fspan) in &info.fields {
            if type_contains_struct(fty, &info.qual, tables, &mut HashSet::new()) {
                return Err(CompileError::at(
                    file,
                    src,
                    *fspan,
                    format!(
                        "recursive field `{fname}` on struct `{}` without indirection",
                        info.qual.join("::")
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn type_contains_struct(
    ty: &Ty,
    target: &[String],
    tables: &Tables,
    walking: &mut HashSet<String>,
) -> bool {
    match ty {
        Ty::Inst { path, args } if path == target => true,
        Ty::Inst { args, .. } => args
            .iter()
            .any(|a| type_contains_struct(a, target, tables, walking)),
        Ty::Struct(q) if q == target => true,
        Ty::Struct(q) => {
            let k = key(q);
            if !walking.insert(k.clone()) {
                return false;
            }
            match tables.structs.get(&k) {
                Some(info) => info
                    .fields
                    .iter()
                    .any(|(_, t, _)| type_contains_struct(t, target, tables, walking)),
                None => false,
            }
        }
        Ty::Array { elem, .. } | Ty::Slice { elem } => {
            type_contains_struct(elem, target, tables, walking)
        }
        Ty::I32 | Ty::Enum { .. } | Ty::Ref { .. } | Ty::Str => false,
    }
}

fn ty_contains_ref(ty: &Ty) -> bool {
    match ty {
        Ty::Ref { .. } => true,
        Ty::Array { elem, .. } | Ty::Slice { elem } => ty_contains_ref(elem),
        Ty::Struct(_) | Ty::Enum { .. } | Ty::I32 | Ty::Inst { .. } | Ty::Str => false,
    }
}

fn key(path: &[String]) -> String {
    path.join("::")
}

fn claim_name(
    file: &str,
    src: &str,
    tables: &Tables,
    k: &str,
    span: Span,
) -> Result<(), CompileError> {
    if tables.fns.contains_key(k)
        || tables.structs.contains_key(k)
        || tables.enums.contains_key(k)
        || tables.mods.contains(k)
        || tables.traits.contains_key(k)
    {
        return Err(CompileError::at(
            file,
            src,
            span,
            format!("duplicate definition `{k}`"),
        ));
    }
    Ok(())
}

fn register_builtins(tables: &mut Tables) {
    let span = Span::point(0);
    let builtins: [(&str, Vec<Ty>, Vec<String>); 11] = [
        (
            "file_byte",
            vec![Ty::Str, Ty::I32],
            vec!["path".into(), "index".into()],
        ),
        (
            "file_write",
            vec![Ty::Str, Ty::Str],
            vec!["path".into(), "data".into()],
        ),
        (
            "tcp_ask",
            vec![Ty::Str, Ty::I32, Ty::Str],
            vec!["host".into(), "port".into(), "msg".into()],
        ),
        (
            "http_get",
            vec![Ty::Str, Ty::I32, Ty::Str],
            vec!["host".into(), "port".into(), "path".into()],
        ),
        (
            "http_get_byte",
            vec![Ty::Str, Ty::I32, Ty::Str, Ty::I32],
            vec!["host".into(), "port".into(), "path".into(), "index".into()],
        ),
        (
            "http_post",
            vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str],
            vec!["host".into(), "port".into(), "path".into(), "body".into()],
        ),
        (
            "http_post_byte",
            vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str, Ty::I32],
            vec![
                "host".into(),
                "port".into(),
                "path".into(),
                "body".into(),
                "index".into(),
            ],
        ),
        (
            "http_get_header",
            vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str, Ty::Str],
            vec![
                "host".into(),
                "port".into(),
                "path".into(),
                "name".into(),
                "value".into(),
            ],
        ),
        (
            "http_post_header",
            vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str, Ty::Str, Ty::Str],
            vec![
                "host".into(),
                "port".into(),
                "path".into(),
                "body".into(),
                "name".into(),
                "value".into(),
            ],
        ),
        ("thread_val", vec![Ty::I32], vec!["n".into()]),
        ("join", vec![Ty::I32], vec!["handle".into()]),
    ];
    for (name, params, param_names) in builtins {
        tables.fns.insert(
            name.to_string(),
            FnSig {
                qual: vec![name.to_string()],
                vis_pub: true,
                params,
                ret: Ty::I32,
                span,
                extern_c: true,
                type_params: Vec::new(),
                bounds: Vec::new(),
                template: None,
                param_names,
                requires: None,
                ensures: None,
                const_body: None,
            },
        );
    }
}

fn register_names(
    file: &str,
    src: &str,
    items: &[Item],
    prefix: &[String],
    tables: &mut Tables,
) -> Result<(), CompileError> {
    for item in items {
        match item {
            Item::Fn(f) => {
                let mut qual = prefix.to_vec();
                qual.push(f.name.clone());
                let k = key(&qual);
                claim_name(file, src, tables, &k, f.name_span)?;
                if f.extern_c {
                    if f.name == "main" {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.name_span,
                            "`main` cannot be an `extern \"C\"` function",
                        ));
                    }
                    if tables.extern_c_names.contains_key(&f.name) {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.name_span,
                            format!(
                                "duplicate extern \"C\" name `{}` (C linkage is the unprefixed identifier)",
                                f.name
                            ),
                        ));
                    }
                    tables.extern_c_names.insert(f.name.clone(), f.name_span);
                }
                tables.fns.insert(
                    k,
                    FnSig {
                        vis_pub: f.vis_pub || prefix.is_empty(),
                        params: Vec::new(),
                        ret: Ty::I32,
                        span: f.name_span,
                        qual,
                        extern_c: f.extern_c,
                        type_params: f.type_params.clone(),
                        bounds: f.bounds.clone(),
                        template: None,
                        param_names: Vec::new(),
                        requires: None,
                        ensures: None,
                        const_body: None,
                    },
                );
            }
            Item::Struct(s) => {
                let mut qual = prefix.to_vec();
                qual.push(s.name.clone());
                let k = key(&qual);
                claim_name(file, src, tables, &k, s.name_span)?;
                if s.fields.is_empty() {
                    return Err(CompileError::at(
                        file,
                        src,
                        s.name_span,
                        format!("struct `{}` must have at least one field", s.name),
                    ));
                }
                tables.structs.insert(
                    k,
                    StructInfo {
                        vis_pub: s.vis_pub || prefix.is_empty(),
                        fields: Vec::new(),
                        qual,
                        type_params: s.type_params.clone(),
                        field_kinds: Vec::new(),
                    },
                );
            }
            Item::Enum(e) => {
                let mut qual = prefix.to_vec();
                qual.push(e.name.clone());
                let k = key(&qual);
                claim_name(file, src, tables, &k, e.name_span)?;
                if e.variants.is_empty() {
                    return Err(CompileError::at(
                        file,
                        src,
                        e.name_span,
                        format!("enum `{}` must have at least one variant", e.name),
                    ));
                }
                let mut variants = Vec::new();
                let mut seen = HashSet::new();
                for (i, v) in e.variants.iter().enumerate() {
                    if !seen.insert(v.name.clone()) {
                        return Err(CompileError::at(
                            file,
                            src,
                            v.span,
                            format!("duplicate variant `{}`", v.name),
                        ));
                    }
                    variants.push(VariantInfo {
                        name: v.name.clone(),
                        discr: i as i32,
                        payload: PayloadKind::Unit,
                    });
                }
                tables.enums.insert(
                    k,
                    EnumInfo {
                        variants,
                        copy: true,
                    },
                );
            }
            Item::Mod(m) => {
                let mut qual = prefix.to_vec();
                qual.push(m.name.clone());
                let k = key(&qual);
                claim_name(file, src, tables, &k, m.name_span)?;
                tables.mods.insert(k);
                register_names(file, src, &m.items, &qual, tables)?;
            }
            Item::Trait(t) => {
                let mut qual = prefix.to_vec();
                qual.push(t.name.clone());
                let k = key(&qual);
                claim_name(file, src, tables, &k, t.name_span)?;
                tables.traits.insert(
                    k,
                    TraitInfo {
                        vis_pub: t.vis_pub || prefix.is_empty(),
                        method_name: t.method.name.clone(),
                        ret: Ty::I32,
                        qual,
                    },
                );
            }
            Item::Impl(_) => {}
        }
    }
    Ok(())
}

fn fill_signatures(
    file: &str,
    src: &str,
    items: &[Item],
    prefix: &[String],
    tables: &mut Tables,
) -> Result<(), CompileError> {
    for item in items {
        match item {
            Item::Fn(f) => {
                let mut qual = prefix.to_vec();
                qual.push(f.name.clone());
                let k = key(&qual);
                let mut seen = HashSet::new();
                for p in &f.params {
                    if !seen.insert(p.name.clone()) {
                        return Err(CompileError::at(
                            file,
                            src,
                            p.span,
                            format!("duplicate parameter `{}`", p.name),
                        ));
                    }
                }
                if prefix.is_empty() && f.name == "main" && !f.type_params.is_empty() {
                    return Err(CompileError::at(
                        file,
                        src,
                        f.name_span,
                        "`main` cannot be generic",
                    ));
                }
                if !f.type_params.is_empty() {
                    let slot = tables.fns.get_mut(&k).unwrap();
                    slot.type_params = f.type_params.clone();
                    slot.bounds = f.bounds.clone();
                    slot.template = Some(f.clone());
                    slot.params = vec![Ty::I32; f.params.len()];
                    fill_contract_slots(slot, f);
                    continue;
                }
                let mut params = Vec::new();
                for p in &f.params {
                    params.push(resolve_type(file, src, prefix, &p.ty.kind, p.ty.span, tables)?);
                }
                let ret = resolve_type(file, src, prefix, &f.ret.kind, f.ret.span, tables)?;
                if matches!(ret, Ty::Slice { .. }) {
                    return Err(CompileError::at(
                        file,
                        src,
                        f.ret.span,
                        format!(
                            "cannot return slice `{}`; returning a slice is not allowed (it would dangle)",
                            ret.display()
                        ),
                    ));
                }
                if ty_contains_ref(&ret) {
                    return Err(CompileError::at(
                        file,
                        src,
                        f.ret.span,
                        format!(
                            "cannot return reference `{}`; a reference must not outlive its referent",
                            ret.display()
                        ),
                    ));
                }
                if f.extern_c {
                    for (p, ty) in f.params.iter().zip(params.iter()) {
                        if *ty != Ty::I32 {
                            return Err(CompileError::at(
                                file,
                                src,
                                p.ty.span,
                                format!(
                                    "extern \"C\" parameter `{}` must be `i32` in this compiler slice, found `{}`",
                                    p.name,
                                    ty.display()
                                ),
                            ));
                        }
                    }
                    if ret != Ty::I32 {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.ret.span,
                            format!(
                                "extern \"C\" return type must be `i32` in this compiler slice, found `{}`",
                                ret.display()
                            ),
                        ));
                    }
                }
                let slot = tables.fns.get_mut(&k).unwrap();
                slot.params = params;
                slot.ret = ret;
                fill_contract_slots(slot, f);
            }
            Item::Struct(s) => {
                let mut qual = prefix.to_vec();
                qual.push(s.name.clone());
                let k = key(&qual);
                let mut fields = Vec::new();
                let mut seen = HashSet::new();
                let mut field_kinds = Vec::new();
                for f in &s.fields {
                    if !seen.insert(f.name.clone()) {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.name_span,
                            format!("duplicate field `{}`", f.name),
                        ));
                    }
                    field_kinds.push((f.name.clone(), f.ty.kind.clone(), f.name_span));
                    if !s.type_params.is_empty() {
                        continue;
                    }
                    let ty = resolve_type(file, src, prefix, &f.ty.kind, f.ty.span, tables)?;
                    if ty_contains_ref(&ty) {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.ty.span,
                            "reference fields are not in this compiler slice; a reference must not outlive its referent",
                        ));
                    }
                    fields.push((f.name.clone(), ty, f.name_span));
                }
                let slot = tables.structs.get_mut(&k).unwrap();
                slot.fields = fields;
                slot.field_kinds = field_kinds;
                slot.type_params = s.type_params.clone();
            }
            Item::Enum(e) => fill_enum_payloads(file, src, e, prefix, tables)?,
            Item::Mod(m) => {
                let mut qual = prefix.to_vec();
                qual.push(m.name.clone());
                fill_signatures(file, src, &m.items, &qual, tables)?;
            }
            Item::Trait(t) => fill_trait(file, src, t, prefix, tables)?,
            Item::Impl(imp) => fill_impl(file, src, imp, prefix, tables)?,
        }
    }
    Ok(())
}

fn fill_trait(
    file: &str,
    src: &str,
    t: &TraitDef,
    prefix: &[String],
    tables: &mut Tables,
) -> Result<(), CompileError> {
    let mut qual = prefix.to_vec();
    qual.push(t.name.clone());
    let k = key(&qual);
    if matches!(t.method.ret.kind, TypeKind::SelfType) {
        return Err(CompileError::at(
            file,
            src,
            t.method.ret.span,
            "`Self` is not allowed as a trait method return type in this compiler slice",
        ));
    }
    let ret = resolve_type(file, src, prefix, &t.method.ret.kind, t.method.ret.span, tables)?;
    tables.traits.get_mut(&k).unwrap().ret = ret;
    Ok(())
}

fn fill_impl(
    file: &str,
    src: &str,
    imp: &ImplDef,
    prefix: &[String],
    tables: &mut Tables,
) -> Result<(), CompileError> {
    if matches!(imp.for_ty.kind, TypeKind::SelfType) {
        return Err(CompileError::at(
            file,
            src,
            imp.for_ty.span,
            "`Self` is not a valid impl type",
        ));
    }
    let for_ty = resolve_type(file, src, prefix, &imp.for_ty.kind, imp.for_ty.span, tables)?;
    let trait_qual = resolve_trait(file, src, prefix, &imp.trait_name, imp.trait_span, tables)?;
    let tinfo = tables.traits.get(&key(&trait_qual)).unwrap();
    if !tinfo.vis_pub && !visible_here(prefix, &tinfo.qual) {
        return Err(CompileError::at(
            file,
            src,
            imp.trait_span,
            format!("trait `{}` is private", imp.trait_name),
        ));
    }
    if imp.method.name != tinfo.method_name {
        return Err(CompileError::at(
            file,
            src,
            imp.method.name_span,
            format!(
                "impl method `{}` does not match trait method `{}`",
                imp.method.name, tinfo.method_name
            ),
        ));
    }
    let trait_ret = tinfo.ret.clone();
    let method_name = tinfo.method_name.clone();
    let self_kind = ty_to_kind(&for_ty);
    let mut method = imp.method.clone();
    subst_self_in_types(&mut method, &self_kind);
    let ret = resolve_type(
        file,
        src,
        prefix,
        &method.ret.kind,
        method.ret.span,
        tables,
    )?;
    if ret != trait_ret {
        return Err(CompileError::at(
            file,
            src,
            method.ret.span,
            format!(
                "impl method return type `{}` does not match trait `{}` (`{}`)",
                ret.display(),
                trait_qual.join("::"),
                trait_ret.display()
            ),
        ));
    }
    if tables
        .impls
        .iter()
        .any(|e| e.self_ty == for_ty && e.trait_qual == trait_qual)
    {
        return Err(CompileError::at(
            file,
            src,
            imp.span,
            format!(
                "duplicate impl of trait `{}` for `{}`",
                trait_qual.join("::"),
                for_ty.display()
            ),
        ));
    }
    let mut path = trait_qual.clone();
    path.push(ty_path_seg(&for_ty));
    path.push(method_name.clone());
    tables.impls.push(ImplEntry {
        trait_qual,
        method_name,
        self_ty: for_ty,
        ret,
        path,
    });
    Ok(())
}

fn resolve_trait(
    file: &str,
    src: &str,
    prefix: &[String],
    name: &str,
    span: Span,
    tables: &Tables,
) -> Result<Vec<String>, CompileError> {
    let local = {
        let mut p = prefix.to_vec();
        p.push(name.to_string());
        p
    };
    if tables.traits.contains_key(&key(&local)) {
        return Ok(local);
    }
    if tables.traits.contains_key(name) {
        return Ok(vec![name.to_string()]);
    }
    Err(CompileError::at(
        file,
        src,
        span,
        format!("unknown trait `{name}`"),
    ))
}

fn ty_path_seg(ty: &Ty) -> String {
    match ty {
        Ty::I32 => "i32".into(),
        Ty::Struct(p) => p.join("_"),
        Ty::Enum { path, .. } => path.join("_"),
        Ty::Inst { path, args } => {
            let mut s = path.join("_");
            for a in args {
                s.push('_');
                s.push_str(&ty_path_seg(a));
            }
            s
        }
        Ty::Array { elem, len } => format!("a_{}_{len}", ty_path_seg(elem)),
        Ty::Slice { elem } => format!("s_{}", ty_path_seg(elem)),
        Ty::Ref { inner, mutable } => {
            if *mutable {
                format!("m_{}", ty_path_seg(inner))
            } else {
                format!("r_{}", ty_path_seg(inner))
            }
        }
        Ty::Str => "str".into(),
    }
}

fn type_implements(tables: &Tables, ty: &Ty, trait_name: &str) -> bool {
    tables.impls.iter().any(|e| {
        &e.self_ty == ty
            && (e.trait_qual.last().map(|s| s.as_str()) == Some(trait_name)
                || e.trait_qual.join("::") == trait_name)
    })
}

/// Types of later items in the same module may not be collected yet. Resolve
/// named types lazily by looking up in current module then crate root; if the
/// name is not yet in the table, keep it as a forward Named path that a second
/// pass would need. We collect in source order, so we two-pass: first register
/// names, then resolve field/fn types.
///
/// Simpler approach used here: two-phase collect. Phase 1 registers empty
/// structs/enums/fns. That's more code. Instead, require types to refer to
/// already-defined or crate-root names, PLUS a second resolution pass.
///
/// Practical: register struct/enum names first (all modules), then fill types.
fn resolve_type(
    file: &str,
    src: &str,
    prefix: &[String],
    kind: &TypeKind,
    span: Span,
    tables: &Tables,
) -> Result<Ty, CompileError> {
    match kind {
        TypeKind::I32 => Ok(Ty::I32),
        TypeKind::Str => Ok(Ty::Str),
        TypeKind::SelfType => Err(CompileError::at(
            file,
            src,
            span,
            "`self`/`Self` is only valid in an `impl` method (after substitution)",
        )),
        TypeKind::Ref { inner, mutable } => Ok(Ty::Ref {
            inner: Box::new(resolve_type(file, src, prefix, inner, span, tables)?),
            mutable: *mutable,
        }),
        TypeKind::Array { elem, len } => {
            if *len <= 0 {
                return Err(CompileError::at(file, src, span, "array length must be positive"));
            }
            let elem = resolve_type(file, src, prefix, elem, span, tables)?;
            if ty_contains_ref(&elem) {
                return Err(CompileError::at(
                    file,
                    src,
                    span,
                    "arrays of references are not in this compiler slice",
                ));
            }
            Ok(Ty::Array {
                elem: Box::new(elem),
                len: *len,
            })
        }
        TypeKind::Slice { elem } => {
            let elem = resolve_type(file, src, prefix, elem, span, tables)?;
            if ty_contains_ref(&elem) {
                return Err(CompileError::at(
                    file,
                    src,
                    span,
                    "slices of references are not in this compiler slice",
                ));
            }
            Ok(Ty::Slice {
                elem: Box::new(elem),
            })
        }
        TypeKind::Named(path) => {
            let qual = resolve_named_type(file, src, prefix, path, tables)?;
            let k = key(&qual);
            if let Some(info) = tables.structs.get(&k) {
                if !info.type_params.is_empty() {
                    return Err(CompileError::at(
                        file,
                        src,
                        path.span,
                        format!(
                            "missing type argument for `{}`; expected `{}<{}>`",
                            path.join(),
                            path.join(),
                            info.type_params.join(", ")
                        ),
                    ));
                }
                Ok(Ty::Struct(qual))
            } else if let Some(info) = tables.enums.get(&k) {
                Ok(Ty::Enum {
                    path: qual,
                    copy: info.copy,
                })
            } else {
                Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    format!("unknown type `{}`", path.join()),
                ))
            }
        }
        TypeKind::App { path, args } => {
            if path.segments.len() == 1 && path.segments[0] == "i32" {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    "type `i32` takes 0 type argument(s)",
                ));
            }
            let qual = match resolve_named_type(file, src, prefix, path, tables) {
                Ok(q) => q,
                Err(_) => {
                    return Err(CompileError::at(
                        file,
                        src,
                        path.span,
                        format!("unknown type `{}`", path.join()),
                    ));
                }
            };
            let k = key(&qual);
            let info = tables.structs.get(&k).ok_or_else(|| {
                CompileError::at(
                    file,
                    src,
                    path.span,
                    format!("`{}` is not a generic struct", path.join()),
                )
            })?;
            if info.type_params.is_empty() {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    format!(
                        "type `{}` takes 0 type argument(s), but {} were given",
                        path.join(),
                        args.len()
                    ),
                ));
            }
            if args.len() != info.type_params.len() {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    format!(
                        "type `{}` takes {} type argument(s), but {} were given",
                        path.join(),
                        info.type_params.len(),
                        args.len()
                    ),
                ));
            }
            let mut inst_args = Vec::new();
            for a in args {
                inst_args.push(resolve_type(file, src, prefix, a, span, tables)?);
            }
            let ty = Ty::Inst {
                path: qual,
                args: inst_args.clone(),
            };
            let fields = inst_fields(file, src, prefix, tables.structs.get(&k).unwrap(), &inst_args, tables)?;
            record_mono_struct(tables, &ty, &fields);
            Ok(ty)
        }
    }
}

fn resolve_named_type(
    file: &str,
    src: &str,
    prefix: &[String],
    path: &Path,
    tables: &Tables,
) -> Result<Vec<String>, CompileError> {
    let k = path.join();
    if path.segments.len() == 1 {
        let local = {
            let mut p = prefix.to_vec();
            p.push(path.segments[0].clone());
            p
        };
        let lk = key(&local);
        if tables.structs.contains_key(&lk) || tables.enums.contains_key(&lk) {
            return Ok(local);
        }
        if tables.structs.contains_key(&k) || tables.enums.contains_key(&k) {
            return Ok(path.segments.clone());
        }
        return Err(CompileError::at(
            file,
            src,
            path.span,
            format!("unknown type `{}`", path.join()),
        ));
    }
    if tables.structs.contains_key(&k) || tables.enums.contains_key(&k) {
        return Ok(path.segments.clone());
    }
    Err(CompileError::at(
        file,
        src,
        path.span,
        format!("unknown type `{}`", path.join()),
    ))
}

fn subst_kind(kind: &TypeKind, map: &HashMap<String, TypeKind>) -> TypeKind {
    match kind {
        TypeKind::Named(p) if p.segments.len() == 1 => {
            if let Some(repl) = map.get(&p.segments[0]) {
                return repl.clone();
            }
            TypeKind::Named(p.clone())
        }
        TypeKind::Named(p) => TypeKind::Named(p.clone()),
        TypeKind::App { path, args } => TypeKind::App {
            path: path.clone(),
            args: args.iter().map(|a| subst_kind(a, map)).collect(),
        },
        TypeKind::Ref { inner, mutable } => TypeKind::Ref {
            inner: Box::new(subst_kind(inner, map)),
            mutable: *mutable,
        },
        TypeKind::Array { elem, len } => TypeKind::Array {
            elem: Box::new(subst_kind(elem, map)),
            len: *len,
        },
        TypeKind::Slice { elem } => TypeKind::Slice {
            elem: Box::new(subst_kind(elem, map)),
        },
        TypeKind::I32 => TypeKind::I32,
        TypeKind::Str => TypeKind::Str,
        TypeKind::SelfType => {
            if let Some(repl) = map.get("Self") {
                return repl.clone();
            }
            TypeKind::SelfType
        }
    }
}

fn subst_self_in_types(f: &mut Function, self_kind: &TypeKind) {
    let mut map = HashMap::new();
    map.insert("Self".into(), self_kind.clone());
    subst_function(f, &map);
}

fn subst_typeref(ty: &mut TypeRef, map: &HashMap<String, TypeKind>) {
    ty.kind = subst_kind(&ty.kind, map);
    ty.resolved = None;
}

fn subst_function(f: &mut Function, map: &HashMap<String, TypeKind>) {
    for p in &mut f.params {
        subst_typeref(&mut p.ty, map);
    }
    subst_typeref(&mut f.ret, map);
    if let Some(e) = &mut f.requires {
        subst_expr(e, map);
    }
    if let Some(e) = &mut f.ensures {
        subst_expr(e, map);
    }
    subst_stmts(&mut f.body, map);
}

fn fill_contract_slots(slot: &mut FnSig, f: &Function) {
    slot.param_names = f.params.iter().map(|p| p.name.clone()).collect();
    slot.requires = f.requires.clone();
    slot.ensures = f.ensures.clone();
    slot.const_body = match f.body.as_slice() {
        [Stmt::Return { value, .. }] => Some(value.clone()),
        _ => None,
    };
}

fn subst_stmts(stmts: &mut [Stmt], map: &HashMap<String, TypeKind>) {
    for s in stmts {
        match s {
            Stmt::Let { ty, value, .. } => {
                subst_typeref(ty, map);
                subst_expr(value, map);
            }
            Stmt::Assign { target, value, .. } => {
                subst_expr(target, map);
                subst_expr(value, map);
            }
            Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => {
                subst_expr(value, map);
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                subst_expr(cond, map);
                subst_stmts(then_body, map);
                if let Some(e) = else_body {
                    subst_stmts(e, map);
                }
            }
            Stmt::While { cond, body, .. } => {
                subst_expr(cond, map);
                subst_stmts(body, map);
            }
            Stmt::Match { scrutinee, arms, .. } => {
                subst_expr(scrutinee, map);
                for a in arms {
                    subst_expr(&mut a.body, map);
                }
            }
        }
    }
}

fn subst_expr(expr: &mut crate::ast::Expr, map: &HashMap<String, TypeKind>) {
    match &mut expr.kind {
        ExprKind::UnaryNeg(inner)
        | ExprKind::Borrow { inner, .. }
        | ExprKind::Deref { inner } => subst_expr(inner, map),
        ExprKind::Binary { left, right, .. } => {
            subst_expr(left, map);
            subst_expr(right, map);
        }
        ExprKind::Call {
            args, type_args, ..
        } => {
            for a in args {
                subst_expr(a, map);
            }
            for t in type_args {
                subst_typeref(t, map);
            }
        }
        ExprKind::MethodCall { base, args, .. } => {
            subst_expr(base, map);
            for a in args {
                subst_expr(a, map);
            }
        }
        ExprKind::Comptime { inner } => subst_expr(inner, map),
        ExprKind::Field { base, .. } => subst_expr(base, map),
        ExprKind::Index { base, index } => {
            subst_expr(base, map);
            subst_expr(index, map);
        }
        ExprKind::StructLit {
            fields, type_args, ..
        } => {
            for f in fields {
                subst_expr(&mut f.value, map);
            }
            for t in type_args {
                subst_typeref(t, map);
            }
        }
        ExprKind::ArrayLit { elems } => {
            for e in elems {
                subst_expr(e, map);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            subst_expr(scrutinee, map);
            for a in arms {
                subst_expr(&mut a.body, map);
            }
        }
        ExprKind::Variant { args, fields, .. } => {
            for a in args {
                subst_expr(a, map);
            }
            for f in fields {
                subst_expr(&mut f.value, map);
            }
        }
        ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Name(_) | ExprKind::Spawn { .. } => {}
    }
}

fn ty_to_kind(ty: &Ty) -> TypeKind {
    match ty {
        Ty::I32 => TypeKind::I32,
        Ty::Str => TypeKind::Str,
        Ty::Struct(p) => TypeKind::Named(Path {
            segments: p.clone(),
            span: Span::point(0),
        }),
        Ty::Enum { path, .. } => TypeKind::Named(Path {
            segments: path.clone(),
            span: Span::point(0),
        }),
        Ty::Inst { path, args } => TypeKind::App {
            path: Path {
                segments: path.clone(),
                span: Span::point(0),
            },
            args: args.iter().map(ty_to_kind).collect(),
        },
        Ty::Array { elem, len } => TypeKind::Array {
            elem: Box::new(ty_to_kind(elem)),
            len: *len,
        },
        Ty::Slice { elem } => TypeKind::Slice {
            elem: Box::new(ty_to_kind(elem)),
        },
        Ty::Ref { inner, mutable } => TypeKind::Ref {
            inner: Box::new(ty_to_kind(inner)),
            mutable: *mutable,
        },
    }
}

fn record_mono_struct(tables: &Tables, ty: &Ty, fields: &[(String, Ty, Span)]) {
    if !matches!(ty, Ty::Inst { .. }) {
        return;
    }
    if tables
        .mono_structs
        .borrow()
        .iter()
        .any(|(t, _)| t == ty)
    {
        return;
    }
    tables.mono_structs.borrow_mut().push((
        ty.clone(),
        fields.iter().map(|(n, t, _)| (n.clone(), t.clone())).collect(),
    ));
}

fn inst_fields(
    file: &str,
    src: &str,
    prefix: &[String],
    info: &StructInfo,
    args: &[Ty],
    tables: &Tables,
) -> Result<Vec<(String, Ty, Span)>, CompileError> {
    if info.type_params.is_empty() {
        return Ok(info.fields.clone());
    }
    let mut map = HashMap::new();
    for (p, a) in info.type_params.iter().zip(args.iter()) {
        map.insert(p.clone(), ty_to_kind(a));
    }
    let mut out = Vec::new();
    for (name, kind, span) in &info.field_kinds {
        let k = subst_kind(kind, &map);
        let ty = resolve_type(file, src, prefix, &k, *span, tables)?;
        out.push((name.clone(), ty, *span));
    }
    Ok(out)
}

fn instantiate_fn(
    file: &str,
    src: &str,
    prefix: &[String],
    sig: &FnSig,
    inst: &[Ty],
    tables: &Tables,
) -> Result<(), CompileError> {
    let key = format!(
        "{}<{}>",
        sig.qual.join("::"),
        inst.iter().map(Ty::display).collect::<Vec<_>>().join(",")
    );
    if !tables.seen_mono.borrow_mut().insert(key) {
        return Ok(());
    }
    let mut f = sig
        .template
        .clone()
        .expect("generic function has a template");
    let mut map = HashMap::new();
    for (p, a) in sig.type_params.iter().zip(inst.iter()) {
        map.insert(p.clone(), ty_to_kind(a));
    }
    subst_function(&mut f, &map);
    f.type_params.clear();
    check_fn(file, src, &mut f, prefix, tables)?;
    tables.mono_fns.borrow_mut().push(MonoFn {
        path: sig.qual.clone(),
        inst: inst.to_vec(),
        func: f,
    });
    Ok(())
}

fn check_items(
    file: &str,
    src: &str,
    items: &mut [Item],
    prefix: &[String],
    tables: &Tables,
) -> Result<(), CompileError> {
    for item in items {
        match item {
            Item::Fn(f) => check_fn(file, src, f, prefix, tables)?,
            Item::Struct(s) => fill_struct_types(file, src, s, prefix, tables)?,
            Item::Enum(e) => fill_enum_types(file, src, e, prefix, tables)?,
            Item::Trait(_) => {}
            Item::Impl(imp) => check_impl(file, src, imp, prefix, tables)?,
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                check_items(file, src, &mut m.items, &child, tables)?;
            }
        }
    }
    Ok(())
}

fn check_impl(
    file: &str,
    src: &str,
    imp: &mut ImplDef,
    prefix: &[String],
    tables: &Tables,
) -> Result<(), CompileError> {
    let for_ty = resolve_type(file, src, prefix, &imp.for_ty.kind, imp.for_ty.span, tables)?;
    let self_kind = ty_to_kind(&for_ty);
    subst_self_in_types(&mut imp.method, &self_kind);
    check_fn(file, src, &mut imp.method, prefix, tables)?;
    let entry = tables
        .impls
        .iter()
        .find(|e| e.self_ty == for_ty && e.method_name == imp.method.name)
        .expect("impl registered in fill_signatures");
    tables.impl_methods.borrow_mut().push(MonoFn {
        path: entry.path.clone(),
        inst: Vec::new(),
        func: imp.method.clone(),
    });
    Ok(())
}

fn fill_struct_types(
    file: &str,
    src: &str,
    s: &mut StructDef,
    prefix: &[String],
    tables: &Tables,
) -> Result<(), CompileError> {
    if !s.type_params.is_empty() {
        return Ok(());
    }
    for f in &mut s.fields {
        f.ty.resolved = Some(resolve_type(file, src, prefix, &f.ty.kind, f.ty.span, tables)?);
    }
    Ok(())
}

fn payload_type_ok(ty: &Ty) -> bool {
    matches!(ty, Ty::I32 | Ty::Struct(_))
}

fn check_payload_type(
    file: &str,
    src: &str,
    ty: &Ty,
    span: Span,
) -> Result<(), CompileError> {
    if payload_type_ok(ty) {
        Ok(())
    } else {
        Err(CompileError::at(
            file,
            src,
            span,
            format!(
                "enum variant payload must be `i32` or a named struct, found `{}`",
                ty.display()
            ),
        ))
    }
}

fn fill_enum_payloads(
    file: &str,
    src: &str,
    e: &crate::ast::EnumDef,
    prefix: &[String],
    tables: &mut Tables,
) -> Result<(), CompileError> {
    let mut qual = prefix.to_vec();
    qual.push(e.name.clone());
    let k = key(&qual);
    let mut variants = Vec::new();
    let mut copy = true;
    for (i, v) in e.variants.iter().enumerate() {
        let payload = match &v.payload {
            VariantPayload::Unit => PayloadKind::Unit,
            VariantPayload::Tuple(types) => {
                let mut tys = Vec::new();
                for t in types {
                    let ty = resolve_type(file, src, prefix, &t.kind, t.span, tables)?;
                    check_payload_type(file, src, &ty, t.span)?;
                    if !ty.is_copy() {
                        copy = false;
                    }
                    tys.push(ty);
                }
                PayloadKind::Tuple(tys)
            }
            VariantPayload::Struct(fields) => {
                let mut out = Vec::new();
                let mut seen = HashSet::new();
                for f in fields {
                    if !seen.insert(f.name.clone()) {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.name_span,
                            format!("duplicate payload field `{}`", f.name),
                        ));
                    }
                    let ty = resolve_type(file, src, prefix, &f.ty.kind, f.ty.span, tables)?;
                    check_payload_type(file, src, &ty, f.ty.span)?;
                    if !ty.is_copy() {
                        copy = false;
                    }
                    out.push((f.name.clone(), ty));
                }
                PayloadKind::Struct(out)
            }
        };
        variants.push(VariantInfo {
            name: v.name.clone(),
            discr: i as i32,
            payload,
        });
    }
    let slot = tables.enums.get_mut(&k).unwrap();
    slot.variants = variants;
    slot.copy = copy;
    Ok(())
}

fn fill_enum_types(
    file: &str,
    src: &str,
    e: &mut crate::ast::EnumDef,
    prefix: &[String],
    tables: &Tables,
) -> Result<(), CompileError> {
    for v in &mut e.variants {
        match &mut v.payload {
            VariantPayload::Unit => {}
            VariantPayload::Tuple(types) => {
                for t in types {
                    t.resolved = Some(resolve_type(file, src, prefix, &t.kind, t.span, tables)?);
                }
            }
            VariantPayload::Struct(fields) => {
                for f in fields {
                    f.ty.resolved =
                        Some(resolve_type(file, src, prefix, &f.ty.kind, f.ty.span, tables)?);
                }
            }
        }
    }
    Ok(())
}

fn check_fn(
    file: &str,
    src: &str,
    f: &mut Function,
    prefix: &[String],
    tables: &Tables,
) -> Result<(), CompileError> {
    if !f.type_params.is_empty() {
        return Ok(());
    }
    f.ret.resolved = Some(resolve_type(file, src, prefix, &f.ret.kind, f.ret.span, tables)?);
    if f.extern_c {
        for p in &mut f.params {
            let ty = resolve_type(file, src, prefix, &p.ty.kind, p.ty.span, tables)?;
            p.ty.resolved = Some(ty);
        }
        return Ok(());
    }
    let mut cx = Cx {
        file,
        src,
        prefix,
        tables,
        scopes: vec![HashMap::new()],
        loans: Vec::new(),
        next_id: 1,
        temp_level: 0,
        loop_floors: Vec::new(),
    };
    for p in &mut f.params {
        let ty = resolve_type(file, src, prefix, &p.ty.kind, p.ty.span, tables)?;
        p.ty.resolved = Some(ty.clone());
        let ref_lifetime = if matches!(ty, Ty::Ref { .. }) {
            Some(0)
        } else {
            None
        };
        let id = cx.alloc_id();
        cx.scopes[0].insert(
            p.name.clone(),
            Var {
                id,
                mutable: false,
                ty,
                moved: false,
                moved_fields: HashSet::new(),
                scope_depth: 0,
                ref_lifetime,
            },
        );
    }
    let ret = f.ret.resolved.clone().unwrap();
    if let Some(req) = &mut f.requires {
        let info = cx.check_expr(req, Some(&Ty::I32), Access::Read)?;
        if info.ty != Ty::I32 {
            return Err(cx.error(
                req.span,
                format!(
                    "`requires` must be an `i32` condition, found `{}`",
                    info.ty.display()
                ),
            ));
        }
    }
    if let Some(ens) = &mut f.ensures {
        if f.params.iter().any(|p| p.name == "result") {
            return Err(CompileError::at(
                file,
                src,
                ens.span,
                "`result` in `ensures` is the return value; a parameter cannot be named `result`",
            ));
        }
        let id = cx.alloc_id();
        cx.scopes[0].insert(
            "result".into(),
            Var {
                id,
                mutable: false,
                ty: ret.clone(),
                moved: false,
                moved_fields: HashSet::new(),
                scope_depth: 0,
                ref_lifetime: None,
            },
        );
        let info = cx.check_expr(ens, Some(&Ty::I32), Access::Read)?;
        cx.scopes[0].remove("result");
        if info.ty != Ty::I32 {
            return Err(cx.error(
                ens.span,
                format!(
                    "`ensures` must be an `i32` condition, found `{}`",
                    info.ty.display()
                ),
            ));
        }
    }
    cx.check_stmts(&mut f.body, &ret)?;
    if !stmts_always_return(&f.body) {
        return Err(CompileError::at(
            file,
            src,
            f.name_span,
            format!("function `{}` may finish without `return`", f.name),
        ));
    }
    Ok(())
}

fn stmts_always_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(stmt_always_return)
}

fn stmt_always_return(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Return { .. } => true,
        Stmt::If {
            then_body,
            else_body,
            ..
        } => match else_body {
            Some(else_body) => stmts_always_return(then_body) && stmts_always_return(else_body),
            None => false,
        },
        Stmt::Let { .. }
        | Stmt::Assign { .. }
        | Stmt::While { .. }
        | Stmt::Match { .. }
        | Stmt::Expr { .. } => false,
    }
}

impl<'a> Cx<'a> {
    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn error(&self, span: Span, message: impl Into<String>) -> CompileError {
        CompileError::at(self.file, self.src, span, message)
    }

    fn depth(&self) -> u32 {
        self.scopes.len().saturating_sub(1) as u32
    }

    fn lookup(&self, name: &str) -> Option<&Var> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v);
            }
        }
        None
    }

    fn lookup_mut(&mut self, name: &str) -> Option<&mut Var> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(v) = scope.get_mut(name) {
                return Some(v);
            }
        }
        None
    }

    fn lookup_id(&self, id: u32) -> Option<&Var> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.values().find(|v| v.id == id) {
                return Some(v);
            }
        }
        None
    }

    fn lookup_id_mut(&mut self, id: u32) -> Option<&mut Var> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(v) = scope.values_mut().find(|v| v.id == id) {
                return Some(v);
            }
        }
        None
    }

    fn is_borrowed(&self, id: u32) -> bool {
        self.loans.iter().any(|l| l.target == id)
    }

    fn is_mutably_borrowed(&self, id: u32) -> bool {
        self.loans.iter().any(|l| l.target == id && l.mutable)
    }

    fn drop_temps(&mut self) {
        self.loans.retain(|l| l.holder.is_some());
    }

    fn drop_temps_to(&mut self, level: u32) {
        self.loans
            .retain(|l| l.holder.is_some() || l.level <= level);
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        let dying = self.scopes.pop().expect("scope");
        let ids: HashSet<u32> = dying.values().map(|v| v.id).collect();
        self.loans.retain(|l| match l.holder {
            Some(h) => !ids.contains(&h),
            None => true,
        });
    }

    fn merge_moved(&mut self, other: &[HashMap<String, Var>]) {
        for (mine, theirs) in self.scopes.iter_mut().zip(other.iter()) {
            for (name, tv) in theirs {
                if let Some(mv) = mine.get_mut(name) {
                    mv.moved |= tv.moved;
                    for f in &tv.moved_fields {
                        mv.moved_fields.insert(f.clone());
                    }
                }
            }
        }
    }

    fn check_live(&self, place: &Place, span: Span) -> Result<(), CompileError> {
        let var = self.lookup_id(place.var_id).ok_or_else(|| {
            self.error(span, format!("undefined variable `{}`", place.name))
        })?;
        if var.moved {
            if let Some(f) = &place.field {
                return Err(self.error(span, format!("use of moved field `{f}`")));
            }
            return Err(self.error(
                span,
                format!("use of moved value `{}`", place.name),
            ));
        }
        if let Some(f) = &place.field {
            if var.moved_fields.contains(f) {
                return Err(self.error(span, format!("use of moved field `{f}`")));
            }
        }
        Ok(())
    }

    fn consume_place(
        &mut self,
        place: &Place,
        ty: &Ty,
        span: Span,
    ) -> Result<(), CompileError> {
        self.check_live(place, span)?;
        if ty.is_copy() {
            return Ok(());
        }
        if let Some(&floor) = self.loop_floors.last() {
            if let Some(var) = self.lookup_id(place.var_id) {
                if var.scope_depth < floor {
                    return Err(self.error(
                        span,
                        format!(
                            "cannot move `{}` in a loop",
                            place.name
                        ),
                    ));
                }
            }
        }
        if self.is_borrowed(place.var_id) {
            return Err(self.error(
                span,
                format!(
                    "cannot move out of `{}` because it is borrowed",
                    place.name
                ),
            ));
        }
        let var = self.lookup_id_mut(place.var_id).unwrap();
        if let Some(f) = &place.field {
            var.moved_fields.insert(f.clone());
        } else {
            if !var.moved_fields.is_empty() {
                return Err(self.error(
                    span,
                    format!("use of partially moved value `{}`", place.name),
                ));
            }
            var.moved = true;
        }
        Ok(())
    }

    fn bind_ref(&mut self, holder: u32, info: &ExprInfo, holder_depth: u32, span: Span) -> Result<Option<u32>, CompileError> {
        if let Some(place) = &info.borrowed {
            if place.lifetime > holder_depth {
                return Err(self.error(
                    span,
                    "reference does not live long enough",
                ));
            }
            self.loans.push(Loan {
                target: place.var_id,
                holder: Some(holder),
                level: 0,
                mutable: matches!(info.ty, Ty::Ref { mutable: true, .. }),
            });
            return Ok(Some(place.lifetime));
        }
        if let Some(from) = info.ref_from {
            let from_lt = self.lookup_id(from).and_then(|v| v.ref_lifetime);
            if let Some(lt) = from_lt {
                if lt > holder_depth {
                    return Err(self.error(
                        span,
                        "reference does not live long enough",
                    ));
                }
            }
            let copies: Vec<Loan> = self
                .loans
                .iter()
                .filter(|l| l.holder == Some(from))
                .cloned()
                .map(|mut l| {
                    l.holder = Some(holder);
                    l
                })
                .collect();
            self.loans.extend(copies);
            return Ok(from_lt);
        }
        Err(self.error(
            span,
            "cannot borrow a temporary; a reference must not outlive its referent",
        ))
    }

    fn check_assign_target(&mut self, target: &mut Expr) -> Result<Ty, CompileError> {
        match &mut target.kind {
            ExprKind::Name(name) => {
                let var = self.lookup(name).ok_or_else(|| {
                    self.error(target.span, format!("undefined variable `{name}`"))
                })?;
                if !var.mutable {
                    return Err(self.error(
                        target.span,
                        format!("cannot assign to immutable variable `{name}`; use `let mut`"),
                    ));
                }
                let var_id = var.id;
                let want = var.ty.clone();
                let place = Place {
                    var_id,
                    name: name.clone(),
                    field: None,
                    lifetime: var.scope_depth,
                };
                self.check_live(&place, target.span)?;
                if self.is_borrowed(var_id) {
                    return Err(self.error(
                        target.span,
                        format!("cannot assign to `{name}` because it is borrowed"),
                    ));
                }
                target.ty = Some(want.clone());
                Ok(want)
            }
            ExprKind::Field {
                base,
                field,
                field_span,
            } => {
                let (base_ty, writable, root_id, root_name) =
                    self.check_place_writable(base, target.span)?;
                if !writable {
                    return Err(self.error(
                        target.span,
                        format!(
                            "cannot assign to field `{field}` of immutable binding `{root_name}`; use `let mut` or `&mut`"
                        ),
                    ));
                }
                let (peeled, through_mut) = peel_ref(&base_ty);
                if matches!(through_mut, Some(false)) {
                    return Err(self.error(
                        target.span,
                        format!("cannot assign to field `{field}` through a shared reference"),
                    ));
                }
                if through_mut.is_none() && self.is_borrowed(root_id) {
                    return Err(self.error(
                        target.span,
                        format!("cannot assign to `{root_name}` because it is borrowed"),
                    ));
                }
                let field_ty = struct_field_ty(
                    self.file,
                    self.src,
                    self.prefix,
                    self.tables,
                    &peeled,
                    field,
                    *field_span,
                )?;
                target.ty = Some(field_ty.clone());
                Ok(field_ty)
            }
            _ => Err(self.error(target.span, "invalid assignment target")),
        }
    }

    fn check_place_writable(
        &mut self,
        expr: &mut Expr,
        span: Span,
    ) -> Result<(Ty, bool, u32, String), CompileError> {
        match &mut expr.kind {
            ExprKind::Name(name) => {
                let var = self.lookup(name).ok_or_else(|| {
                    self.error(span, format!("undefined variable `{name}`"))
                })?;
                if self.is_mutably_borrowed(var.id) {
                    return Err(self.error(
                        span,
                        format!("use of mutably borrowed `{name}`"),
                    ));
                }
                let place = Place {
                    var_id: var.id,
                    name: name.clone(),
                    field: None,
                    lifetime: var.scope_depth,
                };
                self.check_live(&place, span)?;
                let ty = var.ty.clone();
                let writable = var.mutable
                    || matches!(ty, Ty::Ref { mutable: true, .. });
                let id = var.id;
                expr.ty = Some(ty.clone());
                Ok((ty, writable, id, name.clone()))
            }
            ExprKind::Field {
                base,
                field,
                field_span,
            } => {
                let (base_ty, writable, root_id, root_name) =
                    self.check_place_writable(base, span)?;
                let (peeled, through_mut) = peel_ref(&base_ty);
                let writable = writable && through_mut != Some(false);
                let field_ty = struct_field_ty(
                    self.file,
                    self.src,
                    self.prefix,
                    self.tables,
                    &peeled,
                    field,
                    *field_span,
                )?;
                expr.ty = Some(field_ty.clone());
                Ok((field_ty, writable, root_id, root_name))
            }
            _ => Err(self.error(span, "invalid assignment target")),
        }
    }

    fn check_stmts(&mut self, stmts: &mut [Stmt], fn_ret: &Ty) -> Result<(), CompileError> {
        for stmt in stmts {
            self.check_stmt(stmt, fn_ret)?;
        }
        Ok(())
    }

    fn check_stmt(&mut self, stmt: &mut Stmt, fn_ret: &Ty) -> Result<(), CompileError> {
        match stmt {
            Stmt::Let {
                mutable,
                name,
                name_span,
                ty,
                value,
                ..
            } => {
                let want = resolve_type(
                    self.file,
                    self.src,
                    self.prefix,
                    &ty.kind,
                    ty.span,
                    self.tables,
                )?;
                ty.resolved = Some(want.clone());
                let info = self.check_expr(value, Some(&want), Access::Value)?;
                if !assignable(&want, &info.ty) {
                    return Err(self.error(
                        value.span,
                        format!(
                            "expected `{}`, found `{}`",
                            want.display(),
                            info.ty.display()
                        ),
                    ));
                }
                if self.scopes.last().unwrap().contains_key(name) {
                    return Err(self.error(
                        *name_span,
                        format!("duplicate variable `{name}` in this scope"),
                    ));
                }
                let id = self.alloc_id();
                let depth = self.depth();
                let mut ref_lifetime = None;
                if matches!(want, Ty::Ref { .. }) {
                    ref_lifetime = self.bind_ref(id, &info, depth, value.span)?;
                }
                self.scopes.last_mut().unwrap().insert(
                    name.clone(),
                    Var {
                        id,
                        mutable: *mutable,
                        ty: want,
                        moved: false,
                        moved_fields: HashSet::new(),
                        scope_depth: depth,
                        ref_lifetime,
                    },
                );
                self.drop_temps();
                Ok(())
            }
            Stmt::Assign { target, value, .. } => {
                let want = self.check_assign_target(target)?;
                let info = self.check_expr(value, Some(&want), Access::Value)?;
                if !assignable(&want, &info.ty) {
                    return Err(self.error(
                        value.span,
                        format!(
                            "expected `{}`, found `{}`",
                            want.display(),
                            info.ty.display()
                        ),
                    ));
                }
                if let ExprKind::Name(name) = &target.kind {
                    let var_id = self.lookup(name).unwrap().id;
                    let holder_depth = self.lookup(name).unwrap().scope_depth;
                    self.loans.retain(|l| l.holder != Some(var_id));
                    let mut new_lt = None;
                    if matches!(want, Ty::Ref { .. }) {
                        new_lt = self.bind_ref(var_id, &info, holder_depth, value.span)?;
                    }
                    if let Some(var) = self.lookup_mut(name) {
                        var.moved = false;
                        var.moved_fields.clear();
                        var.ref_lifetime = new_lt;
                    }
                } else if let ExprKind::Field { field, .. } = &target.kind {
                    if let Some(root) = assign_root_name(target) {
                        if let Some(var) = self.lookup_mut(&root) {
                            var.moved_fields.remove(field);
                        }
                    }
                }
                self.drop_temps();
                Ok(())
            }
            Stmt::Return { value, span } => {
                if matches!(fn_ret, Ty::Slice { .. }) {
                    return Err(self.error(
                        *span,
                        format!(
                            "cannot return slice `{}`; returning a slice is not allowed (it would dangle)",
                            fn_ret.display()
                        ),
                    ));
                }
                if ty_contains_ref(fn_ret) {
                    return Err(self.error(
                        *span,
                        format!(
                            "cannot return reference `{}`; a reference must not outlive its referent",
                            fn_ret.display()
                        ),
                    ));
                }
                let info = self.check_expr(value, Some(fn_ret), Access::Value)?;
                if matches!(info.ty, Ty::Slice { .. }) {
                    return Err(self.error(
                        value.span,
                        format!(
                            "cannot return slice `{}`; returning a slice is not allowed (it would dangle)",
                            info.ty.display()
                        ),
                    ));
                }
                if info.ty != *fn_ret {
                    return Err(self.error(
                        *span,
                        format!(
                            "expected return type `{}`, found `{}`",
                            fn_ret.display(),
                            info.ty.display()
                        ),
                    ));
                }
                self.drop_temps();
                Ok(())
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                let info = self.check_expr(cond, Some(&Ty::I32), Access::Value)?;
                if info.ty != Ty::I32 {
                    return Err(self.error(
                        cond.span,
                        "if condition must be `i32` (0 is false, nonzero is true)",
                    ));
                }
                self.drop_temps();
                let saved_scopes = self.scopes.clone();
                let saved_loans = self.loans.clone();
                self.push_scope();
                self.check_stmts(then_body, fn_ret)?;
                self.pop_scope();
                let then_scopes = self.scopes.clone();
                self.scopes = saved_scopes;
                self.loans = saved_loans;
                if let Some(else_body) = else_body {
                    self.push_scope();
                    self.check_stmts(else_body, fn_ret)?;
                    self.pop_scope();
                }
                self.merge_moved(&then_scopes);
                Ok(())
            }
            Stmt::While { cond, body, .. } => {
                let info = self.check_expr(cond, Some(&Ty::I32), Access::Value)?;
                if info.ty != Ty::I32 {
                    return Err(self.error(
                        cond.span,
                        "while condition must be `i32` (0 is false, nonzero is true)",
                    ));
                }
                self.drop_temps();
                self.loop_floors.push(self.scopes.len() as u32);
                self.push_scope();
                self.check_stmts(body, fn_ret)?;
                self.pop_scope();
                self.loop_floors.pop();
                Ok(())
            }
            Stmt::Match { .. } => Ok(()),
            Stmt::Expr { expr, .. } => {
                self.check_expr(expr, None, Access::Value)?;
                self.drop_temps();
                Ok(())
            }
        }
    }

    fn check_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
        access: Access,
    ) -> Result<ExprInfo, CompileError> {
        if matches!(&expr.kind, ExprKind::Comptime { .. }) {
            let n = if let ExprKind::Comptime { inner } = &expr.kind {
                eval_const_i32(self.file, self.src, inner)?
            } else {
                unreachable!()
            };
            expr.kind = ExprKind::Int(n);
            expr.ty = Some(Ty::I32);
            return Ok(ExprInfo::of(Ty::I32));
        }
        if let Some(info) = self.check_variant_ctor_if_any(expr)? {
            expr.ty = Some(info.ty.clone());
            if let Some(want) = expected {
                if !assignable(want, &info.ty) {
                    return Err(self.error(
                        expr.span,
                        format!("expected `{}`, found `{}`", want.display(), info.ty.display()),
                    ));
                }
            }
            return Ok(info);
        }
        let info = match &mut expr.kind {
            ExprKind::Int(_) => ExprInfo::of(Ty::I32),
            ExprKind::Str(_) => ExprInfo::of(Ty::Str),
            ExprKind::Name(name) => {
                let var = self.lookup(name).ok_or_else(|| {
                    self.error(expr.span, format!("undefined variable `{name}`"))
                })?;
                if self.is_mutably_borrowed(var.id) {
                    return Err(self.error(
                        expr.span,
                        format!("use of mutably borrowed `{name}`"),
                    ));
                }
                let place = Place {
                    var_id: var.id,
                    name: name.clone(),
                    field: None,
                    lifetime: var.scope_depth,
                };
                let ty = var.ty.clone();
                let id = var.id;
                let is_ref = matches!(ty, Ty::Ref { .. });
                if access == Access::Value {
                    self.consume_place(&place, &ty, expr.span)?;
                } else {
                    self.check_live(&place, expr.span)?;
                }
                ExprInfo {
                    ty,
                    place: Some(place),
                    borrowed: None,
                    ref_from: if is_ref { Some(id) } else { None },
                }
            }
            ExprKind::Variant {
                path,
                discr,
                args,
                fields,
            } => {
                let (enum_ty, info) = lookup_variant(
                    self.file,
                    self.src,
                    self.prefix,
                    path,
                    self.tables,
                )?;
                if !args.is_empty() || !fields.is_empty() {
                    return Err(self.error(
                        expr.span,
                        format!(
                            "variant `{}` payload was not rewritten by the checker",
                            path.join()
                        ),
                    ));
                }
                match &info.payload {
                    PayloadKind::Unit => {}
                    PayloadKind::Tuple(tys) => {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "variant `{}` requires a tuple payload of {} field(s)",
                                path.join(),
                                tys.len()
                            ),
                        ));
                    }
                    PayloadKind::Struct(fs) => {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "variant `{}` requires a struct payload with {} field(s)",
                                path.join(),
                                fs.len()
                            ),
                        ));
                    }
                }
                *discr = Some(info.discr);
                ExprInfo::of(enum_ty)
            }
            ExprKind::UnaryNeg(inner) => {
                let t = self.check_expr(inner, Some(&Ty::I32), Access::Value)?;
                if t.ty != Ty::I32 {
                    return Err(self.error(expr.span, "unary `-` requires `i32`"));
                }
                match fold_arith(inner) {
                    Fold::Overflow => {
                        return Err(self.error(expr.span, "arithmetic overflowed `i32`"));
                    }
                    Fold::Value(v) if v.checked_neg().is_none() => {
                        return Err(self.error(expr.span, "arithmetic overflowed `i32`"));
                    }
                    _ => {}
                }
                ExprInfo::of(Ty::I32)
            }
            ExprKind::Borrow { inner, mutable } => {
                let inner_info = self.check_expr(inner, None, Access::Read)?;
                if matches!(inner_info.ty, Ty::Ref { .. }) {
                    return Err(self.error(
                        expr.span,
                        "cannot borrow a reference; reborrows are not in this compiler slice",
                    ));
                }
                let ty = Ty::Ref {
                    inner: Box::new(inner_info.ty.clone()),
                    mutable: *mutable,
                };
                if let Some(place) = &inner_info.place {
                    self.check_live(place, expr.span)?;
                    if *mutable {
                        let var = self.lookup_id(place.var_id).ok_or_else(|| {
                            self.error(expr.span, format!("undefined variable `{}`", place.name))
                        })?;
                        if !var.mutable {
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "cannot borrow `{}` as `&mut`, it is not `let mut`",
                                    place.name
                                ),
                            ));
                        }
                        if self.is_borrowed(place.var_id) {
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "cannot borrow `{}` as `&mut` because it is already borrowed",
                                    place.name
                                ),
                            ));
                        }
                    } else if self.is_mutably_borrowed(place.var_id) {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "cannot borrow `{}` because it is mutably borrowed",
                                place.name
                            ),
                        ));
                    }
                    self.loans.push(Loan {
                        target: place.var_id,
                        holder: None,
                        level: self.temp_level,
                        mutable: *mutable,
                    });
                    ExprInfo {
                        ty,
                        place: None,
                        borrowed: Some(place.clone()),
                        ref_from: None,
                    }
                } else {
                    ExprInfo {
                        ty,
                        place: None,
                        borrowed: None,
                        ref_from: None,
                    }
                }
            }
            ExprKind::Deref { inner } => {
                let inner_info = self.check_expr(inner, None, Access::Value)?;
                match inner_info.ty {
                    Ty::Ref { inner: t, mutable } => {
                        if access == Access::Value && !t.is_copy() {
                            return Err(self.error(
                                expr.span,
                                if mutable {
                                    "cannot move out of a mutable reference"
                                } else {
                                    "cannot move out of a shared reference"
                                },
                            ));
                        }
                        ExprInfo::of(*t)
                    }
                    other => {
                        return Err(self.error(
                            expr.span,
                            format!("cannot dereference `{}`", other.display()),
                        ));
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                let lt = self.check_expr(left, Some(&Ty::I32), Access::Value)?;
                let rt = self.check_expr(right, Some(&Ty::I32), Access::Value)?;
                if lt.ty != Ty::I32 || rt.ty != Ty::I32 {
                    return Err(self.error(
                        expr.span,
                        format!("operator `{}` requires `i32` operands", op.as_str()),
                    ));
                }
                match fold_binary(*op, left, right) {
                    Fold::Overflow => {
                        return Err(self.error(expr.span, "arithmetic overflowed `i32`"));
                    }
                    Fold::DivZero => {
                        return Err(self.error(expr.span, "division by zero"));
                    }
                    Fold::Value(_) | Fold::NotConst => {}
                }
                ExprInfo::of(Ty::I32)
            }
            ExprKind::Call {
                path,
                args,
                qual,
                param_tys,
                extern_c,
                type_args,
                inst_tys,
            } => {
                let sig = resolve_fn(self.file, self.src, self.prefix, path, self.tables)?;
                if !sig.vis_pub && !visible_here(self.prefix, &sig.qual) {
                    return Err(self.error(
                        path.span,
                        format!("function `{}` is private", path.join()),
                    ));
                }
                let nparams = if let Some(t) = &sig.template {
                    t.params.len()
                } else {
                    sig.params.len()
                };
                if nparams != args.len() {
                    return Err(self.error(
                        expr.span,
                        format!(
                            "function `{}` takes {} argument(s), but {} were given",
                            path.join(),
                            nparams,
                            args.len()
                        ),
                    ));
                }
                let (params, ret, inst) = if !sig.type_params.is_empty() {
                    if type_args.is_empty() {
                        return Err(self.error(
                            path.span,
                            format!(
                                "missing type argument for `{}`; expected `{}::<{}>`",
                                path.join(),
                                path.join(),
                                sig.type_params.join(", ")
                            ),
                        ));
                    }
                    if type_args.len() != sig.type_params.len() {
                        return Err(self.error(
                            path.span,
                            format!(
                                "function `{}` takes {} type argument(s), but {} were given",
                                path.join(),
                                sig.type_params.len(),
                                type_args.len()
                            ),
                        ));
                    }
                    let mut inst = Vec::new();
                    for ta in type_args.iter_mut() {
                        let ty = resolve_type(
                            self.file,
                            self.src,
                            self.prefix,
                            &ta.kind,
                            ta.span,
                            self.tables,
                        )?;
                        ta.resolved = Some(ty.clone());
                        inst.push(ty);
                    }
                    let mut map = HashMap::new();
                    for (p, a) in sig.type_params.iter().zip(inst.iter()) {
                        map.insert(p.clone(), ty_to_kind(a));
                    }
                    let tmpl = sig.template.as_ref().unwrap();
                    for (bound, ty) in tmpl.bounds.iter().zip(inst.iter()) {
                        if let Some(tr) = bound {
                            if !type_implements(self.tables, ty, tr) {
                                return Err(self.error(
                                    path.span,
                                    format!(
                                        "type `{}` does not implement trait `{tr}`",
                                        ty.display()
                                    ),
                                ));
                            }
                        }
                    }
                    let mut params = Vec::new();
                    for p in &tmpl.params {
                        let k = subst_kind(&p.ty.kind, &map);
                        params.push(resolve_type(
                            self.file,
                            self.src,
                            self.prefix,
                            &k,
                            p.ty.span,
                            self.tables,
                        )?);
                    }
                    let rk = subst_kind(&tmpl.ret.kind, &map);
                    let ret = resolve_type(
                        self.file,
                        self.src,
                        self.prefix,
                        &rk,
                        tmpl.ret.span,
                        self.tables,
                    )?;
                    instantiate_fn(
                        self.file,
                        self.src,
                        self.prefix,
                        sig,
                        &inst,
                        self.tables,
                    )?;
                    (params, ret, Some(inst))
                } else {
                    if !type_args.is_empty() {
                        return Err(self.error(
                            path.span,
                            format!(
                                "function `{}` takes 0 type argument(s), but {} were given",
                                path.join(),
                                type_args.len()
                            ),
                        ));
                    }
                    (sig.params.clone(), sig.ret.clone(), None)
                };
                let q = sig.qual.clone();
                let is_extern = sig.extern_c;
                let check_const_contracts = !sig.extern_c && sig.type_params.is_empty();
                let param_names = sig.param_names.clone();
                let requires = sig.requires.clone();
                let ensures = sig.ensures.clone();
                let const_body = sig.const_body.clone();
                self.temp_level += 1;
                for (arg, want) in args.iter_mut().zip(params.iter()) {
                    let got = self.check_expr(arg, Some(want), Access::Value)?;
                    if !assignable(want, &got.ty) {
                        self.temp_level -= 1;
                        return Err(self.error(
                            arg.span,
                            format!(
                                "expected `{}`, found `{}`",
                                want.display(),
                                got.ty.display()
                            ),
                        ));
                    }
                }
                self.temp_level -= 1;
                self.drop_temps_to(self.temp_level);
                if check_const_contracts {
                    check_constant_contracts(
                        self.file,
                        self.src,
                        path.span,
                        &param_names,
                        args,
                        requires.as_ref(),
                        ensures.as_ref(),
                        const_body.as_ref(),
                    )?;
                }
                *qual = Some(q);
                *param_tys = Some(params);
                *extern_c = is_extern;
                *inst_tys = inst;
                ExprInfo::of(ret)
            }
            ExprKind::Spawn {
                path,
                qual,
                extern_c,
            } => {
                let sig = resolve_fn(self.file, self.src, self.prefix, path, self.tables)?;
                if !sig.vis_pub && !visible_here(self.prefix, &sig.qual) {
                    return Err(self.error(
                        path.span,
                        format!("function `{}` is private", path.join()),
                    ));
                }
                if path.join() == "main" || sig.qual == ["main"] {
                    return Err(self.error(path.span, "cannot spawn `main`"));
                }
                if !sig.type_params.is_empty() {
                    return Err(self.error(
                        path.span,
                        format!("cannot spawn generic function `{}`", path.join()),
                    ));
                }
                let nparams = sig.params.len();
                if nparams != 0 {
                    return Err(self.error(
                        expr.span,
                        format!(
                            "spawn requires a function with no arguments, but `{}` takes {}",
                            path.join(),
                            nparams
                        ),
                    ));
                }
                if sig.ret != Ty::I32 {
                    return Err(self.error(
                        expr.span,
                        format!(
                            "spawn requires a function that returns `i32`, but `{}` returns `{}`",
                            path.join(),
                            sig.ret.display()
                        ),
                    ));
                }
                *qual = Some(sig.qual.clone());
                *extern_c = sig.extern_c;
                ExprInfo::of(Ty::I32)
            }
            ExprKind::MethodCall {
                base,
                method,
                method_span,
                args,
                callee,
                param_tys,
            } => {
                let recv = self.check_expr(base, None, Access::Value)?;
                if !args.is_empty() {
                    return Err(self.error(
                        args[0].span,
                        "this compiler slice allows only `self` as a method argument",
                    ));
                }
                let found = self
                    .tables
                    .impls
                    .iter()
                    .find(|e| e.self_ty == recv.ty && e.method_name == *method)
                    .cloned();
                let entry = match found {
                    Some(e) => e,
                    None => {
                        return Err(self.error(
                            *method_span,
                            format!(
                                "no method `{method}` on type `{}`",
                                recv.ty.display()
                            ),
                        ));
                    }
                };
                *callee = Some(entry.path);
                *param_tys = Some(vec![entry.self_ty.clone()]);
                ExprInfo::of(entry.ret)
            }
            ExprKind::Field {
                base,
                field,
                field_span,
            } => {
                let base_info = self.check_expr(base, None, Access::Read)?;
                let mut bt = base_info.ty.clone();
                let mut through_ref = false;
                if let Ty::Ref { inner, .. } = bt {
                    through_ref = true;
                    bt = *inner;
                }
                match &bt {
                    Ty::Struct(qual) | Ty::Inst { path: qual, .. } => {
                        let info = self.tables.structs.get(&key(qual)).unwrap();
                        let inst_args: Vec<Ty> = match &bt {
                            Ty::Inst { args, .. } => args.clone(),
                            _ => Vec::new(),
                        };
                        let fields = inst_fields(
                            self.file,
                            self.src,
                            self.prefix,
                            info,
                            &inst_args,
                            self.tables,
                        )?;
                        let field_ty = match fields.iter().find(|(n, _, _)| n == field) {
                            Some((_, ty, _)) => ty.clone(),
                            None => {
                                return Err(self.error(
                                    *field_span,
                                    format!("no field `{field}` on struct `{}`", qual.join("::")),
                                ));
                            }
                        };
                        let mut place = base_info.place.clone();
                        if let Some(p) = &mut place {
                            if p.field.is_none() {
                                p.field = Some(field.clone());
                            }
                        }
                        if through_ref && access == Access::Value && !field_ty.is_copy() {
                            return Err(self.error(
                                expr.span,
                                "cannot move out of a shared reference",
                            ));
                        }
                        if access == Access::Value {
                            if let Some(p) = &place {
                                self.consume_place(p, &field_ty, expr.span)?;
                            }
                        } else if let Some(p) = &place {
                            self.check_live(p, expr.span)?;
                        }
                        ExprInfo {
                            ty: field_ty,
                            place,
                            borrowed: None,
                            ref_from: None,
                        }
                    }
                    other => {
                        return Err(self.error(
                            base.span,
                            format!("field access requires a struct, found `{}`", other.display()),
                        ));
                    }
                }
            }
            ExprKind::Index { base, index } => {
                let bt = self.check_expr(base, None, Access::Read)?;
                let it = self.check_expr(index, Some(&Ty::I32), Access::Value)?;
                if it.ty != Ty::I32 {
                    return Err(self.error(index.span, "array index must be `i32`"));
                }
                let elem = match &bt.ty {
                    Ty::Array { elem, len } => {
                        if let ExprKind::Int(n) = index.kind {
                            if n < 0 || (n as i32) >= *len {
                                return Err(self.error(
                                    index.span,
                                    format!("index `{n}` is out of bounds for array of length {len}"),
                                ));
                            }
                        }
                        *elem.clone()
                    }
                    Ty::Slice { elem } => *elem.clone(),
                    Ty::Ref { inner, mutable } => {
                        return Err(self.error(
                            base.span,
                            format!(
                                "cannot index `{}`",
                                Ty::Ref {
                                    inner: inner.clone(),
                                    mutable: *mutable,
                                }
                                .display()
                            ),
                        ));
                    }
                    other => {
                        return Err(self.error(
                            base.span,
                            format!("cannot index `{}`", other.display()),
                        ));
                    }
                };
                if access == Access::Value && !elem.is_copy() {
                    return Err(self.error(expr.span, "cannot move out of index"));
                }
                if let Some(p) = &bt.place {
                    self.check_live(p, base.span)?;
                }
                ExprInfo::of(elem)
            }
            ExprKind::StructLit {
                path,
                fields,
                qual,
                type_args,
                inst_tys,
            } => {
                let resolved = resolve_named_type(
                    self.file,
                    self.src,
                    self.prefix,
                    path,
                    self.tables,
                )?;
                let k = key(&resolved);
                let info = self.tables.structs.get(&k).ok_or_else(|| {
                    self.error(path.span, format!("`{}` is not a struct", path.join()))
                })?;
                if !info.vis_pub && !visible_here(self.prefix, &info.qual) {
                    return Err(self.error(
                        path.span,
                        format!("struct `{}` is private", path.join()),
                    ));
                }
                let inst = if !info.type_params.is_empty() {
                    if type_args.is_empty() {
                        return Err(self.error(
                            path.span,
                            format!(
                                "missing type argument for `{}`; expected `{}::<{}>`",
                                path.join(),
                                path.join(),
                                info.type_params.join(", ")
                            ),
                        ));
                    }
                    if type_args.len() != info.type_params.len() {
                        return Err(self.error(
                            path.span,
                            format!(
                                "type `{}` takes {} type argument(s), but {} were given",
                                path.join(),
                                info.type_params.len(),
                                type_args.len()
                            ),
                        ));
                    }
                    let mut inst = Vec::new();
                    for ta in type_args.iter_mut() {
                        let ty = resolve_type(
                            self.file,
                            self.src,
                            self.prefix,
                            &ta.kind,
                            ta.span,
                            self.tables,
                        )?;
                        ta.resolved = Some(ty.clone());
                        inst.push(ty);
                    }
                    inst
                } else {
                    if !type_args.is_empty() {
                        return Err(self.error(
                            path.span,
                            format!(
                                "type `{}` takes 0 type argument(s), but {} were given",
                                path.join(),
                                type_args.len()
                            ),
                        ));
                    }
                    Vec::new()
                };
                let resolved_fields = inst_fields(
                    self.file,
                    self.src,
                    self.prefix,
                    info,
                    &inst,
                    self.tables,
                )?;
                let field_tys: Vec<(String, Ty)> =
                    resolved_fields.iter().map(|(n, t, _)| (n.clone(), t.clone())).collect();
                let required: Vec<(String, Span)> =
                    resolved_fields.iter().map(|(n, _, s)| (n.clone(), *s)).collect();
                let mut seen = HashSet::new();
                for f in fields.iter_mut() {
                    if !seen.insert(f.name.clone()) {
                        return Err(self.error(
                            f.name_span,
                            format!("duplicate field `{}` in struct literal", f.name),
                        ));
                    }
                    let want = field_tys
                        .iter()
                        .find(|(n, _)| n == &f.name)
                        .map(|(_, ty)| ty.clone())
                        .ok_or_else(|| {
                            self.error(
                                f.name_span,
                                format!("no field `{}` on struct `{}`", f.name, path.join()),
                            )
                        })?;
                    let got = self.check_expr(&mut f.value, Some(&want), Access::Value)?;
                    if !assignable(&want, &got.ty) {
                        return Err(self.error(
                            f.value.span,
                            format!(
                                "expected `{}`, found `{}`",
                                want.display(),
                                got.ty.display()
                            ),
                        ));
                    }
                }
                for (n, span) in &required {
                    if !seen.contains(n) {
                        return Err(self.error(
                            *span,
                            format!("missing field `{n}` in struct literal for `{}`", path.join()),
                        ));
                    }
                }
                *qual = Some(resolved.clone());
                *inst_tys = if inst.is_empty() { None } else { Some(inst.clone()) };
                if inst.is_empty() {
                    ExprInfo::of(Ty::Struct(resolved))
                } else {
                    let ty = Ty::Inst {
                        path: resolved,
                        args: inst,
                    };
                    record_mono_struct(self.tables, &ty, &resolved_fields);
                    ExprInfo::of(ty)
                }
            }
            ExprKind::ArrayLit { elems } => {
                let (elem_ty, len) = match expected {
                    Some(Ty::Array { elem, len }) => {
                        if *len != elems.len() as i32 {
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "expected array of length {len}, found {} element(s)",
                                    elems.len()
                                ),
                            ));
                        }
                        (*elem.clone(), *len)
                    }
                    Some(Ty::Slice { elem }) => {
                        if elems.is_empty() {
                            return Err(self.error(expr.span, "array literal cannot be empty"));
                        }
                        (*elem.clone(), elems.len() as i32)
                    }
                    _ => {
                        if elems.is_empty() {
                            return Err(self.error(
                                expr.span,
                                "cannot infer type of empty array literal",
                            ));
                        }
                        let first = self.check_expr(&mut elems[0], None, Access::Value)?;
                        (first.ty, elems.len() as i32)
                    }
                };
                let range_start = if expected.is_none() { 1 } else { 0 };
                for elem in elems.iter_mut().skip(range_start) {
                    let got = self.check_expr(elem, Some(&elem_ty), Access::Value)?;
                    if !assignable(&elem_ty, &got.ty) {
                        return Err(self.error(
                            elem.span,
                            format!(
                                "expected `{}`, found `{}`",
                                elem_ty.display(),
                                got.ty.display()
                            ),
                        ));
                    }
                }
                ExprInfo::of(Ty::Array {
                    elem: Box::new(elem_ty),
                    len,
                })
            }
            ExprKind::Comptime { .. } => unreachable!("folded before match"),
            ExprKind::Match { scrutinee, arms } => {
                let ty = self.check_match(expr.span, scrutinee, arms, expected)?;
                ExprInfo::of(ty)
            }
        };
        expr.ty = Some(info.ty.clone());
        if let Some(want) = expected {
            if !assignable(want, &info.ty) {
                return Err(self.error(
                    expr.span,
                    format!("expected `{}`, found `{}`", want.display(), info.ty.display()),
                ));
            }
        }
        Ok(info)
    }

    fn check_variant_ctor_if_any(
        &mut self,
        expr: &mut Expr,
    ) -> Result<Option<ExprInfo>, CompileError> {
        enum CtorForm {
            Tuple,
            Struct,
        }
        let (form, path, has_targs) = match &expr.kind {
            ExprKind::Call { path, type_args, .. } => {
                (CtorForm::Tuple, path.clone(), !type_args.is_empty())
            }
            ExprKind::StructLit { path, type_args, .. } => {
                (CtorForm::Struct, path.clone(), !type_args.is_empty())
            }
            _ => return Ok(None),
        };
        if has_targs {
            if try_lookup_variant(self.file, self.src, self.prefix, &path, self.tables)?.is_some() {
                return Err(self.error(
                    path.span,
                    "type arguments are not allowed on enum variants",
                ));
            }
            return Ok(None);
        }
        let Some((enum_ty, info)) =
            try_lookup_variant(self.file, self.src, self.prefix, &path, self.tables)?
        else {
            return Ok(None);
        };
        match form {
            CtorForm::Tuple => self.check_tuple_variant_ctor(expr, enum_ty, info).map(Some),
            CtorForm::Struct => self.check_struct_variant_ctor(expr, enum_ty, info).map(Some),
        }
    }

    fn check_tuple_variant_ctor(
        &mut self,
        expr: &mut Expr,
        enum_ty: Ty,
        info: VariantInfo,
    ) -> Result<ExprInfo, CompileError> {
        let (path, mut args) = match &mut expr.kind {
            ExprKind::Call { path, args, .. } => (path.clone(), std::mem::take(args)),
            _ => unreachable!("tuple ctor from Call"),
        };
        let tys = match &info.payload {
            PayloadKind::Tuple(tys) => tys.clone(),
            PayloadKind::Unit => {
                return Err(self.error(
                    expr.span,
                    format!(
                        "variant `{}` has no payload; matching the wrong payload shape",
                        path.join()
                    ),
                ));
            }
            PayloadKind::Struct(_) => {
                return Err(self.error(
                    expr.span,
                    format!(
                        "variant `{}` has a struct payload; use `{} {{ field: expr }}`",
                        path.join(),
                        path.join()
                    ),
                ));
            }
        };
        if args.len() != tys.len() {
            return Err(self.error(
                expr.span,
                format!(
                    "variant `{}` takes {} field(s), but {} were given",
                    path.join(),
                    tys.len(),
                    args.len()
                ),
            ));
        }
        for (arg, want) in args.iter_mut().zip(tys.iter()) {
            let got = self.check_expr(arg, Some(want), Access::Value)?;
            if !assignable(want, &got.ty) {
                return Err(self.error(
                    arg.span,
                    format!("expected `{}`, found `{}`", want.display(), got.ty.display()),
                ));
            }
        }
        expr.kind = ExprKind::Variant {
            path,
            discr: Some(info.discr),
            args,
            fields: Vec::new(),
        };
        Ok(ExprInfo::of(enum_ty))
    }

    fn check_struct_variant_ctor(
        &mut self,
        expr: &mut Expr,
        enum_ty: Ty,
        info: VariantInfo,
    ) -> Result<ExprInfo, CompileError> {
        let (path, mut fields) = match &mut expr.kind {
            ExprKind::StructLit { path, fields, .. } => (path.clone(), std::mem::take(fields)),
            _ => unreachable!("struct ctor from StructLit"),
        };
        let expected = match &info.payload {
            PayloadKind::Struct(fs) => fs.clone(),
            PayloadKind::Unit => {
                return Err(self.error(
                    expr.span,
                    format!(
                        "variant `{}` has no payload; matching the wrong payload shape",
                        path.join()
                    ),
                ));
            }
            PayloadKind::Tuple(_) => {
                return Err(self.error(
                    expr.span,
                    format!(
                        "variant `{}` has a tuple payload; use `{}(expr)`",
                        path.join(),
                        path.join()
                    ),
                ));
            }
        };
        let mut seen = HashSet::new();
        for f in &fields {
            if !seen.insert(f.name.clone()) {
                return Err(self.error(
                    f.name_span,
                    format!("duplicate field `{}` in variant `{}`", f.name, path.join()),
                ));
            }
            if !expected.iter().any(|(n, _)| n == &f.name) {
                return Err(self.error(
                    f.name_span,
                    format!("no field `{}` on variant `{}`", f.name, path.join()),
                ));
            }
        }
        for (name, want) in &expected {
            let Some(f) = fields.iter_mut().find(|f| &f.name == name) else {
                return Err(self.error(
                    expr.span,
                    format!("missing field `{name}` on variant `{}`", path.join()),
                ));
            };
            let got = self.check_expr(&mut f.value, Some(want), Access::Value)?;
            if !assignable(want, &got.ty) {
                return Err(self.error(
                    f.value.span,
                    format!("expected `{}`, found `{}`", want.display(), got.ty.display()),
                ));
            }
        }
        expr.kind = ExprKind::Variant {
            path,
            discr: Some(info.discr),
            args: Vec::new(),
            fields,
        };
        Ok(ExprInfo::of(enum_ty))
    }

    fn check_pat_shape(
        &self,
        path: &Path,
        form: PatForm,
        binds: &[crate::ast::PatBind],
        payload: &PayloadKind,
    ) -> Result<(), CompileError> {
        match (form, payload) {
            (PatForm::Unit, PayloadKind::Unit) => Ok(()),
            (PatForm::Tuple, PayloadKind::Tuple(tys)) => {
                if binds.len() != tys.len() {
                    return Err(self.error(
                        path.span,
                        format!(
                            "pattern `{}` binds {} field(s), but variant has {}",
                            path.join(),
                            binds.len(),
                            tys.len()
                        ),
                    ));
                }
                Ok(())
            }
            (PatForm::Struct, PayloadKind::Struct(fs)) => {
                let mut seen = HashSet::new();
                for b in binds {
                    let Some(field) = &b.field else {
                        return Err(self.error(b.span, "struct pattern field is missing a name"));
                    };
                    if !seen.insert(field.clone()) {
                        return Err(self.error(
                            b.span,
                            format!("duplicate field `{field}` in pattern `{}`", path.join()),
                        ));
                    }
                    if !fs.iter().any(|(n, _)| n == field) {
                        return Err(self.error(
                            b.span,
                            format!("no field `{field}` on variant `{}`", path.join()),
                        ));
                    }
                }
                for (name, _) in fs {
                    if !binds.iter().any(|b| b.field.as_ref() == Some(name)) {
                        return Err(self.error(
                            path.span,
                            format!("missing field `{name}` in pattern `{}`", path.join()),
                        ));
                    }
                }
                Ok(())
            }
            (PatForm::Unit, PayloadKind::Tuple(tys)) => Err(self.error(
                path.span,
                format!(
                    "variant `{}` has a tuple payload of {} field(s); matching the wrong payload shape",
                    path.join(),
                    tys.len()
                ),
            )),
            (PatForm::Unit, PayloadKind::Struct(_)) => Err(self.error(
                path.span,
                format!(
                    "variant `{}` has a struct payload; matching the wrong payload shape",
                    path.join()
                ),
            )),
            (PatForm::Tuple, PayloadKind::Unit) => Err(self.error(
                path.span,
                format!(
                    "variant `{}` has no payload; matching the wrong payload shape",
                    path.join()
                ),
            )),
            (PatForm::Tuple, PayloadKind::Struct(_)) => Err(self.error(
                path.span,
                format!(
                    "variant `{}` has a struct payload; matching the wrong payload shape",
                    path.join()
                ),
            )),
            (PatForm::Struct, PayloadKind::Unit) => Err(self.error(
                path.span,
                format!(
                    "variant `{}` has no payload; matching the wrong payload shape",
                    path.join()
                ),
            )),
            (PatForm::Struct, PayloadKind::Tuple(_)) => Err(self.error(
                path.span,
                format!(
                    "variant `{}` has a tuple payload; matching the wrong payload shape",
                    path.join()
                ),
            )),
        }
    }

    fn bind_pat_payload(
        &mut self,
        payload: &PayloadKind,
        binds: &[crate::ast::PatBind],
    ) -> Result<(), CompileError> {
        let mut names = HashSet::new();
        match payload {
            PayloadKind::Unit => Ok(()),
            PayloadKind::Tuple(tys) => {
                for (b, ty) in binds.iter().zip(tys.iter()) {
                    self.insert_pat_bind(&b.name, b.span, ty, &mut names)?;
                }
                Ok(())
            }
            PayloadKind::Struct(fs) => {
                for b in binds {
                    let field = b.field.as_ref().expect("struct bind field");
                    let ty = fs
                        .iter()
                        .find(|(n, _)| n == field)
                        .map(|(_, t)| t)
                        .expect("checked field");
                    self.insert_pat_bind(&b.name, b.span, ty, &mut names)?;
                }
                Ok(())
            }
        }
    }

    fn insert_pat_bind(
        &mut self,
        name: &str,
        span: Span,
        ty: &Ty,
        names: &mut HashSet<String>,
    ) -> Result<(), CompileError> {
        if name == "_" {
            return Ok(());
        }
        if !names.insert(name.to_string()) {
            return Err(self.error(span, format!("duplicate pattern binding `{name}`")));
        }
        if self.scopes.last().unwrap().contains_key(name) {
            return Err(self.error(span, format!("duplicate pattern binding `{name}`")));
        }
        let id = self.alloc_id();
        let depth = self.depth();
        self.scopes.last_mut().unwrap().insert(
            name.to_string(),
            Var {
                id,
                mutable: false,
                ty: ty.clone(),
                moved: false,
                moved_fields: HashSet::new(),
                scope_depth: depth,
                ref_lifetime: None,
            },
        );
        Ok(())
    }

    fn check_match(
        &mut self,
        match_span: Span,
        scrutinee: &mut Expr,
        arms: &mut [MatchArm],
        expected: Option<&Ty>,
    ) -> Result<Ty, CompileError> {
        let st = self.check_expr(scrutinee, None, Access::Value)?;
        let enum_qual = match &st.ty {
            Ty::Enum { path, .. } => path.clone(),
            other => {
                return Err(self.error(
                    scrutinee.span,
                    format!("`match` requires an enum, found `{}`", other.display()),
                ));
            }
        };
        let info = self.tables.enums.get(&key(&enum_qual)).unwrap();
        if arms.is_empty() {
            return Err(self.error(match_span, "`match` needs at least one arm"));
        }
        let variants: Vec<String> = info.variants.iter().map(|v| v.name.clone()).collect();
        let mut covered: HashSet<String> = HashSet::new();
        let mut has_wild = false;
        let mut arm_ty: Option<Ty> = expected.cloned();
        for arm in arms.iter_mut() {
            let payload = match &arm.pat {
                Pat::Wild { span } => {
                    if has_wild {
                        return Err(self.error(*span, "unreachable `_` pattern"));
                    }
                    has_wild = true;
                    None
                }
                Pat::Variant { path, form, binds } => {
                    let (ty, vinfo) = lookup_variant(
                        self.file,
                        self.src,
                        self.prefix,
                        path,
                        self.tables,
                    )?;
                    if ty != st.ty {
                        return Err(self.error(
                            path.span,
                            format!(
                                "pattern `{}` does not match scrutinee type `{}`",
                                path.join(),
                                st.ty.display()
                            ),
                        ));
                    }
                    let vname = path.segments.last().unwrap();
                    if !covered.insert(vname.clone()) {
                        return Err(self.error(
                            path.span,
                            format!("unreachable pattern `{}`", path.join()),
                        ));
                    }
                    self.check_pat_shape(path, *form, binds, &vinfo.payload)?;
                    Some((vinfo.payload, binds.clone()))
                }
            };
            self.push_scope();
            if let Some((payload, binds)) = payload {
                self.bind_pat_payload(&payload, &binds)?;
            }
            let bt = self.check_expr(&mut arm.body, arm_ty.as_ref(), Access::Value)?;
            self.pop_scope();
            match &arm_ty {
                None => arm_ty = Some(bt.ty),
                Some(want) if assignable(want, &bt.ty) => {}
                Some(want) => {
                    return Err(self.error(
                        arm.body.span,
                        format!(
                            "match arm has type `{}`, expected `{}`",
                            bt.ty.display(),
                            want.display()
                        ),
                    ));
                }
            }
        }
        if !has_wild {
            for v in &variants {
                if !covered.contains(v) {
                    return Err(self.error(
                        match_span,
                        format!(
                            "non-exhaustive `match`: variant `{}` of `{}` is not covered",
                            v,
                            enum_qual.join("::")
                        ),
                    ));
                }
            }
        }
        arm_ty.ok_or_else(|| self.error(scrutinee.span, "cannot infer type of `match`"))
    }
}

fn peel_ref(ty: &Ty) -> (Ty, Option<bool>) {
    match ty {
        Ty::Ref { inner, mutable } => ((**inner).clone(), Some(*mutable)),
        other => (other.clone(), None),
    }
}

fn assign_root_name(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Name(n) => Some(n.clone()),
        ExprKind::Field { base, .. } => assign_root_name(base),
        _ => None,
    }
}

fn struct_field_ty(
    file: &str,
    src: &str,
    prefix: &[String],
    tables: &Tables,
    ty: &Ty,
    field: &str,
    field_span: Span,
) -> Result<Ty, CompileError> {
    match ty {
        Ty::Struct(qual) | Ty::Inst { path: qual, .. } => {
            let info = tables.structs.get(&key(qual)).ok_or_else(|| {
                CompileError::at(
                    file,
                    src,
                    field_span,
                    format!("no field `{field}` on type `{}`", ty.display()),
                )
            })?;
            let inst_args: Vec<Ty> = match ty {
                Ty::Inst { args, .. } => args.clone(),
                _ => Vec::new(),
            };
            let fields = inst_fields(file, src, prefix, info, &inst_args, tables)?;
            match fields.iter().find(|(n, _, _)| n == field) {
                Some((_, fty, _)) => Ok(fty.clone()),
                None => Err(CompileError::at(
                    file,
                    src,
                    field_span,
                    format!("no field `{field}` on struct `{}`", qual.join("::")),
                )),
            }
        }
        other => Err(CompileError::at(
            file,
            src,
            field_span,
            format!("cannot assign field `{field}` on `{}`", other.display()),
        )),
    }
}

fn assignable(want: &Ty, got: &Ty) -> bool {
    if want == got {
        return true;
    }
    match (want, got) {
        (Ty::Slice { elem: w }, Ty::Array { elem: g, .. }) => w == g,
        _ => false,
    }
}

fn visible_here(current_mod: &[String], item_qual: &[String]) -> bool {
    if item_qual.len() == current_mod.len() + 1 && item_qual[..current_mod.len()] == *current_mod {
        return true;
    }
    false
}

fn resolve_fn<'a>(
    file: &str,
    src: &str,
    prefix: &[String],
    path: &Path,
    tables: &'a Tables,
) -> Result<&'a FnSig, CompileError> {
    if path.segments.len() == 1 {
        let mut local = prefix.to_vec();
        local.push(path.segments[0].clone());
        if let Some(s) = tables.fns.get(&key(&local)) {
            return Ok(s);
        }
        if let Some(s) = tables.fns.get(&path.segments[0]) {
            return Ok(s);
        }
    } else if let Some(s) = tables.fns.get(&path.join()) {
        return Ok(s);
    }
    Err(CompileError::at(
        file,
        src,
        path.span,
        format!("undefined function `{}`", path.join()),
    ))
}

fn lookup_enum_qual(prefix: &[String], enum_path: &Path, tables: &Tables) -> Option<Vec<String>> {
    let k = enum_path.join();
    if enum_path.segments.len() == 1 {
        let mut local = prefix.to_vec();
        local.push(enum_path.segments[0].clone());
        if tables.enums.contains_key(&key(&local)) {
            return Some(local);
        }
        if tables.enums.contains_key(&k) {
            return Some(enum_path.segments.clone());
        }
        return None;
    }
    if tables.enums.contains_key(&k) {
        Some(enum_path.segments.clone())
    } else {
        None
    }
}

fn try_lookup_variant(
    file: &str,
    src: &str,
    prefix: &[String],
    path: &Path,
    tables: &Tables,
) -> Result<Option<(Ty, VariantInfo)>, CompileError> {
    if path.segments.len() < 2 {
        return Ok(None);
    }
    let enum_path = Path {
        segments: path.segments[..path.segments.len() - 1].to_vec(),
        span: path.span,
    };
    let Some(qual) = lookup_enum_qual(prefix, &enum_path, tables) else {
        return Ok(None);
    };
    let info = tables.enums.get(&key(&qual)).unwrap();
    let vname = path.segments.last().unwrap();
    match info.variants.iter().find(|v| v.name == *vname) {
        Some(v) => Ok(Some((
            Ty::Enum {
                path: qual,
                copy: info.copy,
            },
            v.clone(),
        ))),
        None => Err(CompileError::at(
            file,
            src,
            path.span,
            format!("no variant `{vname}` on enum `{}`", qual.join("::")),
        )),
    }
}

fn lookup_variant(
    file: &str,
    src: &str,
    prefix: &[String],
    path: &Path,
    tables: &Tables,
) -> Result<(Ty, VariantInfo), CompileError> {
    if path.segments.len() < 2 {
        return Err(CompileError::at(
            file,
            src,
            path.span,
            format!(
                "expected enum variant `Enum::Variant`, found `{}`",
                path.join()
            ),
        ));
    }
    match try_lookup_variant(file, src, prefix, path, tables)? {
        Some(found) => Ok(found),
        None => {
            let enum_path = Path {
                segments: path.segments[..path.segments.len() - 1].to_vec(),
                span: path.span,
            };
            Err(CompileError::at(
                file,
                src,
                path.span,
                format!("`{}` is not an enum", enum_path.join()),
            ))
        }
    }
}

enum Fold {
    NotConst,
    Value(i32),
    Overflow,
    DivZero,
}

fn fold_arith(expr: &Expr) -> Fold {
    match &expr.kind {
        ExprKind::Int(n) => Fold::Value(*n),
        ExprKind::UnaryNeg(inner) => match fold_arith(inner) {
            Fold::Value(v) => v.checked_neg().map(Fold::Value).unwrap_or(Fold::Overflow),
            other => other,
        },
        ExprKind::Binary { op, left, right } => fold_binary(*op, left, right),
        _ => Fold::NotConst,
    }
}

fn fold_binary(op: BinOp, left: &Expr, right: &Expr) -> Fold {
    let l = fold_arith(left);
    let r = fold_arith(right);
    if matches!(op, BinOp::Div) {
        if let Fold::Value(0) = r {
            return Fold::DivZero;
        }
    }
    match (l, r) {
        (Fold::Overflow, _) | (_, Fold::Overflow) => Fold::Overflow,
        (Fold::DivZero, _) | (_, Fold::DivZero) => Fold::DivZero,
        (Fold::Value(a), Fold::Value(b)) => match op {
            BinOp::Add => a.checked_add(b).map(Fold::Value).unwrap_or(Fold::Overflow),
            BinOp::Sub => a.checked_sub(b).map(Fold::Value).unwrap_or(Fold::Overflow),
            BinOp::Mul => a.checked_mul(b).map(Fold::Value).unwrap_or(Fold::Overflow),
            BinOp::Div => a.checked_div(b).map(Fold::Value).unwrap_or(Fold::Overflow),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => Fold::NotConst,
        },
        _ => Fold::NotConst,
    }
}

fn eval_const_i32(file: &str, src: &str, expr: &Expr) -> Result<i32, CompileError> {
    eval_const_i32_env(file, src, expr, &HashMap::new(), false)
}

fn eval_contract(
    file: &str,
    src: &str,
    expr: &Expr,
    env: &HashMap<String, i32>,
) -> Result<i32, CompileError> {
    eval_const_i32_env(file, src, expr, env, true)
}

fn eval_const_i32_env(
    file: &str,
    src: &str,
    expr: &Expr,
    env: &HashMap<String, i32>,
    allow_cmp: bool,
) -> Result<i32, CompileError> {
    match &expr.kind {
        ExprKind::Int(n) => Ok(*n),
        ExprKind::Name(name) => env.get(name).copied().ok_or_else(|| {
            CompileError::at(
                file,
                src,
                expr.span,
                "comptime expression is not a compile-time integer",
            )
        }),
        ExprKind::Comptime { inner } => eval_const_i32_env(file, src, inner, env, allow_cmp),
        ExprKind::UnaryNeg(inner) => {
            let v = eval_const_i32_env(file, src, inner, env, allow_cmp)?;
            v.checked_neg().ok_or_else(|| {
                CompileError::at(
                    file,
                    src,
                    expr.span,
                    "comptime negation overflowed `i32`",
                )
            })
        }
        ExprKind::Binary { op, left, right } => {
            let l = eval_const_i32_env(file, src, left, env, allow_cmp)?;
            let r = eval_const_i32_env(file, src, right, env, allow_cmp)?;
            let overflow = "comptime arithmetic overflowed `i32`";
            match op {
                BinOp::Add => l.checked_add(r).ok_or_else(|| {
                    CompileError::at(file, src, expr.span, overflow)
                }),
                BinOp::Sub => l.checked_sub(r).ok_or_else(|| {
                    CompileError::at(file, src, expr.span, overflow)
                }),
                BinOp::Mul => l.checked_mul(r).ok_or_else(|| {
                    CompileError::at(file, src, expr.span, overflow)
                }),
                BinOp::Div => {
                    if r == 0 {
                        Err(CompileError::at(
                            file,
                            src,
                            expr.span,
                            "division by zero in comptime expression",
                        ))
                    } else {
                        l.checked_div(r).ok_or_else(|| {
                            CompileError::at(file, src, expr.span, overflow)
                        })
                    }
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    if !allow_cmp {
                        return Err(CompileError::at(
                            file,
                            src,
                            expr.span,
                            "comparison operators are not compile-time integers in this compiler slice",
                        ));
                    }
                    let b = match op {
                        BinOp::Eq => l == r,
                        BinOp::Ne => l != r,
                        BinOp::Lt => l < r,
                        BinOp::Le => l <= r,
                        BinOp::Gt => l > r,
                        BinOp::Ge => l >= r,
                        _ => unreachable!(),
                    };
                    Ok(if b { 1 } else { 0 })
                }
            }
        }
        _ => Err(CompileError::at(
            file,
            src,
            expr.span,
            "comptime expression is not a compile-time integer",
        )),
    }
}

fn check_constant_contracts(
    file: &str,
    src: &str,
    call_span: Span,
    param_names: &[String],
    args: &[Expr],
    requires: Option<&Expr>,
    ensures: Option<&Expr>,
    const_body: Option<&Expr>,
) -> Result<(), CompileError> {
    if param_names.len() != args.len() {
        return Ok(());
    }
    let mut env = HashMap::new();
    for (name, arg) in param_names.iter().zip(args.iter()) {
        match eval_const_i32(file, src, arg) {
            Ok(n) => {
                env.insert(name.clone(), n);
            }
            Err(_) => return Ok(()),
        }
    }
    if let Some(req) = requires {
        match eval_contract(file, src, req, &env) {
            Ok(0) => {
                return Err(CompileError::at(
                    file,
                    src,
                    call_span,
                    "contract violation: `requires` does not hold for this constant call",
                ));
            }
            Ok(_) => {}
            Err(_) => {}
        }
    }
    if let (Some(ens), Some(body)) = (ensures, const_body) {
        if let Ok(result) = eval_contract(file, src, body, &env) {
            env.insert("result".into(), result);
            match eval_contract(file, src, ens, &env) {
                Ok(0) => {
                    return Err(CompileError::at(
                        file,
                        src,
                        call_span,
                        "contract violation: `ensures` does not hold for this constant call",
                    ));
                }
                Ok(_) | Err(_) => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lex, parse};

    fn check_src(src: &str) -> Result<(), CompileError> {
        let tokens = lex::tokenize(src)?;
        let mut program = parse::parse("t.sting", src, &tokens)?;
        check("t.sting", src, &mut program)
    }

    #[test]
    fn accepts_return_42() {
        check_src("fn main() -> i32 { return 42; }").unwrap();
    }

    #[test]
    fn rejects_unknown_type() {
        let err = check_src("fn main() -> foo { return 1; }").unwrap_err();
        assert!(err.message.contains("unknown type `foo`"));
        assert!(err.render().contains("t.sting:1:"));
    }

    #[test]
    fn rejects_missing_main() {
        let err = check_src("fn helper() -> i32 { return 1; }").unwrap_err();
        assert!(err.message.contains("missing `main`"));
    }

    #[test]
    fn accepts_struct_field() {
        check_src(
            "struct Point { x: i32, y: i32 } fn main() -> i32 { let p: Point = Point { x: 7, y: 9 }; return p.x; }",
        )
        .unwrap();
    }

    #[test]
    fn rejects_nonexhaustive_match() {
        let err = check_src(
            "enum C { A, B } fn main() -> i32 { return match C::A { C::A => 1, }; }",
        )
        .unwrap_err();
        assert!(err.message.contains("non-exhaustive"));
    }

    #[test]
    fn accepts_payload_match() {
        check_src(
            "enum E { A(i32) } fn main() -> i32 { return match E::A(7) { E::A(x) => x, }; }",
        )
        .unwrap();
    }

    #[test]
    fn rejects_wrong_payload_shape() {
        let err = check_src(
            "enum E { A(i32), B { x: i32 } } fn main() -> i32 { return match E::A(1) { E::A { x } => x, E::B { x } => x, }; }",
        )
        .unwrap_err();
        assert!(
            err.message.contains("wrong payload shape"),
            "{}",
            err.message
        );
    }

    #[test]
    fn nonexhaustive_match_points_at_match_not_variant() {
        let src = "enum C {\n    A,\n    B,\n}\nfn main() -> i32 {\n    return match C::A {\n        C::A => 1,\n    };\n}\n";
        let err = check_src(src).unwrap_err();
        let rendered = err.render();
        assert!(rendered.contains("non-exhaustive"));
        assert!(
            rendered.contains("t.sting:6:"),
            "diagnostic should point at the match, got:\n{rendered}"
        );
        assert!(
            !rendered.contains("t.sting:2:"),
            "diagnostic must not point only at the enum variant, got:\n{rendered}"
        );
    }

    #[test]
    fn rejects_slice_return_type() {
        let err = check_src(
            "fn id(s: [i32]) -> [i32] { return s; } fn main() -> i32 { return 0; }",
        )
        .unwrap_err();
        assert!(err.message.contains("cannot return slice"));
        assert!(err.render().contains("t.sting:1:"));
    }

    #[test]
    fn rejects_returning_array_as_slice() {
        let src = "fn first() -> [i32] {\n    let a: [i32; 2] = [1, 2];\n    return a;\n}\nfn main() -> i32 { return 0; }\n";
        let err = check_src(src).unwrap_err();
        assert!(err.message.contains("cannot return slice"));
        assert!(err.render().contains("t.sting:1:"));
    }

    #[test]
    fn i32_is_copy() {
        check_src("fn main() -> i32 { let a: i32 = 1; let b: i32 = a; return a + b; }").unwrap();
    }

    #[test]
    fn rejects_use_after_move() {
        let err = check_src(
            "struct Point { x: i32 } fn main() -> i32 { let p: Point = Point { x: 1 }; let q: Point = p; return p.x; }",
        )
        .unwrap_err();
        assert!(
            err.message.contains("use of moved value") || err.message.contains("moved field"),
            "{}",
            err.message
        );
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn rejects_double_move() {
        let err = check_src(
            "struct Point { x: i32 } fn main() -> i32 { let p: Point = Point { x: 1 }; let q: Point = p; let r: Point = p; return 0; }",
        )
        .unwrap_err();
        assert!(err.message.contains("use of moved value"), "{}", err.message);
    }

    #[test]
    fn rejects_use_of_moved_field() {
        let err = check_src(
            "struct Inner { n: i32 } struct Outer { inner: Inner } fn main() -> i32 { let o: Outer = Outer { inner: Inner { n: 1 } }; let i: Inner = o.inner; return o.inner.n; }",
        )
        .unwrap_err();
        assert!(err.message.contains("moved field"), "{}", err.message);
    }

    #[test]
    fn accepts_shared_borrow() {
        check_src(
            "struct Point { x: i32, y: i32 } fn get_x(p: &Point) -> i32 { return p.x; } fn main() -> i32 { let p: Point = Point { x: 8, y: 1 }; let r: &Point = &p; return get_x(r); }",
        )
        .unwrap();
    }

    #[test]
    fn rejects_mut_borrow_of_immutable() {
        let err = check_src("fn main() -> i32 { let x: i32 = 1; let r: &mut i32 = &mut x; return 0; }")
            .unwrap_err();
        assert!(
            err.message.contains("&mut") || err.message.contains("let mut"),
            "{}",
            err.message
        );
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn accepts_field_assign_on_mut_struct() {
        check_src(
            "struct Point { x: i32, y: i32 } fn main() -> i32 { let mut p: Point = Point { x: 1, y: 2 }; p.x = 7; return p.x; }",
        )
        .unwrap();
    }

    #[test]
    fn rejects_field_assign_on_immutable_struct() {
        let err = check_src(
            "struct Point { x: i32, y: i32 } fn main() -> i32 { let p: Point = Point { x: 1, y: 2 }; p.x = 7; return p.x; }",
        )
        .unwrap_err();
        assert!(
            err.message.contains("immutable") || err.message.contains("let mut"),
            "{}",
            err.message
        );
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn accepts_mut_ref_field_assign() {
        check_src(
            "struct Point { x: i32, y: i32 } fn set_x(p: &mut Point) -> i32 { p.x = 7; return p.x; } fn main() -> i32 { let mut p: Point = Point { x: 1, y: 2 }; return set_x(&mut p); }",
        )
        .unwrap();
    }

    #[test]
    fn rejects_overlapping_shared_and_mut() {
        let err = check_src(
            "struct Point { x: i32, y: i32 } fn main() -> i32 { let mut p: Point = Point { x: 1, y: 2 }; let r: &Point = &p; let m: &mut Point = &mut p; return r.x; }",
        )
        .unwrap_err();
        assert!(
            err.message.contains("borrow") || err.message.contains("&mut"),
            "{}",
            err.message
        );
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn rejects_use_while_mutably_borrowed() {
        let err = check_src(
            "struct Point { x: i32, y: i32 } fn main() -> i32 { let mut p: Point = Point { x: 1, y: 2 }; let m: &mut Point = &mut p; return p.x; }",
        )
        .unwrap_err();
        assert!(err.message.contains("mutably borrowed"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn accepts_extern_c_i32() {
        check_src("extern \"C\" fn putchar(c: i32) -> i32; fn main() -> i32 { return putchar(65); }")
            .unwrap();
    }

    #[test]
    fn accepts_generic_id_i32() {
        check_src("fn id<T>(x: T) -> T { return x; } fn main() -> i32 { return id::<i32>(7); }")
            .unwrap();
    }

    #[test]
    fn rejects_missing_type_argument() {
        let err = check_src("fn id<T>(x: T) -> T { return x; } fn main() -> i32 { return id(7); }")
            .unwrap_err();
        assert!(err.message.contains("missing type argument"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn rejects_unsupported_abi() {
        let err = check_src("extern \"Rust\" fn foo() -> i32; fn main() -> i32 { return 0; }")
            .unwrap_err();
        assert!(err.message.contains("ABI") || err.message.contains("extern"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn rejects_extern_non_i32() {
        let err = check_src(
            "struct Point { x: i32 } extern \"C\" fn foo(p: Point) -> i32; fn main() -> i32 { return 0; }",
        )
        .unwrap_err();
        assert!(err.message.contains("extern \"C\""), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn comptime_folds_to_int() {
        let src = "fn main() -> i32 { return comptime(2 + 3 * 4); }";
        let tokens = lex::tokenize(src).unwrap();
        let mut program = parse::parse("t.sting", src, &tokens).unwrap();
        check("t.sting", src, &mut program).unwrap();
        match &program.first_fn().unwrap().body[0] {
            crate::ast::Stmt::Return { value, .. } => {
                assert!(matches!(value.kind, ExprKind::Int(14)), "{:?}", value.kind);
            }
            other => panic!("expected return, got {other:?}"),
        }
    }

    #[test]
    fn trait_method_via_bound_checks() {
        check_src(
            "trait Answer { fn get(self) -> i32; } struct Point { x: i32 } impl Answer for Point { fn get(self) -> i32 { return self.x; } } fn through<T: Answer>(x: T) -> i32 { return x.get(); } fn main() -> i32 { return through::<Point>(Point { x: 11 }); }",
        )
        .unwrap();
    }

    #[test]
    fn rejects_method_on_wrong_type() {
        let err = check_src(
            "trait Answer { fn get(self) -> i32; } struct Point { x: i32 } struct Other { x: i32 } impl Answer for Point { fn get(self) -> i32 { return self.x; } } fn main() -> i32 { let o: Other = Other { x: 1 }; return o.get(); }",
        )
        .unwrap_err();
        assert!(err.message.contains("no method"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn rejects_non_const_comptime() {
        let err = check_src("fn main() -> i32 { let x: i32 = 1; return comptime(x); }")
            .unwrap_err();
        assert!(
            err.message.contains("compile-time integer"),
            "{}",
            err.message
        );
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn constant_requires_ok() {
        check_src(
            "fn abs(x: i32) -> i32 requires x >= 0 ensures result >= 0 { return x; } fn main() -> i32 { return abs(7); }",
        )
        .unwrap();
    }

    #[test]
    fn constant_requires_violation() {
        let err = check_src(
            "fn abs(x: i32) -> i32 requires x >= 0 { return x; } fn main() -> i32 { return abs(0 - 1); }",
        )
        .unwrap_err();
        assert!(err.message.contains("requires"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn constant_ensures_violation() {
        let err = check_src(
            "fn bad(x: i32) -> i32 ensures result > x { return x; } fn main() -> i32 { return bad(1); }",
        )
        .unwrap_err();
        assert!(err.message.contains("ensures"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn builtins_typecheck() {
        check_src("fn main() -> i32 { return file_byte(\"x\", 0); }").unwrap();
        check_src("fn main() -> i32 { return file_write(\"x\", \"A\"); }").unwrap();
        check_src("fn main() -> i32 { return tcp_ask(\"127.0.0.1\", 1, \"hi\"); }").unwrap();
        check_src("fn main() -> i32 { return http_get(\"127.0.0.1\", 1, \"/\"); }").unwrap();
        check_src("fn main() -> i32 { return http_get_byte(\"127.0.0.1\", 1, \"/\", 0); }")
            .unwrap();
        check_src("fn main() -> i32 { return http_post(\"127.0.0.1\", 1, \"/\", \"hi\"); }")
            .unwrap();
        check_src(
            "fn main() -> i32 { return http_post_byte(\"127.0.0.1\", 1, \"/\", \"hi\", 0); }",
        )
        .unwrap();
        check_src(
            "fn main() -> i32 { return http_get_header(\"127.0.0.1\", 1, \"/\", \"X-Sting\", \"yes\"); }",
        )
        .unwrap();
        check_src(
            "fn main() -> i32 { return http_post_header(\"127.0.0.1\", 1, \"/\", \"hi\", \"X-Sting\", \"yes\"); }",
        )
        .unwrap();
        check_src("fn main() -> i32 { let s: str = \"hi\"; return thread_val(9); }").unwrap();
        check_src("fn main() -> i32 { return thread_val(9); }").unwrap();
        check_src("fn nine() -> i32 { return 9; } fn main() -> i32 { return join(spawn nine()); }")
            .unwrap();
    }

    #[test]
    fn tcp_ask_requires_host_argument() {
        let err = check_src("fn main() -> i32 { return tcp_ask(1, \"hi\"); }").unwrap_err();
        assert!(
            err.message.contains("argument") || err.message.contains("expected"),
            "{}",
            err.message
        );
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn string_literal_is_not_i32() {
        let err = check_src("fn main() -> i32 { return \"x\"; }").unwrap_err();
        assert!(err.message.contains("str"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn str_let_param_and_return_check() {
        check_src(
            "fn wrap(s: str) -> str { return s; } fn main() -> i32 { let s: str = \"hi\"; let t: str = wrap(s); return 11; }",
        )
        .unwrap();
    }

    #[test]
    fn constant_array_index_oob_is_compile_error() {
        let err = check_src(
            "fn main() -> i32 { let a: [i32; 2] = [1, 2]; return a[2]; }",
        )
        .unwrap_err();
        assert!(err.message.contains("out of bounds"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn missing_return_is_compile_error() {
        let err = check_src("fn main() -> i32 { let x: i32 = 1; }").unwrap_err();
        assert!(err.message.contains("without `return`"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn if_without_else_missing_return_is_error() {
        let err = check_src(
            "fn abs(x: i32) -> i32 { if x < 0 { return 0 - x; } } fn main() -> i32 { return abs(1); }",
        )
        .unwrap_err();
        assert!(err.message.contains("without `return`"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn if_else_both_return_is_ok() {
        check_src(
            "fn abs(x: i32) -> i32 { if x < 0 { return 0 - x; } else { return x; } } fn main() -> i32 { return abs(1); }",
        )
        .unwrap();
    }

    #[test]
    fn constant_division_by_zero_is_compile_error() {
        let err = check_src("fn main() -> i32 { return 1 / 0; }").unwrap_err();
        assert!(err.message.contains("division by zero"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn variable_divided_by_constant_zero_is_compile_error() {
        let err = check_src("fn main() -> i32 { let x: i32 = 1; return x / 0; }").unwrap_err();
        assert!(err.message.contains("division by zero"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }

    #[test]
    fn constant_add_overflow_is_compile_error() {
        let err = check_src("fn main() -> i32 { return 2000000000 + 2000000000; }").unwrap_err();
        assert!(err.message.contains("overflow"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }
}
