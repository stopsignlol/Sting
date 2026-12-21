use std::collections::{HashMap, HashSet};

use crate::ast::{
    Expr, ExprKind, Function, Item, MatchArm, Pat, Path, Program, Stmt, StructDef, Ty, TypeKind,
};
use crate::diag::CompileError;
use crate::span::Span;

struct FnSig {
    qual: Vec<String>,
    vis_pub: bool,
    params: Vec<Ty>,
    ret: Ty,
    span: Span,
}

struct StructInfo {
    qual: Vec<String>,
    vis_pub: bool,
    fields: Vec<(String, Ty, Span)>,
}

struct EnumInfo {
    variants: Vec<(String, i32, Span)>,
}

struct Tables {
    fns: HashMap<String, FnSig>,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    mods: HashSet<String>,
}

struct Var {
    mutable: bool,
    ty: Ty,
}

pub fn check(file: &str, src: &str, program: &mut Program) -> Result<(), CompileError> {
    let mut tables = Tables {
        fns: HashMap::new(),
        structs: HashMap::new(),
        enums: HashMap::new(),
        mods: HashSet::new(),
    };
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
        Ty::I32 | Ty::Enum(_) => false,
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
                tables.fns.insert(
                    k,
                    FnSig {
                        vis_pub: f.vis_pub || prefix.is_empty(),
                        params: Vec::new(),
                        ret: Ty::I32,
                        span: f.name_span,
                        qual,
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
                    variants.push((v.name.clone(), i as i32, v.span));
                }
                tables.enums.insert(
                    k,
                    EnumInfo { variants },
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
                let mut params = Vec::new();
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
                let slot = tables.fns.get_mut(&k).unwrap();
                slot.params = params;
                slot.ret = ret;
            }
            Item::Struct(s) => {
                let mut qual = prefix.to_vec();
                qual.push(s.name.clone());
                let k = key(&qual);
                let mut fields = Vec::new();
                let mut seen = HashSet::new();
                for f in &s.fields {
                    if !seen.insert(f.name.clone()) {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.name_span,
                            format!("duplicate field `{}`", f.name),
                        ));
                    }
                    let ty = resolve_type(file, src, prefix, &f.ty.kind, f.ty.span, tables)?;
                    fields.push((f.name.clone(), ty, f.name_span));
                }
                tables.structs.get_mut(&k).unwrap().fields = fields;
            }
            Item::Enum(_) => {}
            Item::Mod(m) => {
                let mut qual = prefix.to_vec();
                qual.push(m.name.clone());
                fill_signatures(file, src, &m.items, &qual, tables)?;
            }
        }
    }
    Ok(())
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
        TypeKind::Array { elem, len } => {
            if *len <= 0 {
                return Err(CompileError::at(file, src, span, "array length must be positive"));
            }
            Ok(Ty::Array {
                elem: Box::new(resolve_type(file, src, prefix, elem, span, tables)?),
                len: *len,
            })
        }
        TypeKind::Slice { elem } => Ok(Ty::Slice {
            elem: Box::new(resolve_type(file, src, prefix, elem, span, tables)?),
        }),
        TypeKind::Named(path) => {
            let qual = resolve_named_type(file, src, prefix, path, tables)?;
            let k = key(&qual);
            if tables.structs.contains_key(&k) {
                Ok(Ty::Struct(qual))
            } else if tables.enums.contains_key(&k) {
                Ok(Ty::Enum(qual))
            } else {
                Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    format!("unknown type `{}`", path.join()),
                ))
            }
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
            Item::Enum(_) => {}
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                check_items(file, src, &mut m.items, &child, tables)?;
            }
        }
    }
    Ok(())
}

fn fill_struct_types(
    file: &str,
    src: &str,
    s: &mut StructDef,
    prefix: &[String],
    tables: &Tables,
) -> Result<(), CompileError> {
    for f in &mut s.fields {
        f.ty.resolved = Some(resolve_type(file, src, prefix, &f.ty.kind, f.ty.span, tables)?);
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
    f.ret.resolved = Some(resolve_type(file, src, prefix, &f.ret.kind, f.ret.span, tables)?);
    let mut scopes: Vec<HashMap<String, Var>> = vec![HashMap::new()];
    for p in &mut f.params {
        let ty = resolve_type(file, src, prefix, &p.ty.kind, p.ty.span, tables)?;
        p.ty.resolved = Some(ty.clone());
        scopes[0].insert(
            p.name.clone(),
            Var {
                mutable: false,
                ty,
            },
        );
    }
    let ret = f.ret.resolved.clone().unwrap();
    check_stmts(file, src, &mut f.body, prefix, tables, &mut scopes, &ret)?;
    Ok(())
}

fn check_stmts(
    file: &str,
    src: &str,
    stmts: &mut [Stmt],
    prefix: &[String],
    tables: &Tables,
    scopes: &mut Vec<HashMap<String, Var>>,
    fn_ret: &Ty,
) -> Result<(), CompileError> {
    for stmt in stmts {
        check_stmt(file, src, stmt, prefix, tables, scopes, fn_ret)?;
    }
    Ok(())
}

fn check_stmt(
    file: &str,
    src: &str,
    stmt: &mut Stmt,
    prefix: &[String],
    tables: &Tables,
    scopes: &mut Vec<HashMap<String, Var>>,
    fn_ret: &Ty,
) -> Result<(), CompileError> {
    match stmt {
        Stmt::Let {
            mutable,
            name,
            name_span,
            ty,
            value,
            ..
        } => {
            let want = resolve_type(file, src, prefix, &ty.kind, ty.span, tables)?;
            ty.resolved = Some(want.clone());
            let got = check_expr(file, src, value, prefix, tables, scopes, Some(&want))?;
            if !assignable(&want, &got) {
                return Err(CompileError::at(
                    file,
                    src,
                    value.span,
                    format!(
                        "expected `{}`, found `{}`",
                        want.display(),
                        got.display()
                    ),
                ));
            }
            let scope = scopes.last_mut().unwrap();
            if scope.contains_key(name) {
                return Err(CompileError::at(
                    file,
                    src,
                    *name_span,
                    format!("duplicate variable `{name}` in this scope"),
                ));
            }
            scope.insert(
                name.clone(),
                Var {
                    mutable: *mutable,
                    ty: want,
                },
            );
            Ok(())
        }
        Stmt::Assign {
            name,
            name_span,
            value,
            ..
        } => {
            let var = lookup(scopes, name).ok_or_else(|| {
                CompileError::at(file, src, *name_span, format!("undefined variable `{name}`"))
            })?;
            if !var.mutable {
                return Err(CompileError::at(
                    file,
                    src,
                    *name_span,
                    format!("cannot assign to immutable variable `{name}`; use `let mut`"),
                ));
            }
            let want = var.ty.clone();
            let got = check_expr(file, src, value, prefix, tables, scopes, Some(&want))?;
            if !assignable(&want, &got) {
                return Err(CompileError::at(
                    file,
                    src,
                    value.span,
                    format!(
                        "expected `{}`, found `{}`",
                        want.display(),
                        got.display()
                    ),
                ));
            }
            Ok(())
        }
        Stmt::Return { value, span } => {
            if matches!(fn_ret, Ty::Slice { .. }) {
                return Err(CompileError::at(
                    file,
                    src,
                    *span,
                    format!(
                        "cannot return slice `{}`; returning a slice is not allowed (it would dangle)",
                        fn_ret.display()
                    ),
                ));
            }
            let got = check_expr(file, src, value, prefix, tables, scopes, Some(fn_ret))?;
            if matches!(got, Ty::Slice { .. }) {
                return Err(CompileError::at(
                    file,
                    src,
                    value.span,
                    format!(
                        "cannot return slice `{}`; returning a slice is not allowed (it would dangle)",
                        got.display()
                    ),
                ));
            }
            if got != *fn_ret {
                return Err(CompileError::at(
                    file,
                    src,
                    *span,
                    format!(
                        "expected return type `{}`, found `{}`",
                        fn_ret.display(),
                        got.display()
                    ),
                ));
            }
            Ok(())
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            let ct = check_expr(file, src, cond, prefix, tables, scopes, Some(&Ty::I32))?;
            if ct != Ty::I32 {
                return Err(CompileError::at(
                    file,
                    src,
                    cond.span,
                    "if condition must be `i32` (0 is false, nonzero is true)",
                ));
            }
            scopes.push(HashMap::new());
            check_stmts(file, src, then_body, prefix, tables, scopes, fn_ret)?;
            scopes.pop();
            if let Some(else_body) = else_body {
                scopes.push(HashMap::new());
                check_stmts(file, src, else_body, prefix, tables, scopes, fn_ret)?;
                scopes.pop();
            }
            Ok(())
        }
        Stmt::While { cond, body, .. } => {
            let ct = check_expr(file, src, cond, prefix, tables, scopes, Some(&Ty::I32))?;
            if ct != Ty::I32 {
                return Err(CompileError::at(
                    file,
                    src,
                    cond.span,
                    "while condition must be `i32` (0 is false, nonzero is true)",
                ));
            }
            scopes.push(HashMap::new());
            check_stmts(file, src, body, prefix, tables, scopes, fn_ret)?;
            scopes.pop();
            Ok(())
        }
        Stmt::Match { .. } => Ok(()),
        Stmt::Expr { expr, .. } => {
            check_expr(file, src, expr, prefix, tables, scopes, None)?;
            Ok(())
        }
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

fn check_expr(
    file: &str,
    src: &str,
    expr: &mut Expr,
    prefix: &[String],
    tables: &Tables,
    scopes: &[HashMap<String, Var>],
    expected: Option<&Ty>,
) -> Result<Ty, CompileError> {
    let ty = match &mut expr.kind {
        ExprKind::Int(_) => Ty::I32,
        ExprKind::Name(name) => {
            let var = lookup(scopes, name).ok_or_else(|| {
                CompileError::at(
                    file,
                    src,
                    expr.span,
                    format!("undefined variable `{name}`"),
                )
            })?;
            var.ty.clone()
        }
        ExprKind::Variant { path, discr } => {
            let (enum_ty, d) = resolve_variant(file, src, prefix, path, tables)?;
            *discr = Some(d);
            enum_ty
        }
        ExprKind::UnaryNeg(inner) => {
            let t = check_expr(file, src, inner, prefix, tables, scopes, Some(&Ty::I32))?;
            if t != Ty::I32 {
                return Err(CompileError::at(
                    file,
                    src,
                    expr.span,
                    "unary `-` requires `i32`",
                ));
            }
            Ty::I32
        }
        ExprKind::Binary { op, left, right } => {
            let lt = check_expr(file, src, left, prefix, tables, scopes, Some(&Ty::I32))?;
            let rt = check_expr(file, src, right, prefix, tables, scopes, Some(&Ty::I32))?;
            if lt != Ty::I32 || rt != Ty::I32 {
                return Err(CompileError::at(
                    file,
                    src,
                    expr.span,
                    format!("operator `{}` requires `i32` operands", op.as_str()),
                ));
            }
            Ty::I32
        }
        ExprKind::Call {
            path,
            args,
            qual,
            param_tys,
        } => {
            let sig = resolve_fn(file, src, prefix, path, tables)?;
            if !sig.vis_pub && !visible_here(prefix, &sig.qual) {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    format!("function `{}` is private", path.join()),
                ));
            }
            if sig.params.len() != args.len() {
                return Err(CompileError::at(
                    file,
                    src,
                    expr.span,
                    format!(
                        "function `{}` takes {} argument(s), but {} were given",
                        path.join(),
                        sig.params.len(),
                        args.len()
                    ),
                ));
            }
            for (arg, want) in args.iter_mut().zip(sig.params.iter()) {
                let got = check_expr(file, src, arg, prefix, tables, scopes, Some(want))?;
                if !assignable(want, &got) {
                    return Err(CompileError::at(
                        file,
                        src,
                        arg.span,
                        format!(
                            "expected `{}`, found `{}`",
                            want.display(),
                            got.display()
                        ),
                    ));
                }
            }
            *qual = Some(sig.qual.clone());
            *param_tys = Some(sig.params.clone());
            sig.ret.clone()
        }
        ExprKind::Field {
            base,
            field,
            field_span,
        } => {
            let bt = check_expr(file, src, base, prefix, tables, scopes, None)?;
            match &bt {
                Ty::Struct(qual) => {
                    let info = tables.structs.get(&key(qual)).unwrap();
                    match info.fields.iter().find(|(n, _, _)| n == field) {
                        Some((_, ty, _)) => ty.clone(),
                        None => {
                            return Err(CompileError::at(
                                file,
                                src,
                                *field_span,
                                format!("no field `{field}` on struct `{}`", qual.join("::")),
                            ));
                        }
                    }
                }
                other => {
                    return Err(CompileError::at(
                        file,
                        src,
                        base.span,
                        format!("field access requires a struct, found `{}`", other.display()),
                    ));
                }
            }
        }
        ExprKind::Index { base, index } => {
            let bt = check_expr(file, src, base, prefix, tables, scopes, None)?;
            let it = check_expr(file, src, index, prefix, tables, scopes, Some(&Ty::I32))?;
            if it != Ty::I32 {
                return Err(CompileError::at(
                    file,
                    src,
                    index.span,
                    "array index must be `i32`",
                ));
            }
            match &bt {
                Ty::Array { elem, len } => {
                    if let ExprKind::Int(n) = index.kind {
                        if n < 0 || (n as i32) >= *len {
                            return Err(CompileError::at(
                                file,
                                src,
                                index.span,
                                format!("index `{n}` is out of bounds for array of length {len}"),
                            ));
                        }
                    }
                    *elem.clone()
                }
                Ty::Slice { elem } => *elem.clone(),
                other => {
                    return Err(CompileError::at(
                        file,
                        src,
                        base.span,
                        format!("cannot index `{}`", other.display()),
                    ));
                }
            }
        }
        ExprKind::StructLit { path, fields, qual } => {
            let resolved = resolve_named_type(file, src, prefix, path, tables)?;
            let k = key(&resolved);
            let info = tables.structs.get(&k).ok_or_else(|| {
                CompileError::at(
                    file,
                    src,
                    path.span,
                    format!("`{}` is not a struct", path.join()),
                )
            })?;
            if !info.vis_pub && !visible_here(prefix, &info.qual) {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    format!("struct `{}` is private", path.join()),
                ));
            }
            let mut seen = HashSet::new();
            for f in fields.iter_mut() {
                if !seen.insert(f.name.clone()) {
                    return Err(CompileError::at(
                        file,
                        src,
                        f.name_span,
                        format!("duplicate field `{}` in struct literal", f.name),
                    ));
                }
                let want = info
                    .fields
                    .iter()
                    .find(|(n, _, _)| n == &f.name)
                    .map(|(_, ty, _)| ty.clone())
                    .ok_or_else(|| {
                        CompileError::at(
                            file,
                            src,
                            f.name_span,
                            format!("no field `{}` on struct `{}`", f.name, path.join()),
                        )
                    })?;
                let got = check_expr(file, src, &mut f.value, prefix, tables, scopes, Some(&want))?;
                if !assignable(&want, &got) {
                    return Err(CompileError::at(
                        file,
                        src,
                        f.value.span,
                        format!(
                            "expected `{}`, found `{}`",
                            want.display(),
                            got.display()
                        ),
                    ));
                }
            }
            for (n, _, span) in &info.fields {
                if !seen.contains(n) {
                    return Err(CompileError::at(
                        file,
                        src,
                        *span,
                        format!("missing field `{n}` in struct literal for `{}`", path.join()),
                    ));
                }
            }
            *qual = Some(resolved.clone());
            Ty::Struct(resolved)
        }
        ExprKind::ArrayLit { elems } => {
            let (elem_ty, len) = match expected {
                Some(Ty::Array { elem, len }) => {
                    if *len != elems.len() as i32 {
                        return Err(CompileError::at(
                            file,
                            src,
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
                        return Err(CompileError::at(
                            file,
                            src,
                            expr.span,
                            "array literal cannot be empty",
                        ));
                    }
                    (*elem.clone(), elems.len() as i32)
                }
                _ => {
                    if elems.is_empty() {
                        return Err(CompileError::at(
                            file,
                            src,
                            expr.span,
                            "cannot infer type of empty array literal",
                        ));
                    }
                    let first = check_expr(file, src, &mut elems[0], prefix, tables, scopes, None)?;
                    (first, elems.len() as i32)
                }
            };
            let start = if matches!(expected, Some(Ty::Array { .. }) | Some(Ty::Slice { .. }) | None)
                && !elems.is_empty()
                && expected.is_none()
            {
                1
            } else {
                0
            };
            // If we already checked elems[0] when inferring, skip it.
            let range_start = if expected.is_none() { 1 } else { 0 };
            let _ = start;
            for elem in elems.iter_mut().skip(range_start) {
                let got = check_expr(
                    file,
                    src,
                    elem,
                    prefix,
                    tables,
                    scopes,
                    Some(&elem_ty),
                )?;
                if !assignable(&elem_ty, &got) {
                    return Err(CompileError::at(
                        file,
                        src,
                        elem.span,
                        format!(
                            "expected `{}`, found `{}`",
                            elem_ty.display(),
                            got.display()
                        ),
                    ));
                }
            }
            Ty::Array {
                elem: Box::new(elem_ty),
                len,
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            check_match(
                file,
                src,
                expr.span,
                scrutinee,
                arms,
                prefix,
                tables,
                scopes,
                expected,
            )?
        }
    };
    expr.ty = Some(ty.clone());
    if let Some(want) = expected {
        if !assignable(want, &ty) {
            return Err(CompileError::at(
                file,
                src,
                expr.span,
                format!("expected `{}`, found `{}`", want.display(), ty.display()),
            ));
        }
    }
    Ok(ty)
}

fn check_match(
    file: &str,
    src: &str,
    match_span: Span,
    scrutinee: &mut Expr,
    arms: &mut [MatchArm],
    prefix: &[String],
    tables: &Tables,
    scopes: &[HashMap<String, Var>],
    expected: Option<&Ty>,
) -> Result<Ty, CompileError> {
    let st = check_expr(file, src, scrutinee, prefix, tables, scopes, None)?;
    let enum_qual = match &st {
        Ty::Enum(q) => q.clone(),
        other => {
            return Err(CompileError::at(
                file,
                src,
                scrutinee.span,
                format!("`match` requires an enum, found `{}`", other.display()),
            ));
        }
    };
    let info = tables.enums.get(&key(&enum_qual)).unwrap();
    if arms.is_empty() {
        return Err(CompileError::at(
            file,
            src,
            match_span,
            "`match` needs at least one arm",
        ));
    }
    let mut covered: HashSet<String> = HashSet::new();
    let mut has_wild = false;
    let mut arm_ty: Option<Ty> = expected.cloned();
    for arm in arms.iter_mut() {
        match &arm.pat {
            Pat::Wild { span } => {
                if has_wild {
                    return Err(CompileError::at(
                        file,
                        src,
                        *span,
                        "unreachable `_` pattern",
                    ));
                }
                has_wild = true;
            }
            Pat::Variant { path } => {
                let (ty, _) = resolve_variant(file, src, prefix, path, tables)?;
                if ty != st {
                    return Err(CompileError::at(
                        file,
                        src,
                        path.span,
                        format!(
                            "pattern `{}` does not match scrutinee type `{}`",
                            path.join(),
                            st.display()
                        ),
                    ));
                }
                let vname = path.segments.last().unwrap();
                if !covered.insert(vname.clone()) {
                    return Err(CompileError::at(
                        file,
                        src,
                        path.span,
                        format!("unreachable pattern `{}`", path.join()),
                    ));
                }
            }
        }
        let bt = check_expr(
            file,
            src,
            &mut arm.body,
            prefix,
            tables,
            scopes,
            arm_ty.as_ref(),
        )?;
        match &arm_ty {
            None => arm_ty = Some(bt),
            Some(want) if assignable(want, &bt) => {}
            Some(want) => {
                return Err(CompileError::at(
                    file,
                    src,
                    arm.body.span,
                    format!(
                        "match arm has type `{}`, expected `{}`",
                        bt.display(),
                        want.display()
                    ),
                ));
            }
        }
    }
    if !has_wild {
        for (v, _, _) in &info.variants {
            if !covered.contains(v) {
                return Err(CompileError::at(
                    file,
                    src,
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
    arm_ty.ok_or_else(|| {
        CompileError::at(file, src, scrutinee.span, "cannot infer type of `match`")
    })
}

fn visible_here(current_mod: &[String], item_qual: &[String]) -> bool {
    // Visible if defined in current module (item_qual = current + name)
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

fn resolve_variant(
    file: &str,
    src: &str,
    prefix: &[String],
    path: &Path,
    tables: &Tables,
) -> Result<(Ty, i32), CompileError> {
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
    let enum_path = Path {
        segments: path.segments[..path.segments.len() - 1].to_vec(),
        span: path.span,
    };
    let qual = resolve_named_type(file, src, prefix, &enum_path, tables)?;
    let k = key(&qual);
    let info = tables.enums.get(&k).ok_or_else(|| {
        CompileError::at(
            file,
            src,
            path.span,
            format!("`{}` is not an enum", enum_path.join()),
        )
    })?;
    let vname = path.segments.last().unwrap();
    let discr = info
        .variants
        .iter()
        .find(|(n, _, _)| n == vname)
        .map(|(_, d, _)| *d)
        .ok_or_else(|| {
            CompileError::at(
                file,
                src,
                path.span,
                format!("no variant `{vname}` on enum `{}`", qual.join("::")),
            )
        })?;
    Ok((Ty::Enum(qual), discr))
}

fn lookup<'a>(scopes: &'a [HashMap<String, Var>], name: &str) -> Option<&'a Var> {
    for scope in scopes.iter().rev() {
        if let Some(v) = scope.get(name) {
            return Some(v);
        }
    }
    None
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
}
