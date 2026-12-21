//! Optional Cranelift object backend. Incomplete. C remains the default.
//!
//! Supported subset (after a successful check):
//! - crate-root and `mod name;` / `mod name { }` functions `fn name(i32...) -> i32`
//!   (no generics, contracts, traits, or impls)
//! - `struct` with `i32` fields only
//! - `enum` with unit variants and payloads of `i32` or those structs
//! - body: `let` / `let mut` of `i32`, those structs, or those enums; assignment
//!   to an `i32` local or an `i32` field of `let mut`; `return`; `if` / `else`;
//!   `while`; expression statements
//! - `<expr>`: decimal `i32` literals, string literals (as `file_byte` /
//!   `file_write` args), local/parameter names, unary `-`, binary `+` `-` `*`
//!   `/`, comparisons, struct literals, field reads, enum variant construction,
//!   `match` that binds payloads and yields `i32`, calls to those functions
//!   (`name` or `mod::name`), `file_byte` / `file_write`, `http_get` /
//!   `http_get_byte`, and `http_post` / `http_post_byte`
//!
//! `if` / `while` conditions are `i32`: `0` is false, nonzero is true.
//! Runtime `+` `-` `*` and unary `-` overflow print `error: arithmetic overflow`
//! and `exit(1)`. Runtime `/ 0` prints `error: division by zero` and `exit(1)`.
//! `INT32_MIN / -1` is overflow. This is not a complete backend.

use std::collections::{HashMap, HashSet};

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{
    types, AbiParam, FuncRef, GlobalValue, InstBuilder, MemFlagsData, TrapCode, UserFuncName,
    Value,
};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{
    default_libcall_names, DataDescription, DataId, FuncId, Linkage, Module,
};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::ast::{
    BinOp, EnumDef, Expr, ExprKind, Function, Item, MatchArm, Pat, PatForm, Program, Stmt,
    TypeKind, Ty, VariantPayload,
};

struct CollectedFn<'a> {
    func: &'a Function,
    qual: Vec<String>,
}

fn fn_key(qual: &[String]) -> String {
    qual.join("::")
}

fn symbol_name(qual: &[String]) -> String {
    if qual.len() == 1 && qual[0] == "main" {
        "main".to_string()
    } else {
        qual.join("_")
    }
}
use crate::diag::CompileError;
use crate::span::Span;
use std::path::Path;

const OVERFLOW_MSG: &[u8] = b"error: arithmetic overflow\n\0";
const DIV0_MSG: &[u8] = b"error: division by zero\n\0";
const OPEN_MSG: &[u8] = b"error: cannot open file\n\0";
const INDEX_MSG: &[u8] = b"error: file index out of range\n\0";
const WRITE_MSG: &[u8] = b"error: cannot write file\n\0";
const MODE_RB: &[u8] = b"rb\0";
const MODE_WB: &[u8] = b"wb\0";
const EMPTY_CSTR: &[u8] = b"\0";

#[derive(Clone)]
enum SlotLayout {
    I32,
    Struct(Vec<String>),
}

#[derive(Clone)]
enum PayloadLayout {
    Unit,
    Tuple(Vec<SlotLayout>),
    Struct(Vec<(String, SlotLayout)>),
}

#[derive(Clone)]
struct VariantLayout {
    name: String,
    discr: i32,
    payload: PayloadLayout,
}

#[derive(Clone)]
struct EnumLayout {
    variants: Vec<VariantLayout>,
}

pub fn compile_to_exe(
    program: &Program,
    file: &str,
    src: &str,
    out_exe: &Path,
) -> Result<(), CompileError> {
    let (fns, enums, uses_http) = collect_fns(program, file, src)?;
    let obj = emit_object(&fns, &enums, uses_http).map_err(|e| CompileError::message(e))?;
    if uses_http {
        let rt = crate::link::compile_c_to_obj(include_str!("http_rt.c"))?;
        crate::link::link_objs_to_exe(&[&obj, &rt], out_exe, true)
    } else {
        crate::link::link_obj_to_exe(&obj, out_exe)
    }
}

fn collect_fns<'a>(
    program: &'a Program,
    file: &str,
    src: &str,
) -> Result<(Vec<CollectedFn<'a>>, HashMap<String, EnumLayout>, bool), CompileError> {
    if !program.mono_fns.is_empty() {
        let f = &program.mono_fns[0].func;
        return Err(unsupported(file, src, f.span, "generic functions"));
    }
    if !program.mono_structs.is_empty() {
        return Err(unsupported(
            file,
            src,
            Span { start: 0, end: 0 },
            "generic structs",
        ));
    }
    if !program.impl_methods.is_empty() {
        let f = &program.impl_methods[0].func;
        return Err(unsupported(file, src, f.span, "trait impl methods"));
    }

    let mut structs: HashMap<String, Vec<String>> = HashMap::new();
    let mut enum_defs: Vec<(String, &'a EnumDef)> = Vec::new();
    let mut fns: Vec<CollectedFn<'a>> = Vec::new();
    collect_items(
        &program.items,
        &[],
        file,
        src,
        &mut structs,
        &mut enum_defs,
        &mut fns,
    )?;
    let mut enums: HashMap<String, EnumLayout> = HashMap::new();
    for (key, e) in enum_defs {
        enums.insert(key, enum_layout(file, src, e, &structs)?);
    }
    let fn_names: HashSet<String> = fns.iter().map(|f| fn_key(&f.qual)).collect();
    let mut uses_http = false;
    for f in &fns {
        check_fn(file, src, f.func, &structs, &enums, &fn_names)?;
        if fn_uses_http(f.func) {
            uses_http = true;
        }
    }
    Ok((fns, enums, uses_http))
}

fn is_allowed_builtin(key: &str) -> bool {
    matches!(
        key,
        "file_byte"
            | "file_write"
            | "http_get"
            | "http_get_byte"
            | "http_post"
            | "http_post_byte"
    )
}

fn is_http_builtin(key: &str) -> bool {
    matches!(
        key,
        "http_get" | "http_get_byte" | "http_post" | "http_post_byte"
    )
}

fn fn_uses_http(f: &Function) -> bool {
    stmts_use_http(&f.body)
}

fn stmts_use_http(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Let { value, .. } | Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => {
            expr_uses_http(value)
        }
        Stmt::Assign { target, value, .. } => expr_uses_http(target) || expr_uses_http(value),
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            expr_uses_http(cond)
                || stmts_use_http(then_body)
                || else_body.as_ref().is_some_and(|e| stmts_use_http(e))
        }
        Stmt::While { cond, body, .. } => expr_uses_http(cond) || stmts_use_http(body),
        Stmt::Match {
            scrutinee, arms, ..
        } => expr_uses_http(scrutinee) || arms.iter().any(|a| expr_uses_http(&a.body)),
    })
}

fn expr_uses_http(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Call { path, qual, args, .. } => {
            let key = match qual {
                Some(q) => fn_key(q),
                None => path.segments.join("::"),
            };
            is_http_builtin(&key) || args.iter().any(expr_uses_http)
        }
        ExprKind::UnaryNeg(inner)
        | ExprKind::Comptime { inner, .. }
        | ExprKind::Borrow { inner, .. }
        | ExprKind::Deref { inner }
        | ExprKind::Field { base: inner, .. } => expr_uses_http(inner),
        ExprKind::Binary { left, right, .. } => expr_uses_http(left) || expr_uses_http(right),
        ExprKind::MethodCall { base, args, .. } => {
            expr_uses_http(base) || args.iter().any(expr_uses_http)
        }
        ExprKind::Index { base, index } => expr_uses_http(base) || expr_uses_http(index),
        ExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_uses_http(&f.value)),
        ExprKind::ArrayLit { elems } => elems.iter().any(expr_uses_http),
        ExprKind::Variant { args, fields, .. } => {
            args.iter().any(expr_uses_http) || fields.iter().any(|f| expr_uses_http(&f.value))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_uses_http(scrutinee) || arms.iter().any(|a| expr_uses_http(&a.body))
        }
        _ => false,
    }
}

fn collect_items<'a>(
    items: &'a [Item],
    prefix: &[String],
    file: &str,
    src: &str,
    structs: &mut HashMap<String, Vec<String>>,
    enum_defs: &mut Vec<(String, &'a EnumDef)>,
    fns: &mut Vec<CollectedFn<'a>>,
) -> Result<(), CompileError> {
    for item in items {
        match item {
            Item::Fn(f) => {
                let mut qual = prefix.to_vec();
                qual.push(f.name.clone());
                fns.push(CollectedFn { func: f, qual });
            }
            Item::Struct(s) => {
                if !s.type_params.is_empty() {
                    return Err(unsupported(file, src, s.span, "generic structs"));
                }
                let mut fields = Vec::new();
                for f in &s.fields {
                    if !is_i32(&f.ty) {
                        return Err(unsupported(
                            file,
                            src,
                            f.name_span,
                            "non-`i32` struct fields",
                        ));
                    }
                    fields.push(f.name.clone());
                }
                let mut key = prefix.to_vec();
                key.push(s.name.clone());
                structs.insert(fn_key(&key), fields);
            }
            Item::Enum(e) => {
                let mut key = prefix.to_vec();
                key.push(e.name.clone());
                enum_defs.push((fn_key(&key), e));
            }
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                collect_items(&m.items, &child, file, src, structs, enum_defs, fns)?;
            }
            Item::Trait(t) => {
                return Err(unsupported(file, src, t.span, "traits"));
            }
            Item::Impl(i) => {
                return Err(unsupported(file, src, i.span, "impls"));
            }
        }
    }
    Ok(())
}

fn enum_layout(
    file: &str,
    src: &str,
    e: &EnumDef,
    structs: &HashMap<String, Vec<String>>,
) -> Result<EnumLayout, CompileError> {
    let mut variants = Vec::new();
    for (i, v) in e.variants.iter().enumerate() {
        let payload = match &v.payload {
            VariantPayload::Unit => PayloadLayout::Unit,
            VariantPayload::Tuple(types) => {
                let mut slots = Vec::new();
                for t in types {
                    slots.push(slot_layout(file, src, t, structs)?);
                }
                PayloadLayout::Tuple(slots)
            }
            VariantPayload::Struct(fields) => {
                let mut out = Vec::new();
                for f in fields {
                    out.push((f.name.clone(), slot_layout(file, src, &f.ty, structs)?));
                }
                PayloadLayout::Struct(out)
            }
        };
        variants.push(VariantLayout {
            name: v.name.clone(),
            discr: i as i32,
            payload,
        });
    }
    Ok(EnumLayout { variants })
}

fn slot_layout(
    file: &str,
    src: &str,
    ty: &crate::ast::TypeRef,
    structs: &HashMap<String, Vec<String>>,
) -> Result<SlotLayout, CompileError> {
    if is_i32(ty) {
        return Ok(SlotLayout::I32);
    }
    if let Some(name) = type_key(ty) {
        if let Some(fields) = structs.get(&name) {
            return Ok(SlotLayout::Struct(fields.clone()));
        }
    }
    Err(unsupported(
        file,
        src,
        ty.span,
        "this enum payload type",
    ))
}

fn is_i32(ty: &crate::ast::TypeRef) -> bool {
    matches!(ty.kind, TypeKind::I32) || matches!(ty.resolved.as_ref(), Some(Ty::I32))
}

fn type_key(ty: &crate::ast::TypeRef) -> Option<String> {
    match &ty.resolved {
        Some(Ty::Struct(p)) => Some(fn_key(p)),
        Some(Ty::Enum { path, .. }) => Some(fn_key(path)),
        _ => match &ty.kind {
            TypeKind::Named(p) => Some(p.segments.join("::")),
            _ => None,
        },
    }
}

fn is_struct_ty(ty: &crate::ast::TypeRef, layouts: &HashMap<String, Vec<String>>) -> bool {
    type_key(ty).is_some_and(|n| layouts.contains_key(&n))
}

fn is_enum_ty(ty: &crate::ast::TypeRef, enums: &HashMap<String, EnumLayout>) -> bool {
    type_key(ty).is_some_and(|n| enums.contains_key(&n))
}

fn check_fn(
    file: &str,
    src: &str,
    f: &Function,
    structs: &HashMap<String, Vec<String>>,
    enums: &HashMap<String, EnumLayout>,
    fn_names: &HashSet<String>,
) -> Result<(), CompileError> {
    if f.extern_c {
        return Err(unsupported(file, src, f.span, "`extern \"C\"` functions"));
    }
    if !f.type_params.is_empty() {
        return Err(unsupported(file, src, f.name_span, "generic functions"));
    }
    for p in &f.params {
        if !is_i32(&p.ty) {
            return Err(unsupported(
                file,
                src,
                p.span,
                "non-`i32` parameters",
            ));
        }
    }
    if f.requires.is_some() {
        return Err(unsupported(file, src, f.span, "`requires` contracts"));
    }
    if f.ensures.is_some() {
        return Err(unsupported(file, src, f.span, "`ensures` contracts"));
    }
    if !is_i32(&f.ret) {
        return Err(unsupported(
            file,
            src,
            f.ret.span,
            "return type other than `i32`",
        ));
    }
    if f.body.is_empty() {
        return Err(unsupported(file, src, f.span, "an empty function body"));
    }
    check_stmts(file, src, &f.body, structs, enums, fn_names)
}

fn check_stmts(
    file: &str,
    src: &str,
    stmts: &[Stmt],
    structs: &HashMap<String, Vec<String>>,
    enums: &HashMap<String, EnumLayout>,
    fn_names: &HashSet<String>,
) -> Result<(), CompileError> {
    for stmt in stmts {
        match stmt {
            Stmt::Let { ty, value, span, .. } => {
                if !is_i32(ty) && !is_struct_ty(ty, structs) && !is_enum_ty(ty, enums) {
                    return Err(unsupported(file, src, *span, "this local type"));
                }
                check_expr(file, src, value, fn_names)?;
            }
            Stmt::Assign { target, value, span } => match &target.kind {
                ExprKind::Name(_) => check_expr(file, src, value, fn_names)?,
                ExprKind::Field { base, .. } => {
                    if !matches!(&base.kind, ExprKind::Name(_)) {
                        return Err(unsupported(file, src, *span, "this assignment target"));
                    }
                    check_expr(file, src, value, fn_names)?;
                }
                _ => {
                    return Err(unsupported(file, src, *span, "this assignment target"));
                }
            },
            Stmt::Return { value, .. } => check_expr(file, src, value, fn_names)?,
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                check_expr(file, src, cond, fn_names)?;
                check_stmts(file, src, then_body, structs, enums, fn_names)?;
                if let Some(e) = else_body {
                    check_stmts(file, src, e, structs, enums, fn_names)?;
                }
            }
            Stmt::While { cond, body, .. } => {
                check_expr(file, src, cond, fn_names)?;
                check_stmts(file, src, body, structs, enums, fn_names)?;
            }
            Stmt::Expr { expr, .. } => check_expr(file, src, expr, fn_names)?,
            other => {
                return Err(unsupported(file, src, stmt_span(other), stmt_name(other)));
            }
        }
    }
    Ok(())
}

fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::If { span, .. }
        | Stmt::While { span, .. }
        | Stmt::Match { span, .. }
        | Stmt::Expr { span, .. } => *span,
    }
}

fn stmt_name(stmt: &Stmt) -> &'static str {
    match stmt {
        Stmt::Let { .. } => "`let`",
        Stmt::Assign { .. } => "assignment",
        Stmt::Return { .. } => "return",
        Stmt::If { .. } => "`if`",
        Stmt::While { .. } => "`while`",
        Stmt::Match { .. } => "`match`",
        Stmt::Expr { .. } => "expression statements",
    }
}

fn check_expr(
    file: &str,
    src: &str,
    expr: &Expr,
    fn_names: &HashSet<String>,
) -> Result<(), CompileError> {
    match &expr.kind {
        ExprKind::Int(_) | ExprKind::Name(_) => Ok(()),
        ExprKind::UnaryNeg(inner) => check_expr(file, src, inner, fn_names),
        ExprKind::Binary { op, left, right } => {
            match op {
                BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge => {}
            }
            check_expr(file, src, left, fn_names)?;
            check_expr(file, src, right, fn_names)
        }
        ExprKind::Str(_) => Ok(()),
        ExprKind::Call {
            path,
            args,
            qual,
            extern_c,
            type_args,
            ..
        } => {
            if !type_args.is_empty() {
                return Err(unsupported(file, src, expr.span, "generic function calls"));
            }
            let key = match qual {
                Some(q) => fn_key(q),
                None => path.segments.join("::"),
            };
            let builtin = is_allowed_builtin(&key);
            if *extern_c && !builtin {
                return Err(unsupported(file, src, expr.span, "`extern \"C\"` calls"));
            }
            if !builtin && !fn_names.contains(&key) {
                return Err(unsupported(file, src, expr.span, "this call"));
            }
            for a in args {
                check_expr(file, src, a, fn_names)?;
            }
            Ok(())
        }
        ExprKind::MethodCall { .. } => Err(unsupported(file, src, expr.span, "method calls")),
        ExprKind::Spawn { .. } => Err(unsupported(file, src, expr.span, "`spawn`")),
        ExprKind::Field { base, .. } => check_expr(file, src, base, fn_names),
        ExprKind::Index { .. } => Err(unsupported(file, src, expr.span, "indexing")),
        ExprKind::StructLit {
            path,
            fields,
            type_args,
            ..
        } => {
            if !type_args.is_empty() {
                return Err(unsupported(file, src, expr.span, "generic struct literals"));
            }
            if path.segments.len() != 1 {
                return Err(unsupported(file, src, expr.span, "qualified struct literals"));
            }
            for f in fields {
                check_expr(file, src, &f.value, fn_names)?;
            }
            Ok(())
        }
        ExprKind::Variant {
            path, args, fields, ..
        } => {
            if path.segments.len() != 2 {
                return Err(unsupported(file, src, expr.span, "qualified enum variants"));
            }
            for a in args {
                check_expr(file, src, a, fn_names)?;
            }
            for f in fields {
                check_expr(file, src, &f.value, fn_names)?;
            }
            Ok(())
        }
        ExprKind::Match { scrutinee, arms } => {
            if !matches!(expr.ty, Some(Ty::I32)) {
                return Err(unsupported(
                    file,
                    src,
                    expr.span,
                    "match result other than `i32`",
                ));
            }
            check_expr(file, src, scrutinee, fn_names)?;
            for arm in arms {
                check_expr(file, src, &arm.body, fn_names)?;
            }
            Ok(())
        }
        ExprKind::Borrow { .. } => Err(unsupported(file, src, expr.span, "references")),
        ExprKind::Deref { .. } => Err(unsupported(file, src, expr.span, "dereference")),
        ExprKind::ArrayLit { .. } => Err(unsupported(file, src, expr.span, "array literals")),
        ExprKind::Comptime { .. } => Err(unsupported(file, src, expr.span, "`comptime`")),
    }
}

fn unsupported(
    file: &str,
    src: &str,
    span: Span,
    what: impl Into<String>,
) -> CompileError {
    CompileError::at(
        file,
        src,
        span,
        format!(
            "cranelift backend does not yet support {}",
            what.into()
        ),
    )
}

struct AbortIds {
    overflow: FuncId,
    div0: FuncId,
    cannot_open: FuncId,
    index_oob: FuncId,
    cannot_write: FuncId,
}

struct FileRt {
    file_byte: FuncId,
    file_write: FuncId,
}

#[derive(Copy, Clone)]
struct HttpIds {
    get: FuncId,
    get_byte: FuncId,
    post: FuncId,
    post_byte: FuncId,
}

#[derive(Clone)]
enum Local {
    I32(Variable),
    Struct(HashMap<String, Variable>),
    Enum(EnumLocal),
}

#[derive(Clone)]
struct EnumLocal {
    tag: Variable,
    payloads: HashMap<String, PayloadLocal>,
}

#[derive(Clone)]
enum PayloadLocal {
    Unit,
    Tuple(Vec<Local>),
    Struct(HashMap<String, Local>),
}

#[derive(Clone)]
enum Rval {
    I32(Value),
    Struct(HashMap<String, Value>),
    Enum(EnumRval),
}

#[derive(Clone)]
struct EnumRval {
    tag: Value,
    payloads: HashMap<String, PayloadRval>,
}

#[derive(Clone)]
enum PayloadRval {
    Unit,
    Tuple(Vec<Rval>),
    Struct(HashMap<String, Rval>),
}

struct LowerEnv<'a> {
    overflow: FuncRef,
    div0: FuncRef,
    file_byte: FuncRef,
    file_write: FuncRef,
    http_get: Option<FuncRef>,
    http_get_byte: Option<FuncRef>,
    http_post: Option<FuncRef>,
    http_post_byte: Option<FuncRef>,
    funcs: &'a HashMap<String, FuncRef>,
    strings: &'a HashMap<String, GlobalValue>,
    enums: &'a HashMap<String, EnumLayout>,
}

fn emit_object(
    fns: &[CollectedFn],
    enums: &HashMap<String, EnumLayout>,
    uses_http: bool,
) -> Result<Vec<u8>, String> {
    let mut flag_builder = settings::builder();
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag is_pic: {e}"))?;
    let isa_builder = cranelift_native::builder()
        .map_err(|msg| format!("host ISA unsupported: {msg}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("ISA finish: {e}"))?;

    let builder = ObjectBuilder::new(isa, "sting", default_libcall_names())
        .map_err(|e| format!("ObjectBuilder: {e}"))?;
    let mut module = ObjectModule::new(builder);

    let abort = define_abort_helpers(&mut module)?;
    let files = define_file_helpers(&mut module, &abort)?;
    let http_ids = if uses_http {
        Some(declare_http_imports(&mut module)?)
    } else {
        None
    };
    let string_ids = intern_strings(&mut module, fns)?;

    let mut declared: Vec<(FuncId, cranelift_codegen::ir::Signature)> = Vec::new();
    for f in fns {
        let mut sig = module.make_signature();
        for _ in &f.func.params {
            sig.params.push(AbiParam::new(types::I32));
        }
        sig.returns.push(AbiParam::new(types::I32));
        let sym = symbol_name(&f.qual);
        let id = module
            .declare_function(&sym, Linkage::Export, &sig)
            .map_err(|e| format!("declare {sym}: {e}"))?;
        declared.push((id, sig));
    }

    let mut ctx = module.make_context();
    let mut func_ctx = FunctionBuilderContext::new();
    for (f, (id, sig)) in fns.iter().zip(declared.iter()) {
        ctx.func.signature = sig.clone();
        ctx.func.name = UserFuncName::user(0, id.as_u32());
        let overflow_ref = module.declare_func_in_func(abort.overflow, &mut ctx.func);
        let div0_ref = module.declare_func_in_func(abort.div0, &mut ctx.func);
        let file_byte_ref = module.declare_func_in_func(files.file_byte, &mut ctx.func);
        let file_write_ref = module.declare_func_in_func(files.file_write, &mut ctx.func);
        let http_get_ref = http_ids.map(|h| module.declare_func_in_func(h.get, &mut ctx.func));
        let http_get_byte_ref =
            http_ids.map(|h| module.declare_func_in_func(h.get_byte, &mut ctx.func));
        let http_post_ref = http_ids.map(|h| module.declare_func_in_func(h.post, &mut ctx.func));
        let http_post_byte_ref =
            http_ids.map(|h| module.declare_func_in_func(h.post_byte, &mut ctx.func));
        let mut funcs: HashMap<String, FuncRef> = HashMap::new();
        for (g, (gid, _)) in fns.iter().zip(declared.iter()) {
            let r = module.declare_func_in_func(*gid, &mut ctx.func);
            funcs.insert(fn_key(&g.qual), r);
        }
        let mut strings: HashMap<String, GlobalValue> = HashMap::new();
        for (s, id) in &string_ids {
            strings.insert(s.clone(), module.declare_data_in_func(*id, &mut ctx.func));
        }
        let env = LowerEnv {
            overflow: overflow_ref,
            div0: div0_ref,
            file_byte: file_byte_ref,
            file_write: file_write_ref,
            http_get: http_get_ref,
            http_get_byte: http_get_byte_ref,
            http_post: http_post_ref,
            http_post_byte: http_post_byte_ref,
            funcs: &funcs,
            strings: &strings,
            enums,
        };
        {
            let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
            let block = bcx.create_block();
            bcx.switch_to_block(block);
            bcx.append_block_params_for_function_params(block);
            let mut vars: HashMap<String, Local> = HashMap::new();
            let params = bcx.block_params(block).to_vec();
            for (i, p) in f.func.params.iter().enumerate() {
                let var = bcx.declare_var(types::I32);
                bcx.def_var(var, params[i]);
                vars.insert(p.name.clone(), Local::I32(var));
            }
            if !lower_stmts(&mut bcx, &f.func.body, &mut vars, &env) {
                bcx.ins().trap(TrapCode::unwrap_user(1));
            }
            bcx.seal_all_blocks();
            bcx.finalize(module.target_config());
        }
        module
            .define_function(*id, &mut ctx)
            .map_err(|e| format!("define {}: {e}", fn_key(&f.qual)))?;
        module.clear_context(&mut ctx);
    }

    let product = module.finish();
    let bytes = product.emit().map_err(|e| format!("emit object: {e}"))?;
    if bytes.len() < 2 {
        return Err("emitted object is too short".into());
    }
    let machine = u16::from_le_bytes([bytes[0], bytes[1]]);
    if machine != 0x8664 {
        return Err(format!(
            "expected AMD64 COFF machine 0x8664, got 0x{machine:04x}"
        ));
    }
    Ok(bytes)
}

fn define_data(module: &mut ObjectModule, name: &str, bytes: &[u8]) -> Result<DataId, String> {
    let id = module
        .declare_data(name, Linkage::Local, false, false)
        .map_err(|e| format!("declare data {name}: {e}"))?;
    let mut desc = DataDescription::new();
    desc.define(bytes.to_vec().into_boxed_slice());
    module
        .define_data(id, &desc)
        .map_err(|e| format!("define data {name}: {e}"))?;
    Ok(id)
}

fn define_abort_helpers(module: &mut ObjectModule) -> Result<AbortIds, String> {
    let overflow_data = define_data(module, "sting_ovf_msg", OVERFLOW_MSG)?;
    let div0_data = define_data(module, "sting_div0_msg", DIV0_MSG)?;

    let mut iob_sig = module.make_signature();
    iob_sig.params.push(AbiParam::new(types::I32));
    iob_sig.returns.push(AbiParam::new(types::I64));
    let iob_id = module
        .declare_function("__acrt_iob_func", Linkage::Import, &iob_sig)
        .map_err(|e| format!("declare __acrt_iob_func: {e}"))?;

    let mut fputs_sig = module.make_signature();
    fputs_sig.params.push(AbiParam::new(types::I64));
    fputs_sig.params.push(AbiParam::new(types::I64));
    fputs_sig.returns.push(AbiParam::new(types::I32));
    let fputs_id = module
        .declare_function("fputs", Linkage::Import, &fputs_sig)
        .map_err(|e| format!("declare fputs: {e}"))?;

    let mut exit_sig = module.make_signature();
    exit_sig.params.push(AbiParam::new(types::I32));
    let exit_id = module
        .declare_function("exit", Linkage::Import, &exit_sig)
        .map_err(|e| format!("declare exit: {e}"))?;

    let abort_sig = module.make_signature();
    let overflow = module
        .declare_function("sting_clif_overflow", Linkage::Local, &abort_sig)
        .map_err(|e| format!("declare overflow abort: {e}"))?;
    let div0 = module
        .declare_function("sting_clif_div0", Linkage::Local, &abort_sig)
        .map_err(|e| format!("declare div0 abort: {e}"))?;

    let open_data = define_data(module, "sting_open_msg", OPEN_MSG)?;
    let index_data = define_data(module, "sting_index_msg", INDEX_MSG)?;
    let write_data = define_data(module, "sting_write_msg", WRITE_MSG)?;
    let cannot_open = module
        .declare_function("sting_clif_cannot_open", Linkage::Local, &abort_sig)
        .map_err(|e| format!("declare cannot_open abort: {e}"))?;
    let index_oob = module
        .declare_function("sting_clif_index_oob", Linkage::Local, &abort_sig)
        .map_err(|e| format!("declare index_oob abort: {e}"))?;
    let cannot_write = module
        .declare_function("sting_clif_cannot_write", Linkage::Local, &abort_sig)
        .map_err(|e| format!("declare cannot_write abort: {e}"))?;

    define_abort_fn(module, overflow, overflow_data, iob_id, fputs_id, exit_id)?;
    define_abort_fn(module, div0, div0_data, iob_id, fputs_id, exit_id)?;
    define_abort_fn(module, cannot_open, open_data, iob_id, fputs_id, exit_id)?;
    define_abort_fn(module, index_oob, index_data, iob_id, fputs_id, exit_id)?;
    define_abort_fn(module, cannot_write, write_data, iob_id, fputs_id, exit_id)?;
    Ok(AbortIds {
        overflow,
        div0,
        cannot_open,
        index_oob,
        cannot_write,
    })
}

fn define_abort_fn(
    module: &mut ObjectModule,
    id: FuncId,
    msg: DataId,
    iob_id: FuncId,
    fputs_id: FuncId,
    exit_id: FuncId,
) -> Result<(), String> {
    let mut ctx = module.make_context();
    ctx.func.signature = module.make_signature();
    ctx.func.name = UserFuncName::user(0, id.as_u32());
    let iob_ref = module.declare_func_in_func(iob_id, &mut ctx.func);
    let fputs_ref = module.declare_func_in_func(fputs_id, &mut ctx.func);
    let exit_ref = module.declare_func_in_func(exit_id, &mut ctx.func);
    let gv = module.declare_data_in_func(msg, &mut ctx.func);
    let mut func_ctx = FunctionBuilderContext::new();
    {
        let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
        let block = bcx.create_block();
        bcx.switch_to_block(block);
        bcx.append_block_params_for_function_params(block);
        let two = bcx.ins().iconst(types::I32, 2);
        let iob_call = bcx.ins().call(iob_ref, &[two]);
        let stderr = bcx.inst_results(iob_call)[0];
        let ptr = bcx.ins().symbol_value(types::I64, gv);
        bcx.ins().call(fputs_ref, &[ptr, stderr]);
        let one = bcx.ins().iconst(types::I32, 1);
        bcx.ins().call(exit_ref, &[one]);
        bcx.ins().trap(TrapCode::unwrap_user(1));
        bcx.seal_all_blocks();
        bcx.finalize(module.target_config());
    }
    module
        .define_function(id, &mut ctx)
        .map_err(|e| format!("define abort helper: {e}"))?;
    Ok(())
}

fn intern_strings(
    module: &mut ObjectModule,
    fns: &[CollectedFn],
) -> Result<HashMap<String, DataId>, String> {
    let mut seen = HashSet::new();
    let mut list = Vec::new();
    for f in fns {
        collect_strings_stmts(&f.func.body, &mut seen, &mut list);
    }
    let mut map = HashMap::new();
    for (i, s) in list.iter().enumerate() {
        let mut bytes = s.as_bytes().to_vec();
        bytes.push(0);
        let id = define_data(module, &format!("sting_s{i}"), &bytes)?;
        map.insert(s.clone(), id);
    }
    Ok(map)
}

fn collect_strings_stmts(stmts: &[Stmt], seen: &mut HashSet<String>, list: &mut Vec<String>) {
    for stmt in stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => {
                collect_strings_expr(value, seen, list);
            }
            Stmt::Assign { target, value, .. } => {
                collect_strings_expr(target, seen, list);
                collect_strings_expr(value, seen, list);
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                collect_strings_expr(cond, seen, list);
                collect_strings_stmts(then_body, seen, list);
                if let Some(e) = else_body {
                    collect_strings_stmts(e, seen, list);
                }
            }
            Stmt::While { cond, body, .. } => {
                collect_strings_expr(cond, seen, list);
                collect_strings_stmts(body, seen, list);
            }
            Stmt::Match {
                scrutinee, arms, ..
            } => {
                collect_strings_expr(scrutinee, seen, list);
                for arm in arms {
                    collect_strings_expr(&arm.body, seen, list);
                }
            }
        }
    }
}

fn collect_strings_expr(expr: &Expr, seen: &mut HashSet<String>, list: &mut Vec<String>) {
    if let ExprKind::Str(s) = &expr.kind {
        if seen.insert(s.clone()) {
            list.push(s.clone());
        }
    }
    match &expr.kind {
        ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Name(_) | ExprKind::Spawn { .. } => {}
        ExprKind::UnaryNeg(inner)
        | ExprKind::Comptime { inner, .. }
        | ExprKind::Borrow { inner, .. }
        | ExprKind::Deref { inner }
        | ExprKind::Field { base: inner, .. } => {
            collect_strings_expr(inner, seen, list);
        }
        ExprKind::Binary { left, right, .. } => {
            collect_strings_expr(left, seen, list);
            collect_strings_expr(right, seen, list);
        }
        ExprKind::Call { args, .. } | ExprKind::ArrayLit { elems: args } => {
            for a in args {
                collect_strings_expr(a, seen, list);
            }
        }
        ExprKind::MethodCall { base, args, .. } => {
            collect_strings_expr(base, seen, list);
            for a in args {
                collect_strings_expr(a, seen, list);
            }
        }
        ExprKind::Index { base, index } => {
            collect_strings_expr(base, seen, list);
            collect_strings_expr(index, seen, list);
        }
        ExprKind::StructLit { fields, .. } => {
            for f in fields {
                collect_strings_expr(&f.value, seen, list);
            }
        }
        ExprKind::Variant { args, fields, .. } => {
            for a in args {
                collect_strings_expr(a, seen, list);
            }
            for f in fields {
                collect_strings_expr(&f.value, seen, list);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_strings_expr(scrutinee, seen, list);
            for arm in arms {
                collect_strings_expr(&arm.body, seen, list);
            }
        }
    }
}

fn import_fn(
    module: &mut ObjectModule,
    name: &str,
    params: &[cranelift_codegen::ir::Type],
    ret: Option<cranelift_codegen::ir::Type>,
) -> Result<FuncId, String> {
    let mut sig = module.make_signature();
    for &ty in params {
        sig.params.push(AbiParam::new(ty));
    }
    if let Some(ty) = ret {
        sig.returns.push(AbiParam::new(ty));
    }
    module
        .declare_function(name, Linkage::Import, &sig)
        .map_err(|e| format!("declare {name}: {e}"))
}

fn declare_http_imports(module: &mut ObjectModule) -> Result<HttpIds, String> {
    let get = import_fn(
        module,
        "http_get",
        &[types::I64, types::I32, types::I64],
        Some(types::I32),
    )?;
    let get_byte = import_fn(
        module,
        "http_get_byte",
        &[types::I64, types::I32, types::I64, types::I32],
        Some(types::I32),
    )?;
    let post = import_fn(
        module,
        "http_post",
        &[types::I64, types::I32, types::I64, types::I64],
        Some(types::I32),
    )?;
    let post_byte = import_fn(
        module,
        "http_post_byte",
        &[types::I64, types::I32, types::I64, types::I64, types::I32],
        Some(types::I32),
    )?;
    Ok(HttpIds {
        get,
        get_byte,
        post,
        post_byte,
    })
}

fn define_file_helpers(module: &mut ObjectModule, abort: &AbortIds) -> Result<FileRt, String> {
    let fopen = import_fn(module, "fopen", &[types::I64, types::I64], Some(types::I64))?;
    let fclose = import_fn(module, "fclose", &[types::I64], Some(types::I32))?;
    let fseek = import_fn(
        module,
        "fseek",
        &[types::I64, types::I32, types::I32],
        Some(types::I32),
    )?;
    let fgetc = import_fn(module, "fgetc", &[types::I64], Some(types::I32))?;
    let fwrite = import_fn(
        module,
        "fwrite",
        &[types::I64, types::I64, types::I64, types::I64],
        Some(types::I64),
    )?;
    let fflush = import_fn(module, "fflush", &[types::I64], Some(types::I32))?;
    let strlen = import_fn(module, "strlen", &[types::I64], Some(types::I64))?;
    let mode_rb = define_data(module, "sting_mode_rb", MODE_RB)?;
    let mode_wb = define_data(module, "sting_mode_wb", MODE_WB)?;
    let empty = define_data(module, "sting_empty", EMPTY_CSTR)?;

    let mut byte_sig = module.make_signature();
    byte_sig.params.push(AbiParam::new(types::I64));
    byte_sig.params.push(AbiParam::new(types::I32));
    byte_sig.returns.push(AbiParam::new(types::I32));
    let file_byte = module
        .declare_function("sting_clif_file_byte", Linkage::Local, &byte_sig)
        .map_err(|e| format!("declare file_byte: {e}"))?;

    let mut write_sig = module.make_signature();
    write_sig.params.push(AbiParam::new(types::I64));
    write_sig.params.push(AbiParam::new(types::I64));
    write_sig.returns.push(AbiParam::new(types::I32));
    let file_write = module
        .declare_function("sting_clif_file_write", Linkage::Local, &write_sig)
        .map_err(|e| format!("declare file_write: {e}"))?;

    define_file_byte(
        module, file_byte, fopen, fclose, fseek, fgetc, mode_rb, abort,
    )?;
    define_file_write(
        module, file_write, fopen, fclose, fwrite, fflush, strlen, mode_wb, empty, abort,
    )?;
    Ok(FileRt {
        file_byte,
        file_write,
    })
}

fn define_file_byte(
    module: &mut ObjectModule,
    id: FuncId,
    fopen: FuncId,
    fclose: FuncId,
    fseek: FuncId,
    fgetc: FuncId,
    mode_rb: DataId,
    abort: &AbortIds,
) -> Result<(), String> {
    let mut ctx = module.make_context();
    ctx.func.signature = {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(types::I64));
        sig.params.push(AbiParam::new(types::I32));
        sig.returns.push(AbiParam::new(types::I32));
        sig
    };
    ctx.func.name = UserFuncName::user(0, id.as_u32());
    let fopen_r = module.declare_func_in_func(fopen, &mut ctx.func);
    let fclose_r = module.declare_func_in_func(fclose, &mut ctx.func);
    let fseek_r = module.declare_func_in_func(fseek, &mut ctx.func);
    let fgetc_r = module.declare_func_in_func(fgetc, &mut ctx.func);
    let open_r = module.declare_func_in_func(abort.cannot_open, &mut ctx.func);
    let oob_r = module.declare_func_in_func(abort.index_oob, &mut ctx.func);
    let rb = module.declare_data_in_func(mode_rb, &mut ctx.func);
    let mut func_ctx = FunctionBuilderContext::new();
    {
        let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
        let entry = bcx.create_block();
        bcx.switch_to_block(entry);
        bcx.append_block_params_for_function_params(entry);
        let params = bcx.block_params(entry).to_vec();
        let path = params[0];
        let index = params[1];
        let mode = bcx.ins().symbol_value(types::I64, rb);
        let call = bcx.ins().call(fopen_r, &[path, mode]);
        let f = bcx.inst_results(call)[0];
        let is_null = bcx.ins().icmp_imm_u(IntCC::Equal, f, 0);
        abort_if(&mut bcx, is_null, open_r);
        let neg = bcx.ins().icmp_imm_s(IntCC::SignedLessThan, index, 0);
        fclose_abort_if(&mut bcx, neg, f, fclose_r, oob_r);
        let origin = bcx.ins().iconst(types::I32, 0);
        let seek = bcx.ins().call(fseek_r, &[f, index, origin]);
        let seek_v = bcx.inst_results(seek)[0];
        let seek_fail = bcx.ins().icmp_imm_s(IntCC::NotEqual, seek_v, 0);
        fclose_abort_if(&mut bcx, seek_fail, f, fclose_r, oob_r);
        let getc = bcx.ins().call(fgetc_r, &[f]);
        let c = bcx.inst_results(getc)[0];
        bcx.ins().call(fclose_r, &[f]);
        let eof = bcx.ins().icmp_imm_s(IntCC::Equal, c, -1);
        abort_if(&mut bcx, eof, oob_r);
        bcx.ins().return_(&[c]);
        bcx.seal_all_blocks();
        bcx.finalize(module.target_config());
    }
    module
        .define_function(id, &mut ctx)
        .map_err(|e| format!("define file_byte: {e}"))?;
    Ok(())
}

fn define_file_write(
    module: &mut ObjectModule,
    id: FuncId,
    fopen: FuncId,
    fclose: FuncId,
    fwrite: FuncId,
    fflush: FuncId,
    strlen: FuncId,
    mode_wb: DataId,
    empty: DataId,
    abort: &AbortIds,
) -> Result<(), String> {
    let mut ctx = module.make_context();
    ctx.func.signature = {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(types::I64));
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I32));
        sig
    };
    ctx.func.name = UserFuncName::user(0, id.as_u32());
    let fopen_r = module.declare_func_in_func(fopen, &mut ctx.func);
    let fclose_r = module.declare_func_in_func(fclose, &mut ctx.func);
    let fwrite_r = module.declare_func_in_func(fwrite, &mut ctx.func);
    let fflush_r = module.declare_func_in_func(fflush, &mut ctx.func);
    let strlen_r = module.declare_func_in_func(strlen, &mut ctx.func);
    let open_r = module.declare_func_in_func(abort.cannot_open, &mut ctx.func);
    let write_r = module.declare_func_in_func(abort.cannot_write, &mut ctx.func);
    let wb = module.declare_data_in_func(mode_wb, &mut ctx.func);
    let empty_gv = module.declare_data_in_func(empty, &mut ctx.func);
    let mut func_ctx = FunctionBuilderContext::new();
    {
        let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
        let entry = bcx.create_block();
        bcx.switch_to_block(entry);
        bcx.append_block_params_for_function_params(entry);
        let params = bcx.block_params(entry).to_vec();
        let path = params[0];
        let data_in = params[1];
        let path_null = bcx.ins().icmp_imm_u(IntCC::Equal, path, 0);
        abort_if(&mut bcx, path_null, open_r);
        let first = bcx.ins().uload8(types::I32, MemFlagsData::new(), path, 0);
        let empty_path = bcx.ins().icmp_imm_u(IntCC::Equal, first, 0);
        abort_if(&mut bcx, empty_path, open_r);

        let data_var = bcx.declare_var(types::I64);
        bcx.def_var(data_var, data_in);
        let data_null = bcx.ins().icmp_imm_u(IntCC::Equal, data_in, 0);
        let yes = bcx.create_block();
        let no = bcx.create_block();
        bcx.ins().brif(data_null, yes, &[], no, &[]);
        bcx.switch_to_block(yes);
        let empty_ptr = bcx.ins().symbol_value(types::I64, empty_gv);
        bcx.def_var(data_var, empty_ptr);
        bcx.ins().jump(no, &[]);
        bcx.switch_to_block(no);

        let data = bcx.use_var(data_var);
        let mode = bcx.ins().symbol_value(types::I64, wb);
        let call = bcx.ins().call(fopen_r, &[path, mode]);
        let f = bcx.inst_results(call)[0];
        let is_null = bcx.ins().icmp_imm_u(IntCC::Equal, f, 0);
        abort_if(&mut bcx, is_null, open_r);
        let ncall = bcx.ins().call(strlen_r, &[data]);
        let n = bcx.inst_results(ncall)[0];
        let one = bcx.ins().iconst(types::I64, 1);
        let wcall = bcx.ins().call(fwrite_r, &[data, one, n, f]);
        let w = bcx.inst_results(wcall)[0];
        let bad_w = bcx.ins().icmp(IntCC::NotEqual, w, n);
        fclose_abort_if(&mut bcx, bad_w, f, fclose_r, write_r);
        let fl = bcx.ins().call(fflush_r, &[f]);
        let flv = bcx.inst_results(fl)[0];
        let bad_fl = bcx.ins().icmp_imm_s(IntCC::NotEqual, flv, 0);
        fclose_abort_if(&mut bcx, bad_fl, f, fclose_r, write_r);
        let cl = bcx.ins().call(fclose_r, &[f]);
        let clv = bcx.inst_results(cl)[0];
        let bad_cl = bcx.ins().icmp_imm_s(IntCC::NotEqual, clv, 0);
        abort_if(&mut bcx, bad_cl, write_r);
        let zero = bcx.ins().iconst(types::I32, 0);
        bcx.ins().return_(&[zero]);
        bcx.seal_all_blocks();
        bcx.finalize(module.target_config());
    }
    module
        .define_function(id, &mut ctx)
        .map_err(|e| format!("define file_write: {e}"))?;
    Ok(())
}

fn fclose_abort_if(
    bcx: &mut FunctionBuilder,
    cond: Value,
    file: Value,
    fclose: FuncRef,
    abort: FuncRef,
) {
    let yes = bcx.create_block();
    let no = bcx.create_block();
    bcx.ins().brif(cond, yes, &[], no, &[]);
    bcx.switch_to_block(yes);
    bcx.seal_block(yes);
    bcx.ins().call(fclose, &[file]);
    bcx.ins().call(abort, &[]);
    bcx.ins().trap(TrapCode::unwrap_user(1));
    bcx.switch_to_block(no);
    bcx.seal_block(no);
}

fn zero_slot(bcx: &mut FunctionBuilder, slot: &SlotLayout) -> Rval {
    match slot {
        SlotLayout::I32 => Rval::I32(bcx.ins().iconst(types::I32, 0)),
        SlotLayout::Struct(fields) => {
            let mut map = HashMap::new();
            for f in fields {
                map.insert(f.clone(), bcx.ins().iconst(types::I32, 0));
            }
            Rval::Struct(map)
        }
    }
}

fn zero_payload(bcx: &mut FunctionBuilder, payload: &PayloadLayout) -> PayloadRval {
    match payload {
        PayloadLayout::Unit => PayloadRval::Unit,
        PayloadLayout::Tuple(slots) => {
            PayloadRval::Tuple(slots.iter().map(|s| zero_slot(bcx, s)).collect())
        }
        PayloadLayout::Struct(fields) => {
            let mut map = HashMap::new();
            for (name, slot) in fields {
                map.insert(name.clone(), zero_slot(bcx, slot));
            }
            PayloadRval::Struct(map)
        }
    }
}

fn bind_rval(bcx: &mut FunctionBuilder, rval: Rval) -> Local {
    match rval {
        Rval::I32(v) => {
            let var = bcx.declare_var(types::I32);
            bcx.def_var(var, v);
            Local::I32(var)
        }
        Rval::Struct(fields) => {
            let mut bound = HashMap::new();
            for (name, v) in fields {
                let var = bcx.declare_var(types::I32);
                bcx.def_var(var, v);
                bound.insert(name, var);
            }
            Local::Struct(bound)
        }
        Rval::Enum(e) => {
            let tag = bcx.declare_var(types::I32);
            bcx.def_var(tag, e.tag);
            let mut payloads = HashMap::new();
            for (name, p) in e.payloads {
                payloads.insert(name, bind_payload(bcx, p));
            }
            Local::Enum(EnumLocal { tag, payloads })
        }
    }
}

fn bind_payload(bcx: &mut FunctionBuilder, payload: PayloadRval) -> PayloadLocal {
    match payload {
        PayloadRval::Unit => PayloadLocal::Unit,
        PayloadRval::Tuple(slots) => {
            PayloadLocal::Tuple(slots.into_iter().map(|s| bind_rval(bcx, s)).collect())
        }
        PayloadRval::Struct(fields) => {
            let mut map = HashMap::new();
            for (name, v) in fields {
                map.insert(name, bind_rval(bcx, v));
            }
            PayloadLocal::Struct(map)
        }
    }
}

fn assign_local(bcx: &mut FunctionBuilder, local: &Local, rval: Rval) {
    match (local, rval) {
        (Local::I32(var), Rval::I32(v)) => bcx.def_var(*var, v),
        (Local::Struct(dst), Rval::Struct(src)) => {
            for (name, v) in src {
                let var = *dst.get(&name).expect("struct field");
                bcx.def_var(var, v);
            }
        }
        (Local::Enum(dst), Rval::Enum(src)) => {
            bcx.def_var(dst.tag, src.tag);
            for (name, p) in src.payloads {
                let slot = dst.payloads.get(&name).expect("enum variant");
                assign_payload(bcx, slot, p);
            }
        }
        _ => unreachable!("checker matches assign types"),
    }
}

fn assign_payload(bcx: &mut FunctionBuilder, local: &PayloadLocal, rval: PayloadRval) {
    match (local, rval) {
        (PayloadLocal::Unit, PayloadRval::Unit) => {}
        (PayloadLocal::Tuple(dst), PayloadRval::Tuple(src)) => {
            for (d, s) in dst.iter().zip(src) {
                assign_local(bcx, d, s);
            }
        }
        (PayloadLocal::Struct(dst), PayloadRval::Struct(src)) => {
            for (name, v) in src {
                let slot = dst.get(&name).expect("payload field");
                assign_local(bcx, slot, v);
            }
        }
        _ => unreachable!("checker matches payload assign"),
    }
}

fn local_to_rval(bcx: &mut FunctionBuilder, local: &Local) -> Rval {
    match local {
        Local::I32(var) => Rval::I32(bcx.use_var(*var)),
        Local::Struct(fields) => {
            let mut vals = HashMap::new();
            for (k, var) in fields {
                vals.insert(k.clone(), bcx.use_var(*var));
            }
            Rval::Struct(vals)
        }
        Local::Enum(e) => {
            let mut payloads = HashMap::new();
            for (name, p) in &e.payloads {
                payloads.insert(name.clone(), payload_to_rval(bcx, p));
            }
            Rval::Enum(EnumRval {
                tag: bcx.use_var(e.tag),
                payloads,
            })
        }
    }
}

fn payload_to_rval(bcx: &mut FunctionBuilder, payload: &PayloadLocal) -> PayloadRval {
    match payload {
        PayloadLocal::Unit => PayloadRval::Unit,
        PayloadLocal::Tuple(slots) => {
            PayloadRval::Tuple(slots.iter().map(|s| local_to_rval(bcx, s)).collect())
        }
        PayloadLocal::Struct(fields) => {
            let mut map = HashMap::new();
            for (name, v) in fields {
                map.insert(name.clone(), local_to_rval(bcx, v));
            }
            PayloadRval::Struct(map)
        }
    }
}

/// Returns true if the current block is terminated (every path returned).
fn lower_stmts(
    bcx: &mut FunctionBuilder,
    stmts: &[Stmt],
    vars: &mut HashMap<String, Local>,
    env: &LowerEnv,
) -> bool {
    let mut introduced: Vec<String> = Vec::new();
    let mut terminated = false;
    for stmt in stmts {
        if terminated {
            break;
        }
        match stmt {
            Stmt::Let { name, value, .. } => {
                let rval = lower_rval(bcx, value, vars, env);
                let local = bind_rval(bcx, rval);
                vars.insert(name.clone(), local);
                introduced.push(name.clone());
            }
            Stmt::Assign { target, value, .. } => match &target.kind {
                ExprKind::Name(name) => {
                    let rval = lower_rval(bcx, value, vars, env);
                    let local = vars
                        .get(name)
                        .cloned()
                        .expect("checker binds assigned locals");
                    assign_local(bcx, &local, rval);
                }
                ExprKind::Field { base, field, .. } => {
                    let ExprKind::Name(name) = &base.kind else {
                        unreachable!("subset check requires field assign on a local");
                    };
                    let v = lower_i32(bcx, value, vars, env);
                    let Local::Struct(fields) = vars.get(name).expect("struct local") else {
                        unreachable!("checker: field assign on struct");
                    };
                    let var = *fields.get(field).expect("struct field");
                    bcx.def_var(var, v);
                }
                _ => unreachable!("subset check rejects other assignment targets"),
            },
            Stmt::Return { value, .. } => {
                let v = lower_i32(bcx, value, vars, env);
                bcx.ins().return_(&[v]);
                terminated = true;
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                terminated = lower_if(bcx, cond, then_body, else_body.as_deref(), vars, env);
            }
            Stmt::While { cond, body, .. } => {
                lower_while(bcx, cond, body, vars, env);
            }
            Stmt::Expr { expr, .. } => {
                let _ = lower_rval(bcx, expr, vars, env);
            }
            _ => unreachable!("subset check rejects other statements"),
        }
    }
    for name in introduced {
        vars.remove(&name);
    }
    terminated
}

fn is_nonzero(bcx: &mut FunctionBuilder, v: Value) -> Value {
    let zero = bcx.ins().iconst(types::I32, 0);
    bcx.ins().icmp(IntCC::NotEqual, v, zero)
}

fn lower_if(
    bcx: &mut FunctionBuilder,
    cond: &Expr,
    then_body: &[Stmt],
    else_body: Option<&[Stmt]>,
    vars: &mut HashMap<String, Local>,
    env: &LowerEnv,
) -> bool {
    let c = lower_i32(bcx, cond, vars, env);
    let flag = is_nonzero(bcx, c);
    let then_b = bcx.create_block();
    let else_b = bcx.create_block();
    bcx.ins().brif(flag, then_b, &[], else_b, &[]);

    bcx.switch_to_block(then_b);
    let then_term = lower_stmts(bcx, then_body, vars, env);
    let mut merge = None;
    if !then_term {
        let m = bcx.create_block();
        merge = Some(m);
        bcx.ins().jump(m, &[]);
    }

    bcx.switch_to_block(else_b);
    let else_term = match else_body {
        Some(body) => lower_stmts(bcx, body, vars, env),
        None => false,
    };
    if !else_term {
        let m = match merge {
            Some(m) => m,
            None => {
                let m = bcx.create_block();
                merge = Some(m);
                m
            }
        };
        bcx.ins().jump(m, &[]);
    }

    if let Some(m) = merge {
        bcx.switch_to_block(m);
        false
    } else {
        true
    }
}

fn lower_while(
    bcx: &mut FunctionBuilder,
    cond: &Expr,
    body: &[Stmt],
    vars: &mut HashMap<String, Local>,
    env: &LowerEnv,
) {
    let header = bcx.create_block();
    let body_b = bcx.create_block();
    let exit = bcx.create_block();
    bcx.ins().jump(header, &[]);
    bcx.switch_to_block(header);
    let c = lower_i32(bcx, cond, vars, env);
    let flag = is_nonzero(bcx, c);
    bcx.ins().brif(flag, body_b, &[], exit, &[]);
    bcx.switch_to_block(body_b);
    let body_term = lower_stmts(bcx, body, vars, env);
    if !body_term {
        bcx.ins().jump(header, &[]);
    }
    bcx.switch_to_block(exit);
}

fn lower_i32(
    bcx: &mut FunctionBuilder,
    expr: &Expr,
    vars: &HashMap<String, Local>,
    env: &LowerEnv,
) -> Value {
    match lower_rval(bcx, expr, vars, env) {
        Rval::I32(v) => v,
        Rval::Struct(_) | Rval::Enum(_) => unreachable!("checker: expected i32"),
    }
}

fn lower_rval(
    bcx: &mut FunctionBuilder,
    expr: &Expr,
    vars: &HashMap<String, Local>,
    env: &LowerEnv,
) -> Rval {
    match &expr.kind {
        ExprKind::Int(n) => Rval::I32(bcx.ins().iconst(types::I32, i64::from(*n))),
        ExprKind::Name(name) => local_to_rval(bcx, vars.get(name).expect("checker binds names")),
        ExprKind::UnaryNeg(inner) => {
            let v = lower_i32(bcx, inner, vars, env);
            let min = bcx.ins().iconst(types::I32, i64::from(i32::MIN));
            let is_min = bcx.ins().icmp(IntCC::Equal, v, min);
            abort_if(bcx, is_min, env.overflow);
            Rval::I32(bcx.ins().ineg(v))
        }
        ExprKind::Binary { op, left, right } => {
            let l = lower_i32(bcx, left, vars, env);
            let r = lower_i32(bcx, right, vars, env);
            let v = match op {
                BinOp::Add => {
                    let (sum, of) = bcx.ins().sadd_overflow(l, r);
                    abort_if(bcx, of, env.overflow);
                    sum
                }
                BinOp::Sub => {
                    let (diff, of) = bcx.ins().ssub_overflow(l, r);
                    abort_if(bcx, of, env.overflow);
                    diff
                }
                BinOp::Mul => {
                    let (prod, of) = bcx.ins().smul_overflow(l, r);
                    abort_if(bcx, of, env.overflow);
                    prod
                }
                BinOp::Div => {
                    let zero = bcx.ins().iconst(types::I32, 0);
                    let is_zero = bcx.ins().icmp(IntCC::Equal, r, zero);
                    abort_if(bcx, is_zero, env.div0);
                    let min = bcx.ins().iconst(types::I32, i64::from(i32::MIN));
                    let neg1 = bcx.ins().iconst(types::I32, -1);
                    let is_min = bcx.ins().icmp(IntCC::Equal, l, min);
                    let is_neg1 = bcx.ins().icmp(IntCC::Equal, r, neg1);
                    let ov = bcx.ins().band(is_min, is_neg1);
                    abort_if(bcx, ov, env.overflow);
                    bcx.ins().sdiv(l, r)
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let cc = match op {
                        BinOp::Eq => IntCC::Equal,
                        BinOp::Ne => IntCC::NotEqual,
                        BinOp::Lt => IntCC::SignedLessThan,
                        BinOp::Le => IntCC::SignedLessThanOrEqual,
                        BinOp::Gt => IntCC::SignedGreaterThan,
                        BinOp::Ge => IntCC::SignedGreaterThanOrEqual,
                        _ => unreachable!(),
                    };
                    let c = bcx.ins().icmp(cc, l, r);
                    bcx.ins().uextend(types::I32, c)
                }
            };
            Rval::I32(v)
        }
        ExprKind::Call { path, args, qual, .. } => {
            let key = match qual {
                Some(q) => fn_key(q),
                None => path.segments.join("::"),
            };
            let inst = if key == "file_byte" {
                let path = lower_str(bcx, &args[0], env);
                let index = lower_i32(bcx, &args[1], vars, env);
                bcx.ins().call(env.file_byte, &[path, index])
            } else if key == "file_write" {
                let path = lower_str(bcx, &args[0], env);
                let data = lower_str(bcx, &args[1], env);
                bcx.ins().call(env.file_write, &[path, data])
            } else if key == "http_get" {
                let host = lower_str(bcx, &args[0], env);
                let port = lower_i32(bcx, &args[1], vars, env);
                let path = lower_str(bcx, &args[2], env);
                bcx.ins().call(
                    env.http_get.expect("http_get import"),
                    &[host, port, path],
                )
            } else if key == "http_get_byte" {
                let host = lower_str(bcx, &args[0], env);
                let port = lower_i32(bcx, &args[1], vars, env);
                let path = lower_str(bcx, &args[2], env);
                let index = lower_i32(bcx, &args[3], vars, env);
                bcx.ins().call(
                    env.http_get_byte.expect("http_get_byte import"),
                    &[host, port, path, index],
                )
            } else if key == "http_post" {
                let host = lower_str(bcx, &args[0], env);
                let port = lower_i32(bcx, &args[1], vars, env);
                let path = lower_str(bcx, &args[2], env);
                let body = lower_str(bcx, &args[3], env);
                bcx.ins().call(
                    env.http_post.expect("http_post import"),
                    &[host, port, path, body],
                )
            } else if key == "http_post_byte" {
                let host = lower_str(bcx, &args[0], env);
                let port = lower_i32(bcx, &args[1], vars, env);
                let path = lower_str(bcx, &args[2], env);
                let body = lower_str(bcx, &args[3], env);
                let index = lower_i32(bcx, &args[4], vars, env);
                bcx.ins().call(
                    env.http_post_byte.expect("http_post_byte import"),
                    &[host, port, path, body, index],
                )
            } else {
                let callee = *env.funcs.get(&key).expect("checker binds callees");
                let argv: Vec<Value> = args
                    .iter()
                    .map(|a| lower_i32(bcx, a, vars, env))
                    .collect();
                bcx.ins().call(callee, &argv)
            };
            Rval::I32(bcx.inst_results(inst)[0])
        }
        ExprKind::Field { base, field, .. } => {
            let Rval::Struct(fields) = lower_rval(bcx, base, vars, env) else {
                unreachable!("checker: field read on struct");
            };
            Rval::I32(*fields.get(field).expect("struct field"))
        }
        ExprKind::StructLit { fields, .. } => {
            let mut map = HashMap::new();
            for f in fields {
                map.insert(f.name.clone(), lower_i32(bcx, &f.value, vars, env));
            }
            Rval::Struct(map)
        }
        ExprKind::Variant {
            path,
            discr,
            args,
            fields,
        } => {
            let enum_key = path.segments[..path.segments.len() - 1].join("::");
            lower_variant(bcx, &enum_key, *discr, args, fields, vars, env)
        }
        ExprKind::Match { scrutinee, arms } => {
            Rval::I32(lower_match(bcx, scrutinee, arms, vars, env))
        }
        _ => unreachable!("subset check rejects other expressions"),
    }
}

fn lower_variant(
    bcx: &mut FunctionBuilder,
    enum_name: &str,
    discr: Option<i32>,
    args: &[Expr],
    fields: &[crate::ast::FieldInit],
    vars: &HashMap<String, Local>,
    env: &LowerEnv,
) -> Rval {
    let layout = env.enums.get(enum_name).expect("checker binds enums");
    let d = discr.expect("checker fills discriminant");
    let active = layout
        .variants
        .iter()
        .find(|v| v.discr == d)
        .expect("variant discr");
    let mut payloads = HashMap::new();
    for v in &layout.variants {
        if v.name == active.name {
            payloads.insert(v.name.clone(), lower_active_payload(bcx, v, args, fields, vars, env));
        } else {
            payloads.insert(v.name.clone(), zero_payload(bcx, &v.payload));
        }
    }
    Rval::Enum(EnumRval {
        tag: bcx.ins().iconst(types::I32, i64::from(d)),
        payloads,
    })
}

fn lower_active_payload(
    bcx: &mut FunctionBuilder,
    variant: &VariantLayout,
    args: &[Expr],
    fields: &[crate::ast::FieldInit],
    vars: &HashMap<String, Local>,
    env: &LowerEnv,
) -> PayloadRval {
    match &variant.payload {
        PayloadLayout::Unit => PayloadRval::Unit,
        PayloadLayout::Tuple(_) => {
            PayloadRval::Tuple(args.iter().map(|a| lower_rval(bcx, a, vars, env)).collect())
        }
        PayloadLayout::Struct(_) => {
            let mut map = HashMap::new();
            for f in fields {
                map.insert(f.name.clone(), lower_rval(bcx, &f.value, vars, env));
            }
            PayloadRval::Struct(map)
        }
    }
}

fn lower_match(
    bcx: &mut FunctionBuilder,
    scrutinee: &Expr,
    arms: &[MatchArm],
    vars: &HashMap<String, Local>,
    env: &LowerEnv,
) -> Value {
    let scrut = lower_rval(bcx, scrutinee, vars, env);
    let tmp = bind_rval(bcx, scrut);
    let Local::Enum(en) = tmp else {
        unreachable!("checker: match on enum");
    };
    let result = bcx.declare_var(types::I32);
    let join = bcx.create_block();

    for (i, arm) in arms.iter().enumerate() {
        let is_last = i + 1 == arms.len();
        match &arm.pat {
            Pat::Wild { .. } => {
                let v = lower_arm_body(bcx, arm, &en, vars, env);
                bcx.def_var(result, v);
                bcx.ins().jump(join, &[]);
                break;
            }
            Pat::Variant { path, .. } => {
                let vname = path.segments.last().expect("variant name");
                let enum_name = match &scrutinee.ty {
                    Some(Ty::Enum { path: p, .. }) => fn_key(p),
                    _ => path.segments[..path.segments.len().saturating_sub(1)].join("::"),
                };
                let discr = env
                    .enums
                    .get(&enum_name)
                    .expect("enum layout")
                    .variants
                    .iter()
                    .find(|v| v.name == *vname)
                    .map(|v| v.discr)
                    .expect("variant layout");
                if is_last {
                    let v = lower_arm_body(bcx, arm, &en, vars, env);
                    bcx.def_var(result, v);
                    bcx.ins().jump(join, &[]);
                } else {
                    let taken = bcx.create_block();
                    let skip = bcx.create_block();
                    let tag = bcx.use_var(en.tag);
                    let want = bcx.ins().iconst(types::I32, i64::from(discr));
                    let eq = bcx.ins().icmp(IntCC::Equal, tag, want);
                    bcx.ins().brif(eq, taken, &[], skip, &[]);
                    bcx.switch_to_block(taken);
                    let v = lower_arm_body(bcx, arm, &en, vars, env);
                    bcx.def_var(result, v);
                    bcx.ins().jump(join, &[]);
                    bcx.switch_to_block(skip);
                }
            }
        }
    }

    bcx.switch_to_block(join);
    bcx.use_var(result)
}

fn lower_arm_body(
    bcx: &mut FunctionBuilder,
    arm: &MatchArm,
    en: &EnumLocal,
    vars: &HashMap<String, Local>,
    env: &LowerEnv,
) -> Value {
    let mut arm_vars = vars.clone();
    bind_pat(bcx, &arm.pat, en, &mut arm_vars);
    lower_i32(bcx, &arm.body, &arm_vars, env)
}

fn bind_pat(
    bcx: &mut FunctionBuilder,
    pat: &Pat,
    en: &EnumLocal,
    vars: &mut HashMap<String, Local>,
) {
    let Pat::Variant { path, form, binds } = pat else {
        return;
    };
    let vname = path.segments.last().expect("variant name");
    let payload = en.payloads.get(vname).expect("payload slots");
    match (form, payload) {
        (PatForm::Unit, PayloadLocal::Unit) => {}
        (PatForm::Tuple, PayloadLocal::Tuple(slots)) => {
            for (i, b) in binds.iter().enumerate() {
                if b.name == "_" {
                    continue;
                }
                let rval = local_to_rval(bcx, &slots[i]);
                vars.insert(b.name.clone(), bind_rval(bcx, rval));
            }
        }
        (PatForm::Struct, PayloadLocal::Struct(fields)) => {
            for b in binds {
                if b.name == "_" {
                    continue;
                }
                let field = b.field.as_ref().expect("struct bind field");
                let rval = local_to_rval(bcx, fields.get(field).expect("payload field"));
                vars.insert(b.name.clone(), bind_rval(bcx, rval));
            }
        }
        _ => unreachable!("checker matches payload form"),
    }
}

fn lower_str(bcx: &mut FunctionBuilder, expr: &Expr, env: &LowerEnv) -> Value {
    let ExprKind::Str(s) = &expr.kind else {
        unreachable!("file builtins take string literals");
    };
    let gv = *env.strings.get(s).expect("interned string");
    bcx.ins().symbol_value(types::I64, gv)
}

fn abort_if(bcx: &mut FunctionBuilder, cond: Value, abort: FuncRef) {
    let yes = bcx.create_block();
    let no = bcx.create_block();
    bcx.ins().brif(cond, yes, &[], no, &[]);
    bcx.switch_to_block(yes);
    bcx.seal_block(yes);
    bcx.ins().call(abort, &[]);
    bcx.ins().trap(TrapCode::unwrap_user(1));
    bcx.switch_to_block(no);
    bcx.seal_block(no);
}
