//! Optional Cranelift object backend. Incomplete. C remains the default.
//!
//! Supported subset (after a successful check):
//! - crate-root `fn name(i32...) -> i32` (no generics, contracts, `extern "C"`,
//!   structs, enums, modules, traits, or impls)
//! - body: `let` / `let mut` of `i32`, assignment to an `i32` local, `return`,
//!   `if` / `else`, `while`
//! - `<expr>`: decimal `i32` literals, local/parameter names, unary `-`,
//!   binary `+` `-` `*` `/`, comparisons, calls to those crate-root functions
//!
//! `if` / `while` conditions are `i32`: `0` is false, nonzero is true.
//! Runtime `+` `-` `*` and unary `-` overflow print `error: arithmetic overflow`
//! and `exit(1)`. Runtime `/ 0` prints `error: division by zero` and `exit(1)`.
//! `INT32_MIN / -1` is overflow. This is not a complete backend.

use std::collections::HashMap;

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{
    types, AbiParam, FuncRef, InstBuilder, TrapCode, UserFuncName, Value,
};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{
    default_libcall_names, DataDescription, DataId, FuncId, Linkage, Module,
};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::ast::{BinOp, Expr, ExprKind, Function, Item, Program, Stmt, TypeKind, Ty};
use crate::diag::CompileError;
use crate::span::Span;
use std::path::Path;

const OVERFLOW_MSG: &[u8] = b"error: arithmetic overflow\n\0";
const DIV0_MSG: &[u8] = b"error: division by zero\n\0";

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

fn is_i32(ty: &crate::ast::TypeRef) -> bool {
    matches!(ty.kind, TypeKind::I32) || matches!(ty.resolved.as_ref(), Some(Ty::I32))
}

fn check_fn(file: &str, src: &str, f: &Function) -> Result<(), CompileError> {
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
    check_stmts(file, src, &f.body)
}

fn check_stmts(file: &str, src: &str, stmts: &[Stmt]) -> Result<(), CompileError> {
    for stmt in stmts {
        match stmt {
            Stmt::Let { ty, value, span, .. } => {
                if !is_i32(ty) {
                    return Err(unsupported(file, src, *span, "non-`i32` locals"));
                }
                check_expr(file, src, value)?;
            }
            Stmt::Assign { target, value, span } => match &target.kind {
                ExprKind::Name(_) => check_expr(file, src, value)?,
                ExprKind::Field { .. } => {
                    return Err(unsupported(file, src, *span, "field assignment"));
                }
                _ => {
                    return Err(unsupported(file, src, *span, "this assignment target"));
                }
            },
            Stmt::Return { value, .. } => check_expr(file, src, value)?,
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                check_expr(file, src, cond)?;
                check_stmts(file, src, then_body)?;
                if let Some(e) = else_body {
                    check_stmts(file, src, e)?;
                }
            }
            Stmt::While { cond, body, .. } => {
                check_expr(file, src, cond)?;
                check_stmts(file, src, body)?;
            }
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

fn check_expr(file: &str, src: &str, expr: &Expr) -> Result<(), CompileError> {
    match &expr.kind {
        ExprKind::Int(_) | ExprKind::Name(_) => Ok(()),
        ExprKind::UnaryNeg(inner) => check_expr(file, src, inner),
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
            check_expr(file, src, left)?;
            check_expr(file, src, right)
        }
        ExprKind::Str(_) => Err(unsupported(file, src, expr.span, "string literals")),
        ExprKind::Call {
            path,
            args,
            extern_c,
            type_args,
            ..
        } => {
            if *extern_c {
                return Err(unsupported(file, src, expr.span, "`extern \"C\"` calls"));
            }
            if !type_args.is_empty() {
                return Err(unsupported(file, src, expr.span, "generic function calls"));
            }
            if path.segments.len() != 1 {
                return Err(unsupported(file, src, expr.span, "qualified calls"));
            }
            for a in args {
                check_expr(file, src, a)?;
            }
            Ok(())
        }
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

struct AbortIds {
    overflow: FuncId,
    div0: FuncId,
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

    let abort = define_abort_helpers(&mut module)?;

    let mut declared: Vec<(FuncId, cranelift_codegen::ir::Signature)> = Vec::new();
    for f in fns {
        let mut sig = module.make_signature();
        for _ in &f.params {
            sig.params.push(AbiParam::new(types::I32));
        }
        sig.returns.push(AbiParam::new(types::I32));
        let id = module
            .declare_function(&f.name, Linkage::Export, &sig)
            .map_err(|e| format!("declare {}: {e}", f.name))?;
        declared.push((id, sig));
    }

    let mut ctx = module.make_context();
    let mut func_ctx = FunctionBuilderContext::new();
    for (f, (id, sig)) in fns.iter().zip(declared.iter()) {
        ctx.func.signature = sig.clone();
        ctx.func.name = UserFuncName::user(0, id.as_u32());
        let overflow_ref = module.declare_func_in_func(abort.overflow, &mut ctx.func);
        let div0_ref = module.declare_func_in_func(abort.div0, &mut ctx.func);
        let mut funcs: HashMap<String, FuncRef> = HashMap::new();
        for (g, (gid, _)) in fns.iter().zip(declared.iter()) {
            let r = module.declare_func_in_func(*gid, &mut ctx.func);
            funcs.insert(g.name.clone(), r);
        }
        {
            let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
            let block = bcx.create_block();
            bcx.switch_to_block(block);
            bcx.append_block_params_for_function_params(block);
            let mut vars: HashMap<String, Variable> = HashMap::new();
            let params = bcx.block_params(block).to_vec();
            for (i, p) in f.params.iter().enumerate() {
                let var = bcx.declare_var(types::I32);
                bcx.def_var(var, params[i]);
                vars.insert(p.name.clone(), var);
            }
            if !lower_stmts(&mut bcx, &f.body, &mut vars, overflow_ref, div0_ref, &funcs) {
                bcx.ins().trap(TrapCode::unwrap_user(1));
            }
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

    define_abort_fn(module, overflow, overflow_data, iob_id, fputs_id, exit_id)?;
    define_abort_fn(module, div0, div0_data, iob_id, fputs_id, exit_id)?;
    Ok(AbortIds { overflow, div0 })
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

/// Returns true if the current block is terminated (every path returned).
fn lower_stmts(
    bcx: &mut FunctionBuilder,
    stmts: &[Stmt],
    vars: &mut HashMap<String, Variable>,
    overflow: FuncRef,
    div0: FuncRef,
    funcs: &HashMap<String, FuncRef>,
) -> bool {
    let mut introduced: Vec<String> = Vec::new();
    let mut terminated = false;
    for stmt in stmts {
        if terminated {
            break;
        }
        match stmt {
            Stmt::Let { name, value, .. } => {
                let v = lower_expr(bcx, value, vars, overflow, div0, funcs);
                let var = bcx.declare_var(types::I32);
                bcx.def_var(var, v);
                vars.insert(name.clone(), var);
                introduced.push(name.clone());
            }
            Stmt::Assign { target, value, .. } => {
                let ExprKind::Name(name) = &target.kind else {
                    unreachable!("subset check requires assign to a name");
                };
                let v = lower_expr(bcx, value, vars, overflow, div0, funcs);
                let var = *vars.get(name).expect("checker binds assigned locals");
                bcx.def_var(var, v);
            }
            Stmt::Return { value, .. } => {
                let v = lower_expr(bcx, value, vars, overflow, div0, funcs);
                bcx.ins().return_(&[v]);
                terminated = true;
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                terminated = lower_if(bcx, cond, then_body, else_body.as_deref(), vars, overflow, div0, funcs);
            }
            Stmt::While { cond, body, .. } => {
                lower_while(bcx, cond, body, vars, overflow, div0, funcs);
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
    vars: &mut HashMap<String, Variable>,
    overflow: FuncRef,
    div0: FuncRef,
    funcs: &HashMap<String, FuncRef>,
) -> bool {
    let c = lower_expr(bcx, cond, vars, overflow, div0, funcs);
    let flag = is_nonzero(bcx, c);
    let then_b = bcx.create_block();
    let else_b = bcx.create_block();
    bcx.ins().brif(flag, then_b, &[], else_b, &[]);

    bcx.switch_to_block(then_b);
    let then_term = lower_stmts(bcx, then_body, vars, overflow, div0, funcs);
    let mut merge = None;
    if !then_term {
        let m = bcx.create_block();
        merge = Some(m);
        bcx.ins().jump(m, &[]);
    }

    bcx.switch_to_block(else_b);
    let else_term = match else_body {
        Some(body) => lower_stmts(bcx, body, vars, overflow, div0, funcs),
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
    vars: &mut HashMap<String, Variable>,
    overflow: FuncRef,
    div0: FuncRef,
    funcs: &HashMap<String, FuncRef>,
) {
    let header = bcx.create_block();
    let body_b = bcx.create_block();
    let exit = bcx.create_block();
    bcx.ins().jump(header, &[]);
    bcx.switch_to_block(header);
    let c = lower_expr(bcx, cond, vars, overflow, div0, funcs);
    let flag = is_nonzero(bcx, c);
    bcx.ins().brif(flag, body_b, &[], exit, &[]);
    bcx.switch_to_block(body_b);
    let body_term = lower_stmts(bcx, body, vars, overflow, div0, funcs);
    if !body_term {
        bcx.ins().jump(header, &[]);
    }
    bcx.switch_to_block(exit);
}

fn lower_expr(
    bcx: &mut FunctionBuilder,
    expr: &Expr,
    vars: &HashMap<String, Variable>,
    overflow: FuncRef,
    div0: FuncRef,
    funcs: &HashMap<String, FuncRef>,
) -> Value {
    match &expr.kind {
        ExprKind::Int(n) => bcx.ins().iconst(types::I32, i64::from(*n)),
        ExprKind::Name(name) => bcx.use_var(*vars.get(name).expect("checker binds names")),
        ExprKind::UnaryNeg(inner) => {
            let v = lower_expr(bcx, inner, vars, overflow, div0, funcs);
            let min = bcx.ins().iconst(types::I32, i64::from(i32::MIN));
            let is_min = bcx.ins().icmp(IntCC::Equal, v, min);
            abort_if(bcx, is_min, overflow);
            bcx.ins().ineg(v)
        }
        ExprKind::Binary { op, left, right } => {
            let l = lower_expr(bcx, left, vars, overflow, div0, funcs);
            let r = lower_expr(bcx, right, vars, overflow, div0, funcs);
            match op {
                BinOp::Add => {
                    let (sum, of) = bcx.ins().sadd_overflow(l, r);
                    abort_if(bcx, of, overflow);
                    sum
                }
                BinOp::Sub => {
                    let (diff, of) = bcx.ins().ssub_overflow(l, r);
                    abort_if(bcx, of, overflow);
                    diff
                }
                BinOp::Mul => {
                    let (prod, of) = bcx.ins().smul_overflow(l, r);
                    abort_if(bcx, of, overflow);
                    prod
                }
                BinOp::Div => {
                    let zero = bcx.ins().iconst(types::I32, 0);
                    let is_zero = bcx.ins().icmp(IntCC::Equal, r, zero);
                    abort_if(bcx, is_zero, div0);
                    let min = bcx.ins().iconst(types::I32, i64::from(i32::MIN));
                    let neg1 = bcx.ins().iconst(types::I32, -1);
                    let is_min = bcx.ins().icmp(IntCC::Equal, l, min);
                    let is_neg1 = bcx.ins().icmp(IntCC::Equal, r, neg1);
                    let ov = bcx.ins().band(is_min, is_neg1);
                    abort_if(bcx, ov, overflow);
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
            }
        }
        ExprKind::Call { path, args, .. } => {
            let name = path.segments.last().expect("call path");
            let callee = *funcs.get(name).expect("checker binds callees");
            let argv: Vec<Value> = args
                .iter()
                .map(|a| lower_expr(bcx, a, vars, overflow, div0, funcs))
                .collect();
            let inst = bcx.ins().call(callee, &argv);
            bcx.inst_results(inst)[0]
        }
        _ => unreachable!("subset check rejects other expressions"),
    }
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
