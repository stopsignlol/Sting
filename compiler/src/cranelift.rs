//! Optional Cranelift object backend. Incomplete. C remains the default.
//!
//! Supported subset (after a successful check):
//! - crate-root `fn name() -> i32` only (no parameters, generics, contracts,
//!   `extern "C"`, structs, enums, modules, traits, or impls)
//! - body is a single `return <expr>;`
//! - `<expr>` is an `i32` decimal literal, unary `-`, or binary `+` `-` `*` `/`
//!
//! Arithmetic is wrapping. Runtime `/ 0` is Cranelift's sdiv trap, not the C
//! backend's `error: division by zero` abort. This is not a complete backend.

use cranelift_codegen::ir::{types, AbiParam, InstBuilder, UserFuncName, Value};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{default_libcall_names, FuncId, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::ast::{BinOp, Expr, ExprKind, Function, Item, Program, Stmt, TypeKind, Ty};
use crate::diag::CompileError;
use crate::span::Span;
use std::path::Path;

pub fn compile_to_exe(
    program: &Program,
    file: &str,
    src: &str,
    out_exe: &Path,
) -> Result<(), CompileError> {
    let fns = collect_fns(program, file, src)?;
    let obj = emit_object(&fns).map_err(|e| CompileError::message(e))?;
    crate::link::link_obj_to_exe(&obj, out_exe)
}

fn collect_fns<'a>(
    program: &'a Program,
    file: &str,
    src: &str,
) -> Result<Vec<&'a Function>, CompileError> {
    if !program.loaded_mods.is_empty() {
        return Err(unsupported(
            file,
            src,
            Span { start: 0, end: 0 },
            "modules",
        ));
    }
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

    let mut fns = Vec::new();
    for item in &program.items {
        match item {
            Item::Fn(f) => {
                check_fn(file, src, f)?;
                fns.push(f);
            }
            Item::Struct(s) => {
                return Err(unsupported(file, src, s.span, "structs"));
            }
            Item::Enum(e) => {
                return Err(unsupported(file, src, e.span, "enums"));
            }
            Item::Mod(m) => {
                return Err(unsupported(file, src, m.span, "modules"));
            }
            Item::Trait(t) => {
                return Err(unsupported(file, src, t.span, "traits"));
            }
            Item::Impl(i) => {
                return Err(unsupported(file, src, i.span, "impls"));
            }
        }
    }
    Ok(fns)
}

fn check_fn(file: &str, src: &str, f: &Function) -> Result<(), CompileError> {
    if f.extern_c {
        return Err(unsupported(file, src, f.span, "`extern \"C\"` functions"));
    }
    if !f.type_params.is_empty() {
        return Err(unsupported(file, src, f.name_span, "generic functions"));
    }
    if !f.params.is_empty() {
        return Err(unsupported(
            file,
            src,
            f.params[0].span,
            "function parameters",
        ));
    }
    if f.requires.is_some() {
        return Err(unsupported(file, src, f.span, "`requires` contracts"));
    }
    if f.ensures.is_some() {
        return Err(unsupported(file, src, f.span, "`ensures` contracts"));
    }
    let ret_ok = matches!(f.ret.kind, TypeKind::I32)
        || matches!(f.ret.resolved.as_ref(), Some(Ty::I32));
    if !ret_ok {
        return Err(unsupported(
            file,
            src,
            f.ret.span,
            "return type other than `i32`",
        ));
    }
    match f.body.as_slice() {
        [Stmt::Return { value, .. }] => check_expr(file, src, value),
        [other, ..] => Err(unsupported(file, src, stmt_span(other), stmt_name(other))),
        [] => Err(unsupported(file, src, f.span, "an empty function body")),
    }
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
        Stmt::Return { .. } => "multiple statements in a function body",
        Stmt::If { .. } => "`if`",
        Stmt::While { .. } => "`while`",
        Stmt::Match { .. } => "`match`",
        Stmt::Expr { .. } => "expression statements",
    }
}

fn check_expr(file: &str, src: &str, expr: &Expr) -> Result<(), CompileError> {
    match &expr.kind {
        ExprKind::Int(_) => Ok(()),
        ExprKind::UnaryNeg(inner) => check_expr(file, src, inner),
        ExprKind::Binary { op, left, right } => {
            match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {}
                other => {
                    return Err(unsupported(
                        file,
                        src,
                        expr.span,
                        format!("`{}`", other.as_str()),
                    ));
                }
            }
            check_expr(file, src, left)?;
            check_expr(file, src, right)
        }
        ExprKind::Str(_) => Err(unsupported(file, src, expr.span, "string literals")),
        ExprKind::Name(_) => Err(unsupported(file, src, expr.span, "names")),
        ExprKind::Call { .. } => Err(unsupported(file, src, expr.span, "function calls")),
        ExprKind::MethodCall { .. } => Err(unsupported(file, src, expr.span, "method calls")),
        ExprKind::Spawn { .. } => Err(unsupported(file, src, expr.span, "`spawn`")),
        ExprKind::Field { .. } => Err(unsupported(file, src, expr.span, "field access")),
        ExprKind::Index { .. } => Err(unsupported(file, src, expr.span, "indexing")),
        ExprKind::StructLit { .. } => Err(unsupported(file, src, expr.span, "struct literals")),
        ExprKind::Variant { .. } => Err(unsupported(file, src, expr.span, "enum variants")),
        ExprKind::Match { .. } => Err(unsupported(file, src, expr.span, "`match`")),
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

fn emit_object(fns: &[&Function]) -> Result<Vec<u8>, String> {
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

    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I32));

    let mut ids: Vec<FuncId> = Vec::new();
    for f in fns {
        let id = module
            .declare_function(&f.name, Linkage::Export, &sig)
            .map_err(|e| format!("declare {}: {e}", f.name))?;
        ids.push(id);
    }

    let mut ctx = module.make_context();
    let mut func_ctx = FunctionBuilderContext::new();
    for (f, id) in fns.iter().zip(ids.iter()) {
        ctx.func.signature = sig.clone();
        ctx.func.name = UserFuncName::user(0, id.as_u32());
        {
            let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
            let block = bcx.create_block();
            bcx.switch_to_block(block);
            bcx.append_block_params_for_function_params(block);
            let Stmt::Return { value, .. } = &f.body[0] else {
                unreachable!("subset check requires a single return");
            };
            let ret = lower_expr(&mut bcx, value);
            bcx.ins().return_(&[ret]);
            bcx.seal_all_blocks();
            bcx.finalize(module.target_config());
        }
        module
            .define_function(*id, &mut ctx)
            .map_err(|e| format!("define {}: {e}", f.name))?;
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

fn lower_expr(bcx: &mut FunctionBuilder, expr: &Expr) -> Value {
    match &expr.kind {
        ExprKind::Int(n) => bcx.ins().iconst(types::I32, i64::from(*n)),
        ExprKind::UnaryNeg(inner) => {
            let v = lower_expr(bcx, inner);
            bcx.ins().ineg(v)
        }
        ExprKind::Binary { op, left, right } => {
            let l = lower_expr(bcx, left);
            let r = lower_expr(bcx, right);
            match op {
                BinOp::Add => bcx.ins().iadd(l, r),
                BinOp::Sub => bcx.ins().isub(l, r),
                BinOp::Mul => bcx.ins().imul(l, r),
                BinOp::Div => bcx.ins().sdiv(l, r),
                _ => unreachable!("subset check rejects other operators"),
            }
        }
        _ => unreachable!("subset check rejects other expressions"),
    }
}
