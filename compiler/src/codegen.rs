use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone)]
enum DeferItem {
    Stmts(Vec<Stmt>),
    Raw(String),
}

thread_local! {
    static DEFER_FRAMES: RefCell<Vec<Vec<DeferItem>>> = const { RefCell::new(Vec::new()) };
    static DEFER_LOOP_FLOORS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static NO_DROP_NAMES: RefCell<std::collections::HashSet<String>> = RefCell::new(std::collections::HashSet::new());
    static MATCH_ENV_STACK: RefCell<Vec<HashMap<String, String>>> = const { RefCell::new(Vec::new()) };
}

fn match_env_lookup(name: &str) -> Option<String> {
    MATCH_ENV_STACK.with(|st| {
        for frame in st.borrow().iter().rev() {
            if let Some(v) = frame.get(name) {
                return Some(v.clone());
            }
        }
        None
    })
}

fn defer_push_frame() {
    DEFER_FRAMES.with(|f| f.borrow_mut().push(Vec::new()));
}

fn defer_register(body: Vec<Stmt>) {
    DEFER_FRAMES.with(|f| {
        if let Some(top) = f.borrow_mut().last_mut() {
            top.push(DeferItem::Stmts(body));
        }
    });
}

fn defer_register_raw(stmt: String) {
    DEFER_FRAMES.with(|f| {
        if let Some(top) = f.borrow_mut().last_mut() {
            top.push(DeferItem::Raw(stmt));
        }
    });
}

fn defer_pop_frame() -> Vec<DeferItem> {
    DEFER_FRAMES.with(|f| f.borrow_mut().pop().unwrap_or_default())
}

fn defer_snapshot_from(floor: usize) -> Vec<DeferItem> {
    DEFER_FRAMES.with(|f| {
        let frames = f.borrow();
        let mut out = Vec::new();
        for frame in frames.iter().skip(floor).rev() {
            for d in frame.iter().rev() {
                out.push(d.clone());
            }
        }
        out
    })
}

fn defer_emit_list(
    o: &mut String,
    list: &[DeferItem],
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    counter: &mut usize,
) {
    let p = pad(indent);
    for item in list {
        match item {
            DeferItem::Stmts(body) => emit_stmts(o, body, indent, ensures, fn_ret, counter),
            DeferItem::Raw(raw) => o.push_str(&format!("{p}{raw}\n")),
        }
    }
}

/// M69: conservatively collect local names that must NOT be auto-dropped
/// (shadowed/redeclared, reassigned as a whole, returned, passed by value,
/// stored in a composite, or aliased). Unmoved `Vec<T>` / `String` locals are
/// freed automatically via `DEFER_FRAMES` on normal exit, `return`, `?`,
/// `break`, and `continue`.
fn collect_non_droppable_names(body: &[Stmt]) -> std::collections::HashSet<String> {
    let mut decls: HashMap<String, usize> = HashMap::new();
    let mut no_drop = std::collections::HashSet::new();

    fn mark_expr(e: &Expr, by_value: bool, no_drop: &mut std::collections::HashSet<String>) {
        match &e.kind {
            ExprKind::Name(n) => {
                if by_value {
                    no_drop.insert(n.clone());
                }
            }
            ExprKind::Borrow { inner, .. } => {
                mark_expr(inner, false, no_drop);
            }
            ExprKind::Deref { inner }
            | ExprKind::UnaryNeg(inner)
            | ExprKind::LogicalNot(inner)
            | ExprKind::Comptime { inner }
            | ExprKind::Try(inner)
            | ExprKind::Return(inner) => mark_expr(inner, true, no_drop),
                ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
                let mut sub_decls = HashMap::new();
                walk_stmts(stmts, &mut sub_decls, no_drop);
                if let Some(t) = tail {
                    mark_expr(t, by_value, no_drop);
                }
            }
            ExprKind::Cast { expr: inner, .. } => mark_expr(inner, true, no_drop),
            ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } => {
                // M77: moving a `Buf` or non-scalar owning field out of a struct
                // could double-free if the struct were also auto-dropped.
                let moves_owner = by_value
                    && matches!(
                        e.ty,
                        Some(Ty::Buf | Ty::OwnedStr | Ty::Arena | Ty::Vec(_) | Ty::Map(_, _) | Ty::Secret(_) | Ty::Struct(_))
                    );
                mark_expr(base, moves_owner, no_drop);
            }
            ExprKind::Index { base, index } => {
                mark_expr(base, false, no_drop);
                mark_expr(index, true, no_drop);
            }
            ExprKind::Binary { left, right, .. } => {
                mark_expr(left, true, no_drop);
                mark_expr(right, true, no_drop);
            }
            ExprKind::Call { args, param_tys, .. } => {
                for (i, a) in args.iter().enumerate() {
                    let is_ref = matches!(param_tys.as_ref().and_then(|pt| pt.get(i)), Some(Ty::Ref { .. }));
                    mark_expr(a, !is_ref, no_drop);
                }
            }
            ExprKind::MethodCall { base, args, callee, param_tys, .. } => {
                let is_builtin = callee
                    .as_ref()
                    .and_then(|q| q.first())
                    .map(|s| s == "__sting_vec_method" || s == "__sting_map_method" || s == "__sting_string_method" || s == "__sting_arena_method" || s == "__sting_buf_method" || s == "__sting_opt_method" || s == "__sting_res_method" || s == "__sting_secret_method" || s == "__sting_chan_method")
                    .unwrap_or(false);
                let recv_is_ref = is_builtin
                    || matches!(param_tys.as_ref().and_then(|pt| pt.first()), Some(Ty::Ref { .. }));
                mark_expr(base, !recv_is_ref, no_drop);
                for (i, a) in args.iter().enumerate() {
                    let is_ref = !is_builtin
                        && matches!(param_tys.as_ref().and_then(|pt| pt.get(i + 1)), Some(Ty::Ref { .. }));
                    mark_expr(a, !is_ref, no_drop);
                }
            }
            ExprKind::StructLit { fields, .. } => {
                for f in fields {
                    mark_expr(&f.value, true, no_drop);
                }
            }
            ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => {
                for el in elems {
                    mark_expr(el, true, no_drop);
                }
            }
            ExprKind::ArrayRepeat { elem, .. } => mark_expr(elem, true, no_drop),
            ExprKind::Variant { args, fields, .. } => {
                for a in args {
                    mark_expr(a, true, no_drop);
                }
                for f in fields {
                    mark_expr(&f.value, true, no_drop);
                }
            }
            ExprKind::If { cond, then_expr, else_expr } => {
                mark_expr(cond, true, no_drop);
                mark_expr(then_expr, by_value, no_drop);
                mark_expr(else_expr, by_value, no_drop);
            }
            ExprKind::Match { scrutinee, arms } => {
                mark_expr(scrutinee, false, no_drop);
                for a in arms {
                    if let Some(g) = &a.guard {
                        mark_expr(g, true, no_drop);
                    }
                    mark_expr(&a.body, by_value, no_drop);
                }
            }
            _ => {}
        }
    }

    fn walk_stmts(
        stmts: &[Stmt],
        decls: &mut HashMap<String, usize>,
        no_drop: &mut std::collections::HashSet<String>,
    ) {
        for s in stmts {
            match s {
                Stmt::LetTuple { bindings, value, .. } => {
                    for (_, n, _) in bindings {
                        if n != "_" {
                            let c = decls.entry(n.clone()).or_insert(0);
                            *c += 1;
                            if *c > 1 {
                                no_drop.insert(n.clone());
                            }
                        }
                    }
                    mark_expr(value, true, no_drop);
                }
            Stmt::Let { name, value, .. } => {
                    let c = decls.entry(name.clone()).or_insert(0);
                    *c += 1;
                    if *c > 1 {
                        no_drop.insert(name.clone());
                    }
                    mark_expr(value, true, no_drop);
                }
                Stmt::Assign { target, value, .. } => {
                    if let ExprKind::Name(n) = &target.kind {
                        no_drop.insert(n.clone());
                    } else if let ExprKind::Field { base, .. } = &target.kind {
                        let reassigns_owner = matches!(
                            target.ty,
                            Some(Ty::Buf | Ty::OwnedStr | Ty::Arena | Ty::Vec(_) | Ty::Map(_, _) | Ty::Secret(_) | Ty::Struct(_))
                        );
                        mark_expr(base, reassigns_owner, no_drop);
                    } else {
                        mark_expr(target, false, no_drop);
                    }
                    mark_expr(value, true, no_drop);
                }
                Stmt::Return { value, .. } => mark_expr(value, true, no_drop),
                Stmt::If { cond, then_body, else_body, .. } => {
                    mark_expr(cond, true, no_drop);
                    walk_stmts(then_body, decls, no_drop);
                    if let Some(eb) = else_body {
                        walk_stmts(eb, decls, no_drop);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    mark_expr(cond, true, no_drop);
                    walk_stmts(body, decls, no_drop);
                }
                Stmt::For { start, end, body, .. } => {
                    mark_expr(start, true, no_drop);
                    mark_expr(end, true, no_drop);
                    walk_stmts(body, decls, no_drop);
                }
                Stmt::ForEach { iter, body, .. } => {
                    mark_expr(iter, false, no_drop);
                    walk_stmts(body, decls, no_drop);
                }
                Stmt::Defer { body, .. } => walk_stmts(body, decls, no_drop),
                Stmt::Match { scrutinee, arms, .. } => {
                    mark_expr(scrutinee, false, no_drop);
                    for a in arms {
                        mark_expr(&a.body, true, no_drop);
                    }
                }
                Stmt::Expr { expr, .. } => mark_expr(expr, true, no_drop),
                Stmt::Break(_) | Stmt::Continue(_) => {}
            }
        }
    }

    walk_stmts(body, &mut decls, &mut no_drop);
    no_drop
}

use crate::ast::{
    BinOp, EnumDef, Expr, ExprKind, Function, Item, MatchArm, MonoFn, Pat, PatForm, Program, Stmt,
    StructDef, Ty, TypeRef, VariantPayload,
};

/// Lower a checked program to C11. The result is an intermediate, not the
/// source language.
pub fn emit_c(program: &Program) -> String {
    emit_c_with_pco(program, None)
}

thread_local! {
    // Span offsets are local to their source file. The analyzer visits only
    // non-generic root functions. Modules and generated bodies cannot share
    // proofs even if their byte offsets happen to coincide.
    static PCO_ROOT_FN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PCO_ARITH: RefCell<std::collections::HashSet<(u32, u32)>> = RefCell::new(std::collections::HashSet::new());
    static PCO_INDEX: RefCell<std::collections::HashSet<(u32, u32)>> = RefCell::new(std::collections::HashSet::new());
    static DROPPABLE_STRUCTS: RefCell<std::collections::HashSet<String>> = RefCell::new(std::collections::HashSet::new());
}

fn pco_arith_proved(span: crate::span::Span) -> bool {
    PCO_ROOT_FN.with(|active| active.get())
        && PCO_ARITH.with(|s| s.borrow().contains(&(span.start, span.end)))
}

fn pco_index_proved(span: crate::span::Span) -> bool {
    PCO_ROOT_FN.with(|active| active.get())
        && PCO_INDEX.with(|s| s.borrow().contains(&(span.start, span.end)))
}

/// Lower a checked program to C11, optionally eliminating ONLY checks backed by
/// a `proof.rs`-verified `sting-proof/1` certificate in `pco`.
pub fn emit_c_with_pco(program: &Program, pco: Option<&crate::pco::PcoReport>) -> String {
    if let Some(rep) = pco {
        PCO_ARITH.with(|s| *s.borrow_mut() = rep.verified_arith.difference(&rep.conditional_arith).copied().collect());
        PCO_INDEX.with(|s| *s.borrow_mut() = rep.verified_index.clone());
    } else {
        PCO_ARITH.with(|s| s.borrow_mut().clear());
        PCO_INDEX.with(|s| s.borrow_mut().clear());
    }
    let out = emit_c_inner(program, false, false);
    PCO_ARITH.with(|s| s.borrow_mut().clear());
    PCO_INDEX.with(|s| s.borrow_mut().clear());
    out
}

/// Lower a checked program to a hosted C11 object translation unit. Every
/// Sting function gets external linkage under its `sting_<qual>` C name so a
/// C caller can link against the object. The full hosted runtime is present.
pub fn emit_c_object(program: &Program) -> String {
    emit_c_inner(program, false, true)
}

/// Lower a checked freestanding subgroup to C11 with no hosted headers,
/// sockets, files, threads, allocation or CRT calls. See
/// `validate_freestanding` for the accepted subset. Checked arithmetic traps
/// with the `int3` debug-break intrinsic instead of calling `exit`.
pub fn emit_c_freestanding(program: &Program) -> String {
    emit_c_inner(program, true, true)
}

fn emit_c_inner(program: &Program, freestanding: bool, export_all: bool) -> String {
    let mut body_c = String::new();

    // Type definitions are emitted as one dependency-ordered sequence: every
    // struct/enum/array/slice/Option/Result is defined after all of the types
    // it embeds by value, regardless of where those types are mentioned.
    // Forward typedefs come first so pointer references always resolve.
    emit_forward_typedefs(&mut body_c, &program.items, &[]);
    let mut defs = TypeDefPlan::new(program);
    defs.collect_program();
    defs.emit_all(&mut body_c);
    if defs.has_any() {
        body_c.push('\n');
    }
    // M93: emit Secret<T> volatile-zero helpers after all typedefs.
    defs.emit_secret_helpers(&mut body_c);
    // M63: emit Vec<T> helpers after all typedefs so element types and Option<T> exist.
    defs.emit_vec_helpers(&mut body_c);
    // M74: emit Map<K, V> open-addressing hash map helpers after all typedefs.
    defs.emit_map_helpers(&mut body_c);
    // M94: emit Channel<T> thread-safe bounded ring-buffer helpers after all typedefs.
    defs.emit_channel_helpers(&mut body_c);
    // M68: placeholder replaced after function emission with only used struct `==`/`!=` helpers.
    const EQ_MARKER: &str = "/*__STING_EQ_HELPERS__*/";
    body_c.push_str(EQ_MARKER);
    body_c.push('\n');
    // M77: placeholder replaced after function emission with recursive struct drop helpers.
    const DROP_MARKER: &str = "/*__STING_DROP_HELPERS__*/";
    body_c.push_str(DROP_MARKER);
    body_c.push('\n');
    let drop_set = defs.collect_droppable_struct_tags();
    DROPPABLE_STRUCTS.with(|ds| *ds.borrow_mut() = drop_set);

    emit_prototypes(&mut body_c, &program.items, &[], export_all);
    for mf in &program.mono_fns {
        body_c.push_str(&mono_prototype(mf));
        body_c.push('\n');
    }
    for mf in &program.impl_methods {
        body_c.push_str(&mono_prototype(mf));
        body_c.push('\n');
    }
    let mut closures: Vec<CollectedClosure<'_>> = Vec::new();
    collect_closures_items(&program.items, &mut closures);
    for mf in &program.mono_fns {
        collect_closures_stmts(&mf.func.body, &mut closures);
    }
    for mf in &program.impl_methods {
        collect_closures_stmts(&mf.func.body, &mut closures);
    }
    if !closures.is_empty() {
        body_c.push('\n');
        for cl in &closures {
            if !cl.captures.is_empty() {
                body_c.push_str(&format!("typedef struct _sting_cl_env_{} {{\n", cl.id));
                for (cname, cty) in cl.captures {
                    body_c.push_str(&format!("    {} {};\n", c_ty(cty), c_var(cname)));
                }
                body_c.push_str(&format!("}} _sting_cl_env_{};\n", cl.id));
            }
            body_c.push_str(&closure_prototype(cl));
            body_c.push('\n');
        }
    }
    let mut spawns: Vec<CollectedSpawn<'_>> = Vec::new();
    collect_spawns_items(&program.items, &mut spawns);
    for mf in &program.mono_fns {
        collect_spawns_stmts(&mf.func.body, &mut spawns);
    }
    for mf in &program.impl_methods {
        collect_spawns_stmts(&mf.func.body, &mut spawns);
    }
    if !spawns.is_empty() {
        body_c.push('\n');
        for sp in &spawns {
            body_c.push_str(&format!("typedef struct _sting_sp_args_{} {{\n", sp.id));
            for (i, pty) in sp.param_tys.iter().enumerate() {
                body_c.push_str(&format!("    {} a{i};\n", c_ty(pty)));
            }
            body_c.push_str(&format!("}} _sting_sp_args_{};\n", sp.id));
            body_c.push_str(&format!("static int32_t _sting_sp_run_{}(void *_raw);\n", sp.id));
        }
    }
    body_c.push('\n');
    let pre_fn_pos = body_c.len();
    emit_functions(&mut body_c, &program.items, &[], export_all);
    for mf in &program.mono_fns {
        emit_mono_fn(&mut body_c, mf);
    }
    for mf in &program.impl_methods {
        emit_mono_fn(&mut body_c, mf);
    }
    for cl in &closures {
        emit_closure_fn(&mut body_c, cl);
    }
    for sp in &spawns {
        emit_spawn_thunk(&mut body_c, sp);
    }

    // M99: emit env_get / file_read_str / file_write_str after typedefs so
    // Option<String>, Result<String, i32>, Result<(), i32> are defined.
    let used = c_identifiers(&body_c[pre_fn_pos..]);
    let mut os_defs = String::new();
    if used.contains("http_path") {
        os_defs.push_str("static inline sting_Option_HttpPath http_path(char const *s) {\n    if (!sting_valid_path(s)) return (sting_Option_HttpPath){0};\n    return (sting_Option_HttpPath){ .tag=1, .u.p_Some.f_0={s} };\n}\n");
    }
    if used.contains("http_header") {
        os_defs.push_str("static inline sting_Option_HttpHeader http_header(char const *name, char const *value) {\n    if (!sting_valid_header(name, value)) return (sting_Option_HttpHeader){0};\n    return (sting_Option_HttpHeader){ .tag=1, .u.p_Some.f_0={name, value} };\n}\n");
    }
    if used.contains("sting_http_serve_routes") {
        os_defs.push_str("static inline int32_t sting_http_serve_routes(int32_t l, int32_t n, int32_t w, sting_fn_str_str_r_str cb) {\n    return sting_http_serve_impl(l, n, w, NULL, cb.call);\n}\n");
    }
    if used.contains("env_get") {
        os_defs.push_str(
            "static sting_Option_String env_get(char const *name) {\n\
             \x20   if (!name || name[0] == '\\0') return (sting_Option_String){ .tag = 0 };\n\
             \x20   char const *v = getenv(name);\n\
             \x20   if (!v) return (sting_Option_String){ .tag = 0 };\n\
             \x20   return (sting_Option_String){ .tag = 1, .u = { .p_Some = { .f_0 = sting_string_from(v) } } };\n\
             }\n\n",
        );
    }
    if used.contains("file_read_str") {
        os_defs.push_str(
            "static sting_Result_String_i32 file_read_str(char const *path) {\n\
             \x20   if (!path || path[0] == '\\0') return (sting_Result_String_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } };\n\
             \x20   FILE *fp = fopen(path, \"rb\");\n\
             \x20   if (!fp) return (sting_Result_String_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } };\n\
             \x20   if (fseek(fp, 0, SEEK_END) != 0) { fclose(fp); return (sting_Result_String_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } }; }\n\
             \x20   long sz = ftell(fp);\n\
             \x20   if (sz < 0 || sz > 16 * 1024 * 1024) { fclose(fp); return (sting_Result_String_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } }; }\n\
             \x20   if (fseek(fp, 0, SEEK_SET) != 0) { fclose(fp); return (sting_Result_String_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } }; }\n\
             \x20   char *buf = (char *)malloc((size_t)sz + 1);\n\
             \x20   if (!buf) { fclose(fp); return (sting_Result_String_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } }; }\n\
             \x20   size_t got = sz > 0 ? fread(buf, 1, (size_t)sz, fp) : 0;\n\
             \x20   fclose(fp);\n\
             \x20   if (got != (size_t)sz) { free(buf); return (sting_Result_String_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } }; }\n\
             \x20   buf[sz] = '\\0';\n\
             \x20   sting_string s = { .data = buf, .len = (int32_t)sz, .cap = (int32_t)sz + 1 };\n\
             \x20   return (sting_Result_String_i32){ .tag = 0, .u = { .p_Ok = { .f_0 = s } } };\n\
             }\n\n",
        );
    }
    if used.contains("file_write_str") {
        os_defs.push_str(
            "static sting_Result_unit_i32 file_write_str(char const *path, char const *data) {\n\
             \x20   if (!path || path[0] == '\\0' || !data) return (sting_Result_unit_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } };\n\
             \x20   FILE *fp = fopen(path, \"wb\");\n\
             \x20   if (!fp) return (sting_Result_unit_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } };\n\
             \x20   size_t n = strlen(data);\n\
             \x20   size_t wrote = n > 0 ? fwrite(data, 1, n, fp) : 0;\n\
             \x20   int rc = fclose(fp);\n\
             \x20   if (wrote != n || rc != 0) return (sting_Result_unit_i32){ .tag = 1, .u = { .p_Err = { .f_0 = 1 } } };\n\
             \x20   return (sting_Result_unit_i32){ .tag = 0, .u = { .p_Ok = { .f_0 = STING_UNIT } } };\n\
             }\n\n",
        );
    }
    if !os_defs.is_empty() {
        body_c.insert_str(pre_fn_pos, &os_defs);
    }

    if body_c.contains("sting_unit") || body_c.contains("STING_UNIT") {
        let unit_def = "typedef struct { uint8_t _u; } sting_unit;\nstatic const sting_unit STING_UNIT = { 0 };\n\n";
        body_c.insert_str(0, unit_def);
    }

    // M68: emit structural equality helpers only for struct types compared with `==`/`!=`.
    let mut eq_defs = String::new();
    let mut eq_protos = String::new();
    defs.emit_struct_eq_helpers(&body_c, &mut eq_protos, &mut eq_defs);
    if !eq_defs.is_empty() {
        body_c = body_c.replacen(EQ_MARKER, &format!("{eq_protos}\n{eq_defs}"), 1);
    } else {
        body_c = body_c.replacen(EQ_MARKER, "", 1);
    }

    // M77: emit recursive struct drop helpers only for actually-dropped struct types.
    let mut drop_protos = String::new();
    let mut drop_defs = String::new();
    defs.emit_struct_drop_helpers(&body_c, &mut drop_protos, &mut drop_defs);
    DROPPABLE_STRUCTS.with(|ds| ds.borrow_mut().clear());
    if !drop_defs.is_empty() {
        body_c = body_c.replacen(DROP_MARKER, &format!("{drop_protos}\n{drop_defs}"), 1);
    } else {
        body_c = body_c.replacen(DROP_MARKER, "", 1);
    }

    let mut o = String::with_capacity(body_c.len() + 256);
    o.push_str("/* generated by sting Ã¢â‚¬â€ intermediate C, not Sting source */\n");
    if freestanding {
        o.push_str("#include <stdint.h>\n");
        o.push('\n');
        o.push_str(FREESTANDING_HELPERS);
        if body_c.contains("sting_vec4") {
            o.push_str("\n#define STING_FREESTANDING 1\n");
            o.push_str(RT_SIMD);
        }
        if body_c.contains("sting_memory_fence") {
            o.push_str("\nstatic inline void sting_memory_fence(void) {\n#if defined(__GNUC__) || defined(__clang__)\n    __atomic_thread_fence(__ATOMIC_SEQ_CST);\n#elif defined(_MSC_VER)\n    _ReadWriteBarrier();\n#else\n    __sync_synchronize();\n#endif\n}\n");
        }
        o.push('\n');
        o.push_str(&body_c);
        return o;
    }

    let needs = RuntimeNeeds::scan(&body_c);
    if needs.sockets || needs.threads || needs.clock {
        o.push_str("#ifdef _WIN32\n");
        o.push_str("#define WIN32_LEAN_AND_MEAN\n#define NOMINMAX\n#ifndef _WIN32_WINNT\n#define _WIN32_WINNT 0x0601\n#endif\n");
        o.push_str("#define _CRT_SECURE_NO_WARNINGS\n");
        if needs.sockets {
            o.push_str("#include <winsock2.h>\n");
            o.push_str("#include <ws2tcpip.h>\n");
        }
        o.push_str("#include <windows.h>\n");
        if needs.sockets {
            o.push_str("#pragma comment(lib, \"ws2_32.lib\")\n");
        }
        o.push_str("#else\n");
        o.push_str("#define _POSIX_C_SOURCE 200809L\n");
        if needs.clock {
            o.push_str("#include <time.h>\n");
        }
        if needs.sockets {
            o.push_str("#include <arpa/inet.h>\n");
            o.push_str("#include <errno.h>\n");
            o.push_str("#include <netdb.h>\n");
            o.push_str("#include <netinet/in.h>\n");
        }
        if needs.threads {
            o.push_str("#include <pthread.h>\n");
        }
        if needs.sockets {
            o.push_str("#include <sys/select.h>\n");
            o.push_str("#include <sys/socket.h>\n");
            o.push_str("#include <sys/time.h>\n");
            o.push_str("#include <sys/types.h>\n");
            o.push_str("#include <unistd.h>\n");
            o.push_str("typedef int SOCKET;\n");
            o.push_str("typedef int WSADATA;\n");
            o.push_str("#define INVALID_SOCKET (-1)\n");
            o.push_str("#define SOCKET_ERROR (-1)\n");
            o.push_str("#define closesocket close\n");
            o.push_str("#define SD_SEND SHUT_WR\n");
            o.push_str("#define MAKEWORD(a, b) 0\n");
            o.push_str("#define WSAStartup(v, p) ((void)(v), (void)(p), 0)\n");
            o.push_str("#define WSACleanup() ((void)0)\n");
            o.push_str("#define WSAGetLastError() errno\n");
            o.push_str("#define WSAETIMEDOUT EAGAIN\n");
        }
        o.push_str("#endif\n");
    } else if needs.need_stdio() || needs.need_string() {
        o.push_str("#ifdef _WIN32\n");
        o.push_str("#define _CRT_SECURE_NO_WARNINGS\n");
        o.push_str("#endif\n");
    }
    let need_secret_zero = body_c.contains("sting_secure_zero") || body_c.contains("sting_buf_secure_wipe");
    if (needs.args || need_secret_zero) && !needs.need_stdio() && !needs.need_stdlib() && !needs.need_string() {
        o.push_str("#include <stddef.h>\n");
    }
    o.push_str("#include <stdint.h>\n");
    if needs.need_stdio() {
        o.push_str("#include <stdio.h>\n");
    }
    if needs.need_stdlib() {
        o.push_str("#include <stdlib.h>\n");
    }
    if needs.need_string() {
        o.push_str("#include <string.h>\n");
    }
    if needs.math {
        o.push_str("#include <math.h>\n");
    }
    o.push('\n');
    needs.emit(&mut o);
    o.push('\n');

    if needs.args && !export_all {
        const MAIN_SIG: &str = "\nint main(int argc, char **argv) {\n";
        if let Some(pos) = body_c.find(MAIN_SIG) {
            let insert_at = pos + MAIN_SIG.len();
            o.push_str(&body_c[..insert_at]);
            o.push_str("    sting_argc = argc;\n");
            o.push_str("    sting_argv = argv;\n");
            o.push_str(&body_c[insert_at..]);
        } else {
            o.push_str(&body_c);
        }
    } else {
        o.push_str(&body_c);
    }
    o
}

/// The tiny freestanding runtime: no stdio, stdlib, Windows or sockets.
/// Arithmetic traps use the MSVC `__debugbreak` intrinsic (an `int3`
/// instruction), so the object has no CRT or Win32 imports for these paths.
const FREESTANDING_HELPERS: &str = r#"
static void sting_fs_trap(void) {
#ifdef _WIN32
    __debugbreak();
#else
    __builtin_trap();
#endif
}

static int64_t sting_rt_add64(int64_t a, int64_t b) {
    if ((b > 0 && a > INT64_MAX - b) || (b < 0 && a < INT64_MIN - b)) {
        sting_fs_trap();
    }
    return a + b;
}

static int64_t sting_rt_sub64(int64_t a, int64_t b) {
    if ((b < 0 && a > INT64_MAX + b) || (b > 0 && a < INT64_MIN + b)) {
        sting_fs_trap();
    }
    return a - b;
}

static int64_t sting_rt_mul64(int64_t a, int64_t b) {
    if (a == 0 || b == 0) {
        return 0;
    }
    if (a > 0) {
        if (b > 0) {
            if (a > INT64_MAX / b) {
                sting_fs_trap();
            }
        } else {
            if (b < INT64_MIN / a) {
                sting_fs_trap();
            }
        }
    } else {
        if (b > 0) {
            if (a < INT64_MIN / b) {
                sting_fs_trap();
            }
        } else {
            if (a < INT64_MAX / b) {
                sting_fs_trap();
            }
        }
    }
    return a * b;
}

static int64_t sting_rt_neg64(int64_t a) {
    if (a == INT64_MIN) {
        sting_fs_trap();
    }
    return -a;
}

static int64_t sting_rt_div64(int64_t a, int64_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    if (a == INT64_MIN && b == -1) {
        sting_fs_trap();
    }
    return a / b;
}

static int64_t sting_rt_rem64(int64_t a, int64_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    if (a == INT64_MIN && b == -1) {
        sting_fs_trap();
    }
    return a % b;
}

static int64_t sting_rt_shl64(int64_t a, int64_t b) {
    if (b < 0 || b >= 64) {
        sting_fs_trap();
    }
    return (int64_t)((uint64_t)a << (uint64_t)b);
}

static int64_t sting_rt_shr64(int64_t a, int64_t b) {
    if (b < 0 || b >= 64) {
        sting_fs_trap();
    }
    if (a >= 0) {
        return (int64_t)((uint64_t)a >> (uint64_t)b);
    }
    return (int64_t)(~((~(uint64_t)a) >> (uint64_t)b));
}

/* M57: checked unsigned 64-bit helpers (freestanding parity with hosted). */
static uint64_t sting_rt_addu64(uint64_t a, uint64_t b) {
    if (a > UINT64_MAX - b) {
        sting_fs_trap();
    }
    return a + b;
}

static uint64_t sting_rt_subu64(uint64_t a, uint64_t b) {
    if (a < b) {
        sting_fs_trap();
    }
    return a - b;
}

static uint64_t sting_rt_mulu64(uint64_t a, uint64_t b) {
    if (a != 0 && b > UINT64_MAX / a) {
        sting_fs_trap();
    }
    return a * b;
}

static uint64_t sting_rt_divu64(uint64_t a, uint64_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    return a / b;
}

static uint64_t sting_rt_remu64(uint64_t a, uint64_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    return a % b;
}

static uint64_t sting_rt_shlu64(uint64_t a, uint64_t b) {
    if (b >= 64) {
        sting_fs_trap();
    }
    return a << (unsigned)b;
}

static uint64_t sting_rt_shru64(uint64_t a, uint64_t b) {
    if (b >= 64) {
        sting_fs_trap();
    }
    return a >> (unsigned)b;
}

/* M58: checked unsigned 32-bit helpers (freestanding parity with hosted). */
static uint32_t sting_rt_addu32(uint32_t a, uint32_t b) {
    if (a > UINT32_MAX - b) {
        sting_fs_trap();
    }
    return (uint32_t)(a + b);
}

static uint32_t sting_rt_subu32(uint32_t a, uint32_t b) {
    if (a < b) {
        sting_fs_trap();
    }
    return (uint32_t)(a - b);
}

static uint32_t sting_rt_mulu32(uint32_t a, uint32_t b) {
    if (a != 0 && b > UINT32_MAX / a) {
        sting_fs_trap();
    }
    return (uint32_t)(a * b);
}

static uint32_t sting_rt_divu32(uint32_t a, uint32_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    return (uint32_t)(a / b);
}

static uint32_t sting_rt_remu32(uint32_t a, uint32_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    return (uint32_t)(a % b);
}

static uint32_t sting_rt_shlu32(uint32_t a, uint32_t b) {
    if (b >= 32) {
        sting_fs_trap();
    }
    return (uint32_t)((uint64_t)a << (unsigned)b);
}

static uint32_t sting_rt_shru32(uint32_t a, uint32_t b) {
    if (b >= 32) {
        sting_fs_trap();
    }
    return (uint32_t)((uint64_t)a >> (unsigned)b);
}

static int32_t sting_rt_add(int32_t a, int32_t b) {
    int64_t r = (int64_t)a + (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        sting_fs_trap();
    }
    return (int32_t)r;
}

static int32_t sting_rt_sub(int32_t a, int32_t b) {
    int64_t r = (int64_t)a - (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        sting_fs_trap();
    }
    return (int32_t)r;
}

static int32_t sting_rt_mul(int32_t a, int32_t b) {
    int64_t r = (int64_t)a * (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        sting_fs_trap();
    }
    return (int32_t)r;
}

static int32_t sting_rt_neg(int32_t a) {
    if (a == INT32_MIN) {
        sting_fs_trap();
    }
    return -a;
}

static int32_t sting_rt_div(int32_t a, int32_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    if (a == INT32_MIN && b == -1) {
        sting_fs_trap();
    }
    return a / b;
}

static int32_t sting_rt_rem(int32_t a, int32_t b) {
    if (b == 0) {
        sting_fs_trap();
    }
    if (a == INT32_MIN && b == -1) {
        sting_fs_trap();
    }
    return a % b;
}

static int32_t sting_rt_shl(int32_t a, int32_t b) {
    if (b < 0 || b >= 32) {
        sting_fs_trap();
    }
    return (int32_t)((uint32_t)a << (uint32_t)b);
}

static int32_t sting_rt_shr(int32_t a, int32_t b) {
    if (b < 0 || b >= 32) {
        sting_fs_trap();
    }
    if (a >= 0) {
        return (int32_t)((uint32_t)a >> b);
    }
    return (int32_t)(~((~(uint32_t)a) >> b));
}
"#;

fn c_ident(parts: &[String]) -> String {
    let mut s = String::from("sting");
    for p in parts {
        s.push('_');
        s.push_str(p);
    }
    s
}

fn c_fn_name(qual: &[String]) -> String {
    if qual.len() == 1 && qual[0] == "main" {
        "main".to_string()
    } else {
        c_ident(qual)
    }
}

fn c_call_name(qual: &[String], extern_c: bool) -> String {
    if extern_c {
        qual.last().cloned().unwrap_or_else(|| "unknown".into())
    } else {
        c_fn_name(qual)
    }
}

fn c_var(name: &str) -> String {
    format!("v_{name}")
}

fn c_field(name: &str) -> String {
    format!("f_{name}")
}

fn c_ty(ty: &Ty) -> String {
    match ty {
        Ty::I32 => "int32_t".into(),
        Ty::I64 => "int64_t".into(),
        Ty::U64 => "uint64_t".into(),
        Ty::U32 => "uint32_t".into(),
        Ty::F64 => "double".into(),
        Ty::Bool => "int32_t".into(),
        Ty::Struct(p) => c_ident(p),
        Ty::Enum { path, .. } => c_ident(path),
        Ty::Array { elem, len } => format!("sting_a_{}_{len}", ty_tag(elem)),
        Ty::Slice { elem } => format!("sting_s_{}", ty_tag(elem)),
        Ty::Ref { inner, mutable } => {
            if *mutable {
                format!("{}*", c_ty(inner))
            } else {
                format!("{} const*", c_ty(inner))
            }
        }
        Ty::Inst { path, args } => mono_c_name(path, args),
        Ty::Str => "char const*".into(),
        Ty::OwnedStr => "sting_string".into(),
        Ty::Arena => "sting_arena".into(),
        Ty::HttpPath => "sting_http_path_t".into(),
        Ty::HttpHeader => "sting_http_header_t".into(),
        Ty::Vec4i32 => "sting_vec4i32".into(),
        Ty::Vec4f64 => "sting_vec4f64".into(),
        Ty::Buf => "int32_t".into(),
        Ty::Unit => "sting_unit".into(),
        Ty::Option(t) => format!("sting_Option_{}", ty_tag(t)),
        Ty::Vec(t) => format!("sting_vec_{}", ty_tag(t)),
        Ty::Map(k, v) => format!("sting_map_{}_{}", ty_tag(k), ty_tag(v)),
        Ty::Secret(t) => format!("sting_secret_{}", ty_tag(t)),
        Ty::Channel(t) => format!("sting_chan_{}", ty_tag(t)),
        Ty::Tuple(elems) => {
            format!("sting_tup_{}", elems.iter().map(ty_tag).collect::<Vec<_>>().join("_"))
        }
        Ty::Result { ok, err } => format!("sting_Result_{}_{}", ty_tag(ok), ty_tag(err)),
        Ty::Fn { .. } => format!("sting_{}", ty_tag(ty)),
    }
}

fn ty_tag(ty: &Ty) -> String {
    match ty {
        Ty::I32 => "i32".into(),
        Ty::I64 => "i64".into(),
        Ty::U64 => "u64".into(),
        Ty::U32 => "u32".into(),
        Ty::F64 => "f64".into(),
        Ty::Unit => "unit".into(),
        Ty::Bool => "bool".into(),
        Ty::Struct(p) => p.join("_"),
        Ty::Enum { path, .. } => path.join("_"),
        Ty::Array { elem, len } => format!("a_{}_{len}", ty_tag(elem)),
        Ty::Slice { elem } => format!("s_{}", ty_tag(elem)),
        Ty::Ref { inner, mutable } => {
            if *mutable {
                format!("m_{}", ty_tag(inner))
            } else {
                format!("r_{}", ty_tag(inner))
            }
        }
        Ty::Inst { path, args } => {
            let mut s = path.join("_");
            for a in args {
                s.push('_');
                s.push_str(&ty_tag(a));
            }
            s
        }
        Ty::Str => "str".into(),
        Ty::OwnedStr => "String".into(),
        Ty::Arena => "Arena".into(),
        Ty::HttpPath => "HttpPath".into(),
        Ty::HttpHeader => "HttpHeader".into(),
        Ty::Vec4i32 => "vec4i32".into(),
        Ty::Vec4f64 => "vec4f64".into(),
        Ty::Buf => "buf".into(),
        Ty::Option(t) => format!("Option_{}", ty_tag(t)),
        Ty::Vec(t) => format!("Vec_{}", ty_tag(t)),
        Ty::Map(k, v) => format!("Map_{}_{}", ty_tag(k), ty_tag(v)),
        Ty::Secret(t) => format!("Secret_{}", ty_tag(t)),
        Ty::Channel(t) => format!("Channel_{}", ty_tag(t)),
        Ty::Tuple(elems) => {
            format!("t{}_{}", elems.len(), elems.iter().map(ty_tag).collect::<Vec<_>>().join("_"))
        }
        Ty::Result { ok, err } => format!("Result_{}_{}", ty_tag(ok), ty_tag(err)),
        Ty::Fn { params, ret } => {
            if params.is_empty() {
                format!("fn_r_{}", ty_tag(ret))
            } else {
                let ps = params.iter().map(ty_tag).collect::<Vec<_>>().join("_");
                format!("fn_{ps}_r_{}", ty_tag(ret))
            }
        }
    }
}

fn mono_c_name(path: &[String], inst: &[Ty]) -> String {
    let mut parts = path.to_vec();
    for t in inst {
        parts.push(ty_tag(t));
    }
    c_ident(&parts)
}

fn resolved(ty: &TypeRef) -> &Ty {
    ty.resolved.as_ref().expect("types filled by checker")
}

fn emit_forward_typedefs(o: &mut String, items: &[Item], prefix: &[String]) {
    for item in items {
        match item {
            Item::Struct(s) if s.type_params.is_empty() => {
                let mut qual = prefix.to_vec();
                qual.push(s.name.clone());
                let name = c_ident(&qual);
                o.push_str(&format!("typedef struct {name} {name};\n"));
            }
            Item::Enum(e) => {
                let mut qual = prefix.to_vec();
                qual.push(e.name.clone());
                let name = c_ident(&qual);
                o.push_str(&format!("typedef struct {name} {name};\n"));
            }
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                emit_forward_typedefs(o, &m.items, &child);
            }
            _ => {}
        }
    }
}

fn emit_enum_typedefs(o: &mut String, qual: &[String], e: &EnumDef) {
    let name = c_ident(qual);
    o.push_str(&format!("struct {name} {{\n"));
    o.push_str("    int32_t tag;\n");
    let has_payload = e
        .variants
        .iter()
        .any(|v| !matches!(v.payload, VariantPayload::Unit));
    if has_payload {
        o.push_str("    union {\n");
        for v in &e.variants {
            match &v.payload {
                VariantPayload::Unit => {}
                VariantPayload::Tuple(types) => {
                    o.push_str("        struct {\n");
                    for (i, t) in types.iter().enumerate() {
                        o.push_str(&format!(
                            "            {} f_{i};\n",
                            c_ty(resolved(t))
                        ));
                    }
                    o.push_str(&format!("        }} p_{};\n", v.name));
                }
                VariantPayload::Struct(fields) => {
                    o.push_str("        struct {\n");
                    for f in fields {
                        o.push_str(&format!(
                            "            {} {};\n",
                            c_ty(resolved(&f.ty)),
                            c_field(&f.name)
                        ));
                    }
                    o.push_str(&format!("        }} p_{};\n", v.name));
                }
            }
        }
        o.push_str("    } u;\n");
    }
    o.push_str("};\n");
    o.push_str("enum {\n");
    for (i, v) in e.variants.iter().enumerate() {
        let mut vqual = qual.to_vec();
        vqual.push(v.name.clone());
        o.push_str(&format!("    {} = {},\n", c_ident(&vqual), i));
    }
    o.push_str("};\n\n");
}

fn emit_struct(o: &mut String, qual: &[String], s: &StructDef) {
    let name = c_ident(qual);
    o.push_str(&format!("struct {name} {{\n"));
    for (i, f) in s.fields.iter().enumerate() {
        if let (0, Some(n)) = (i, s.alignment) {
            // Align the first member, preserving its natural alignment.
            // C11 applies the strictest of the two alignment specifiers.
            let ty = c_ty(resolved(&f.ty));
            o.push_str(&format!("    _Alignas(({n} > _Alignof({ty})) ? {n} : _Alignof({ty}))"));
        }
        o.push_str(&format!(
            "    {} {};\n",
            c_ty(resolved(&f.ty)),
            c_field(&f.name)
        ));
    }
    o.push_str("};\n\n");
}

fn emit_slice_typedef(o: &mut String, ty: &Ty) {
    if let Ty::Slice { elem } = ty {
        let name = c_ty(ty);
        o.push_str(&format!(
            "typedef struct {name} {{ {elem}* data; int32_t len; }} {name};\n",
            elem = c_ty(elem)
        ));
    }
}

fn emit_array_typedef(o: &mut String, ty: &Ty) {
    if let Ty::Array { elem, len } = ty {
        let name = c_ty(ty);
        o.push_str(&format!(
            "typedef struct {name} {{ {elem} d[{len}]; }} {name};\n",
            elem = c_ty(elem)
        ));
    }
}

/// Dependency-aware C type definition emission.
///
/// Every named struct/enum plus every composite type used anywhere in the
/// program (arrays, slices, `Option`, `Result`, monomorphized generic structs)
/// is a node in a dependency graph. A node is defined only after every type it
/// embeds by value has been defined, so field order, module nesting, and where
/// a type first appears in a function body no longer matter. Forward typedefs
/// (emitted separately) keep pointer references well-formed.
struct TypeDefPlan<'a> {
    program: &'a Program,
    structs: HashMap<Vec<String>, &'a StructDef>,
    enums: HashMap<Vec<String>, &'a EnumDef>,
    mono: HashMap<String, &'a Vec<(String, Ty)>>,
    nodes: HashMap<String, TyDefNode>,
    order: Vec<String>,
}

#[derive(Clone)]
enum TyDefNode {
    Struct(Vec<String>),
    Enum(Vec<String>),
    Inst(Ty),
    Array(Ty),
    Slice(Ty),
    Option(Ty),
    Vec(Ty),
    Map(Ty),
    Secret(Ty),
    Channel(Ty),
    Result(Ty),
    Tuple(Ty),
    Fn(Ty),
}

fn def_key_struct(qual: &[String]) -> String {
    format!("struct:{}", qual.join("::"))
}

fn def_key_enum(path: &[String]) -> String {
    format!("enum:{}", path.join("::"))
}

/// Key of the definition node needed to spell `ty`, if it is not a primitive
/// or pointer type. References are transparent (they are C pointers); a pointer
/// to a composite type still needs a completed typedef for the pointee.
fn def_key_for_ty(ty: &Ty) -> Option<String> {
    match ty {
        Ty::Struct(qual) => Some(def_key_struct(qual)),
        Ty::Enum { path, .. } => Some(def_key_enum(path)),
        Ty::Array { .. } | Ty::Slice { .. } | Ty::Inst { .. } | Ty::Option(_) | Ty::Vec(_) | Ty::Map(_, _) | Ty::Secret(_) | Ty::Channel(_) | Ty::Result { .. } | Ty::Tuple(_) | Ty::Fn { .. } => {
            Some(format!("ty:{}", c_ty(ty)))
        }
        Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Str | Ty::OwnedStr | Ty::Arena | Ty::HttpPath | Ty::HttpHeader | Ty::Vec4i32 | Ty::Vec4f64 | Ty::Buf | Ty::Unit | Ty::Ref { .. } => None,
    }
}

fn push_dep_keys(ty: &Ty, out: &mut Vec<String>) {
    match ty {
        Ty::Ref { inner, .. } => push_dep_keys(inner, out),
        _ => {
            if let Some(k) = def_key_for_ty(ty) {
                out.push(k);
            }
        }
    }
}

fn collect_named_items<'a>(
    items: &'a [Item],
    prefix: &[String],
    structs: &mut HashMap<Vec<String>, &'a StructDef>,
    enums: &mut HashMap<Vec<String>, &'a EnumDef>,
) {
    for item in items {
        match item {
            Item::Struct(s) if s.type_params.is_empty() => {
                let mut qual = prefix.to_vec();
                qual.push(s.name.clone());
                structs.entry(qual).or_insert(s);
            }
            Item::Enum(e) => {
                let mut qual = prefix.to_vec();
                qual.push(e.name.clone());
                enums.entry(qual).or_insert(e);
            }
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                collect_named_items(&m.items, &child, structs, enums);
            }
            _ => {}
        }
    }
}

impl<'a> TypeDefPlan<'a> {
    fn new(program: &'a Program) -> Self {
        let mut structs = HashMap::new();
        let mut enums = HashMap::new();
        collect_named_items(&program.items, &[], &mut structs, &mut enums);
        let mut mono = HashMap::new();
        for (t, fields) in &program.mono_structs {
            mono.entry(c_ty(t)).or_insert(fields);
        }
        Self {
            program,
            structs,
            enums,
            mono,
            nodes: HashMap::new(),
            order: Vec::new(),
        }
    }

    fn has_any(&self) -> bool {
        !self.order.is_empty()
    }

    fn collect_program(&mut self) {
        let items: &'a [Item] = &self.program.items;
        self.collect_items(items, &[]);
        let mut extra: Vec<Ty> = Vec::new();
        collect_ty_defs(items, &mut extra);
        for mf in &self.program.mono_fns {
            collect_fn_tys(&mf.func, &mut extra);
            for t in &mf.inst {
                push_ty(t, &mut extra);
            }
        }
        for mf in &self.program.impl_methods {
            collect_fn_tys(&mf.func, &mut extra);
        }
        for ty in &extra {
            self.visit_ty(ty);
        }
    }

    fn collect_items(&mut self, items: &'a [Item], prefix: &[String]) {
        for item in items {
            match item {
                Item::Struct(s) if s.type_params.is_empty() => {
                    let mut qual = prefix.to_vec();
                    qual.push(s.name.clone());
                    self.visit_struct_qual(&qual);
                }
                Item::Enum(e) => {
                    let mut qual = prefix.to_vec();
                    qual.push(e.name.clone());
                    self.visit_enum_qual(&qual);
                }
                Item::Mod(m) => {
                    let mut child = prefix.to_vec();
                    child.push(m.name.clone());
                    self.collect_items(&m.items, &child);
                }
                _ => {}
            }
        }
    }

    fn visit_struct_qual(&mut self, qual: &[String]) {
        let key = def_key_struct(qual);
        if self.nodes.contains_key(&key) {
            return;
        }
        let Some(def) = self.structs.get(qual).copied() else {
            return;
        };
        self.nodes.insert(key.clone(), TyDefNode::Struct(qual.to_vec()));
        self.order.push(key);
        for f in &def.fields {
            if let Some(t) = &f.ty.resolved {
                self.visit_ty(t);
            }
        }
    }

    fn visit_enum_qual(&mut self, qual: &[String]) {
        let key = def_key_enum(qual);
        if self.nodes.contains_key(&key) {
            return;
        }
        let Some(def) = self.enums.get(qual).copied() else {
            return;
        };
        self.nodes.insert(key.clone(), TyDefNode::Enum(qual.to_vec()));
        self.order.push(key);
        for v in &def.variants {
            match &v.payload {
                VariantPayload::Unit => {}
                VariantPayload::Tuple(types) => {
                    for t in types {
                        if let Some(ty) = &t.resolved {
                            self.visit_ty(ty);
                        }
                    }
                }
                VariantPayload::Struct(fields) => {
                    for f in fields {
                        if let Some(ty) = &f.ty.resolved {
                            self.visit_ty(ty);
                        }
                    }
                }
            }
        }
    }

    fn visit_ty(&mut self, ty: &Ty) {
        match ty {
            Ty::Ref { inner, .. } => self.visit_ty(inner),
            Ty::Struct(qual) => self.visit_struct_qual(qual),
            Ty::Enum { path, .. } => self.visit_enum_qual(path),
            Ty::Vec(elem) => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Vec(ty.clone()));
                        self.order.push(key);
                    }
                }
                self.visit_ty(&Ty::Option(elem.clone()));
                self.visit_ty(elem);
            }
            Ty::Map(k, v) => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Map(ty.clone()));
                        self.order.push(key);
                    }
                }
                self.visit_ty(&Ty::Option(v.clone()));
                self.visit_ty(k);
                self.visit_ty(v);
            }
            Ty::Secret(inner) => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Secret(ty.clone()));
                        self.order.push(key);
                    }
                }
                self.visit_ty(inner);
            }
            Ty::Channel(elem) => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Channel(ty.clone()));
                        self.order.push(key);
                    }
                }
                self.visit_ty(&Ty::Option(elem.clone()));
                self.visit_ty(elem);
            }
            Ty::Array { elem, .. } | Ty::Slice { elem } | Ty::Option(elem) => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        let node = match ty {
                            Ty::Array { .. } => TyDefNode::Array(ty.clone()),
                            Ty::Slice { .. } => TyDefNode::Slice(ty.clone()),
                            _ => TyDefNode::Option(ty.clone()),
                        };
                        self.nodes.insert(key.clone(), node);
                        self.order.push(key);
                    }
                }
                self.visit_ty(elem);
            }
            Ty::Tuple(elems) => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Tuple(ty.clone()));
                        self.order.push(key);
                    }
                }
                for e in elems {
                    self.visit_ty(e);
                }
            }
            Ty::Result { ok, err } => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Result(ty.clone()));
                        self.order.push(key);
                    }
                }
                self.visit_ty(ok);
                self.visit_ty(err);
            }
            Ty::Inst { args, .. } => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Inst(ty.clone()));
                        self.order.push(key);
                    }
                }
                if let Some(fields) = self.mono.get(&c_ty(ty)).copied() {
                    for (_, fty) in fields {
                        self.visit_ty(fty);
                    }
                }
                for a in args {
                    self.visit_ty(a);
                }
            }
            Ty::Fn { params, ret } => {
                if let Some(key) = def_key_for_ty(ty) {
                    if !self.nodes.contains_key(&key) {
                        self.nodes.insert(key.clone(), TyDefNode::Fn(ty.clone()));
                        self.order.push(key);
                    }
                }
                for p in params {
                    self.visit_ty(p);
                }
                self.visit_ty(ret);
            }
            Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Str | Ty::OwnedStr | Ty::Arena | Ty::HttpPath | Ty::HttpHeader | Ty::Vec4i32 | Ty::Vec4f64 | Ty::Buf | Ty::Unit => {}
        }
    }

    fn deps_of_key(&self, key: &str) -> Vec<String> {
        let mut out = Vec::new();
        match self.nodes.get(key) {
            Some(TyDefNode::Struct(qual)) => {
                if let Some(def) = self.structs.get(qual) {
                    for f in &def.fields {
                        if let Some(t) = &f.ty.resolved {
                            push_dep_keys(t, &mut out);
                        }
                    }
                }
            }
            Some(TyDefNode::Enum(qual)) => {
                if let Some(def) = self.enums.get(qual) {
                    for v in &def.variants {
                        match &v.payload {
                            VariantPayload::Unit => {}
                            VariantPayload::Tuple(types) => {
                                for t in types {
                                    if let Some(ty) = &t.resolved {
                                        push_dep_keys(ty, &mut out);
                                    }
                                }
                            }
                            VariantPayload::Struct(fields) => {
                                for f in fields {
                                    if let Some(ty) = &f.ty.resolved {
                                        push_dep_keys(ty, &mut out);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Some(TyDefNode::Inst(t)) => {
                if let Some(fields) = self.mono.get(&c_ty(t)).copied() {
                    for (_, fty) in fields {
                        push_dep_keys(fty, &mut out);
                    }
                }
            }
            Some(TyDefNode::Vec(t)) => {
                if let Ty::Vec(elem) = t {
                    push_dep_keys(elem, &mut out);
                }
            }
            Some(TyDefNode::Map(t)) => {
                if let Ty::Map(k, v) = t {
                    push_dep_keys(k, &mut out);
                    push_dep_keys(v, &mut out);
                }
            }
            Some(TyDefNode::Secret(t)) => {
                if let Ty::Secret(inner) = t {
                    push_dep_keys(inner, &mut out);
                }
            }
            Some(TyDefNode::Channel(t)) => {
                if let Ty::Channel(elem) = t {
                    push_dep_keys(elem, &mut out);
                }
            }
            Some(TyDefNode::Array(t))
            | Some(TyDefNode::Slice(t))
            | Some(TyDefNode::Option(t)) => {
                if let Ty::Array { elem, .. } | Ty::Slice { elem } | Ty::Option(elem) = t {
                    push_dep_keys(elem, &mut out);
                }
            }
            Some(TyDefNode::Tuple(t)) => {
                if let Ty::Tuple(elems) = t {
                    for e in elems {
                        push_dep_keys(e, &mut out);
                    }
                }
            }
            Some(TyDefNode::Result(t)) => {
                if let Ty::Result { ok, err } = t {
                    push_dep_keys(ok, &mut out);
                    push_dep_keys(err, &mut out);
                }
            }
            Some(TyDefNode::Fn(t)) => {
                if let Ty::Fn { params, ret } = t {
                    for p in params {
                        push_dep_keys(p, &mut out);
                    }
                    push_dep_keys(ret, &mut out);
                }
            }
            None => {}
        }
        out
    }

    fn emit_eq_expr(&self, ty: &Ty, a: &str, b: &str) -> Option<String> {
        match ty {
            Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64 | Ty::Bool => {
                Some(format!("(({a}) == ({b}))"))
            }
            Ty::Str => Some(format!("((({a}) == ({b})) || (({a}) && ({b}) && strcmp(({a}), ({b})) == 0))")),
            Ty::Enum { .. } => Some(format!("(({a}).tag == ({b}).tag)")),
            Ty::Struct(q) => Some(format!("sting_eq_{}(({a}), ({b}))", ty_tag(&Ty::Struct(q.clone())))),
            Ty::Array { elem, len } => {
                let inner = self.emit_eq_expr(elem, &format!("({a}).d[_i]"), &format!("({b}).d[_i]"))?;
                Some(format!("({{ int32_t _ok = 1; for (int32_t _i = 0; _i < {len}; _i++) if (!{inner}) {{ _ok = 0; break; }} _ok; }})"))
            }
            _ => None,
        }
    }

    fn emit_struct_eq_helpers(&self, body_c: &str, protos: &mut String, o: &mut String) {
        let mut emitted = std::collections::HashSet::new();
        let mut changed = true;
        while changed {
            changed = false;
            for key in &self.order {
                if let Some(TyDefNode::Struct(qual)) = self.nodes.get(key) {
                    let ty = Ty::Struct(qual.clone());
                    let tag = ty_tag(&ty);
                    let fname = format!("sting_eq_{tag}");
                    if emitted.contains(&fname) {
                        continue;
                    }
                    if !body_c.contains(&fname) && !o.contains(&fname) {
                        continue;
                    }
                    let Some(def) = self.structs.get(qual) else { continue };
                    let cty = c_ty(&ty);
                    let mut body = String::new();
                    let mut ok = true;
                    for f in &def.fields {
                        let Some(fty) = f.ty.resolved.as_ref() else { ok = false; break; };
                        let cf = c_field(&f.name);
                        let lhs = format!("a.{cf}");
                        let rhs = format!("b.{cf}");
                        match fty {
                            Ty::Array { elem, len } => {
                                let Some(cmp) = self.emit_eq_expr(elem, &format!("{lhs}.d[_i]"), &format!("{rhs}.d[_i]")) else { ok = false; break; };
                                body.push_str(&format!("    for (int32_t _i = 0; _i < {len}; _i++) {{ if (!{cmp}) return 0; }}\n"));
                            }
                            _ => {
                                let Some(cmp) = self.emit_eq_expr(fty, &lhs, &rhs) else { ok = false; break; };
                                body.push_str(&format!("    if (!{cmp}) return 0;\n"));
                            }
                        }
                    }
                    if ok {
                        protos.push_str(&format!("static inline int32_t {fname}({cty} a, {cty} b);\n"));
                        o.push_str(&format!(
                            "static inline int32_t {fname}({cty} a, {cty} b) {{\n{body}    return 1;\n}}\n"
                        ));
                        emitted.insert(fname);
                        changed = true;
                    }
                }
            }
        }
    }

    fn emit_struct_drop_helpers(&self, body_c: &str, protos: &mut String, out: &mut String) {
        let mut emitted: std::collections::HashSet<String> = std::collections::HashSet::new();
        let droppable = self.collect_droppable_struct_tags();
        let mut changed = true;
        while changed {
            changed = false;
            for key in &self.order {
                if let Some(TyDefNode::Struct(qual)) = self.nodes.get(key) {
                    let ty = Ty::Struct(qual.clone());
                    let tag = ty_tag(&ty);
                    if !droppable.contains(&tag) {
                        continue;
                    }
                    let fname = format!("sting_drop_{tag}");
                    if emitted.contains(&fname) {
                        continue;
                    }
                    if !body_c.contains(&fname) && !out.contains(&fname) {
                        continue;
                    }
                    let Some(def) = self.structs.get(qual) else { continue };
                    let cty = c_ty(&ty);
                    let mut body = String::new();
                    // Drop fields in reverse declaration order (matching Rust).
                    for f in def.fields.iter().rev() {
                        let Some(fty) = f.ty.resolved.as_ref() else { continue };
                        let cf = c_field(&f.name);
                        match fty {
                            Ty::OwnedStr => body.push_str(&format!("    sting_string_free(&x->{cf});\n")),
                            Ty::Arena => body.push_str(&format!("    sting_arena_free(&x->{cf});\n")),
                            Ty::Vec(elem) => body.push_str(&format!("    sting_vec_{}_free(&x->{cf});\n", ty_tag(elem))),
                            Ty::Map(k, v) => body.push_str(&format!("    sting_map_{}_{}_free(&x->{cf});\n", ty_tag(k), ty_tag(v))),
                            Ty::Secret(inner) => body.push_str(&format!("    sting_secret_{}_drop(&x->{cf});\n", ty_tag(inner))),
                            Ty::Struct(fq) => {
                                let ftag = ty_tag(&Ty::Struct(fq.clone()));
                                if droppable.contains(&ftag) {
                                    body.push_str(&format!("    sting_drop_{ftag}(&x->{cf});\n"));
                                }
                            }
                            _ => {}
                        }
                    }
                    if !body.is_empty() {
                        protos.push_str(&format!("static inline void {fname}({cty} *x);\n"));
                        out.push_str(&format!("static inline void {fname}({cty} *x) {{\n{body}}}\n\n"));
                        emitted.insert(fname);
                        changed = true;
                    }
                }
            }
        }
    }

    fn collect_droppable_struct_tags(&self) -> std::collections::HashSet<String> {
        let mut set: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut changed = true;
        while changed {
            changed = false;
            for key in &self.order {
                if let Some(TyDefNode::Struct(qual)) = self.nodes.get(key) {
                    let Some(def) = self.structs.get(qual) else { continue };
                    // Never auto-drop `copy struct` (copying duplicates `Buf` handles!).
                    if def.is_copy {
                        continue;
                    }
                    let tag = ty_tag(&Ty::Struct(qual.clone()));
                    if set.contains(&tag) {
                        continue;
                    }
                    // Only auto-drop true unique-ownership fields (`String`, `Vec`, `Map`).
                    // `Buf` is a Copy handle and may alias a caller-owned buffer (e.g. `LayoutCtx`).
                    let owns = def.fields.iter().any(|f| match f.ty.resolved.as_ref() {
                        Some(Ty::OwnedStr | Ty::Arena | Ty::Vec(_) | Ty::Map(_, _) | Ty::Secret(_)) => true,
                        Some(Ty::Struct(fq)) => set.contains(&ty_tag(&Ty::Struct(fq.clone()))),
                        _ => false,
                    });
                    if owns {
                        set.insert(tag);
                        changed = true;
                    }
                }
            }
        }
        set
    }

    fn emit_vec_helpers(&self, o: &mut String) {
        for key in &self.order {
            if let Some(TyDefNode::Vec(Ty::Vec(elem))) = self.nodes.get(key) {
                let tag = ty_tag(elem);
                let vty = format!("sting_vec_{tag}");
                let ety = c_ty(elem);
                let opt_ty = format!("sting_Option_{tag}");
                // pop/remove transfer ownership; clear/free destroy live elements only.
                let destroy = match elem.as_ref() {
                    Ty::OwnedStr => Some("sting_string_free".to_owned()),
                    Ty::Arena => Some("sting_arena_free".to_owned()),
                    Ty::Secret(inner) => Some(format!("sting_secret_{}_drop", ty_tag(inner))),
                    _ => None,
                };
                let clear = destroy.map(|drop| format!("while (v->len > 0) {{ {drop}(&v->data[--v->len]); }}"))
                    .unwrap_or_else(|| "v->len = 0;".into());
                let contains_fn = match elem.as_ref() {
                    Ty::Str => format!("static inline int32_t {vty}_contains({vty} const *v, {ety} x) {{ for (int32_t _i = 0; _i < v->len; _i++) {{ if (v->data[_i] && x && strcmp(v->data[_i], x) == 0) return 1; }} return 0; }}\n"),
                    Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64 | Ty::Bool => format!("static inline int32_t {vty}_contains({vty} const *v, {ety} x) {{ for (int32_t _i = 0; _i < v->len; _i++) {{ if (v->data[_i] == x) return 1; }} return 0; }}\n"),
                    _ => String::new(),
                };
                let stats_fn = match elem.as_ref() {
                    Ty::I32 => format!(
                        "static inline {ety} {vty}_sum({vty} const *v) {{ {ety} s = 0; for (int32_t _i = 0; _i < v->len; _i++) {{ s = sting_rt_add(s, v->data[_i]); }} return s; }}\n\
static inline {opt_ty} {vty}_min({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] < m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n\
static inline {opt_ty} {vty}_max({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] > m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n"
                    ),
                    Ty::I64 => format!(
                        "static inline {ety} {vty}_sum({vty} const *v) {{ {ety} s = 0; for (int32_t _i = 0; _i < v->len; _i++) {{ s = sting_rt_add64(s, v->data[_i]); }} return s; }}\n\
static inline {opt_ty} {vty}_min({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] < m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n\
static inline {opt_ty} {vty}_max({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] > m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n"
                    ),
                    Ty::U32 => format!(
                        "static inline {ety} {vty}_sum({vty} const *v) {{ {ety} s = 0; for (int32_t _i = 0; _i < v->len; _i++) {{ s = sting_rt_addu32(s, v->data[_i]); }} return s; }}\n\
static inline {opt_ty} {vty}_min({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] < m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n\
static inline {opt_ty} {vty}_max({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] > m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n"
                    ),
                    Ty::U64 => format!(
                        "static inline {ety} {vty}_sum({vty} const *v) {{ {ety} s = 0; for (int32_t _i = 0; _i < v->len; _i++) {{ s = sting_rt_addu64(s, v->data[_i]); }} return s; }}\n\
static inline {opt_ty} {vty}_min({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] < m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n\
static inline {opt_ty} {vty}_max({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] > m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n"
                    ),
                    Ty::F64 => format!(
                        "static inline {ety} {vty}_sum({vty} const *v) {{ {ety} s = 0.0; for (int32_t _i = 0; _i < v->len; _i++) {{ s += v->data[_i]; }} return s; }}\n\
static inline {opt_ty} {vty}_min({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] < m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n\
static inline {opt_ty} {vty}_max({vty} const *v) {{ if (v->len == 0) return ({opt_ty}){{ .tag = 0 }}; {ety} m = v->data[0]; for (int32_t _i = 1; _i < v->len; _i++) {{ if (v->data[_i] > m) m = v->data[_i]; }} return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m }} }} }}; }}\n"
                    ),
                    _ => String::new(),
                };
                o.push_str(&format!(
                    "static inline {vty} {vty}_new(void) {{\n    return ({vty}){{ .data = NULL, .len = 0, .cap = 0 }};\n}}\n\
static inline void {vty}_push({vty} *v, {ety} x) {{\n    if (v->len == v->cap) {{\n        int32_t ncap = (v->cap == 0) ? 8 : ((v->cap > INT32_MAX / 2) ? (fprintf(stderr, \"error: vec capacity overflow\\n\"), exit(1), 0) : (v->cap * 2));\n        if ((size_t)ncap > SIZE_MAX / sizeof({ety})) {{ fprintf(stderr, \"error: vec capacity overflow\\n\"); exit(1); }}\n        {ety} *nd = ({ety} *)realloc(v->data, (size_t)ncap * sizeof({ety}));\n        if (!nd) {{ fprintf(stderr, \"error: out of memory\\n\"); exit(1); }}\n        v->data = nd;\n        v->cap = ncap;\n    }}\n    v->data[v->len++] = x;\n}}\n\
static inline {opt_ty} {vty}_pop({vty} *v) {{\n    if (v->len == 0) return ({opt_ty}){{ .tag = 0 }};\n    v->len--;\n    return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = v->data[v->len] }} }} }};\n}}\n\
static inline {ety} {vty}_remove({vty} *v, int32_t i) {{\n    if (i < 0 || i >= v->len) {{\n        fprintf(stderr, \"error: index out of bounds\\n\");\n        exit(1);\n    }}\n    {ety} out = v->data[i];\n    for (int32_t _j = i; _j < v->len - 1; _j++) {{\n        v->data[_j] = v->data[_j + 1];\n    }}\n    v->len--;\n    return out;\n}}\n\
static inline int32_t {vty}_len({vty} const *v) {{ return v->len; }}\n\
static inline int32_t {vty}_is_empty({vty} const *v) {{ return v->len == 0; }}\n\
static inline void {vty}_clear({vty} *v) {{ {clear} }}\n\
static inline void {vty}_free({vty} *v) {{ {vty}_clear(v); free(v->data); v->data = NULL; v->len = 0; v->cap = 0; }}\n{contains_fn}{stats_fn}\n"
                ));
            }
        }
    }

    fn emit_channel_helpers(&self, o: &mut String) {
        for key in &self.order {
            if let Some(TyDefNode::Channel(Ty::Channel(elem))) = self.nodes.get(key) {
                let tag = ty_tag(elem);
                let cty = format!("sting_chan_{tag}");
                let inner_ty = format!("sting_chan_inner_{tag}");
                let ety = c_ty(elem);
                let opt_ty = format!("sting_Option_{tag}");
                o.push_str(&format!(
                    "typedef struct {inner_ty} {{\n\
    {ety} *buf;\n\
    int32_t cap;\n\
    int32_t head;\n\
    int32_t tail;\n\
    int32_t len;\n\
    int32_t closed;\n\
#ifdef _WIN32\n\
    CRITICAL_SECTION lock;\n\
    CONDITION_VARIABLE not_empty;\n\
    CONDITION_VARIABLE not_full;\n\
#else\n\
    pthread_mutex_t lock;\n\
    pthread_cond_t not_empty;\n\
    pthread_cond_t not_full;\n\
#endif\n\
}} {inner_ty};\n\
static inline {cty} {cty}_new(int32_t cap) {{\n\
    if (cap <= 0) {{ fprintf(stderr, \"error: channel capacity must be positive\\n\"); exit(1); }}\n\
    {inner_ty} *c = ({inner_ty} *)calloc(1, sizeof({inner_ty}));\n\
    if (!c) {{ fprintf(stderr, \"error: out of memory\\n\"); exit(1); }}\n\
    c->buf = ({ety} *)calloc((size_t)cap, sizeof({ety}));\n\
    if (!c->buf) {{ free(c); fprintf(stderr, \"error: out of memory\\n\"); exit(1); }}\n\
    c->cap = cap;\n\
#ifdef _WIN32\n\
    InitializeCriticalSection(&c->lock);\n\
    InitializeConditionVariable(&c->not_empty);\n\
    InitializeConditionVariable(&c->not_full);\n\
#else\n\
    if (pthread_mutex_init(&c->lock, NULL) != 0) abort();\n\
    if (pthread_cond_init(&c->not_empty, NULL) != 0) abort();\n\
    if (pthread_cond_init(&c->not_full, NULL) != 0) abort();\n\
#endif\n\
    return ({cty}){{ .p = (void *)c }};\n\
}}\n\
static inline int32_t {cty}_send({cty} ch, {ety} val) {{\n\
    {inner_ty} *c = ({inner_ty} *)ch.p;\n\
#ifdef _WIN32\n\
    EnterCriticalSection(&c->lock);\n\
    while (c->len == c->cap && !c->closed) {{ SleepConditionVariableCS(&c->not_full, &c->lock, INFINITE); }}\n\
    if (c->closed) {{ LeaveCriticalSection(&c->lock); return 0; }}\n\
    c->buf[c->tail] = val;\n\
    c->tail = (c->tail + 1) % c->cap;\n\
    c->len++;\n\
    WakeConditionVariable(&c->not_empty);\n\
    LeaveCriticalSection(&c->lock);\n\
#else\n\
    pthread_mutex_lock(&c->lock);\n\
    while (c->len == c->cap && !c->closed) {{ pthread_cond_wait(&c->not_full, &c->lock); }}\n\
    if (c->closed) {{ pthread_mutex_unlock(&c->lock); return 0; }}\n\
    c->buf[c->tail] = val;\n\
    c->tail = (c->tail + 1) % c->cap;\n\
    c->len++;\n\
    pthread_cond_signal(&c->not_empty);\n\
    pthread_mutex_unlock(&c->lock);\n\
#endif\n\
    return 1;\n\
}}\n\
static inline {opt_ty} {cty}_recv({cty} ch) {{\n\
    {inner_ty} *c = ({inner_ty} *)ch.p;\n\
    {opt_ty} out;\n\
#ifdef _WIN32\n\
    EnterCriticalSection(&c->lock);\n\
    while (c->len == 0 && !c->closed) {{ SleepConditionVariableCS(&c->not_empty, &c->lock, INFINITE); }}\n\
    if (c->len == 0 && c->closed) {{ LeaveCriticalSection(&c->lock); return ({opt_ty}){{ .tag = 0 }}; }}\n\
    out = ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = c->buf[c->head] }} }} }};\n\
    c->head = (c->head + 1) % c->cap;\n\
    c->len--;\n\
    WakeConditionVariable(&c->not_full);\n\
    LeaveCriticalSection(&c->lock);\n\
#else\n\
    pthread_mutex_lock(&c->lock);\n\
    while (c->len == 0 && !c->closed) {{ pthread_cond_wait(&c->not_empty, &c->lock); }}\n\
    if (c->len == 0 && c->closed) {{ pthread_mutex_unlock(&c->lock); return ({opt_ty}){{ .tag = 0 }}; }}\n\
    out = ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = c->buf[c->head] }} }} }};\n\
    c->head = (c->head + 1) % c->cap;\n\
    c->len--;\n\
    pthread_cond_signal(&c->not_full);\n\
    pthread_mutex_unlock(&c->lock);\n\
#endif\n\
    return out;\n\
}}\n\
static inline void {cty}_close({cty} ch) {{\n\
    {inner_ty} *c = ({inner_ty} *)ch.p;\n\
#ifdef _WIN32\n\
    EnterCriticalSection(&c->lock);\n\
    c->closed = 1;\n\
    WakeAllConditionVariable(&c->not_empty);\n\
    WakeAllConditionVariable(&c->not_full);\n\
    LeaveCriticalSection(&c->lock);\n\
#else\n\
    pthread_mutex_lock(&c->lock);\n\
    c->closed = 1;\n\
    pthread_cond_broadcast(&c->not_empty);\n\
    pthread_cond_broadcast(&c->not_full);\n\
    pthread_mutex_unlock(&c->lock);\n\
#endif\n\
}}\n\
static inline void {cty}_free({cty} ch) {{\n\
    {inner_ty} *c = ({inner_ty} *)ch.p;\n\
    if (!c) return;\n\
#ifdef _WIN32\n\
    DeleteCriticalSection(&c->lock);\n\
#else\n\
    pthread_mutex_destroy(&c->lock);\n\
    pthread_cond_destroy(&c->not_empty);\n\
    pthread_cond_destroy(&c->not_full);\n\
#endif\n\
    free(c->buf);\n\
    free(c);\n\
}}\n\n"
                ));
            }
        }
    }

    fn emit_secret_helpers(&self, o: &mut String) {
        let mut emitted_zero = false;
        for key in &self.order {
            if let Some(TyDefNode::Secret(Ty::Secret(inner))) = self.nodes.get(key) {
                if !emitted_zero {
                    emitted_zero = true;
                    o.push_str(
                        "static inline void sting_secure_zero(void *p, size_t n) {\n    volatile unsigned char *vp = (volatile unsigned char *)p;\n    while (n--) { *vp++ = 0; }\n}\n\n",
                    );
                }
                let tag = ty_tag(inner);
                let sty = format!("sting_secret_{tag}");
                let ct = c_ty(inner);
                let expose_ret = if matches!(inner.as_ref(), Ty::OwnedStr | Ty::Array { .. }) {
                    format!("{ct} const*")
                } else {
                    ct.clone()
                };
                let expose_body = if matches!(inner.as_ref(), Ty::OwnedStr | Ty::Array { .. }) {
                    "return &s->val;"
                } else {
                    "return s->val;"
                };
                let (wipe_body, drop_body, ct_eq_body) = match inner.as_ref() {
                    Ty::OwnedStr => (
                        "if (s->val.data && s->val.cap > 0) { sting_secure_zero(s->val.data, (size_t)s->val.cap); } s->val.len = 0; if (s->val.data) { s->val.data[0] = '\\0'; }",
                        format!("{sty}_wipe(s); sting_string_free(&s->val);"),
                        "size_t la = (size_t)a->val.len, lb = (size_t)b->val.len; size_t mn = la < lb ? la : lb; volatile unsigned char acc = (unsigned char)(la != lb); for (size_t _i = 0; _i < mn; _i++) { acc = (unsigned char)(acc | ((unsigned char)a->val.data[_i] ^ (unsigned char)b->val.data[_i])); } return acc == 0;",
                    ),
                    Ty::Buf => (
                        "sting_buf_secure_wipe(s->val);",
                        format!("{sty}_wipe(s);"),
                        "int32_t la = buf_len(a->val), lb = buf_len(b->val); int32_t mn = la < lb ? la : lb; volatile unsigned char acc = (unsigned char)(la != lb); for (int32_t _i = 0; _i < mn; _i++) { acc = (unsigned char)(acc | ((unsigned char)buf_get(a->val, _i) ^ (unsigned char)buf_get(b->val, _i))); } return acc == 0;",
                    ),
                    Ty::Str => (
                        "s->val = \"\";",
                        format!("{sty}_wipe(s);"),
                        "char const *sa = a->val ? a->val : \"\"; char const *sb = b->val ? b->val : \"\"; size_t la = strlen(sa), lb = strlen(sb); size_t mn = la < lb ? la : lb; volatile unsigned char acc = (unsigned char)(la != lb); for (size_t _i = 0; _i < mn; _i++) { acc = (unsigned char)(acc | ((unsigned char)sa[_i] ^ (unsigned char)sb[_i])); } return acc == 0;",
                    ),
                    Ty::Array { .. } => (
                        "sting_secure_zero(&s->val, sizeof(s->val));",
                        format!("{sty}_wipe(s);"),
                        "unsigned char const *pa = (unsigned char const *)&a->val; unsigned char const *pb = (unsigned char const *)&b->val; volatile unsigned char acc = 0; for (size_t _i = 0; _i < sizeof(a->val); _i++) { acc = (unsigned char)(acc | (pa[_i] ^ pb[_i])); } return acc == 0;",
                    ),
                    _ => (
                        "sting_secure_zero(&s->val, sizeof(s->val));",
                        format!("{sty}_wipe(s);"),
                        "volatile uint64_t _d = (uint64_t)(a->val) ^ (uint64_t)(b->val); return _d == 0;",
                    ),
                };
                o.push_str(&format!(
                    "static inline {sty} {sty}_new({ct} v) {{ return ({sty}){{ .val = v }}; }}\n\
static inline {expose_ret} {sty}_expose({sty} const *s) {{ {expose_body} }}\n\
static inline void {sty}_wipe({sty} *s) {{ {wipe_body} }}\n\
static inline void {sty}_drop({sty} *s) {{ {drop_body} }}\n\
static inline int32_t {sty}_ct_eq({sty} const *a, {sty} const *b) {{ {ct_eq_body} }}\n\n"
                ));
            }
        }
    }

    fn emit_map_helpers(&self, o: &mut String) {
        let mut emitted_str_dup = false;
        for key in &self.order {
            if let Some(TyDefNode::Map(Ty::Map(k, v))) = self.nodes.get(key) {
                let ktag = ty_tag(k);
                let vtag = ty_tag(v);
                let mty = format!("sting_map_{ktag}_{vtag}");
                let ckt = c_ty(k);
                let cvt = c_ty(v);
                let opt_ty = format!("sting_Option_{vtag}");
                let is_str = matches!(k.as_ref(), Ty::Str);
                if is_str && !emitted_str_dup {
                    emitted_str_dup = true;
                    o.push_str(
                        "static inline char *sting_map_str_dup(char const *s) {\n    if (!s) { fprintf(stderr, \"error: null map key\\n\"); exit(1); }\n    size_t n = strlen(s);\n    char *cp = (char *)malloc(n + 1);\n    if (!cp) { fprintf(stderr, \"error: out of memory\\n\"); exit(1); }\n    memcpy(cp, s, n + 1);\n    return cp;\n}\nstatic inline uint64_t sting_map_str_hash(char const *s) {\n    if (!s) { fprintf(stderr, \"error: null map key\\n\"); exit(1); }\n    uint64_t h = 14695981039346656037ULL;\n    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {\n        h ^= (uint64_t)(*p);\n        h *= 1099511628211ULL;\n    }\n    return h;\n}\n\n",
                    );
                }
                let hash_expr = match k.as_ref() {
                    Ty::Str => "sting_map_str_hash(k)".to_string(),
                    Ty::I32 | Ty::U32 => "{ uint64_t _h = (uint64_t)(uint32_t)(k); _h ^= _h >> 16; _h *= 0x7feb352dU; _h ^= _h >> 15; _h *= 0x846ca68bU; _h ^= _h >> 16; return _h; }".to_string(),
                    _ => "{ uint64_t _h = (uint64_t)(k); _h = (_h ^ (_h >> 30)) * 0xbf58476d1ce4e5b9ULL; _h = (_h ^ (_h >> 27)) * 0x94d049bb133111ebULL; return _h ^ (_h >> 31); }".to_string(),
                };
                let hash_fn_body = if is_str {
                    format!("return {hash_expr};")
                } else {
                    hash_expr
                };
                let eq_expr = if is_str {
                    "strcmp(a, b) == 0"
                } else {
                    "a == b"
                };
                let key_store = if is_str { "sting_map_str_dup(k)" } else { "k" };
                let key_free_slot = if is_str {
                    "free((void *)m->keys[i]);"
                } else {
                    "(void)0;"
                };
                let key_free_idx = if is_str {
                    "free((void *)m->keys[idx]);"
                } else {
                    "(void)0;"
                };
                o.push_str(&format!(
                    "static inline uint64_t {mty}_hash({ckt} k) {{ {hash_fn_body} }}\n\
static inline int32_t {mty}_keq({ckt} a, {ckt} b) {{ return {eq_expr}; }}\n\
static inline {mty} {mty}_new(void) {{\n    return ({mty}){{ .states = NULL, .keys = NULL, .vals = NULL, .len = 0, .used = 0, .cap = 0 }};\n}}\n\
static inline void {mty}_rehash({mty} *m, int32_t ncap) {{\n\
    uint8_t *ns = (uint8_t *)calloc((size_t)ncap, 1);\n\
    {ckt} *nk = ({ckt} *)malloc((size_t)ncap * sizeof({ckt}));\n\
    {cvt} *nv = ({cvt} *)malloc((size_t)ncap * sizeof({cvt}));\n\
    if (!ns || !nk || !nv) {{ fprintf(stderr, \"error: out of memory\\n\"); exit(1); }}\n\
    int32_t mask = ncap - 1;\n\
    for (int32_t i = 0; i < m->cap; i++) {{\n\
        if (m->states[i] == 1) {{\n\
            int32_t idx = (int32_t)({mty}_hash(m->keys[i]) & (uint64_t)mask);\n\
            while (ns[idx] == 1) {{ idx = (idx + 1) & mask; }}\n\
            ns[idx] = 1;\n\
            nk[idx] = m->keys[i];\n\
            nv[idx] = m->vals[i];\n\
        }}\n\
    }}\n\
    free(m->states); free(m->keys); free(m->vals);\n\
    m->states = ns; m->keys = nk; m->vals = nv;\n\
    m->cap = ncap; m->used = m->len;\n\
}}\n\
static inline void {mty}_insert({mty} *m, {ckt} k, {cvt} v) {{\n\
    if (m->cap == 0) {{\n\
        {mty}_rehash(m, 8);\n\
    }} else if ((int64_t)(m->used + 1) * 10 > (int64_t)m->cap * 7) {{\n\
        int32_t ncap = (m->len * 2 < m->cap) ? m->cap : ((m->cap > INT32_MAX / 2) ? (fprintf(stderr, \"error: map capacity overflow\\n\"), exit(1), 0) : (m->cap * 2));\n\
        {mty}_rehash(m, ncap);\n\
    }}\n\
    int32_t mask = m->cap - 1;\n\
    int32_t idx = (int32_t)({mty}_hash(k) & (uint64_t)mask);\n\
    int32_t first_tomb = -1;\n\
    for (;;) {{\n\
        uint8_t st = m->states[idx];\n\
        if (st == 0) {{\n\
            int32_t dst = (first_tomb >= 0) ? first_tomb : idx;\n\
            if (first_tomb < 0) {{ m->used++; }}\n\
            m->states[dst] = 1;\n\
            m->keys[dst] = {key_store};\n\
            m->vals[dst] = v;\n\
            m->len++;\n\
            return;\n\
        }}\n\
        if (st == 1 && {mty}_keq(m->keys[idx], k)) {{\n\
            m->vals[idx] = v;\n\
            return;\n\
        }}\n\
        if (st == 2 && first_tomb < 0) {{ first_tomb = idx; }}\n\
        idx = (idx + 1) & mask;\n\
    }}\n\
}}\n\
static inline int32_t {mty}_find({mty} const *m, {ckt} k) {{\n\
    if (m->cap == 0) return -1;\n\
    int32_t mask = m->cap - 1;\n\
    int32_t idx = (int32_t)({mty}_hash(k) & (uint64_t)mask);\n\
    for (;;) {{\n\
        uint8_t st = m->states[idx];\n\
        if (st == 0) return -1;\n\
        if (st == 1 && {mty}_keq(m->keys[idx], k)) return idx;\n\
        idx = (idx + 1) & mask;\n\
    }}\n\
}}\n\
static inline {opt_ty} {mty}_get({mty} const *m, {ckt} k) {{\n\
    int32_t idx = {mty}_find(m, k);\n\
    if (idx < 0) return ({opt_ty}){{ .tag = 0 }};\n\
    return ({opt_ty}){{ .tag = 1, .u = {{ .p_Some = {{ .f_0 = m->vals[idx] }} }} }};\n\
}}\n\
static inline {cvt} {mty}_get_or({mty} const *m, {ckt} k, {cvt} dflt) {{\n\
    int32_t idx = {mty}_find(m, k);\n\
    return (idx < 0) ? dflt : m->vals[idx];\n\
}}\n\
static inline int32_t {mty}_contains({mty} const *m, {ckt} k) {{ return {mty}_find(m, k) >= 0; }}\n\
static inline int32_t {mty}_remove({mty} *m, {ckt} k) {{\n\
    int32_t idx = {mty}_find(m, k);\n\
    if (idx < 0) return 0;\n\
    {key_free_idx}\n\
    m->states[idx] = 2;\n\
    m->len--;\n\
    return 1;\n\
}}\n\
static inline int32_t {mty}_len({mty} const *m) {{ return m->len; }}\n\
static inline int32_t {mty}_is_empty({mty} const *m) {{ return m->len == 0; }}\n\
static inline void {mty}_clear({mty} *m) {{\n\
    if (!m->states) return;\n\
    for (int32_t i = 0; i < m->cap; i++) {{\n\
        if (m->states[i] == 1) {{ {key_free_slot} }}\n\
        m->states[i] = 0;\n\
    }}\n\
    m->len = 0; m->used = 0;\n\
}}\n\
static inline void {mty}_free({mty} *m) {{\n\
    if (m->states) {{\n\
        for (int32_t i = 0; i < m->cap; i++) {{\n\
            if (m->states[i] == 1) {{ {key_free_slot} }}\n\
        }}\n\
    }}\n\
    free(m->states); free(m->keys); free(m->vals);\n\
    m->states = NULL; m->keys = NULL; m->vals = NULL;\n\
    m->len = 0; m->used = 0; m->cap = 0;\n\
}}\n\n"
                ));
            }
        }
    }

    fn emit_all(&self, o: &mut String) {
        let mut state: HashMap<String, u8> = HashMap::new();
        for key in &self.order {
            self.emit_key(o, key, &mut state);
        }
    }

    fn emit_key(&self, o: &mut String, key: &str, state: &mut HashMap<String, u8>) {
        match state.get(key) {
            Some(2) => return,
            // The checker rejects recursive by-value structs; if a cycle still
            // reaches codegen, stop recursing instead of looping forever.
            Some(_) => return,
            None => {}
        }
        state.insert(key.to_string(), 1);
        for dep in self.deps_of_key(key) {
            if self.nodes.contains_key(&dep) {
                self.emit_key(o, &dep, state);
            }
        }
        self.render_key(o, key);
        state.insert(key.to_string(), 2);
    }

    fn render_key(&self, o: &mut String, key: &str) {
        match self.nodes.get(key) {
            Some(TyDefNode::Struct(qual)) => {
                if let Some(def) = self.structs.get(qual) {
                    emit_struct(o, qual, def);
                }
            }
            Some(TyDefNode::Enum(qual)) => {
                if let Some(def) = self.enums.get(qual) {
                    emit_enum_typedefs(o, qual, def);
                }
            }
            Some(TyDefNode::Inst(t)) => {
                if let Some(fields) = self.mono.get(&c_ty(t)).copied() {
                    emit_inst_struct(o, t, fields);
                }
            }
            Some(TyDefNode::Vec(t)) => {
                if let Ty::Vec(elem) = t {
                    let name = c_ty(t);
                    o.push_str(&format!(
                        "typedef struct {name} {{\n    {} *data;\n    int32_t len;\n    int32_t cap;\n}} {name};\n\n",
                        c_ty(elem)
                    ));
                }
            }
            Some(TyDefNode::Map(t)) => {
                if let Ty::Map(k, v) = t {
                    let name = c_ty(t);
                    o.push_str(&format!(
                        "typedef struct {name} {{\n    uint8_t *states;\n    {} *keys;\n    {} *vals;\n    int32_t len;\n    int32_t used;\n    int32_t cap;\n}} {name};\n\n",
                        c_ty(k),
                        c_ty(v)
                    ));
                }
            }
            Some(TyDefNode::Secret(t)) => {
                if let Ty::Secret(inner) = t {
                    let name = c_ty(t);
                    o.push_str(&format!(
                        "typedef struct {name} {{\n    {} val;\n}} {name};\n\n",
                        c_ty(inner)
                    ));
                }
            }
            Some(TyDefNode::Channel(t)) => {
                let name = c_ty(t);
                o.push_str(&format!("typedef struct {name} {{\n    void *p;\n}} {name};\n\n"));
            }
            Some(TyDefNode::Array(t)) => emit_array_typedef(o, t),
            Some(TyDefNode::Slice(t)) => emit_slice_typedef(o, t),
            Some(TyDefNode::Option(t)) => {
                if let Ty::Option(inner) = t {
                    let name = c_ty(t);
                    o.push_str(&format!(
                        "typedef struct {name} {{\n    int32_t tag;\n    union {{\n        struct {{\n            {} f_0;\n        }} p_Some;\n    }} u;\n}} {name};\n\n",
                        c_ty(inner)
                    ));
                }
            }
            Some(TyDefNode::Tuple(t)) => {
                if let Ty::Tuple(elems) = t {
                    let name = c_ty(t);
                    o.push_str(&format!("typedef struct {name} {{\n"));
                    for (i, e) in elems.iter().enumerate() {
                        o.push_str(&format!("    {} f_{i};\n", c_ty(e)));
                    }
                    o.push_str(&format!("}} {name};\n\n"));
                }
            }
            Some(TyDefNode::Result(t)) => {
                if let Ty::Result { ok, err } = t {
                    let name = c_ty(t);
                    o.push_str(&format!(
                        "typedef struct {name} {{\n    int32_t tag;\n    union {{\n        struct {{\n            {} f_0;\n        }} p_Ok;\n        struct {{\n            {} f_0;\n        }} p_Err;\n    }} u;\n}} {name};\n\n",
                        c_ty(ok),
                        c_ty(err)
                    ));
                }
            }
            Some(TyDefNode::Fn(t)) => {
                if let Ty::Fn { params, ret } = t {
                    let name = c_ty(t);
                    let mut pstrs = Vec::with_capacity(params.len() + 1);
                    pstrs.push("void *_env".to_string());
                    for p in params {
                        pstrs.push(c_ty(p));
                    }
                    o.push_str(&format!(
                        "typedef struct {name} {{\n    {} (*call)({});\n    void *_env;\n}} {name};\n\n",
                        c_ty(ret),
                        pstrs.join(", ")
                    ));
                }
            }
            None => {}
        }
    }
}

fn collect_ty_defs(
    items: &[Item],
    out: &mut Vec<Ty>,
) {
    for item in items {
        match item {
            Item::Fn(f) => {
                if !f.type_params.is_empty() {
                    continue;
                }
                collect_fn_tys(f, out);
            }
            Item::Struct(s) => {
                for f in &s.fields {
                    if let Some(ty) = &f.ty.resolved {
                        push_ty(ty, out);
                    }
                }
            }
            Item::Mod(m) => collect_ty_defs(&m.items, out),
            Item::Enum(e) => {
                for v in &e.variants {
                    match &v.payload {
                        VariantPayload::Unit => {}
                        VariantPayload::Tuple(types) => {
                            for t in types {
                                if let Some(ty) = &t.resolved {
                                    push_ty(ty, out);
                                }
                            }
                        }
                        VariantPayload::Struct(fields) => {
                            for f in fields {
                                if let Some(ty) = &f.ty.resolved {
                                    push_ty(ty, out);
                                }
                            }
                        }
                    }
                }
            }
            Item::Trait(_) | Item::Impl(_) | Item::Const(_) | Item::Use(_) => {}
        }
    }
}

fn walk_stmts(
    stmts: &[Stmt],
    out: &mut Vec<Ty>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::LetTuple { ty, value, .. } => {
            if let Some(t) = &ty.resolved {
                push_ty(t, out);
            }
            walk_expr(value, out);
        }
        Stmt::Let { ty, value, .. } => {
                if let Some(t) = &ty.resolved {
                    push_ty(t, out);
                }
                walk_expr(value, out);
            }
            Stmt::Assign { target, value, .. } => {
                walk_expr(target, out);
                walk_expr(value, out);
            }
            Stmt::Return { value, .. } => walk_expr(value, out),

            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                walk_expr(cond, out);
                walk_stmts(then_body, out);
                if let Some(b) = else_body {
                    walk_stmts(b, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                walk_expr(cond, out);
                walk_stmts(body, out);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                walk_expr(start, out);
                walk_expr(end, out);
                walk_stmts(body, out);
            }
            Stmt::ForEach { iter, body, .. } => {
                walk_expr(iter, out);
                walk_stmts(body, out);
            }
            Stmt::Defer { body, .. } => walk_stmts(body, out),
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Match { scrutinee, arms, .. } => {
                walk_expr(scrutinee, out);
                for a in arms {
                    walk_expr(&a.body, out);
                }
            }
            Stmt::Expr { expr, .. } => walk_expr(expr, out),
        }
    }
}

fn walk_expr(
    expr: &Expr,
    out: &mut Vec<Ty>,
) {
    if let Some(ty) = &expr.ty {
        push_ty(ty, out);
    }
    match &expr.kind {
        ExprKind::UnaryNeg(e)
        | ExprKind::LogicalNot(e)
        | ExprKind::Borrow { inner: e, .. }
        | ExprKind::Deref { inner: e }
        | ExprKind::Cast { expr: e, .. }
        | ExprKind::Try(e)
        | ExprKind::Return(e) => {
            walk_expr(e, out)
        }
        ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
            walk_stmts(stmts, out);
            if let Some(t) = tail {
                walk_expr(t, out);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            walk_expr(left, out);
            walk_expr(right, out);
        }
        ExprKind::Call {
            args,
            qual,
            inst_tys,
            ..
        } => {
            if let Some(q) = qual {
                if q.len() == 1 && (q[0] == "__sting_sizeof" || q[0] == "__sting_alignof") {
                    if let Some(inst) = inst_tys {
                        for t in inst {
                            push_ty(t, out);
                        }
                    }
                }
            }
            for a in args {
                walk_expr(a, out);
            }
        }
        ExprKind::MethodCall { base, args, .. } => {
            walk_expr(base, out);
            for a in args {
                walk_expr(a, out);
            }
        }
        ExprKind::Comptime { inner } => walk_expr(inner, out),
        ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } => walk_expr(base, out),
        ExprKind::Index { base, index } => {
            walk_expr(base, out);
            walk_expr(index, out);
        }
        ExprKind::StructLit { fields, .. } => {
            for f in fields {
                walk_expr(&f.value, out);
            }
        }
        ExprKind::Variant { args, fields, .. } => {
            for a in args {
                walk_expr(a, out);
            }
            for f in fields {
                walk_expr(&f.value, out);
            }
        }
        ExprKind::ArrayRepeat { elem, .. } => walk_expr(elem, out),
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => {
            for e in elems {
                walk_expr(e, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            walk_expr(scrutinee, out);
            for a in arms {
                if let Some(g) = &a.guard {
                    walk_expr(g, out);
                }
                walk_expr(&a.body, out);
            }
        }
        ExprKind::If {
            cond,
            then_expr,
            else_expr,
        } => {
            walk_expr(cond, out);
            walk_expr(then_expr, out);
            walk_expr(else_expr, out);
        }
        ExprKind::Closure { body, captures, .. } => {
            for (_, cty) in captures {
                push_ty(cty, out);
            }
            walk_expr(body, out);
        }
        ExprKind::Spawn { args, .. } => {
            for a in args {
                walk_expr(a, out);
            }
        }
        _ => {}
    }
}

fn push_ty(
    ty: &Ty,
    out: &mut Vec<Ty>,
) {
    if !out.iter().any(|t| t == ty) {
        out.push(ty.clone());
    }
    match ty {
        Ty::Array { elem, .. } | Ty::Slice { elem } | Ty::Ref { inner: elem, .. } => {
            push_ty(elem, out)
        }
        Ty::Inst { args, .. } => {
            for a in args {
                push_ty(a, out);
            }
        }
        Ty::Option(inner) => push_ty(inner, out),
        Ty::Vec(inner) => {
            push_ty(inner, out);
            push_ty(&Ty::Option(inner.clone()), out);
        }
        Ty::Map(k, v) => {
            push_ty(k, out);
            push_ty(v, out);
            push_ty(&Ty::Option(v.clone()), out);
        }
        Ty::Secret(inner) => push_ty(inner, out),
        Ty::Channel(elem) => {
            push_ty(elem, out);
            push_ty(&Ty::Option(elem.clone()), out);
        }
        Ty::Result { ok, err } => {
            push_ty(ok, out);
            push_ty(err, out);
        }
        Ty::Fn { params, ret } => {
            for p in params {
                push_ty(p, out);
            }
            push_ty(ret, out);
        }
        _ => {}
    }
}

fn collect_fn_tys(
    f: &Function,
    out: &mut Vec<Ty>,
) {
    if let Some(t) = &f.ret.resolved {
        push_ty(t, out);
    }
    for p in &f.params {
        if let Some(t) = &p.ty.resolved {
            push_ty(t, out);
        }
    }
    if let Some(e) = &f.requires {
        walk_expr(e, out);
    }
    if let Some(e) = &f.ensures {
        walk_expr(e, out);
    }
    walk_stmts(&f.body, out);
}

fn hash_bytes(h: &mut u64, data: &[u8]) {
    for b in data {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x100000001b3);
    }
}

pub fn runtime_source_hash() -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for part in ALL_RUNTIME_SECTIONS {
        hash_bytes(&mut h, part.as_bytes());
    }
    h
}

const ALL_RUNTIME_SECTIONS: &[&str] = &[
    RT_CHECK_INDEX,
    RT_ARITH,
    RT_ARGS,
    RT_PRINT,
    RT_FILE,
    RT_BUF,
    RT_TCP,
    RT_HTTP_CORE,
    RT_HTTP_EXCHANGE,
    RT_HTTP_CLIENT,
    RT_HTTP_LEGACY,
    RT_THREADS,
    RT_STR,
    RT_HTTP_SERVER,
    RT_HTTP_TYPES,
    RT_HTTPS,
    RT_ARENA, RT_ARENA_SLICE_STR, RT_CLOCK, RT_SIMD, RT_MATH, RT_BITOPS,
    RT_OWNED_STR, RT_BUF_TO_STR,
];

const RT_HTTP_TYPES: &str = include_str!("http_types.c");
const RT_HTTPS: &str = include_str!("https_rt.c");
const RT_TCP_SOCKETS: &str = include_str!("tcp_rt.c");

#[derive(Default)]
struct RuntimeNeeds {
    check_index: bool,
    arith: bool,
    args: bool,
    print: bool,
    math: bool,
    bitops: bool,
    file: bool,
    buf: bool,
    tcp: bool,
    http_core: bool,
    http_client: bool,
    http_legacy: bool,
    threads: bool,
    clock: bool,
    str_helpers: bool,
    owned_str: bool,
    arena: bool,
    arena_slice_str: bool,
    simd: bool,
    buf_to_str: bool,
    http_server: bool,
    http_types: bool,
    https: bool,
    tcp_sockets: bool,
    conv: bool,
    memory_fence: bool,
    sockets: bool,
    extra_stdio: bool,
    extra_stdlib: bool,
}

// Generated strings can themselves contain complete runtime source (notably
// in the self-host compiler). Only C identifiers outside literals select helpers.
pub(crate) fn c_identifiers(body_c: &str) -> std::collections::HashSet<&str> {
    let mut idents = std::collections::HashSet::new();
    let bytes = body_c.as_bytes();
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i < bytes.len() {
        if matches!(bytes[i], b'"' | b'\'') {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                i += 1;
                if c == quote { break; }
                if c == b'\\' && i < bytes.len() { i += 1; }
            }
        } else if bytes[i..].starts_with(b"/*") {
            i = body_c[i + 2..].find("*/").map_or(bytes.len(), |n| i + n + 4);
        } else if bytes[i..].starts_with(b"//") {
            i = body_c[i..].find('\n').map_or(bytes.len(), |n| i + n + 1);
        } else if is_id(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_id(bytes[i]) {
                i += 1;
            }
            idents.insert(&body_c[start..i]);
        } else {
            i += 1;
        }
    }
    idents
}

impl RuntimeNeeds {
    fn scan(body_c: &str) -> Self {
        let idents = c_identifiers(body_c);
        let has_any = |names: &[&str]| names.iter().any(|n| idents.contains(n));

        let mut n = Self {
            check_index: idents.contains("sting_check_index"),
            arith: has_any(&[
                "sting_rt_add",
                "sting_rt_sub",
                "sting_rt_mul",
                "sting_rt_neg",
                "sting_rt_div",
                "sting_rt_rem",
                "sting_rt_shl",
                "sting_rt_shr",
                "sting_rt_add64",
                "sting_rt_sub64",
                "sting_rt_mul64",
                "sting_rt_neg64",
                "sting_rt_div64",
                "sting_rt_rem64",
                "sting_rt_shl64",
                "sting_rt_shr64",
                "sting_rt_addu64",
                "sting_rt_subu64",
                "sting_rt_mulu64",
                "sting_rt_divu64",
                "sting_rt_remu64",
                "sting_rt_shlu64",
                "sting_rt_shru64",
                "sting_rt_addu32",
                "sting_rt_subu32",
                "sting_rt_mulu32",
                "sting_rt_divu32",
                "sting_rt_remu32",
                "sting_rt_shlu32",
                "sting_rt_shru32",
                "i64_abs",
            ]),
            args: has_any(&["arg_count", "arg_get", "sting_argc", "sting_argv"]),
            print: has_any(&["print_str", "println", "print_i32", "print_i64", "print_u64", "print_u32", "print_f64", "eprint_str"]),
            math: has_any(&[
                "f64_sqrt", "f64_abs", "f64_floor", "f64_ceil", "f64_sin",
                "f64_cos", "f64_exp", "f64_log", "f64_pow", "f64_min",
                "f64_max", "fmod",
            ]),
            bitops: has_any(&[
                "u32_wrapping_add", "u32_wrapping_sub", "u32_wrapping_mul",
                "u32_rotl", "u32_rotr", "u32_clz", "u32_ctz", "u32_popcnt",
                "u64_wrapping_add", "u64_wrapping_sub", "u64_wrapping_mul",
                "u64_rotl", "u64_rotr", "u64_popcnt",
                "i32_wrapping_add", "i32_wrapping_sub",
                "sting_assert",
                "sting_assert_at",
            ]),
            file: has_any(&["file_exists", "file_byte", "file_write"]),
            buf: has_any(&[
                "buf_new",
                "buf_from_file",
                "buf_len",
                "buf_get",
                "buf_push",
                "buf_set",
                "buf_u16_le",
                "buf_put_u16_le",
                "buf_u32_le",
                "buf_put_u32_le",
                "buf_clear",
                "sting_buf_secure_wipe",
                "buf_write_file",
                "buf_free",
                "sting_buf_slot",
                "sting_buf_install",
                "StingBuf",
            ]),
            tcp: has_any(&["tcp_ask", "sting_tcp_connect", "sting_tcp_close"]),
            http_core: has_any(&[
                "sting_http_content_length",
                "sting_http_ci_eq",
                "sting_http_is_chunked",
                "sting_hex_digit",
                "sting_http_decode_chunked",
                "sting_http_reject_crlf",
            ]),
            http_client: has_any(&[
                "http_client_set_limit",
                "http_client_status",
                "http_client_is_body_capped",
                "http_client_clear",
                "http_client_last_body",
                "http_get_body",
                "http_post_body",
                "http_get_header_body",
                "http_post_header_body",
                "sting_http_exchange_buf",
            ]),
            http_legacy: has_any(&[
                "http_get",
                "http_post",
                "http_get_byte",
                "http_post_byte",
                "http_get_header",
                "http_post_header",
                "sting_http_exchange",
            ]),
            threads: has_any(&["thread_val", "sting_spawn", "sting_spawn_arg", "join"])
                || idents.iter().any(|s| s.starts_with("sting_chan_")),
            clock: has_any(&["time_now_ms", "time_mono_ns", "sleep_ms"]),
            str_helpers: has_any(&[
                "str_len",
                "str_byte",
                "str_eq",
                "str_contains",
                "str_starts_with",
                "str_is_utf8",
                "str_char_count",
                "str_find",
                "str_cmp",
            ]),
            owned_str: has_any(&[
                "sting_string",
                "sting_string_new",
                "sting_string_from",
                "sting_string_push_str",
                "sting_string_push_byte",
                "sting_string_as_str",
                "sting_string_len",
                "sting_string_is_empty",
                "sting_string_clear",
                "sting_string_free",
                "sting_string_is_utf8",
                "sting_string_char_count",
                "str_slice",
            ]),
            arena: idents.iter().any(|s| s.starts_with("sting_arena")),
            arena_slice_str: idents.contains("sting_arena_slice_str"),
            simd: idents.iter().any(|s| s.starts_with("sting_vec4")),
            buf_to_str: idents.contains("buf_to_str"),
            http_server: has_any(&[
                "http_listen",
                "http_listen_port",
                "http_listener_close",
                "http_accept",
                "http_req_method",
                "http_req_path",
                "http_req_header",
                "http_req_body_len",
                "http_req_body_byte",
                "http_req_body",
                "http_req_close",
                "http_respond_text",
                "http_respond",
                "http_serve_concurrent",
            ]),
            http_types: has_any(&["sting_http_path_t", "sting_http_header_t", "http_path", "http_header"]),
            https: has_any(&["https_get", "https_post", "https_get_with_header"]),
            tcp_sockets: idents.iter().any(|s| (s.starts_with("sting_tcp_") || s.starts_with("sting_udp_")) && s.ends_with("_raw")),
            conv: has_any(&["sting_i32_to_str", "sting_i64_to_str", "sting_u64_to_str", "sting_str_parse_i32_raw", "sting_str_parse_i64_raw"]),
            memory_fence: idents.contains("sting_memory_fence"),
            sockets: false,
            extra_stdio: has_any(&["fprintf", "printf", "snprintf", "fwrite", "stderr", "stdout", "sting_assert", "sting_assert_at"]),
            extra_stdlib: has_any(&["exit", "malloc", "realloc", "free", "abort", "sting_assert", "sting_assert_at"]),
        };
        if idents.contains("strcmp") {
            n.str_helpers = true;
        }

        // Transitive dependency closure.
        if n.https {
            n.http_types = true;
            n.sockets = true;
            n.extra_stdio = true;
            n.extra_stdlib = true;
        }
        if has_any(&["http_serve_concurrent", "sting_http_serve_routes"]) {
            n.http_server = true;
            n.threads = true;
        }
        if has_any(&["env_get", "file_read_str"]) {
            n.owned_str = true;
        }
        if has_any(&["env_get", "file_read_str", "file_write_str"]) {
            n.extra_stdio = true;
            n.extra_stdlib = true;
            n.str_helpers = true;
        }
        if n.http_server {
            n.buf = true;
            n.sockets = true;
        }
        if n.http_client {
            n.buf = true;
            n.tcp = true;
            n.http_core = true;
            n.sockets = true;
        }
        if n.http_legacy {
            n.tcp = true;
            n.http_core = true;
            n.sockets = true;
        }
        if n.conv {
            n.owned_str = true;
            n.str_helpers = true;
            n.extra_stdlib = true;
        }
        if n.tcp_sockets {
            n.buf = true;
            n.sockets = true;
            n.threads = true;
            n.extra_stdio = true;
            n.str_helpers = true;
        }
        if n.tcp {
            n.sockets = true;
        }
        if n.buf_to_str {
            n.buf = true;
            n.owned_str = true;
        }
        if n.arena_slice_str {
            n.arena = true;
            n.owned_str = true;
        }
        if n.owned_str {
            n.str_helpers = true;
        }
        n
    }

    fn need_stdio(&self) -> bool {
        self.check_index
            || self.arith
            || self.print
            || self.file
            || self.buf
            || self.tcp
            || self.http_core
            || self.http_client
            || self.http_legacy
            || self.threads
            || self.http_server
            || self.owned_str
            || self.arena
            || self.simd
            || self.extra_stdio
    }

    fn need_stdlib(&self) -> bool {
        self.check_index
            || self.arith
            || self.file
            || self.buf
            || self.tcp
            || self.http_core
            || self.http_client
            || self.http_legacy
            || self.threads
            || self.http_server
            || self.owned_str
            || self.arena
            || self.simd
            || self.extra_stdlib
    }

    fn need_string(&self) -> bool {
        self.http_types || self.print
            || self.file
            || self.tcp
            || self.http_core
            || self.http_client
            || self.http_legacy
            || self.str_helpers
            || self.owned_str
            || self.arena
            || self.http_server
    }

    fn emit(&self, o: &mut String) {
        if self.check_index {
            o.push_str(RT_CHECK_INDEX);
        }
        if self.arith {
            o.push_str(RT_ARITH);
        }
        if self.args {
            o.push_str(RT_ARGS);
        }
        if self.print {
            o.push_str(RT_PRINT);
        }
        if self.math {
            o.push_str(RT_MATH);
        }
        if self.bitops {
            o.push_str(RT_BITOPS);
        }
        if self.file {
            o.push_str(RT_FILE);
        }
        if self.buf {
            if self.threads {
                o.push_str("#define STING_BUF_THREADED 1\n#ifndef _WIN32\n#include <pthread.h>\n#endif\n");
            }
            o.push_str(RT_BUF);
        }
        if self.tcp {
            o.push_str(RT_TCP);
        }
        if self.http_core {
            o.push_str(RT_HTTP_CORE);
        }
        if self.http_legacy {
            o.push_str(RT_HTTP_EXCHANGE);
        }
        if self.http_client {
            o.push_str(RT_HTTP_CLIENT);
        }
        if self.http_legacy {
            o.push_str(RT_HTTP_LEGACY);
        }
        if self.threads {
            o.push_str(RT_THREADS);
        }
        if self.clock {
            o.push_str(RT_CLOCK);
        }
        if self.str_helpers {
            o.push_str(RT_STR);
        }
        if self.owned_str {
            o.push_str(RT_OWNED_STR);
        }
        if self.conv {
            o.push_str(RT_CONV);
        }
        if self.arena {
            o.push_str(RT_ARENA);
        }
        if self.arena_slice_str {
            o.push_str(RT_ARENA_SLICE_STR);
        }
        if self.simd {
            o.push_str(RT_SIMD);
        }
        if self.buf_to_str {
            o.push_str(RT_BUF_TO_STR);
        }
        if self.http_types { o.push_str(RT_HTTP_TYPES); }
        if self.https { o.push_str(RT_HTTPS); }
        if self.tcp_sockets { o.push_str(RT_TCP_SOCKETS); }
        if self.memory_fence {
            o.push_str("\nstatic inline void sting_memory_fence(void) {\n#if defined(__GNUC__) || defined(__clang__)\n    __atomic_thread_fence(__ATOMIC_SEQ_CST);\n#elif defined(_MSC_VER)\n    _ReadWriteBarrier();\n#else\n    __sync_synchronize();\n#endif\n}\n");
        }
        if self.http_server {
            o.push_str(RT_HTTP_SERVER);
        }
    }
}

const RT_CLOCK: &str = r#"
/* M99: portable POSIX/Win32 clock & sleep helpers (Capability::Clock). */
static inline int64_t time_now_ms(void) {
#ifdef _WIN32
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    uint64_t ticks = ((uint64_t)ft.dwHighDateTime << 32) | (uint64_t)ft.dwLowDateTime;
    uint64_t ms = ticks / 10000ULL;
    if (ms < 11644473600000ULL) return 0;
    return (int64_t)(ms - 11644473600000ULL);
#else
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000LL + (int64_t)(ts.tv_nsec / 1000000L);
#endif
}

static inline int64_t time_mono_ns(void) {
#ifdef _WIN32
    LARGE_INTEGER freq, cnt;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&cnt);
    if (freq.QuadPart <= 0) return 0;
    int64_t q = (int64_t)cnt.QuadPart;
    int64_t f = (int64_t)freq.QuadPart;
    return (q / f) * 1000000000LL + ((q % f) * 1000000000LL) / f;
#else
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000000000LL + (int64_t)ts.tv_nsec;
#endif
}

static inline void sleep_ms(int32_t ms) {
    if (ms <= 0) return;
#ifdef _WIN32
    Sleep((DWORD)ms);
#else
    struct timespec ts;
    ts.tv_sec = ms / 1000;
    ts.tv_nsec = (long)(ms % 1000) * 1000000L;
    nanosleep(&ts, NULL);
#endif
}
"#;

const RT_CHECK_INDEX: &str = r#"
static inline int32_t sting_check_index(int32_t i, int32_t len) {
    if (i < 0 || i >= len) {
        fprintf(stderr, "error: index out of bounds\n");
        exit(1);
    }
    return i;
}
"#;

pub(crate) const RT_ARITH: &str = r#"
static inline int64_t sting_rt_add64(int64_t a, int64_t b) {
#if defined(__GNUC__) || defined(__clang__)
    int64_t r;
    if (__builtin_expect(__builtin_add_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if ((b > 0 && a > INT64_MAX - b) || (b < 0 && a < INT64_MIN - b)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a + b;
#endif
}

static inline int64_t sting_rt_sub64(int64_t a, int64_t b) {
#if defined(__GNUC__) || defined(__clang__)
    int64_t r;
    if (__builtin_expect(__builtin_sub_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if ((b < 0 && a > INT64_MAX + b) || (b > 0 && a < INT64_MIN + b)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a - b;
#endif
}

static inline int64_t sting_rt_mul64(int64_t a, int64_t b) {
#if defined(__GNUC__) || defined(__clang__)
    int64_t r;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if (a == 0 || b == 0) {
        return 0;
    }
    if (a > 0) {
        if (b > 0) {
            if (a > INT64_MAX / b) {
                fprintf(stderr, "error: arithmetic overflow\n");
                exit(1);
            }
        } else {
            if (b < INT64_MIN / a) {
                fprintf(stderr, "error: arithmetic overflow\n");
                exit(1);
            }
        }
    } else {
        if (b > 0) {
            if (a < INT64_MIN / b) {
                fprintf(stderr, "error: arithmetic overflow\n");
                exit(1);
            }
        } else {
            if (a < INT64_MAX / b) {
                fprintf(stderr, "error: arithmetic overflow\n");
                exit(1);
            }
        }
    }
    return a * b;
#endif
}

static inline int64_t sting_rt_neg64(int64_t a) {
    if (a == INT64_MIN) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return -a;
}

static inline int64_t i64_abs(int64_t x) {
    return x < 0 ? sting_rt_neg64(x) : x;
}

static inline int64_t sting_rt_div64(int64_t a, int64_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    if (a == INT64_MIN && b == -1) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a / b;
}

static inline int64_t sting_rt_rem64(int64_t a, int64_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    if (a == INT64_MIN && b == -1) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a % b;
}

static inline int64_t sting_rt_shl64(int64_t a, int64_t b) {
    if (b < 0 || b >= 64) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    return (int64_t)((uint64_t)a << (uint64_t)b);
}

static inline int64_t sting_rt_shr64(int64_t a, int64_t b) {
    if (b < 0 || b >= 64) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    if (a >= 0) {
        return (int64_t)((uint64_t)a >> (uint64_t)b);
    }
    return (int64_t)(~((~(uint64_t)a) >> (uint64_t)b));
}

/* M57: checked unsigned 64-bit helpers. All checks are done in unsigned
   arithmetic on uint64_t (portable C11, no __int128). */
static inline uint64_t sting_rt_addu64(uint64_t a, uint64_t b) {
#if defined(__GNUC__) || defined(__clang__)
    uint64_t r;
    if (__builtin_expect(__builtin_add_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if (a > UINT64_MAX - b) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a + b;
#endif
}

static inline uint64_t sting_rt_subu64(uint64_t a, uint64_t b) {
#if defined(__GNUC__) || defined(__clang__)
    uint64_t r;
    if (__builtin_expect(__builtin_sub_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if (a < b) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a - b;
#endif
}

static inline uint64_t sting_rt_mulu64(uint64_t a, uint64_t b) {
#if defined(__GNUC__) || defined(__clang__)
    uint64_t r;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if (a != 0 && b > UINT64_MAX / a) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a * b;
#endif
}

static inline uint64_t sting_rt_divu64(uint64_t a, uint64_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    return a / b;
}

static inline uint64_t sting_rt_remu64(uint64_t a, uint64_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    return a % b;
}

static inline uint64_t sting_rt_shlu64(uint64_t a, uint64_t b) {
    if (b >= 64) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    return a << (unsigned)b;
}

static inline uint64_t sting_rt_shru64(uint64_t a, uint64_t b) {
    if (b >= 64) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    return a >> (unsigned)b;
}

/* M58: checked unsigned 32-bit helpers. All checks are done in unsigned
   arithmetic on uint32_t (portable C11, no __int128); results are cast back
   to uint32_t so C integer promotions cannot change 32-bit wrap/truncation. */
static inline uint32_t sting_rt_addu32(uint32_t a, uint32_t b) {
#if defined(__GNUC__) || defined(__clang__)
    uint32_t r;
    if (__builtin_expect(__builtin_add_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if (a > UINT32_MAX - b) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return (uint32_t)(a + b);
#endif
}

static inline uint32_t sting_rt_subu32(uint32_t a, uint32_t b) {
#if defined(__GNUC__) || defined(__clang__)
    uint32_t r;
    if (__builtin_expect(__builtin_sub_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if (a < b) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return (uint32_t)(a - b);
#endif
}

static inline uint32_t sting_rt_mulu32(uint32_t a, uint32_t b) {
#if defined(__GNUC__) || defined(__clang__)
    uint32_t r;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    if (a != 0 && b > UINT32_MAX / a) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return (uint32_t)(a * b);
#endif
}

static inline uint32_t sting_rt_divu32(uint32_t a, uint32_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    return (uint32_t)(a / b);
}

static inline uint32_t sting_rt_remu32(uint32_t a, uint32_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    return (uint32_t)(a % b);
}

static inline uint32_t sting_rt_shlu32(uint32_t a, uint32_t b) {
    if (b >= 32) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    return (uint32_t)((uint64_t)a << (unsigned)b);
}

static inline uint32_t sting_rt_shru32(uint32_t a, uint32_t b) {
    if (b >= 32) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    return (uint32_t)((uint64_t)a >> (unsigned)b);
}

static inline int32_t sting_rt_add(int32_t a, int32_t b) {
#if defined(__GNUC__) || defined(__clang__)
    int32_t r;
    if (__builtin_expect(__builtin_add_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    int64_t r = (int64_t)a + (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return (int32_t)r;
#endif
}

static inline int32_t sting_rt_sub(int32_t a, int32_t b) {
#if defined(__GNUC__) || defined(__clang__)
    int32_t r;
    if (__builtin_expect(__builtin_sub_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    int64_t r = (int64_t)a - (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return (int32_t)r;
#endif
}

static inline int32_t sting_rt_mul(int32_t a, int32_t b) {
#if defined(__GNUC__) || defined(__clang__)
    int32_t r;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &r), 0)) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return r;
#else
    int64_t r = (int64_t)a * (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return (int32_t)r;
#endif
}

static inline int32_t sting_rt_neg(int32_t a) {
    if (a == INT32_MIN) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return -a;
}

static inline int32_t sting_rt_div(int32_t a, int32_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    if (a == INT32_MIN && b == -1) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a / b;
}

static inline int32_t sting_rt_rem(int32_t a, int32_t b) {
    if (b == 0) {
        fprintf(stderr, "error: division by zero\n");
        exit(1);
    }
    if (a == INT32_MIN && b == -1) {
        fprintf(stderr, "error: arithmetic overflow\n");
        exit(1);
    }
    return a % b;
}

static inline int32_t sting_rt_shl(int32_t a, int32_t b) {
    if (b < 0 || b >= 32) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    return (int32_t)((uint32_t)a << (uint32_t)b);
}

static inline int32_t sting_rt_shr(int32_t a, int32_t b) {
    if (b < 0 || b >= 32) {
        fprintf(stderr, "error: shift count out of range\n");
        exit(1);
    }
    if (a >= 0) {
        return (int32_t)((uint32_t)a >> b);
    }
    return (int32_t)(~((~(uint32_t)a) >> b));
}
"#;

const RT_ARGS: &str = r#"
static int sting_argc = 0;
static char **sting_argv = NULL;

static inline int32_t arg_count(void) {
    return (int32_t)sting_argc;
}

static inline char const *arg_get(int32_t index) {
    if (index < 0 || index >= sting_argc || !sting_argv) {
        return "";
    }
    return sting_argv[index] ? sting_argv[index] : "";
}
"#;

const RT_BITOPS: &str = r#"
static inline uint32_t u32_wrapping_add(uint32_t a, uint32_t b) { return (uint32_t)(a + b); }
static inline uint32_t u32_wrapping_sub(uint32_t a, uint32_t b) { return (uint32_t)(a - b); }
static inline uint32_t u32_wrapping_mul(uint32_t a, uint32_t b) { return (uint32_t)(a * b); }
static inline uint32_t u32_rotl(uint32_t x, uint32_t n) {
    n &= 31u;
    return n == 0u ? x : (uint32_t)((x << n) | (x >> (32u - n)));
}
static inline uint32_t u32_rotr(uint32_t x, uint32_t n) {
    n &= 31u;
    return n == 0u ? x : (uint32_t)((x >> n) | (x << (32u - n)));
}
static inline uint32_t u32_clz(uint32_t x) {
    if (x == 0u) return 32u;
#if defined(__GNUC__) || defined(__clang__)
    return (uint32_t)__builtin_clz(x);
#else
    uint32_t n = 0u;
    while ((x & 0x80000000u) == 0u) { n++; x <<= 1; }
    return n;
#endif
}
static inline uint32_t u32_ctz(uint32_t x) {
    if (x == 0u) return 32u;
#if defined(__GNUC__) || defined(__clang__)
    return (uint32_t)__builtin_ctz(x);
#else
    uint32_t n = 0u;
    while ((x & 1u) == 0u) { n++; x >>= 1; }
    return n;
#endif
}
static inline uint32_t u32_popcnt(uint32_t x) {
#if defined(__GNUC__) || defined(__clang__)
    return (uint32_t)__builtin_popcount(x);
#else
    uint32_t n = 0u;
    while (x) { x &= x - 1u; n++; }
    return n;
#endif
}
static inline uint64_t u64_wrapping_add(uint64_t a, uint64_t b) { return a + b; }
static inline uint64_t u64_wrapping_sub(uint64_t a, uint64_t b) { return a - b; }
static inline uint64_t u64_wrapping_mul(uint64_t a, uint64_t b) { return a * b; }
static inline uint64_t u64_rotl(uint64_t x, uint32_t n) {
    n &= 63u;
    return n == 0u ? x : ((x << n) | (x >> (64u - n)));
}
static inline uint64_t u64_rotr(uint64_t x, uint32_t n) {
    n &= 63u;
    return n == 0u ? x : ((x >> n) | (x << (64u - n)));
}
static inline uint32_t u64_popcnt(uint64_t x) {
#if defined(__GNUC__) || defined(__clang__)
    return (uint32_t)__builtin_popcountll(x);
#else
    uint32_t n = 0u;
    while (x) { x &= x - 1ull; n++; }
    return n;
#endif
}
static inline int32_t i32_wrapping_add(int32_t a, int32_t b) { return (int32_t)((uint32_t)a + (uint32_t)b); }
static inline int32_t i32_wrapping_sub(int32_t a, int32_t b) { return (int32_t)((uint32_t)a - (uint32_t)b); }
static inline void sting_assert(int32_t cond) {
#if defined(__GNUC__) || defined(__clang__)
    if (__builtin_expect(!cond, 0)) {
#else
    if (!cond) {
#endif
        fprintf(stderr, "error: assertion failed\n");
        exit(1);
    }
}
static inline void sting_assert_at(int32_t cond, char const *loc) {
#if defined(__GNUC__) || defined(__clang__)
    if (__builtin_expect(!cond, 0)) {
#else
    if (!cond) {
#endif
        fprintf(stderr, "error: assertion failed at %s\n", loc ? loc : "<unknown>");
        exit(1);
    }
}
"#;

const RT_MATH: &str = r#"
static inline double f64_sqrt(double x) { return sqrt(x); }
static inline double f64_abs(double x) { return fabs(x); }
static inline double f64_floor(double x) { return floor(x); }
static inline double f64_ceil(double x) { return ceil(x); }
static inline double f64_sin(double x) { return sin(x); }
static inline double f64_cos(double x) { return cos(x); }
static inline double f64_exp(double x) { return exp(x); }
static inline double f64_log(double x) { return log(x); }
static inline double f64_pow(double a, double b) { return pow(a, b); }
static inline double f64_min(double a, double b) { return fmin(a, b); }
static inline double f64_max(double a, double b) { return fmax(a, b); }
"#;

const RT_PRINT: &str = r#"
static inline int32_t print_str(char const *s) {
    size_t n;
    if (!s) {
        return -1;
    }
    n = strlen(s);
    if (n > 0 && fwrite(s, 1, n, stdout) != n) {
        return -1;
    }
    if (fflush(stdout) != 0) {
        return -1;
    }
    return 0;
}

static inline int32_t println(char const *s) {
    size_t n;
    if (!s) {
        return -1;
    }
    n = strlen(s);
    if (n > 0 && fwrite(s, 1, n, stdout) != n) {
        return -1;
    }
    if (fputc('\n', stdout) == EOF) {
        return -1;
    }
    if (fflush(stdout) != 0) {
        return -1;
    }
    return 0;
}

static inline int32_t print_i32(int32_t n) {
    char buf[16];
    int len;
    len = snprintf(buf, sizeof(buf), "%ld", (long)n);
    if (len < 0 || (size_t)len >= sizeof(buf)) {
        return -1;
    }
    if (fwrite(buf, 1, (size_t)len, stdout) != (size_t)len) {
        return -1;
    }
    if (fflush(stdout) != 0) {
        return -1;
    }
    return 0;
}

static inline int32_t print_i64(int64_t n) {
    char buf[32];
    int len;
    len = snprintf(buf, sizeof(buf), "%lld", (long long)n);
    if (len < 0 || (size_t)len >= sizeof(buf)) {
        return -1;
    }
    if (fwrite(buf, 1, (size_t)len, stdout) != (size_t)len) {
        return -1;
    }
    if (fflush(stdout) != 0) {
        return -1;
    }
    return 0;
}

static inline int32_t print_u64(uint64_t n) {
    char buf[32];
    int len;
    len = snprintf(buf, sizeof(buf), "%llu", (unsigned long long)n);
    if (len < 0 || (size_t)len >= sizeof(buf)) {
        return -1;
    }
    if (fwrite(buf, 1, (size_t)len, stdout) != (size_t)len) {
        return -1;
    }
    if (fflush(stdout) != 0) {
        return -1;
    }
    return 0;
}

static inline int32_t print_f64(double n) {
    char buf[64];
    int len;
    len = snprintf(buf, sizeof(buf), "%.15g", n);
    if (len < 0 || (size_t)len >= sizeof(buf)) {
        return -1;
    }
    if (fwrite(buf, 1, (size_t)len, stdout) != (size_t)len) {
        return -1;
    }
    if (fflush(stdout) != 0) {
        return -1;
    }
    return 0;
}

static inline int32_t print_u32(uint32_t n) {
    char buf[16];
    int len;
    len = snprintf(buf, sizeof(buf), "%u", (unsigned)n);
    if (len < 0 || (size_t)len >= sizeof(buf)) {
        return -1;
    }
    if (fwrite(buf, 1, (size_t)len, stdout) != (size_t)len) {
        return -1;
    }
    if (fflush(stdout) != 0) {
        return -1;
    }
    return 0;
}

static inline int32_t eprint_str(char const *s) {
    size_t n;
    if (!s) {
        return -1;
    }
    n = strlen(s);
    if (n > 0 && fwrite(s, 1, n, stderr) != n) {
        return -1;
    }
    if (fflush(stderr) != 0) {
        return -1;
    }
    return 0;
}
"#;

const RT_FILE: &str = r#"
static inline int32_t file_exists(char const *path) {
    FILE *f;
    if (!path || path[0] == '\0') {
        return -1;
    }
    f = fopen(path, "rb");
    if (!f) {
        return 0;
    }
    fclose(f);
    return 1;
}

static inline int32_t file_byte(char const *path, int32_t index) {
    FILE *f;
    int c;
    f = fopen(path, "rb");
    if (!f) {
        fprintf(stderr, "error: cannot open file\n");
        exit(1);
    }
    if (index < 0) {
        fclose(f);
        fprintf(stderr, "error: file index out of range\n");
        exit(1);
    }
    if (fseek(f, (long)index, SEEK_SET) != 0) {
        fclose(f);
        fprintf(stderr, "error: file index out of range\n");
        exit(1);
    }
    c = fgetc(f);
    fclose(f);
    if (c == EOF) {
        fprintf(stderr, "error: file index out of range\n");
        exit(1);
    }
    return (int32_t)c;
}

static inline int32_t file_write(char const *path, char const *data) {
    FILE *f;
    size_t n;
    size_t w;
    if (!path || path[0] == '\0') {
        fprintf(stderr, "error: cannot open file\n");
        exit(1);
    }
    if (!data) {
        data = "";
    }
    f = fopen(path, "wb");
    if (!f) {
        fprintf(stderr, "error: cannot open file\n");
        exit(1);
    }
    n = strlen(data);
    w = fwrite(data, 1, n, f);
    if (w != n || fflush(f) != 0) {
        fclose(f);
        fprintf(stderr, "error: cannot write file\n");
        exit(1);
    }
    if (fclose(f) != 0) {
        fprintf(stderr, "error: cannot write file\n");
        exit(1);
    }
    return 0;
}
"#;

const RT_BUF: &str = r#"
/* Bounded byte buffers. Handles are positive; errors are negative:
 * -1 invalid argument/handle/open, -2 limit exceeded, -3 index out of
 * range, -4 no memory/slot, -5 I/O read/write failure. Passing a negative
 * value to a buf_* function returns that same error. */
#define STING_BUF_BUCKETS 256

typedef struct StingBuf {
    unsigned char *data;
    int32_t len;
    int32_t cap;
    int32_t limit;
    uint32_t gen;
    struct StingBuf *next;
} StingBuf;

static StingBuf *sting_bufs[STING_BUF_BUCKETS];
static uint32_t sting_buf_next_gen = 1;

#ifdef STING_BUF_THREADED
#ifdef _WIN32
#include <windows.h>
static INIT_ONCE sting_buf_once = INIT_ONCE_STATIC_INIT;
static CRITICAL_SECTION sting_buf_mu;
static BOOL CALLBACK sting_buf_init_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once; (void)param; (void)ctx;
    InitializeCriticalSection(&sting_buf_mu);
    return TRUE;
}
static inline void sting_buf_lock(void) {
    if (!InitOnceExecuteOnce(&sting_buf_once, sting_buf_init_cb, NULL, NULL)) abort();
    EnterCriticalSection(&sting_buf_mu);
}
static inline void sting_buf_unlock(void) {
    LeaveCriticalSection(&sting_buf_mu);
}
#else
static pthread_mutex_t sting_buf_mu = PTHREAD_MUTEX_INITIALIZER;
static inline void sting_buf_lock(void) { pthread_mutex_lock(&sting_buf_mu); }
static inline void sting_buf_unlock(void) { pthread_mutex_unlock(&sting_buf_mu); }
#endif
#else
static inline void sting_buf_lock(void) {}
static inline void sting_buf_unlock(void) {}
#endif

/* Low bits select a bucket, high bits identify its generation. Independent
 * handles never move. The owner must join all users before freeing a Buf.
 * Exhausting positive handle IDs fails closed rather than reviving stale IDs. */
static inline StingBuf *sting_buf_slot(int32_t handle) {
    if (handle <= 0) return NULL;
    sting_buf_lock();
    StingBuf *b = sting_bufs[handle % STING_BUF_BUCKETS];
    while (b && b->gen != (uint32_t)handle) b = b->next;
    sting_buf_unlock();
    return b;
}

static inline int32_t sting_buf_install(unsigned char *data, int32_t len, int32_t cap, int32_t limit) {
    StingBuf *b = (StingBuf *)malloc(sizeof(*b));
    if (!b) return -4;
    data[len] = 0;
    b->data = data;
    b->len = len;
    b->cap = cap;
    b->limit = limit;
    sting_buf_lock();
    if (sting_buf_next_gen > INT32_MAX) {
        sting_buf_unlock();
        free(b);
        return -4;
    }
    uint32_t id = sting_buf_next_gen++;
    unsigned i = id % STING_BUF_BUCKETS;
    b->gen = id;
    b->next = sting_bufs[i];
    sting_bufs[i] = b;
    sting_buf_unlock();
    return (int32_t)id;
}

static inline int32_t buf_new(int32_t limit) {
    if (limit < 0) return -1;
    unsigned char *data = (unsigned char *)malloc((size_t)limit + 1);
    if (!data) return -4;
    data[limit] = 0;
    int32_t id = sting_buf_install(data, 0, limit, limit);
    if (id < 0) free(data);
    return id;
}

static inline int32_t buf_free(int32_t handle);

static inline int32_t buf_from_file(char const *path, int32_t limit) {
    FILE *f;
    int32_t handle;
    StingBuf *b;
    size_t got;
    int extra;
    if (!path || path[0] == '\0' || limit < 0) {
        return -1;
    }
    f = fopen(path, "rb");
    if (!f) {
        return -1;
    }
    handle = buf_new(limit);
    if (handle < 0) {
        fclose(f);
        return handle;
    }
    b = sting_buf_slot(handle);
    got = fread(b->data, 1, (size_t)b->limit, f);
    extra = fgetc(f);
    if (ferror(f)) {
        fclose(f);
        (void)buf_free(handle);
        return -5;
    }
    if (extra != EOF) {
        fclose(f);
        (void)buf_free(handle);
        return -2;
    }
    fclose(f);
    b->len = (int32_t)got;
    return handle;
}

static inline int32_t buf_len(int32_t handle) {
    StingBuf *b;
    if (handle < 0) {
        return handle;
    }
    b = sting_buf_slot(handle);
    if (!b) {
        return -1;
    }
    return b->len;
}

static inline int32_t buf_get(int32_t handle, int32_t index) {
    StingBuf *b;
    if (handle < 0) {
        return handle;
    }
    b = sting_buf_slot(handle);
    if (!b) {
        return -1;
    }
    if (index < 0 || index >= b->len) {
        return -3;
    }
    return (int32_t)b->data[index];
}

static inline int32_t buf_push(int32_t handle, int32_t byte) {
    StingBuf *b;
    if (handle < 0) {
        return handle;
    }
    b = sting_buf_slot(handle);
    if (!b) {
        return -1;
    }
    if (byte < 0 || byte > 255) {
        return -1;
    }
    if (b->len >= b->cap) {
        return -2;
    }
    b->data[b->len] = (unsigned char)byte;
    b->len += 1;
    return 0;
}

static inline int32_t buf_set(int32_t handle, int32_t index, int32_t byte) {
    StingBuf *b;
    if (handle < 0) {
        return handle;
    }
    b = sting_buf_slot(handle);
    if (!b) {
        return -1;
    }
    if (index < 0 || index >= b->len) {
        return -3;
    }
    if (byte < 0 || byte > 255) {
        return -1;
    }
    b->data[index] = (unsigned char)byte;
    return 0;
}

static inline int64_t buf_u16_le(int32_t handle, int32_t index) {
    if (handle < 0) return handle;
    StingBuf *b = sting_buf_slot(handle);
    if (!b) return -1;
    if (index < 0 || index > b->len - 2) return -3;
    uint32_t value = 0;
    for (int i = 0; i < 2; ++i)
        value |= (uint32_t)b->data[index + i] << (8 * i);
    return (int64_t)value;
}

static inline int32_t buf_put_u16_le(int32_t handle, int32_t index, uint32_t value) {
    if (handle < 0) return handle;
    StingBuf *b = sting_buf_slot(handle);
    if (!b) return -1;
    if (index < 0 || index > b->len - 2) return -3;
    if (value > 65535u) return -1;
    for (int i = 0; i < 2; ++i)
        b->data[index + i] = (unsigned char)(value >> (8 * i));
    return 0;
}

static inline int64_t buf_u32_le(int32_t handle, int32_t index) {
    if (handle < 0) return handle;
    StingBuf *b = sting_buf_slot(handle);
    if (!b) return -1;
    if (index < 0 || index > b->len - 4) return -3;
    uint32_t value = 0;
    for (int i = 0; i < 4; ++i)
        value |= (uint32_t)b->data[index + i] << (8 * i);
    return (int64_t)value;
}

static inline int32_t buf_put_u32_le(int32_t handle, int32_t index, uint32_t value) {
    if (handle < 0) return handle;
    StingBuf *b = sting_buf_slot(handle);
    if (!b) return -1;
    if (index < 0 || index > b->len - 4) return -3;
    for (int i = 0; i < 4; ++i)
        b->data[index + i] = (unsigned char)(value >> (8 * i));
    return 0;
}

static inline int32_t buf_clear(int32_t handle) {
    StingBuf *b;
    if (handle < 0) {
        return handle;
    }
    b = sting_buf_slot(handle);
    if (!b) {
        return -1;
    }
    b->len = 0;
    b->data[0] = 0;
    return 0;
}

static inline void sting_buf_secure_wipe(int32_t handle) {
    StingBuf *b = sting_buf_slot(handle);
    if (b && b->data && b->cap > 0) {
        volatile unsigned char *vp = (volatile unsigned char *)b->data;
        size_t n = (size_t)b->cap;
        while (n--) { *vp++ = 0; }
    }
    if (b) {
        b->len = 0;
        if (b->data) b->data[0] = 0;
    }
}

static inline int32_t buf_write_file(char const *path, int32_t handle) {
    FILE *f;
    StingBuf *b;
    size_t w;
    if (!path || path[0] == '\0') {
        return -1;
    }
    if (handle < 0) {
        return handle;
    }
    b = sting_buf_slot(handle);
    if (!b) {
        return -1;
    }
    f = fopen(path, "wb");
    if (!f) {
        return -1;
    }
    w = fwrite(b->data, 1, (size_t)b->len, f);
    if (w != (size_t)b->len || fflush(f) != 0) {
        fclose(f);
        return -5;
    }
    if (fclose(f) != 0) {
        return -5;
    }
    return 0;
}

static inline int32_t buf_free(int32_t handle) {
    if (handle < 0) return handle;
    sting_buf_lock();
    StingBuf **slot = &sting_bufs[handle % STING_BUF_BUCKETS];
    while (*slot && (*slot)->gen != (uint32_t)handle) slot = &(*slot)->next;
    StingBuf *b = *slot;
    if (b) *slot = b->next;
    sting_buf_unlock();
    if (!b) return -1;
    free(b->data);
    free(b);
    return 0;
}
"#;

const RT_TCP: &str = r#"
static inline SOCKET sting_tcp_connect(char const *host, int32_t port) {
    WSADATA wsa;
    SOCKET s;
    struct sockaddr_in addr;
    if (!host || host[0] == '\0') {
        fprintf(stderr, "error: missing tcp host\n");
        exit(1);
    }
    if (port < 1 || port > 65535) {
        fprintf(stderr, "error: invalid tcp port\n");
        exit(1);
    }
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
        fprintf(stderr, "error: WSAStartup failed\n");
        exit(1);
    }
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &addr.sin_addr) != 1) {
        struct addrinfo hints;
        struct addrinfo *res;
        int err;
        memset(&hints, 0, sizeof(hints));
        hints.ai_family = AF_INET;
        hints.ai_socktype = SOCK_STREAM;
        hints.ai_protocol = IPPROTO_TCP;
        res = NULL;
        err = getaddrinfo(host, NULL, &hints, &res);
        if (err != 0 || res == NULL || res->ai_addr == NULL
            || res->ai_addrlen < sizeof(struct sockaddr_in)) {
            fprintf(stderr, "error: host not found\n");
            if (res != NULL) {
                freeaddrinfo(res);
            }
            WSACleanup();
            exit(1);
        }
        memcpy(&addr, res->ai_addr, sizeof(struct sockaddr_in));
        addr.sin_family = AF_INET;
        addr.sin_port = htons((unsigned short)port);
        freeaddrinfo(res);
    }
    s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if (s == INVALID_SOCKET) {
        fprintf(stderr, "error: socket failed\n");
        WSACleanup();
        exit(1);
    }
    if (connect(s, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        fprintf(stderr, "error: connection refused\n");
        closesocket(s);
        WSACleanup();
        exit(1);
    }
    return s;
}

static inline void sting_tcp_close(SOCKET s) {
    closesocket(s);
    WSACleanup();
}

static inline int32_t tcp_ask(char const *host, int32_t port, char const *msg) {
    SOCKET s;
    char buf[1];
    int n;
    int r;
    s = sting_tcp_connect(host, port);
    n = (int)strlen(msg);
    if (n > 0 && send(s, msg, n, 0) != n) {
        fprintf(stderr, "error: tcp send failed\n");
        sting_tcp_close(s);
        exit(1);
    }
    r = recv(s, buf, 1, 0);
    if (r <= 0) {
        fprintf(stderr, "error: tcp recv failed\n");
        sting_tcp_close(s);
        exit(1);
    }
    sting_tcp_close(s);
    return (int32_t)(unsigned char)buf[0];
}
"#;

const RT_HTTP_CORE: &str = r#"
static inline int sting_http_content_length(char const *h, int n) {
    int i;
    for (i = 0; i + 15 < n; i++) {
        int k;
        int same = 1;
        char const *lit = "content-length:";
        for (k = 0; k < 15; k++) {
            char c = h[i + k];
            char d = lit[k];
            if (c >= 'A' && c <= 'Z') {
                c = (char)(c - 'A' + 'a');
            }
            if (c != d) {
                same = 0;
                break;
            }
        }
        if (same) {
            int v = 0;
            int any = 0;
            i += 15;
            while (i < n && (h[i] == ' ' || h[i] == '\t')) {
                i++;
            }
            while (i < n && h[i] >= '0' && h[i] <= '9') {
                any = 1;
                v = v * 10 + (h[i] - '0');
                i++;
                if (v > 1048576) {
                    return v;
                }
            }
            if (any) {
                return v;
            }
        }
    }
    return -1;
}

static inline int sting_http_ci_eq(char const *h, int n, int i, char const *lit, int litlen) {
    int k;
    if (i < 0 || i + litlen > n) {
        return 0;
    }
    for (k = 0; k < litlen; k++) {
        char c = h[i + k];
        char d = lit[k];
        if (c >= 'A' && c <= 'Z') {
            c = (char)(c - 'A' + 'a');
        }
        if (c != d) {
            return 0;
        }
    }
    return 1;
}

static inline int sting_http_is_chunked(char const *h, int n) {
    int i;
    for (i = 0; i + 18 <= n; i++) {
        if (sting_http_ci_eq(h, n, i, "transfer-encoding:", 18)) {
            int j = i + 18;
            while (j < n && h[j] != '\r' && h[j] != '\n') {
                if (sting_http_ci_eq(h, n, j, "chunked", 7)) {
                    char next = (j + 7 < n) ? h[j + 7] : '\r';
                    if (next == '\r' || next == '\n' || next == ',' || next == ' ' || next == '\t' || next == ';') {
                        return 1;
                    }
                }
                j++;
            }
        }
    }
    return 0;
}

static inline int sting_hex_digit(char c) {
    if (c >= '0' && c <= '9') {
        return c - '0';
    }
    if (c >= 'a' && c <= 'f') {
        return c - 'a' + 10;
    }
    if (c >= 'A' && c <= 'F') {
        return c - 'A' + 10;
    }
    return -1;
}

static inline int sting_http_decode_chunked(char *body, int raw_len) {
    char *src;
    char *dst;
    char *end;
    src = body;
    dst = body;
    end = body + raw_len;
    while (1) {
        int size;
        int digits;
        int d;
        size = 0;
        digits = 0;
        if (src >= end) {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        while (src < end) {
            d = sting_hex_digit(*src);
            if (d < 0) {
                break;
            }
            digits = 1;
            if (size > 65536) {
                fprintf(stderr, "error: invalid http chunk\n");
                exit(1);
            }
            size = size * 16 + d;
            src++;
        }
        if (!digits) {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        while (src < end && *src != '\r') {
            src++;
        }
        if (src + 1 >= end || src[0] != '\r' || src[1] != '\n') {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        src += 2;
        if (size == 0) {
            return (int)(dst - body);
        }
        if (src + size + 2 > end) {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        if (dst != src) {
            memmove(dst, src, (size_t)size);
        }
        dst += size;
        src += size;
        if (src[0] != '\r' || src[1] != '\n') {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        src += 2;
    }
}

static inline void sting_http_reject_crlf(char const *s, char const *what) {
    if (!s) {
        return;
    }
    if (strchr(s, '\r') != NULL || strchr(s, '\n') != NULL) {
        fprintf(stderr, "error: invalid http %s\n", what);
        exit(1);
    }
}
"#;

const RT_HTTP_EXCHANGE: &str = r#"
static inline int sting_http_exchange(
    char const *host,
    int32_t port,
    char const *path,
    char const *method,
    char const *body,
    char const *hdr_name,
    char const *hdr_value,
    char *resp,
    int cap,
    int *status_out,
    char **body_out,
    int *body_len_out
) {
    SOCKET s;
    char req[1024];
    int nreq;
    int got;
    int r;
    int status;
    char *blank;
    int header_len;
    int cl;
    int body_len;
    int post;
    unsigned blen;
    if (!path || path[0] == '\0') {
        path = "/";
    }
    if (path[0] != '/' || strchr(path, '\r') != NULL || strchr(path, '\n') != NULL) {
        fprintf(stderr, "error: invalid http path\n");
        exit(1);
    }
    if (!method || method[0] == '\0') {
        method = "GET";
    }
    if (!body) {
        body = "";
    }
    if ((hdr_name && !hdr_value) || (!hdr_name && hdr_value)) {
        fprintf(stderr, "error: invalid http header\n");
        exit(1);
    }
    if (hdr_name) {
        if (hdr_name[0] == '\0') {
            fprintf(stderr, "error: invalid http header\n");
            exit(1);
        }
        sting_http_reject_crlf(hdr_name, "header");
        sting_http_reject_crlf(hdr_value, "header");
    }
    post = strcmp(method, "POST") == 0;
    blen = (unsigned)strlen(body);
    if (post) {
        if (hdr_name) {
            nreq = snprintf(
                req,
                sizeof(req),
                "POST %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %u\r\n%s: %s\r\n\r\n",
                path,
                host,
                port,
                blen,
                hdr_name,
                hdr_value
            );
        } else {
            nreq = snprintf(
                req,
                sizeof(req),
                "POST %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %u\r\n\r\n",
                path,
                host,
                port,
                blen
            );
        }
    } else if (hdr_name) {
        nreq = snprintf(
            req,
            sizeof(req),
            "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n%s: %s\r\n\r\n",
            path,
            host,
            port,
            hdr_name,
            hdr_value
        );
    } else {
        nreq = snprintf(
            req,
            sizeof(req),
            "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n\r\n",
            path,
            host,
            port
        );
    }
    if (nreq < 0 || nreq >= (int)sizeof(req)) {
        fprintf(stderr, "error: http request too long\n");
        exit(1);
    }
    if (post && blen > 0) {
        if (nreq + (int)blen >= (int)sizeof(req)) {
            fprintf(stderr, "error: http request too long\n");
            exit(1);
        }
        memcpy(req + nreq, body, blen);
        nreq += (int)blen;
    }
    s = sting_tcp_connect(host, port);
    if (send(s, req, nreq, 0) != nreq) {
        fprintf(stderr, "error: tcp send failed\n");
        sting_tcp_close(s);
        exit(1);
    }
    got = 0;
    while (got < cap - 1) {
        r = recv(s, resp + got, cap - 1 - got, 0);
        if (r <= 0) {
            break;
        }
        got += r;
    }
    sting_tcp_close(s);
    if (got < 12) {
        fprintf(stderr, "error: not an HTTP response\n");
        exit(1);
    }
    resp[got] = '\0';
    if (strncmp(resp, "HTTP/1.", 7) != 0
        || resp[7] < '0' || resp[7] > '9'
        || resp[8] != ' '
        || resp[9] < '0' || resp[9] > '9'
        || resp[10] < '0' || resp[10] > '9'
        || resp[11] < '0' || resp[11] > '9') {
        fprintf(stderr, "error: not an HTTP response\n");
        exit(1);
    }
    status = (resp[9] - '0') * 100 + (resp[10] - '0') * 10 + (resp[11] - '0');
    blank = strstr(resp, "\r\n\r\n");
    if (blank == NULL) {
        header_len = got;
        body_len = 0;
        *body_out = resp + got;
    } else {
        header_len = (int)(blank - resp);
        *body_out = blank + 4;
        body_len = got - (header_len + 4);
        if (body_len < 0) {
            body_len = 0;
        }
        if (sting_http_is_chunked(resp, header_len)) {
            body_len = sting_http_decode_chunked(*body_out, body_len);
        } else {
            cl = sting_http_content_length(resp, header_len);
            if (cl >= 0 && cl < body_len) {
                body_len = cl;
            }
        }
    }
    *status_out = status;
    *body_len_out = body_len;
    return got;
}
"#;

const RT_HTTP_CLIENT: &str = r#"
/* ---- HTTP client response body buffer (M5 client slice).
 * Legacy http_get/http_post/http_get_byte and friends keep their 2048-byte
 * scratch behavior and never touch this cache. The body-aware entry point is
 * sting_http_exchange_buf; the http_client_* builtins report its observations.
 * One response is cached at a time: raw body bytes in a growable heap buffer,
 * status, whether the body exceeded the configured limit (capped), and whether
 * the declared length was not fully received (truncated). Bodies larger than
 * the limit are truncated, not rejected; the handle is refreshed on each
 * fetch. http_client_last_body returns -1 when nothing is cached. */
static int32_t sting_http_client_buf_handle = 0;
static int sting_http_client_status = 0;
static int sting_http_client_capped = 0;
static int sting_http_client_truncated = 0;
static int sting_http_client_chunked = 0;
static int sting_http_client_limit = 1048576;
static int sting_http_client_valid = 0;

static inline void sting_http_client_reset(int release) {
    if (release && sting_http_client_valid && sting_http_client_buf_handle > 0) {
        buf_free(sting_http_client_buf_handle);
    }
    sting_http_client_buf_handle = 0;
    sting_http_client_status = 0;
    sting_http_client_capped = 0;
    sting_http_client_truncated = 0;
    sting_http_client_chunked = 0;
    sting_http_client_valid = 0;
}

static inline int32_t http_client_set_limit(int32_t limit) {
    if (limit < 0) {
        return -1;
    }
    sting_http_client_limit = (int)limit;
    /* Drop any cached body sized under the old limit so the next fetch and
     * http_client_last_body use the new limit. */
    if (sting_http_client_valid && sting_http_client_buf_handle > 0) {
        sting_http_client_reset(1);
    }
    return 0;
}

static inline int32_t http_client_status(void) {
    return sting_http_client_valid ? sting_http_client_status : -1;
}

static inline int32_t http_client_is_body_capped(void) {
    return sting_http_client_valid ? (sting_http_client_capped || sting_http_client_truncated || sting_http_client_chunked) : 0;
}

static inline int32_t http_client_clear(void) {
    sting_http_client_reset(1);
    return 0;
}

static inline int32_t http_client_last_body(void) {
    int32_t limit;
    if (sting_http_client_valid && sting_http_client_buf_handle > 0) {
        return sting_http_client_buf_handle;
    }
    /* Lazily create an empty cache buffer once space exists. */
    limit = sting_http_client_limit;
    if (limit < 0) {
        return -4;
    }
    if (!sting_http_client_valid) {
        sting_http_client_buf_handle = buf_new(limit);
        if (sting_http_client_buf_handle < 0) {
            return sting_http_client_buf_handle;
        }
        sting_http_client_status = 0;
        sting_http_client_capped = 0;
        sting_http_client_truncated = 0;
        sting_http_client_chunked = 0;
        sting_http_client_valid = 1;
    }
    return sting_http_client_buf_handle;
}

/* Fetch one HTTP response and collect its body into a fresh Buf handle owned
 * by the cache. Returns the HTTP status, -1 for a malformed response, or -4
 * when no Buf slot is free (the previous cached body is kept on error). */
static inline int32_t sting_http_exchange_buf(
    char const *host,
    int32_t port,
    char const *path,
    char const *method,
    char const *req_body,
    char const *hdr_name,
    char const *hdr_value,
    int32_t *status_out
) {
    SOCKET s;
    char req[1024];
    char head[16384];
    int nreq;
    int head_len;
    int status;
    char *blank;
    int header_len;
    int cl;
    int chunked;
    int read_failed;
    int i;
    int blen;
    int post;
    unsigned char *data;
    int len;
    int cap;
    int limit;
    int capped;
    int truncated;
    int32_t handle;
    limit = sting_http_client_limit;
    if (limit < 0) {
        limit = 0;
    }
    if (!path || path[0] == '\0') {
        path = "/";
    }
    if (path[0] != '/' || strchr(path, '\r') != NULL || strchr(path, '\n') != NULL) {
        fprintf(stderr, "error: invalid http path\n");
        exit(1);
    }
    if (!method || method[0] == '\0') {
        method = "GET";
    }
    if (!req_body) {
        req_body = "";
    }
    if ((hdr_name && !hdr_value) || (!hdr_name && hdr_value)) {
        fprintf(stderr, "error: invalid http header\n");
        exit(1);
    }
    if (hdr_name) {
        if (hdr_name[0] == '\0') {
            fprintf(stderr, "error: invalid http header\n");
            exit(1);
        }
        sting_http_reject_crlf(hdr_name, "header");
        sting_http_reject_crlf(hdr_value, "header");
    }
    post = strcmp(method, "POST") == 0;
    blen = (int)strlen(req_body);
    if (post && hdr_name) {
        nreq = snprintf(req, sizeof(req),
            "POST %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %d\r\n%s: %s\r\n\r\n",
            path, host, (int)port, blen, hdr_name, hdr_value);
    } else if (post) {
        nreq = snprintf(req, sizeof(req),
            "POST %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %d\r\n\r\n",
            path, host, (int)port, blen);
    } else if (hdr_name) {
        nreq = snprintf(req, sizeof(req),
            "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n%s: %s\r\n\r\n",
            path, host, (int)port, hdr_name, hdr_value);
    } else {
        nreq = snprintf(req, sizeof(req),
            "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n\r\n",
            path, host, (int)port);
    }
    if (nreq < 0 || nreq >= (int)sizeof(req)) {
        fprintf(stderr, "error: http request too long\n");
        exit(1);
    }
    if (post && blen > 0) {
        if (nreq + blen >= (int)sizeof(req)) {
            fprintf(stderr, "error: http request too long\n");
            exit(1);
        }
        memcpy(req + nreq, req_body, (size_t)blen);
        nreq += blen;
    }
    s = sting_tcp_connect(host, port);
    if (send(s, req, nreq, 0) != nreq) {
        fprintf(stderr, "error: tcp send failed\n");
        sting_tcp_close(s);
        exit(1);
    }
    head_len = 0;
    blank = NULL;
    while (head_len < (int)sizeof(head)) {
        int r = recv(s, head + head_len, (int)sizeof(head) - head_len, 0);
        if (r <= 0) {
            break;
        }
        head_len += r;
        blank = NULL;
        for (i = 0; i + 3 < head_len; i++) {
            if (head[i] == '\r' && head[i + 1] == '\n' && head[i + 2] == '\r' && head[i + 3] == '\n') {
                blank = head + i;
                break;
            }
        }
        if (blank != NULL) {
            break;
        }
    }
    if (blank == NULL) {
        sting_tcp_close(s);
        return -1;
    }
    header_len = (int)(blank - head);
    if (header_len < 12
        || strncmp(head, "HTTP/1.", 7) != 0
        || head[7] < '0' || head[7] > '9'
        || head[8] != ' '
        || head[9] < '0' || head[9] > '9'
        || head[10] < '0' || head[10] > '9'
        || head[11] < '0' || head[11] > '9') {
        sting_tcp_close(s);
        return -1;
    }
    status = (head[9] - '0') * 100 + (head[10] - '0') * 10 + (head[11] - '0');
    cl = sting_http_content_length(head, header_len);
    chunked = sting_http_is_chunked(head, header_len);
    cap = limit;
    data = (unsigned char *)malloc((size_t)cap + 1);
    if (!data) {
        sting_tcp_close(s);
        return -4;
    }
    len = 0;
    capped = 0;
    truncated = 0;
    read_failed = 0;
    {
        int already = head_len - (header_len + 4);
        if (already > 0) {
            int take = already;
            if (take > cap) {
                take = cap;
                capped = 1;
            }
            if (take > 0) {
                memcpy(data, head + header_len + 4, (size_t)take);
                len = take;
            }
        }
    }
    /* Drain the rest of the body bytes after the head. */
    while (1) {
        unsigned char chunk[4096];
        int r;
        int room;
        if (!capped && !chunked && cl >= 0 && len >= cl) {
            break;
        }
        r = recv(s, (char *)chunk, (int)sizeof(chunk), 0);
        if (r < 0) {
            read_failed = 1;
            break;
        }
        if (r == 0) {
            break;
        }
        if (capped) {
            continue;
        }
        room = cap - len;
        if (room > 0) {
            int take = r < room ? r : room;
            memcpy(data + len, chunk, (size_t)take);
            len += take;
            if (take < r) {
                capped = 1;
            }
        } else {
            capped = 1;
        }
    }
    sting_tcp_close(s);
    if (read_failed) {
        truncated = 1;
    }
    if (!chunked && cl >= 0 && len < cl) {
        truncated = 1;
    }
    if (chunked) {
        truncated = 1;
    }
    data[len] = 0;
    sting_http_client_reset(1);
    handle = sting_buf_install(data, len, cap, cap);
    if (handle < 0) {
        free(data);
        return handle;
    }
    sting_http_client_buf_handle = handle;
    sting_http_client_status = status;
    sting_http_client_capped = capped;
    sting_http_client_truncated = truncated;
    sting_http_client_chunked = chunked;
    sting_http_client_valid = 1;
    if (status_out != NULL) {
        *status_out = status;
    }
    return status;
}

/* Body-collecting client entry points: same request shapes as the legacy
 * helpers above, but they cache the response body so http_client_last_body,
 * http_client_status and http_client_is_body_capped can report it. */
static inline int32_t http_get_body(char const *host, int32_t port, char const *path) {
    return sting_http_exchange_buf(host, port, path, "GET", NULL, NULL, NULL, NULL);
}

static inline int32_t http_post_body(char const *host, int32_t port, char const *path, char const *body) {
    return sting_http_exchange_buf(host, port, path, "POST", body, NULL, NULL, NULL);
}

static inline int32_t http_get_header_body(
    char const *host,
    int32_t port,
    char const *path,
    char const *name,
    char const *value
) {
    return sting_http_exchange_buf(host, port, path, "GET", NULL, name, value, NULL);
}

static inline int32_t http_post_header_body(
    char const *host,
    int32_t port,
    char const *path,
    char const *body,
    char const *name,
    char const *value
) {
    return sting_http_exchange_buf(host, port, path, "POST", body, name, value, NULL);
}
"#;

const RT_HTTP_LEGACY: &str = r#"
static inline int32_t http_get(char const *host, int32_t port, char const *path) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "GET", NULL, NULL, NULL, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)body;
    (void)body_len;
    return (int32_t)status;
}

static inline int32_t http_post(char const *host, int32_t port, char const *path, char const *body) {
    char resp[2048];
    int status;
    char *resp_body;
    int body_len;
    sting_http_exchange(host, port, path, "POST", body, NULL, NULL, resp, (int)sizeof(resp), &status, &resp_body, &body_len);
    (void)resp_body;
    (void)body_len;
    return (int32_t)status;
}

static inline int32_t http_get_byte(char const *host, int32_t port, char const *path, int32_t index) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "GET", NULL, NULL, NULL, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)status;
    if (index < 0 || index >= body_len) {
        fprintf(stderr, "error: http body index out of range\n");
        exit(1);
    }
    return (int32_t)(unsigned char)body[index];
}

static inline int32_t http_post_byte(
    char const *host,
    int32_t port,
    char const *path,
    char const *req_body,
    int32_t index
) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "POST", req_body, NULL, NULL, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)status;
    if (index < 0 || index >= body_len) {
        fprintf(stderr, "error: http body index out of range\n");
        exit(1);
    }
    return (int32_t)(unsigned char)body[index];
}

static inline int32_t http_get_header(
    char const *host,
    int32_t port,
    char const *path,
    char const *name,
    char const *value
) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "GET", NULL, name, value, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)body;
    (void)body_len;
    return (int32_t)status;
}

static inline int32_t http_post_header(
    char const *host,
    int32_t port,
    char const *path,
    char const *body,
    char const *name,
    char const *value
) {
    char resp[2048];
    int status;
    char *resp_body;
    int body_len;
    sting_http_exchange(host, port, path, "POST", body, name, value, resp, (int)sizeof(resp), &status, &resp_body, &body_len);
    (void)resp_body;
    (void)body_len;
    return (int32_t)status;
}
"#;

const RT_THREADS: &str = r#"
#ifdef _WIN32
static inline DWORD WINAPI sting_thread_proc(LPVOID p) {
    return (DWORD)(uintptr_t)p;
}

static inline int32_t thread_val(int32_t n) {
    HANDLE h;
    DWORD code;
    h = CreateThread(NULL, 0, sting_thread_proc, (LPVOID)(uintptr_t)(uint32_t)n, 0, NULL);
    if (h == NULL) {
        fprintf(stderr, "error: thread spawn failed\n");
        exit(1);
    }
    WaitForSingleObject(h, INFINITE);
    code = 0;
    GetExitCodeThread(h, &code);
    CloseHandle(h);
    return (int32_t)code;
}

#define STING_MAX_THREADS 8
static HANDLE sting_th[STING_MAX_THREADS];
static int sting_th_live[STING_MAX_THREADS];
static CRITICAL_SECTION sting_th_lock;
static int sting_th_lock_ready;

static inline void sting_th_init(void) {
    if (!sting_th_lock_ready) {
        InitializeCriticalSection(&sting_th_lock);
        sting_th_lock_ready = 1;
    }
}

static inline DWORD WINAPI sting_spawn_proc(LPVOID p) {
    int32_t (*fn)(void) = (int32_t (*)(void))(uintptr_t)p;
    return (DWORD)(uint32_t)fn();
}

static inline int32_t sting_spawn(int32_t (*fn)(void)) {
    HANDLE h;
    int i;
    sting_th_init();
    EnterCriticalSection(&sting_th_lock);
    for (i = 0; i < STING_MAX_THREADS; i++) {
        if (!sting_th_live[i]) {
            h = CreateThread(NULL, 0, sting_spawn_proc, (LPVOID)(uintptr_t)fn, 0, NULL);
            if (h == NULL) {
                LeaveCriticalSection(&sting_th_lock);
                fprintf(stderr, "error: thread spawn failed\n");
                exit(1);
            }
            sting_th[i] = h;
            sting_th_live[i] = 1;
            LeaveCriticalSection(&sting_th_lock);
            return (int32_t)(i + 1);
        }
    }
    LeaveCriticalSection(&sting_th_lock);
    fprintf(stderr, "error: too many threads\n");
    exit(1);
    return 0;
}

typedef struct StingSpawnThunk { int32_t (*fn)(void *); void *arg; } StingSpawnThunk;
static inline DWORD WINAPI sting_spawn_arg_proc(LPVOID p) {
    StingSpawnThunk *t = (StingSpawnThunk *)p;
    int32_t (*fn)(void *) = t->fn;
    void *arg = t->arg;
    free(t);
    return (DWORD)(uint32_t)fn(arg);
}
static inline int32_t sting_spawn_arg(int32_t (*fn)(void *), void *arg) {
    HANDLE h;
    int i;
    StingSpawnThunk *t = (StingSpawnThunk *)malloc(sizeof(StingSpawnThunk));
    if (!t) { free(arg); fprintf(stderr, "error: out of memory\n"); exit(1); }
    t->fn = fn;
    t->arg = arg;
    sting_th_init();
    EnterCriticalSection(&sting_th_lock);
    for (i = 0; i < STING_MAX_THREADS; i++) {
        if (!sting_th_live[i]) {
            h = CreateThread(NULL, 0, sting_spawn_arg_proc, (LPVOID)t, 0, NULL);
            if (h == NULL) {
                LeaveCriticalSection(&sting_th_lock);
                free(t);
                free(arg);
                fprintf(stderr, "error: thread spawn failed\n");
                exit(1);
            }
            sting_th[i] = h;
            sting_th_live[i] = 1;
            LeaveCriticalSection(&sting_th_lock);
            return (int32_t)(i + 1);
        }
    }
    LeaveCriticalSection(&sting_th_lock);
    free(t);
    free(arg);
    fprintf(stderr, "error: too many threads\n");
    exit(1);
    return 0;
}

static inline int32_t join(int32_t handle) {
    int i;
    HANDLE h;
    DWORD code;
    sting_th_init();
    i = handle - 1;
    EnterCriticalSection(&sting_th_lock);
    if (handle < 1 || handle > STING_MAX_THREADS || !sting_th_live[i]) {
        LeaveCriticalSection(&sting_th_lock);
        fprintf(stderr, "error: invalid thread handle\n");
        exit(1);
    }
    sting_th_live[i] = 0;
    h = sting_th[i];
    LeaveCriticalSection(&sting_th_lock);
    WaitForSingleObject(h, INFINITE);
    code = 0;
    GetExitCodeThread(h, &code);
    CloseHandle(h);
    return (int32_t)code;
}
#else
static inline void *sting_thread_proc(void *p) {
    return p;
}

static inline int32_t thread_val(int32_t n) {
    pthread_t th;
    void *res = NULL;
    if (pthread_create(&th, NULL, sting_thread_proc, (void *)(uintptr_t)(uint32_t)n) != 0) {
        fprintf(stderr, "error: thread spawn failed\n");
        exit(1);
    }
    pthread_join(th, &res);
    return (int32_t)(uint32_t)(uintptr_t)res;
}

#define STING_MAX_THREADS 8
static pthread_t sting_th[STING_MAX_THREADS];
static int sting_th_live[STING_MAX_THREADS];
static pthread_mutex_t sting_th_lock = PTHREAD_MUTEX_INITIALIZER;

static inline void *sting_spawn_proc(void *p) {
    int32_t (*fn)(void) = (int32_t (*)(void))(uintptr_t)p;
    return (void *)(uintptr_t)(uint32_t)fn();
}

static inline int32_t sting_spawn(int32_t (*fn)(void)) {
    pthread_t th;
    int i;
    pthread_mutex_lock(&sting_th_lock);
    for (i = 0; i < STING_MAX_THREADS; i++) {
        if (!sting_th_live[i]) {
            if (pthread_create(&th, NULL, sting_spawn_proc, (void *)(uintptr_t)fn) != 0) {
                pthread_mutex_unlock(&sting_th_lock);
                fprintf(stderr, "error: thread spawn failed\n");
                exit(1);
            }
            sting_th[i] = th;
            sting_th_live[i] = 1;
            pthread_mutex_unlock(&sting_th_lock);
            return (int32_t)(i + 1);
        }
    }
    pthread_mutex_unlock(&sting_th_lock);
    fprintf(stderr, "error: too many threads\n");
    exit(1);
    return 0;
}

typedef struct StingSpawnThunk { int32_t (*fn)(void *); void *arg; } StingSpawnThunk;
static inline void *sting_spawn_arg_proc(void *p) {
    StingSpawnThunk *t = (StingSpawnThunk *)p;
    int32_t (*fn)(void *) = t->fn;
    void *arg = t->arg;
    free(t);
    return (void *)(uintptr_t)(uint32_t)fn(arg);
}
static inline int32_t sting_spawn_arg(int32_t (*fn)(void *), void *arg) {
    pthread_t th;
    int i;
    StingSpawnThunk *t = (StingSpawnThunk *)malloc(sizeof(StingSpawnThunk));
    if (!t) { free(arg); fprintf(stderr, "error: out of memory\n"); exit(1); }
    t->fn = fn;
    t->arg = arg;
    pthread_mutex_lock(&sting_th_lock);
    for (i = 0; i < STING_MAX_THREADS; i++) {
        if (!sting_th_live[i]) {
            if (pthread_create(&th, NULL, sting_spawn_arg_proc, (void *)t) != 0) {
                pthread_mutex_unlock(&sting_th_lock);
                free(t);
                free(arg);
                fprintf(stderr, "error: thread spawn failed\n");
                exit(1);
            }
            sting_th[i] = th;
            sting_th_live[i] = 1;
            pthread_mutex_unlock(&sting_th_lock);
            return (int32_t)(i + 1);
        }
    }
    pthread_mutex_unlock(&sting_th_lock);
    free(t);
    free(arg);
    fprintf(stderr, "error: too many threads\n");
    exit(1);
    return 0;
}

static inline int32_t join(int32_t handle) {
    int i;
    pthread_t th;
    void *res = NULL;
    i = handle - 1;
    pthread_mutex_lock(&sting_th_lock);
    if (handle < 1 || handle > STING_MAX_THREADS || !sting_th_live[i]) {
        pthread_mutex_unlock(&sting_th_lock);
        fprintf(stderr, "error: invalid thread handle\n");
        exit(1);
    }
    sting_th_live[i] = 0;
    th = sting_th[i];
    pthread_mutex_unlock(&sting_th_lock);
    pthread_join(th, &res);
    return (int32_t)(uint32_t)(uintptr_t)res;
}
#endif
"#;

const RT_STR: &str = r#"
/* ---- Minimal string helpers over NUL-terminated `str` values ---- */
static inline int32_t str_len(char const *s) {
    if (!s) {
        return -1;
    }
    return (int32_t)strlen(s);
}

static inline int32_t str_byte(char const *s, int32_t index) {
    size_t n;
    if (!s) {
        return -1;
    }
    n = strlen(s);
    if (index < 0 || (size_t)index >= n) {
        return -3;
    }
    return (int32_t)(unsigned char)s[index];
}

static inline int32_t str_contains(char const *s, char const *needle) {
    return s && needle && strstr(s, needle) != NULL;
}

static inline int32_t str_eq(char const *a, char const *b) {
    if (!a || !b) {
        return 0;
    }
    return strcmp(a, b) == 0 ? 1 : 0;
}

static inline int32_t str_starts_with(char const *s, char const *prefix) {
    size_t pn;
    if (!s || !prefix) {
        return 0;
    }
    pn = strlen(prefix);
    return strncmp(s, prefix, pn) == 0 ? 1 : 0;
}

/* M67: exact RFC 3629 UTF-8 validation and scalar counting. */
static inline int32_t sting_utf8_step(unsigned char const *p, int32_t *out_bytes) {
    unsigned char b0 = p[0];
    if (b0 < 0x80u) {
        *out_bytes = 1;
        return 1;
    }
    if (b0 >= 0xC2u && b0 <= 0xDFu) {
        unsigned char b1 = p[1];
        if ((b1 & 0xC0u) != 0x80u) return 0;
        *out_bytes = 2;
        return 1;
    }
    if (b0 >= 0xE0u && b0 <= 0xEFu) {
        unsigned char b1 = p[1];
        unsigned char b2 = p[2];
        if ((b1 & 0xC0u) != 0x80u || (b2 & 0xC0u) != 0x80u) return 0;
        if (b0 == 0xE0u && b1 < 0xA0u) return 0; /* overlong */
        if (b0 == 0xEDu && b1 >= 0xA0u) return 0; /* UTF-16 surrogate */
        *out_bytes = 3;
        return 1;
    }
    if (b0 >= 0xF0u && b0 <= 0xF4u) {
        unsigned char b1 = p[1];
        unsigned char b2 = p[2];
        unsigned char b3 = p[3];
        if ((b1 & 0xC0u) != 0x80u || (b2 & 0xC0u) != 0x80u || (b3 & 0xC0u) != 0x80u) return 0;
        if (b0 == 0xF0u && b1 < 0x90u) return 0; /* overlong */
        if (b0 == 0xF4u && b1 > 0x8Fu) return 0; /* > U+10FFFF */
        *out_bytes = 4;
        return 1;
    }
    return 0;
}

static inline int32_t str_is_utf8_len(unsigned char const *p, size_t n) {
    size_t i = 0;
    while (i < n) {
        int32_t step = 0;
        unsigned char buf[4] = {0, 0, 0, 0};
        size_t rem = n - i;
        size_t k;
        for (k = 0; k < 4 && k < rem; k++) buf[k] = p[i + k];
        if (!sting_utf8_step(buf, &step) || (size_t)step > rem) return 0;
        i += (size_t)step;
    }
    return 1;
}

static inline int32_t str_char_count_len(unsigned char const *p, size_t n) {
    size_t i = 0;
    int32_t count = 0;
    while (i < n) {
        int32_t step = 0;
        unsigned char buf[4] = {0, 0, 0, 0};
        size_t rem = n - i;
        size_t k;
        for (k = 0; k < 4 && k < rem; k++) buf[k] = p[i + k];
        if (!sting_utf8_step(buf, &step) || (size_t)step > rem) return -1;
        i += (size_t)step;
        count++;
    }
    return count;
}

static inline int32_t str_is_utf8(char const *s) {
    if (!s) return 0;
    return str_is_utf8_len((unsigned char const *)s, strlen(s));
}

static inline int32_t str_char_count(char const *s) {
    if (!s) return -1;
    return str_char_count_len((unsigned char const *)s, strlen(s));
}

static inline int32_t str_find(char const *haystack, char const *needle) {
    char const *found;
    if (!haystack || !needle) return -1;
    if (needle[0] == '\0') return 0;
    found = strstr(haystack, needle);
    if (!found) return -1;
    return (int32_t)(found - haystack);
}

static inline int32_t str_cmp(char const *a, char const *b) {
    int r;
    if (a == b) return 0;
    if (!a) return -1;
    if (!b) return 1;
    r = strcmp(a, b);
    return r < 0 ? -1 : (r > 0 ? 1 : 0);
}
"#;

const RT_ARENA: &str = r#"
/* M97: non-Copy bump region allocator (zero global slot cap, auto-Drop). */
typedef struct sting_arena {
    uint8_t *data;
    int32_t used;
    int32_t cap;
} sting_arena;

static inline sting_arena sting_arena_new(int32_t cap) {
    if (cap <= 0) {
        fprintf(stderr, "error: arena capacity must be positive\n");
        exit(1);
    }
    uint8_t *p = (uint8_t *)malloc((size_t)cap);
    if (!p) {
        fprintf(stderr, "error: out of memory\n");
        exit(1);
    }
    return (sting_arena){ .data = p, .used = 0, .cap = cap };
}

static inline int32_t sting_arena_used(const sting_arena *a) { return a->used; }
static inline int32_t sting_arena_cap(const sting_arena *a) { return a->cap; }
static inline int32_t sting_arena_remaining(const sting_arena *a) { return a->cap - a->used; }
static inline void sting_arena_reset(sting_arena *a) { a->used = 0; }
static inline void sting_arena_free(sting_arena *a) {
    if (a->data) {
        free(a->data);
        a->data = NULL;
    }
    a->used = 0;
    a->cap = 0;
}

static inline int32_t sting_arena_push_u8(sting_arena *a, int32_t v) {
    if (!a->data || a->cap - a->used < 1) return -1;
    int32_t off = a->used;
    a->data[off] = (uint8_t)((uint32_t)v & 0xffu);
    a->used = off + 1;
    return off;
}

static inline int32_t sting_arena_push_u32_le(sting_arena *a, uint32_t v) {
    if (!a->data || a->cap - a->used < 4) return -1;
    int32_t off = a->used;
    a->data[off + 0] = (uint8_t)(v & 0xffu);
    a->data[off + 1] = (uint8_t)((v >> 8) & 0xffu);
    a->data[off + 2] = (uint8_t)((v >> 16) & 0xffu);
    a->data[off + 3] = (uint8_t)((v >> 24) & 0xffu);
    a->used = off + 4;
    return off;
}

static inline int32_t sting_arena_push_i32_le(sting_arena *a, int32_t v) {
    return sting_arena_push_u32_le(a, (uint32_t)v);
}

static inline int32_t sting_arena_push_i64_le(sting_arena *a, int64_t v) {
    if (!a->data || a->cap - a->used < 8) return -1;
    uint64_t u = (uint64_t)v;
    int32_t off = a->used;
    for (int i = 0; i < 8; i++) {
        a->data[off + i] = (uint8_t)((u >> (i * 8)) & 0xffu);
    }
    a->used = off + 8;
    return off;
}

static inline int32_t sting_arena_push_str(sting_arena *a, char const *s) {
    if (!a->data || !s) return -1;
    size_t n = strlen(s);
    if (n > (size_t)(a->cap - a->used)) return -1;
    int32_t off = a->used;
    if (n > 0) memcpy(a->data + off, s, n);
    a->used = off + (int32_t)n;
    return off;
}

static inline void sting_arena_check_bounds(const sting_arena *a, int32_t off, int32_t len) {
    if (!a->data || off < 0 || len < 0 || a->used < off || a->used - off < len) {
        fprintf(stderr, "error: arena index out of bounds\n");
        exit(1);
    }
}

static inline int32_t sting_arena_get_u8(const sting_arena *a, int32_t off) {
    sting_arena_check_bounds(a, off, 1);
    return (int32_t)a->data[off];
}

static inline uint32_t sting_arena_get_u32_le(const sting_arena *a, int32_t off) {
    sting_arena_check_bounds(a, off, 4);
    return ((uint32_t)a->data[off + 0])
         | ((uint32_t)a->data[off + 1] << 8)
         | ((uint32_t)a->data[off + 2] << 16)
         | ((uint32_t)a->data[off + 3] << 24);
}

static inline int32_t sting_arena_get_i32_le(const sting_arena *a, int32_t off) {
    return (int32_t)sting_arena_get_u32_le(a, off);
}

static inline int64_t sting_arena_get_i64_le(const sting_arena *a, int32_t off) {
    sting_arena_check_bounds(a, off, 8);
    uint64_t u = 0;
    for (int i = 0; i < 8; i++) {
        u |= ((uint64_t)a->data[off + i]) << (i * 8);
    }
    return (int64_t)u;
}
"#;

const RT_SIMD: &str = r#"
/* M101: portable SIMD vec4i32 (16 B) and vec4f64 (32 B). */
#if defined(__GNUC__) || defined(__clang__)
typedef uint32_t sting_vec4i32_v __attribute__((vector_size(16)));
typedef double sting_vec4f64_v __attribute__((vector_size(32)));
typedef struct sting_vec4i32 { sting_vec4i32_v v; } sting_vec4i32;
typedef struct sting_vec4f64 { sting_vec4f64_v v; } sting_vec4f64;

static inline sting_vec4i32 sting_vec4i32_new(int32_t a, int32_t b, int32_t c, int32_t d) {
    sting_vec4i32_v t = { (uint32_t)a, (uint32_t)b, (uint32_t)c, (uint32_t)d };
    sting_vec4i32 r;
    r.v = t;
    return r;
}
static inline sting_vec4i32 sting_vec4i32_splat(int32_t x) {
    uint32_t u = (uint32_t)x;
    sting_vec4i32_v t = { u, u, u, u };
    sting_vec4i32 r;
    r.v = t;
    return r;
}
static inline sting_vec4i32 sting_vec4i32_add(sting_vec4i32 a, sting_vec4i32 b) {
    sting_vec4i32 r; r.v = a.v + b.v; return r;
}
static inline sting_vec4i32 sting_vec4i32_sub(sting_vec4i32 a, sting_vec4i32 b) {
    sting_vec4i32 r; r.v = a.v - b.v; return r;
}
static inline sting_vec4i32 sting_vec4i32_mul(sting_vec4i32 a, sting_vec4i32 b) {
    sting_vec4i32 r; r.v = a.v * b.v; return r;
}

static inline sting_vec4f64 sting_vec4f64_new(double a, double b, double c, double d) {
    sting_vec4f64_v t = { a, b, c, d };
    sting_vec4f64 r;
    r.v = t;
    return r;
}
static inline sting_vec4f64 sting_vec4f64_splat(double x) {
    sting_vec4f64_v t = { x, x, x, x };
    sting_vec4f64 r;
    r.v = t;
    return r;
}
static inline sting_vec4f64 sting_vec4f64_add(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r; r.v = a.v + b.v; return r;
}
static inline sting_vec4f64 sting_vec4f64_sub(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r; r.v = a.v - b.v; return r;
}
static inline sting_vec4f64 sting_vec4f64_mul(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r; r.v = a.v * b.v; return r;
}
static inline sting_vec4f64 sting_vec4f64_div(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r; r.v = a.v / b.v; return r;
}
#else
typedef struct sting_vec4i32 { uint32_t v[4]; } sting_vec4i32;
typedef struct sting_vec4f64 { double v[4]; } sting_vec4f64;

static inline sting_vec4i32 sting_vec4i32_new(int32_t a, int32_t b, int32_t c, int32_t d) {
    sting_vec4i32 r;
    r.v[0] = (uint32_t)a; r.v[1] = (uint32_t)b; r.v[2] = (uint32_t)c; r.v[3] = (uint32_t)d;
    return r;
}
static inline sting_vec4i32 sting_vec4i32_splat(int32_t x) {
    uint32_t u = (uint32_t)x;
    sting_vec4i32 r;
    r.v[0] = u; r.v[1] = u; r.v[2] = u; r.v[3] = u;
    return r;
}
static inline sting_vec4i32 sting_vec4i32_add(sting_vec4i32 a, sting_vec4i32 b) {
    sting_vec4i32 r;
    for (int i = 0; i < 4; i++) r.v[i] = a.v[i] + b.v[i];
    return r;
}
static inline sting_vec4i32 sting_vec4i32_sub(sting_vec4i32 a, sting_vec4i32 b) {
    sting_vec4i32 r;
    for (int i = 0; i < 4; i++) r.v[i] = a.v[i] - b.v[i];
    return r;
}
static inline sting_vec4i32 sting_vec4i32_mul(sting_vec4i32 a, sting_vec4i32 b) {
    sting_vec4i32 r;
    for (int i = 0; i < 4; i++) r.v[i] = a.v[i] * b.v[i];
    return r;
}

static inline sting_vec4f64 sting_vec4f64_new(double a, double b, double c, double d) {
    sting_vec4f64 r;
    r.v[0] = a; r.v[1] = b; r.v[2] = c; r.v[3] = d;
    return r;
}
static inline sting_vec4f64 sting_vec4f64_splat(double x) {
    sting_vec4f64 r;
    r.v[0] = x; r.v[1] = x; r.v[2] = x; r.v[3] = x;
    return r;
}
static inline sting_vec4f64 sting_vec4f64_add(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r;
    for (int i = 0; i < 4; i++) r.v[i] = a.v[i] + b.v[i];
    return r;
}
static inline sting_vec4f64 sting_vec4f64_sub(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r;
    for (int i = 0; i < 4; i++) r.v[i] = a.v[i] - b.v[i];
    return r;
}
static inline sting_vec4f64 sting_vec4f64_mul(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r;
    for (int i = 0; i < 4; i++) r.v[i] = a.v[i] * b.v[i];
    return r;
}
static inline sting_vec4f64 sting_vec4f64_div(sting_vec4f64 a, sting_vec4f64 b) {
    sting_vec4f64 r;
    for (int i = 0; i < 4; i++) r.v[i] = a.v[i] / b.v[i];
    return r;
}
#endif

static inline void sting_vec4_trap(void) {
#ifdef STING_FREESTANDING
    sting_fs_trap();
#else
    fprintf(stderr, "error: index out of bounds\n");
    exit(1);
#endif
}

static inline int32_t sting_vec4i32_lane(sting_vec4i32 a, int32_t i) {
    if (i < 0 || i >= 4) { sting_vec4_trap(); return 0; }
    return (int32_t)a.v[i];
}
static inline int32_t sting_vec4i32_sum(sting_vec4i32 a) {
    return (int32_t)(a.v[0] + a.v[1] + a.v[2] + a.v[3]);
}
static inline int32_t sting_vec4i32_dot(sting_vec4i32 a, sting_vec4i32 b) {
    return sting_vec4i32_sum(sting_vec4i32_mul(a, b));
}

static inline double sting_vec4f64_lane(sting_vec4f64 a, int32_t i) {
    if (i < 0 || i >= 4) { sting_vec4_trap(); return 0.0; }
    return a.v[i];
}
static inline double sting_vec4f64_sum(sting_vec4f64 a) {
    return (a.v[0] + a.v[1]) + (a.v[2] + a.v[3]);
}
static inline double sting_vec4f64_dot(sting_vec4f64 a, sting_vec4f64 b) {
    return sting_vec4f64_sum(sting_vec4f64_mul(a, b));
}
"#;

const RT_CONV: &str = r#"
/* M108: Pure needs() integer <-> String conversions (strict ASCII, zero strtol/UB). */
static inline sting_string sting_u64_to_str(uint64_t x) {
    char tmp[32];
    int32_t n = 0;
    if (x == 0) {
        tmp[n++] = '0';
    } else {
        while (x > 0) {
            tmp[n++] = (char)('0' + (x % 10ULL));
            x /= 10ULL;
        }
    }
    char *p = (char *)malloc((size_t)n + 1);
    if (!p) { fprintf(stderr, "error: out of memory\n"); exit(1); }
    for (int32_t i = 0; i < n; i++) p[i] = tmp[n - 1 - i];
    p[n] = '\0';
    return (sting_string){ .data = p, .len = n, .cap = n + 1 };
}

static inline sting_string sting_i64_to_str(int64_t x) {
    if (x >= 0) return sting_u64_to_str((uint64_t)x);
    uint64_t mag = (uint64_t)(-(x + 1)) + 1ULL;
    sting_string u = sting_u64_to_str(mag);
    char *p = (char *)malloc((size_t)u.len + 2);
    if (!p) { sting_string_free(&u); fprintf(stderr, "error: out of memory\n"); exit(1); }
    p[0] = '-';
    memcpy(p + 1, u.data, (size_t)u.len + 1);
    int32_t len = u.len + 1;
    sting_string_free(&u);
    return (sting_string){ .data = p, .len = len, .cap = len + 1 };
}

static inline sting_string sting_i32_to_str(int32_t x) {
    return sting_i64_to_str((int64_t)x);
}

static inline int32_t sting_str_parse_i64_raw(char const *s, int64_t *out) {
    if (!s || s[0] == '\0') return 1;
    int neg = 0;
    size_t i = 0;
    if (s[0] == '-') {
        neg = 1;
        i = 1;
        if (s[i] == '\0') return 1;
    }
    uint64_t limit = neg ? ((uint64_t)INT64_MAX + 1ULL) : (uint64_t)INT64_MAX;
    uint64_t acc = 0;
    int overflow = 0;
    for (; s[i] != '\0'; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c < '0' || c > '9') return 1;
        uint64_t d = (uint64_t)(c - '0');
        if (acc > (limit - d) / 10ULL) {
            overflow = 1;
        } else {
            acc = acc * 10ULL + d;
        }
    }
    if (overflow) return 2;
    if (neg) {
        if (acc == (uint64_t)INT64_MAX + 1ULL) {
            *out = INT64_MIN;
        } else {
            *out = -(int64_t)acc;
        }
    } else {
        *out = (int64_t)acc;
    }
    return 0;
}

static inline int32_t sting_str_parse_i32_raw(char const *s, int32_t *out) {
    int64_t v = 0;
    int32_t err = sting_str_parse_i64_raw(s, &v);
    if (err != 0) return err;
    if (v < (int64_t)INT32_MIN || v > (int64_t)INT32_MAX) return 2;
    *out = (int32_t)v;
    return 0;
}
"#;

const RT_ARENA_SLICE_STR: &str = r#"
static inline sting_string sting_arena_slice_str(const sting_arena *a, int32_t off, int32_t len) {
    sting_arena_check_bounds(a, off, len);
    if (len > INT32_MAX - 1) {
        fprintf(stderr, "error: arena index out of bounds\n");
        exit(1);
    }
    char *p = (char *)malloc((size_t)len + 1);
    if (!p) {
        fprintf(stderr, "error: out of memory\n");
        exit(1);
    }
    if (len > 0) memcpy(p, a->data + off, (size_t)len);
    p[len] = '\0';
    return (sting_string){ .data = p, .len = len, .cap = len + 1 };
}
"#;

const RT_OWNED_STR: &str = r#"
/* M67: owned growable UTF-8-capable byte string (always NUL-terminated for as_str). */
typedef struct sting_string {
    char *data;
    int32_t len;
    int32_t cap;
} sting_string;

static inline void sting_string_reserve(sting_string *s, int32_t extra) {
    if (extra < 0 || s->len > INT32_MAX - extra - 1) {
        fprintf(stderr, "error: string capacity overflow\n");
        exit(1);
    }
    int32_t need = s->len + extra + 1;
    if (need <= s->cap) return;
    int32_t ncap = s->cap == 0 ? 16 : s->cap;
    while (ncap < need) {
        if (ncap > INT32_MAX / 2) {
            ncap = need;
            break;
        }
        ncap *= 2;
    }
    char *nd = (char *)realloc(s->data, (size_t)ncap);
    if (!nd) {
        fprintf(stderr, "error: out of memory\n");
        exit(1);
    }
    s->data = nd;
    s->cap = ncap;
}

static inline sting_string sting_string_new(void) {
    return (sting_string){ .data = NULL, .len = 0, .cap = 0 };
}

static inline void sting_string_push_str(sting_string *s, char const *src) {
    if (!src) return;
    size_t n = strlen(src);
    if (n == 0) return;
    if (n > (size_t)INT32_MAX) {
        fprintf(stderr, "error: string capacity overflow\n");
        exit(1);
    }
    sting_string_reserve(s, (int32_t)n);
    memcpy(s->data + s->len, src, n);
    s->len += (int32_t)n;
    s->data[s->len] = '\0';
}

static inline sting_string sting_string_from(char const *src) {
    sting_string s = sting_string_new();
    sting_string_push_str(&s, src);
    return s;
}

static inline void sting_string_push_byte(sting_string *s, int32_t b) {
    if (b < 0 || b > 255) {
        fprintf(stderr, "error: byte value out of range\n");
        exit(1);
    }
    sting_string_reserve(s, 1);
    s->data[s->len++] = (char)(unsigned char)b;
    s->data[s->len] = '\0';
}

static inline char const *sting_string_as_str(sting_string const *s) {
    return s->data ? s->data : "";
}

static inline int32_t sting_string_len(sting_string const *s) {
    return s->len;
}

static inline int32_t sting_string_is_empty(sting_string const *s) {
    return s->len == 0;
}

static inline void sting_string_clear(sting_string *s) {
    s->len = 0;
    if (s->data) s->data[0] = '\0';
}

static inline void sting_string_free(sting_string *s) {
    free(s->data);
    s->data = NULL;
    s->len = 0;
    s->cap = 0;
}

static inline int32_t sting_string_is_utf8(sting_string const *s) {
    if (!s->data || s->len == 0) return 1;
    return str_is_utf8_len((unsigned char const *)s->data, (size_t)s->len);
}

static inline int32_t sting_string_char_count(sting_string const *s) {
    if (!s->data || s->len == 0) return 0;
    return str_char_count_len((unsigned char const *)s->data, (size_t)s->len);
}

static inline sting_string sting_slice_to_string(char const *p, size_t n, int32_t start, int32_t len) {
    sting_string out;
    if (!p || start < 0 || len < 0 || (size_t)start > n || (size_t)len > n - (size_t)start) {
        fprintf(stderr, "error: index out of bounds\n");
        exit(1);
    }
    out = sting_string_new();
    if (len > 0) {
        sting_string_reserve(&out, len);
        memcpy(out.data, p + (size_t)start, (size_t)len);
        out.len = len;
        out.data[len] = '\0';
    }
    return out;
}

static inline sting_string str_slice(char const *s, int32_t start, int32_t len) {
    if (!s) {
        fprintf(stderr, "error: index out of bounds\n");
        exit(1);
    }
    return sting_slice_to_string(s, strlen(s), start, len);
}
"#;

const RT_BUF_TO_STR: &str = r#"
static inline sting_string buf_to_str(int32_t handle, int32_t start, int32_t len) {
    StingBuf *b;
    if (handle < 0) {
        fprintf(stderr, "error: invalid buffer handle\n");
        exit(1);
    }
    b = sting_buf_slot(handle);
    if (!b) {
        fprintf(stderr, "error: invalid buffer handle\n");
        exit(1);
    }
    return sting_slice_to_string((char const *)b->data, (size_t)b->len, start, len);
}
"#;

const RT_HTTP_SERVER: &str = r#"
/* ---- Bounded, loopback-only HTTP/1.1 server slice.
 * Listener handles are 1..8, request handles are 1..16, 0 is "no request
 * yet" and negative values are errors. The server handles one request at a
 * time (sequential), reads at most 16 KiB of request head, enforces the
 * listener's body limit with 413, uses 5 s socket I/O timeouts, supports
 * Content-Length bodies only, and always closes the connection after one
 * response. It binds loopback only. Bodies are never decoded as chunked. */
#define STING_HTTP_MAX_LISTENERS 8
#define STING_HTTP_MAX_CONNS 16
#define STING_HTTP_MAX_HEADER 16384
#define STING_HTTP_MAX_BODY_LIMIT (16 * 1024 * 1024)
#define STING_HTTP_IO_TIMEOUT_MS 5000
#define STING_HTTP_ACCEPT_BACKLOG 32

typedef struct StingHttpListener {
    int used;
    SOCKET sock;
    int port;
    int body_limit;
} StingHttpListener;

typedef struct StingHttpReq {
    int used;
    SOCKET sock;
    char method[16];
    char path[2048];
    char *headers;
    int headers_len;
    unsigned char *body;
    int body_len;
    char scratch[2048];
} StingHttpReq;

static StingHttpListener sting_http_listeners[STING_HTTP_MAX_LISTENERS];
static StingHttpReq sting_http_reqs[STING_HTTP_MAX_CONNS];
static int sting_http_wsa_refs = 0;

static inline int sting_http_wsa_acquire(void) {
    WSADATA wsa;
    if (sting_http_wsa_refs == 0) {
        if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
            return -1;
        }
    }
    sting_http_wsa_refs += 1;
    return 0;
}

static inline void sting_http_wsa_release(void) {
    if (sting_http_wsa_refs > 0) {
        sting_http_wsa_refs -= 1;
        if (sting_http_wsa_refs == 0) {
            WSACleanup();
        }
    }
}

static inline StingHttpListener *sting_http_listener_slot(int32_t handle) {
    int i = handle - 1;
    if (handle < 1 || i >= STING_HTTP_MAX_LISTENERS || !sting_http_listeners[i].used) {
        return NULL;
    }
    return &sting_http_listeners[i];
}

static inline StingHttpReq *sting_http_req_slot(int32_t handle) {
    int i = handle - 1;
    if (handle < 1 || i >= STING_HTTP_MAX_CONNS || !sting_http_reqs[i].used) {
        return NULL;
    }
    return &sting_http_reqs[i];
}

static inline char const *sting_http_reason(int status) {
    switch (status) {
        case 200: return "OK";
        case 201: return "Created";
        case 204: return "No Content";
        case 400: return "Bad Request";
        case 401: return "Unauthorized";
        case 403: return "Forbidden";
        case 404: return "Not Found";
        case 405: return "Method Not Allowed";
        case 408: return "Request Timeout";
        case 411: return "Length Required";
        case 413: return "Payload Too Large";
        case 431: return "Request Header Fields Too Large";
        case 500: return "Internal Server Error";
        case 501: return "Not Implemented";
        case 503: return "Service Unavailable";
        case 505: return "HTTP Version Not Supported";
        default: return "Status";
    }
}

static inline int sting_http_send_all(SOCKET s, void const *data, int n) {
    char const *p = (char const *)data;
    while (n > 0) {
#ifdef MSG_NOSIGNAL
        int w = send(s, p, n, MSG_NOSIGNAL);
#else
        int w = send(s, p, n, 0);
#endif
        if (w <= 0) {
            return -1;
        }
        p += w;
        n -= w;
    }
    return 0;
}

static inline void sting_http_reject(SOCKET s, int status, char const *body) {
    char head[512];
    int hn;
    int bn = body ? (int)strlen(body) : 0;
    hn = snprintf(head, sizeof(head),
                  "HTTP/1.1 %d %s\r\nContent-Type: text/plain; charset=utf-8\r\n"
                  "Content-Length: %d\r\nConnection: close\r\n\r\n",
                  status, sting_http_reason(status), bn);
    if (hn > 0 && (size_t)hn < sizeof(head)) {
        (void)sting_http_send_all(s, head, hn);
        if (bn > 0) {
            (void)sting_http_send_all(s, body, bn);
        }
    }
    (void)shutdown(s, SD_SEND);
}

static inline int sting_http_ieq_n(char const *a, char const *b, size_t n) {
    size_t i;
    for (i = 0; i < n; i++) {
        char c = a[i];
        char d = b[i];
        if (c >= 'A' && c <= 'Z') c = (char)(c - 'A' + 'a');
        if (d >= 'A' && d <= 'Z') d = (char)(d - 'A' + 'a');
        if (c != d) return 0;
    }
    return 1;
}

static inline int32_t http_listen(int32_t port, int32_t body_limit) {
    int i;
    SOCKET s;
    struct sockaddr_in addr;
#ifdef _WIN32
    int addr_len;
#else
    socklen_t addr_len;
#endif
    if (port < 0 || port > 65535) return -1;
    if (body_limit < 0 || body_limit > STING_HTTP_MAX_BODY_LIMIT) return -1;
    for (i = 0; i < STING_HTTP_MAX_LISTENERS; i++) {
        if (!sting_http_listeners[i].used) break;
    }
    if (i == STING_HTTP_MAX_LISTENERS) return -4;
    if (sting_http_wsa_acquire() != 0) return -2;
    s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if (s == INVALID_SOCKET) {
        sting_http_wsa_release();
        return -2;
    }
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons((unsigned short)port);
    if (bind(s, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        closesocket(s);
        sting_http_wsa_release();
        return -2;
    }
    if (listen(s, STING_HTTP_ACCEPT_BACKLOG) != 0) {
        closesocket(s);
        sting_http_wsa_release();
        return -2;
    }
#ifdef _WIN32
    addr_len = (int)sizeof(addr);
#else
    addr_len = (socklen_t)sizeof(addr);
#endif
    memset(&addr, 0, sizeof(addr));
    if (getsockname(s, (struct sockaddr *)&addr, &addr_len) != 0) {
        closesocket(s);
        sting_http_wsa_release();
        return -2;
    }
    sting_http_listeners[i].used = 1;
    sting_http_listeners[i].sock = s;
    sting_http_listeners[i].port = (int)ntohs(addr.sin_port);
    sting_http_listeners[i].body_limit = body_limit;
    return (int32_t)(i + 1);
}

static inline int32_t http_listen_port(int32_t listener) {
    StingHttpListener *l = sting_http_listener_slot(listener);
    if (!l) return -1;
    return (int32_t)l->port;
}

static inline int32_t http_listener_close(int32_t listener) {
    StingHttpListener *l = sting_http_listener_slot(listener);
    if (!l) return -1;
    closesocket(l->sock);
    l->sock = INVALID_SOCKET;
    l->used = 0;
    l->port = 0;
    l->body_limit = 0;
    sting_http_wsa_release();
    return 0;
}

static inline void sting_http_free_req(StingHttpReq *r) {
    if (!r) return;
    if (r->sock != INVALID_SOCKET) {
        (void)shutdown(r->sock, SD_SEND);
        closesocket(r->sock);
    }
    free(r->headers);
    free(r->body);
    memset(r, 0, sizeof(*r));
    r->sock = INVALID_SOCKET;
}

static inline int sting_http_find_header_end(char const *b, int n) {
    int i;
    for (i = 0; i + 3 < n; i++) {
        if (b[i] == '\r' && b[i + 1] == '\n' && b[i + 2] == '\r' && b[i + 3] == '\n') {
            return i + 4;
        }
    }
    return -1;
}

static inline int sting_http_is_token(char const *s, int n) {
    int i;
    if (n < 1) return 0;
    for (i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z')
              || (c >= '0' && c <= '9') || c == '-' || c == '_')) {
            return 0;
        }
    }
    return 1;
}

/* Read one request from an accepted socket into a free connection slot.
 * On any admission/parse failure the appropriate HTTP error response is sent,
 * the socket is closed, and -3 is returned. */
static inline int sting_http_read_request(StingHttpListener *l, SOCKET s, StingHttpReq *r) {
    char hbuf[STING_HTTP_MAX_HEADER + 1];
    int total = 0;
    int he = -1;
    int prefix = 0;
    unsigned char *overflow = NULL;
    char *raw = NULL;
    char *reqline_end;
    char *method;
    char *target;
    char *version;
    char *sp1;
    char *sp2;
    char *line;
    int content_length = 0;
    int saw_length = 0;
    int i;
    size_t plen;

    for (;;) {
        int got;
        he = sting_http_find_header_end(hbuf, total);
        if (he >= 0) break;
        if (total >= STING_HTTP_MAX_HEADER) {
            sting_http_reject(s, 431, "request head too large");
            return -3;
        }
        got = recv(s, hbuf + total, STING_HTTP_MAX_HEADER - total, 0);
        if (got <= 0) {
            int timed_out = (got == SOCKET_ERROR && (WSAGetLastError() == WSAETIMEDOUT
#ifndef _WIN32
                || errno == EWOULDBLOCK
#endif
                ));
            sting_http_reject(s, timed_out ? 408 : 400, "incomplete request");
            return -3;
        }
        total += got;
    }

    prefix = total - he;
    if (prefix > 0) {
        overflow = (unsigned char *)malloc((size_t)prefix + 1);
        if (!overflow) {
            sting_http_reject(s, 500, "out of memory");
            return -3;
        }
        memcpy(overflow, hbuf + he, (size_t)prefix);
    }
    raw = (char *)malloc((size_t)he + 1);
    if (!raw) {
        free(overflow);
        sting_http_reject(s, 500, "out of memory");
        return -3;
    }
    memcpy(raw, hbuf, (size_t)he);
    raw[he] = 0;
    hbuf[he] = 0;
    r->headers = raw;
    r->headers_len = he;

    if (memchr(hbuf, '\0', (size_t)he) != NULL) {
        free(overflow);
        sting_http_reject(s, 400, "NUL in request head");
        return -3;
    }
    reqline_end = strstr(hbuf, "\r\n");
    if (!reqline_end) {
        free(overflow);
        sting_http_reject(s, 400, "missing request line");
        return -3;
    }
    *reqline_end = 0;
    sp1 = strchr(hbuf, ' ');
    if (!sp1) {
        free(overflow);
        sting_http_reject(s, 400, "malformed request line");
        return -3;
    }
    *sp1 = 0;
    method = hbuf;
    target = sp1 + 1;
    sp2 = strchr(target, ' ');
    if (!sp2) {
        free(overflow);
        sting_http_reject(s, 400, "malformed request line");
        return -3;
    }
    *sp2 = 0;
    version = sp2 + 1;
    plen = strlen(target);
    if (!sting_http_is_token(method, (int)strlen(method)) || strlen(method) > 15) {
        free(overflow);
        sting_http_reject(s, 400, "invalid method");
        return -3;
    }
    if (plen < 1 || plen > 2047 || target[0] != '/') {
        free(overflow);
        sting_http_reject(s, 400, "invalid request target");
        return -3;
    }
    for (i = 0; (size_t)i < plen; i++) {
        unsigned char c = (unsigned char)target[i];
        if (c < 0x21 || c > 0x7e) {
            free(overflow);
            sting_http_reject(s, 400, "invalid request target");
            return -3;
        }
    }
    if (strcmp(version, "HTTP/1.1") != 0 && strcmp(version, "HTTP/1.0") != 0) {
        free(overflow);
        sting_http_reject(s, 505, "unsupported HTTP version");
        return -3;
    }
    strcpy(r->method, method);
    strcpy(r->path, target);

    line = reqline_end + 2;
    while (*line) {
        char *eol = strstr(line, "\r\n");
        char *colon;
        char *name;
        char *name_end;
        char *value;
        char *value_end;
        size_t nlen;
        if (!eol) break;
        *eol = 0;
        if (line[0] == 0) break;
        colon = strchr(line, ':');
        if (!colon) {
            free(overflow);
            sting_http_reject(s, 400, "malformed header");
            return -3;
        }
        name = line;
        name_end = colon;
        while (name_end > name && (name_end[-1] == ' ' || name_end[-1] == '\t')) name_end--;
        value = colon + 1;
        while (*value == ' ' || *value == '\t') value++;
        value_end = eol;
        while (value_end > value && (value_end[-1] == ' ' || value_end[-1] == '\t')) value_end--;
        nlen = (size_t)(name_end - name);
        if (nlen == 0 || !sting_http_is_token(name, (int)nlen)) {
            free(overflow);
            sting_http_reject(s, 400, "malformed header name");
            return -3;
        }
        if (nlen == 14 && sting_http_ieq_n(name, "content-length", 14)) {
            int64_t v = 0;
            int any = 0;
            char *p = value;
            while (p < value_end) {
                if (*p < '0' || *p > '9') {
                    free(overflow);
                    sting_http_reject(s, 400, "invalid content-length");
                    return -3;
                }
                v = v * 10 + (*p - '0');
                if (v > 2147483647LL) {
                    free(overflow);
                    sting_http_reject(s, 413, "body too large");
                    return -3;
                }
                any = 1;
                p++;
            }
            if (!any) {
                free(overflow);
                sting_http_reject(s, 400, "invalid content-length");
                return -3;
            }
            if (saw_length && v != content_length) {
                free(overflow);
                sting_http_reject(s, 400, "conflicting content-length");
                return -3;
            }
            content_length = (int)v;
            saw_length = 1;
        } else if (nlen == 17 && sting_http_ieq_n(name, "transfer-encoding", 17)) {
            free(overflow);
            sting_http_reject(s, 501, "transfer-encoding not supported");
            return -3;
        }
        line = eol + 2;
    }

    if (content_length > l->body_limit) {
        free(overflow);
        sting_http_reject(s, 413, "body too large");
        return -3;
    }
    r->body = (unsigned char *)malloc((size_t)content_length + 1);
    if (!r->body) {
        free(overflow);
        sting_http_reject(s, 500, "out of memory");
        return -3;
    }
    r->body_len = content_length;
    r->body[content_length] = 0;
    {
        int have = 0;
        if (prefix > 0) {
            have = prefix < content_length ? prefix : content_length;
            memcpy(r->body, overflow, (size_t)have);
        }
        free(overflow);
        overflow = NULL;
        while (have < content_length) {
            int got = recv(s, r->body + have, content_length - have, 0);
            if (got <= 0) {
                int timed_out = (got == SOCKET_ERROR && (WSAGetLastError() == WSAETIMEDOUT
#ifndef _WIN32
                    || errno == EWOULDBLOCK
#endif
                    ));
                sting_http_reject(s, timed_out ? 408 : 400, "incomplete body");
                return -3;
            }
            have += got;
        }
    }
    return 0;
}

static inline int32_t http_accept(int32_t listener, int32_t timeout_ms) {
    StingHttpListener *l = sting_http_listener_slot(listener);
    fd_set readfds;
    struct timeval tv;
    SOCKET client;
    int i;
    int ready;
    StingHttpReq *r;
    if (!l) return -1;
    if (timeout_ms < 0 || timeout_ms > 3600000) return -1;
    for (i = 0; i < STING_HTTP_MAX_CONNS; i++) {
        if (!sting_http_reqs[i].used) break;
    }
    if (i == STING_HTTP_MAX_CONNS) return -4;
#ifndef _WIN32
    if (l->sock < 0 || l->sock >= FD_SETSIZE) return -1;
#endif
    FD_ZERO(&readfds);
    FD_SET(l->sock, &readfds);
    tv.tv_sec = timeout_ms / 1000;
    tv.tv_usec = (timeout_ms % 1000) * 1000;
    ready = select((int)(l->sock + 1), &readfds, NULL, NULL, &tv);
    if (ready == 0) return 0;
    if (ready == SOCKET_ERROR) return -2;
    client = accept(l->sock, NULL, NULL);
    if (client == INVALID_SOCKET) return -2;
    {
#ifdef _WIN32
        DWORD tv_ms = STING_HTTP_IO_TIMEOUT_MS;
        setsockopt(client, SOL_SOCKET, SO_RCVTIMEO, (char const *)&tv_ms, sizeof(tv_ms));
        setsockopt(client, SOL_SOCKET, SO_SNDTIMEO, (char const *)&tv_ms, sizeof(tv_ms));
#else
        struct timeval io_tv;
        io_tv.tv_sec = STING_HTTP_IO_TIMEOUT_MS / 1000;
        io_tv.tv_usec = (STING_HTTP_IO_TIMEOUT_MS % 1000) * 1000;
        setsockopt(client, SOL_SOCKET, SO_RCVTIMEO, &io_tv, sizeof(io_tv));
        setsockopt(client, SOL_SOCKET, SO_SNDTIMEO, &io_tv, sizeof(io_tv));
#endif
    }
    r = &sting_http_reqs[i];
    memset(r, 0, sizeof(*r));
    r->sock = client;
    if (sting_http_read_request(l, client, r) != 0) {
        sting_http_free_req(r);
        return -3;
    }
    r->used = 1;
    return (int32_t)(i + 1);
}

static inline char const *http_req_method(int32_t conn) {
    StingHttpReq *r = sting_http_req_slot(conn);
    if (!r) return "";
    return r->method;
}

static inline char const *http_req_path(int32_t conn) {
    StingHttpReq *r = sting_http_req_slot(conn);
    if (!r) return "";
    return r->path;
}

static inline char const *http_req_header(int32_t conn, char const *name) {
    StingHttpReq *r = sting_http_req_slot(conn);
    int nlen;
    char const *p;
    char const *end;
    if (!r || !name) return "";
    nlen = (int)strlen(name);
    if (nlen < 1) return "";
    p = r->headers;
    end = r->headers + r->headers_len;
    /* Skip the request line. */
    {
        char const *eol = p;
        while (eol + 1 < end && !(eol[0] == '\r' && eol[1] == '\n')) eol++;
        if (eol + 1 >= end) return "";
        p = eol + 2;
    }
    while (p < end) {
        char const *eol = p;
        char const *colon;
        char const *name_end;
        char const *value;
        char const *value_end;
        size_t len;
        while (eol + 1 < end && !(eol[0] == '\r' && eol[1] == '\n')) eol++;
        if (eol + 1 >= end) break;
        if (eol == p) break;
        colon = memchr(p, ':', (size_t)(eol - p));
        if (colon) {
            name_end = colon;
            while (name_end > p && (name_end[-1] == ' ' || name_end[-1] == '\t')) name_end--;
            len = (size_t)(name_end - p);
            if ((int)len == nlen && sting_http_ieq_n(p, name, len)) {
                value = colon + 1;
                while (value < eol && (*value == ' ' || *value == '\t')) value++;
                value_end = eol;
                while (value_end > value && (value_end[-1] == ' ' || value_end[-1] == '\t')) value_end--;
                len = (size_t)(value_end - value);
                if (len >= sizeof(r->scratch)) len = sizeof(r->scratch) - 1;
                memcpy(r->scratch, value, len);
                r->scratch[len] = 0;
                return r->scratch;
            }
        }
        p = eol + 2;
    }
    return "";
}

static inline int32_t http_req_body_len(int32_t conn) {
    StingHttpReq *r = sting_http_req_slot(conn);
    if (!r) return -1;
    return (int32_t)r->body_len;
}

static inline int32_t http_req_body_byte(int32_t conn, int32_t index) {
    StingHttpReq *r = sting_http_req_slot(conn);
    if (!r) return -1;
    if (index < 0 || index >= r->body_len) return -3;
    return (int32_t)r->body[index];
}

static inline int32_t http_req_body(int32_t conn) {
    StingHttpReq *r = sting_http_req_slot(conn);
    int32_t h;
    int32_t i;
    if (!r) return -1;
    h = buf_new(r->body_len);
    if (h < 0) return h;
    for (i = 0; i < r->body_len; i++) {
        int32_t rc = buf_push(h, (int32_t)r->body[i]);
        if (rc != 0) {
            (void)buf_free(h);
            return rc;
        }
    }
    return h;
}

static inline int32_t http_req_close(int32_t conn) {
    StingHttpReq *r = sting_http_req_slot(conn);
    if (!r) return -1;
    sting_http_free_req(r);
    return 0;
}

static inline int32_t http_respond_text(int32_t conn, int32_t status, char const *ctype, char const *body) {
    StingHttpReq *r = sting_http_req_slot(conn);
    char head[512];
    int hn;
    int bn;
    int rc = 0;
    if (!r) return -1;
    if (status < 100 || status > 599) return -1;
    if (!ctype) ctype = "application/octet-stream";
    if (!body) body = "";
    if (strchr(ctype, '\r') || strchr(ctype, '\n')) return -1;
    bn = (int)strlen(body);
    hn = snprintf(head, sizeof(head),
                  "HTTP/1.1 %d %s\r\nContent-Type: %s\r\nContent-Length: %d\r\n"
                  "Connection: close\r\n\r\n",
                  status, sting_http_reason(status), ctype, bn);
    if (hn <= 0 || (size_t)hn >= sizeof(head)) return -1;
    if (sting_http_send_all(r->sock, head, hn) != 0) rc = -2;
    if (rc == 0 && strcmp(r->method, "HEAD") != 0 && bn > 0
        && sting_http_send_all(r->sock, body, bn) != 0) rc = -2;
    sting_http_free_req(r);
    return rc;
}

static inline int32_t http_respond(int32_t conn, int32_t status, char const *ctype, int32_t body_handle) {
    StingHttpReq *r = sting_http_req_slot(conn);
    StingBuf *b;
    char head[512];
    int hn;
    int rc = 0;
    if (!r) return -1;
    if (status < 100 || status > 599) return -1;
    if (body_handle < 0) return -1;
    b = sting_buf_slot(body_handle);
    if (!b) return -1;
    if (!ctype) ctype = "application/octet-stream";
    if (strchr(ctype, '\r') || strchr(ctype, '\n')) return -1;
    hn = snprintf(head, sizeof(head),
                  "HTTP/1.1 %d %s\r\nContent-Type: %s\r\nContent-Length: %d\r\n"
                  "Connection: close\r\n\r\n",
                  status, sting_http_reason(status), ctype, b->len);
    if (hn <= 0 || (size_t)hn >= sizeof(head)) return -1;
    if (sting_http_send_all(r->sock, head, hn) != 0) rc = -2;
    if (rc == 0 && strcmp(r->method, "HEAD") != 0 && b->len > 0
        && sting_http_send_all(r->sock, b->data, b->len) != 0) rc = -2;
    sting_http_free_req(r);
    return rc;
}

/* M99 / M5S: race-free bounded concurrent loopback HTTP/1.1 server.
 * Each worker owns a heap-allocated context and stack-local StingHttpReq
 * (zero shared mutable global request slots), enforces body_limit with 413,
 * applies 5s socket timeouts, and joins every worker before returning. */
#ifdef STING_BUF_THREADED
#ifdef _WIN32
typedef struct StingHttpWorkerCtx {
    SOCKET sock;
    int body_limit;
    char const *reply_body;
    char const *(*route)(void *, char const *, char const *);
    int *handled;
    CRITICAL_SECTION *mu;
} StingHttpWorkerCtx;

static inline DWORD WINAPI sting_http_worker_proc(LPVOID raw) {
    StingHttpWorkerCtx *ctx = (StingHttpWorkerCtx *)raw;
    StingHttpListener local_l;
    StingHttpReq r;
    memset(&local_l, 0, sizeof(local_l));
    local_l.body_limit = ctx->body_limit;
    memset(&r, 0, sizeof(r));
    r.sock = ctx->sock;
    if (sting_http_read_request(&local_l, ctx->sock, &r) == 0) {
        char head[512];
        char const *body = ctx->route ? ctx->route(NULL, r.method, r.path) : ctx->reply_body;
        if (!body) body = "";
        int bn = (int)strlen(body);
        int hn = snprintf(head, sizeof(head),
                          "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: %d\r\nConnection: close\r\n\r\n",
                          bn);
        if (hn > 0 && (size_t)hn < sizeof(head)) {
            if (sting_http_send_all(ctx->sock, head, hn) == 0 && bn > 0 && strcmp(r.method, "HEAD") != 0) {
                (void)sting_http_send_all(ctx->sock, body, bn);
            }
        }
        EnterCriticalSection(ctx->mu);
        (*ctx->handled)++;
        LeaveCriticalSection(ctx->mu);
    }
    sting_http_free_req(&r);
    free(ctx);
    return 0;
}
#else
typedef struct StingHttpWorkerCtx {
    SOCKET sock;
    int body_limit;
    char const *reply_body;
    char const *(*route)(void *, char const *, char const *);
    int *handled;
    pthread_mutex_t *mu;
} StingHttpWorkerCtx;

static inline void *sting_http_worker_proc(void *raw) {
    StingHttpWorkerCtx *ctx = (StingHttpWorkerCtx *)raw;
    StingHttpListener local_l;
    StingHttpReq r;
    memset(&local_l, 0, sizeof(local_l));
    local_l.body_limit = ctx->body_limit;
    memset(&r, 0, sizeof(r));
    r.sock = ctx->sock;
    if (sting_http_read_request(&local_l, ctx->sock, &r) == 0) {
        char head[512];
        char const *body = ctx->route ? ctx->route(NULL, r.method, r.path) : ctx->reply_body;
        if (!body) body = "";
        int bn = (int)strlen(body);
        int hn = snprintf(head, sizeof(head),
                          "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: %d\r\nConnection: close\r\n\r\n",
                          bn);
        if (hn > 0 && (size_t)hn < sizeof(head)) {
            if (sting_http_send_all(ctx->sock, head, hn) == 0 && bn > 0 && strcmp(r.method, "HEAD") != 0) {
                (void)sting_http_send_all(ctx->sock, body, bn);
            }
        }
        pthread_mutex_lock(ctx->mu);
        (*ctx->handled)++;
        pthread_mutex_unlock(ctx->mu);
    }
    sting_http_free_req(&r);
    free(ctx);
    return NULL;
}
#endif

static inline int32_t sting_http_serve_impl(int32_t listener, int32_t max_requests, int32_t max_workers,
        char const *reply_body, char const *(*route)(void *, char const *, char const *)) {
    StingHttpListener *l = sting_http_listener_slot(listener);
    if (!l || max_requests < 1 || max_requests > 1024 || max_workers < 1 || max_workers > 16) return -1;
    int body_limit = l->body_limit;
    int handled = 0;
    int active = 0;
    int accepted = 0;
#ifdef _WIN32
    CRITICAL_SECTION mu;
    HANDLE workers[16];
    InitializeCriticalSection(&mu);
#else
    pthread_mutex_t mu;
    pthread_t workers[16];
    if (pthread_mutex_init(&mu, NULL) != 0) return -1;
#endif
    while (accepted < max_requests) {
        fd_set readfds;
        struct timeval tv;
        SOCKET client;
        StingHttpWorkerCtx *ctx;
#ifndef _WIN32
        if (l->sock < 0 || l->sock >= FD_SETSIZE) break;
#endif
        FD_ZERO(&readfds);
        FD_SET(l->sock, &readfds);
        tv.tv_sec = STING_HTTP_IO_TIMEOUT_MS / 1000;
        tv.tv_usec = (STING_HTTP_IO_TIMEOUT_MS % 1000) * 1000;
        int ready = select((int)(l->sock + 1), &readfds, NULL, NULL, &tv);
        if (ready <= 0) break;
        client = accept(l->sock, NULL, NULL);
        if (client == INVALID_SOCKET) break;
#ifdef _WIN32
        { DWORD tv_ms = STING_HTTP_IO_TIMEOUT_MS; setsockopt(client, SOL_SOCKET, SO_RCVTIMEO, (char const *)&tv_ms, sizeof(tv_ms)); setsockopt(client, SOL_SOCKET, SO_SNDTIMEO, (char const *)&tv_ms, sizeof(tv_ms)); }
#else
        { struct timeval io_tv; io_tv.tv_sec = STING_HTTP_IO_TIMEOUT_MS / 1000; io_tv.tv_usec = (STING_HTTP_IO_TIMEOUT_MS % 1000) * 1000; setsockopt(client, SOL_SOCKET, SO_RCVTIMEO, &io_tv, sizeof(io_tv)); setsockopt(client, SOL_SOCKET, SO_SNDTIMEO, &io_tv, sizeof(io_tv)); }
#endif
        if (active == max_workers) {
#ifdef _WIN32
            if (WaitForSingleObject(workers[0], INFINITE) != WAIT_OBJECT_0) abort();
            CloseHandle(workers[0]);
#else
            if (pthread_join(workers[0], NULL) != 0) abort();
#endif
            for (int k = 1; k < active; k++) workers[k - 1] = workers[k];
            active--;
        }
        ctx = (StingHttpWorkerCtx *)malloc(sizeof(StingHttpWorkerCtx));
        if (!ctx) { closesocket(client); break; }
        ctx->sock = client;
        ctx->body_limit = body_limit;
        ctx->reply_body = reply_body;
        ctx->route = route;
        ctx->handled = &handled;
        ctx->mu = &mu;
#ifdef _WIN32
        workers[active] = CreateThread(NULL, 0, sting_http_worker_proc, ctx, 0, NULL);
        if (!workers[active]) { free(ctx); closesocket(client); break; }
#else
        if (pthread_create(&workers[active], NULL, sting_http_worker_proc, ctx) != 0) { free(ctx); closesocket(client); break; }
#endif
        active++;
        accepted++;
    }
    for (int k = 0; k < active; k++) {
#ifdef _WIN32
        if (WaitForSingleObject(workers[k], INFINITE) != WAIT_OBJECT_0) abort();
        CloseHandle(workers[k]);
#else
        if (pthread_join(workers[k], NULL) != 0) abort();
#endif
    }
#ifdef _WIN32
    DeleteCriticalSection(&mu);
#else
    pthread_mutex_destroy(&mu);
#endif
    return (int32_t)handled;
}

static inline int32_t http_serve_concurrent(int32_t listener, int32_t requests, int32_t workers, char const *body) {
    return sting_http_serve_impl(listener, requests, workers, body, NULL);
}
#endif
"#;

fn emit_inst_struct(o: &mut String, ty: &Ty, fields: &[(String, Ty)]) {
    let name = c_ty(ty);
    o.push_str(&format!("typedef struct {name} {{\n"));
    for (fname, fty) in fields {
        o.push_str(&format!("    {} {};\n", c_ty(fty), c_field(fname)));
    }
    o.push_str(&format!("}} {name};\n\n"));
}

fn mono_prototype(mf: &MonoFn) -> String {
    let cname = mono_c_name(&mf.path, &mf.inst);
    let ret = format!("static {}", c_ty(resolved(&mf.func.ret)));
    let params = if mf.func.params.is_empty() {
        "void".to_string()
    } else {
        mf.func
            .params
            .iter()
            .map(|p| format!("{} {}", c_ty(resolved(&p.ty)), c_var(&p.name)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("{ret} {cname}({params});")
}

fn emit_mono_fn(o: &mut String, mf: &MonoFn) {
    let cname = mono_c_name(&mf.path, &mf.inst);
    let ret = format!("static {}", c_ty(resolved(&mf.func.ret)));
    let params = if mf.func.params.is_empty() {
        "void".to_string()
    } else {
        mf.func
            .params
            .iter()
            .map(|p| format!("{} {}", c_ty(resolved(&p.ty)), c_var(&p.name)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    o.push_str(&format!("{ret} {cname}({params}) {{\n"));
    emit_fn_body(o, &mf.func);
    o.push_str("}\n\n");
}

/// Restrict split compilation to signatures with a fixed scalar C ABI.
/// The cache separately checks each emitted body and its dependencies.
#[cfg(unix)]
pub(crate) fn scalar_signatures(program: &Program) -> std::collections::BTreeMap<String, String> {
    use std::collections::BTreeMap;
    fn scalar(t: &Ty) -> bool {
        matches!(t, Ty::I32 | Ty::U32 | Ty::I64 | Ty::U64 | Ty::Bool)
    }
    fn visit(items: &[Item], prefix: &[String], sigs: &mut BTreeMap<String, String>) {
        for item in items {
            match item {
                Item::Fn(f) if !f.extern_c && f.type_params.is_empty()
                    && scalar(resolved(&f.ret))
                    && f.params.iter().all(|p| scalar(resolved(&p.ty))) => {
                    let name = c_fn_name(&qual_fn(prefix, &f.name));
                    if name != "main" {
                        let proto = prototype(f, prefix, true);
                        sigs.insert(name, proto.trim_end_matches(';').to_owned());
                    }
                }
                Item::Mod(m) => visit(&m.items, &qual_fn(prefix, &m.name), sigs),
                _ => {}
            }
        }
    }
    let mut sigs = BTreeMap::new();
    visit(&program.items, &[], &mut sigs);
    sigs
}

fn emit_prototypes(o: &mut String, items: &[Item], prefix: &[String], export_all: bool) {
    for item in items {
        match item {
            Item::Fn(f) => {
                if !f.type_params.is_empty() {
                    continue;
                }
                o.push_str(&prototype(f, prefix, export_all));
                o.push('\n');
            }
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                emit_prototypes(o, &m.items, &child, export_all);
            }
            _ => {}
        }
    }
}

fn qual_fn(prefix: &[String], name: &str) -> Vec<String> {
    let mut q = prefix.to_vec();
    q.push(name.to_string());
    q
}

fn prototype(f: &Function, prefix: &[String], export_all: bool) -> String {
    let qual = qual_fn(prefix, &f.name);
    let cname = c_call_name(&qual, f.extern_c);
    let ret = if cname == "main" {
        "int".to_string()
    } else if f.extern_c {
        if matches!(resolved(&f.ret), Ty::Unit) {
            "void".to_string()
        } else {
            c_ty(resolved(&f.ret))
        }
    } else if export_all {
        c_ty(resolved(&f.ret))
    } else {
        format!("static {}", c_ty(resolved(&f.ret)))
    };
    let params = if cname == "main" && !export_all {
        "int argc, char **argv".to_string()
    } else if f.params.is_empty() {
        "void".to_string()
    } else {
        f.params
            .iter()
            .map(|p| format!("{} {}", c_ty(resolved(&p.ty)), c_var(&p.name)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("{ret} {cname}({params});")
}

fn emit_functions(o: &mut String, items: &[Item], prefix: &[String], export_all: bool) {
    for item in items {
        match item {
            Item::Fn(f) => emit_function(o, f, prefix, export_all),
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                emit_functions(o, &m.items, &child, export_all);
            }
            _ => {}
        }
    }
}

fn emit_function(o: &mut String, f: &Function, prefix: &[String], export_all: bool) {
    if f.extern_c || !f.type_params.is_empty() {
        return;
    }
    let qual = qual_fn(prefix, &f.name);
    let cname = c_fn_name(&qual);
    let ret = if cname == "main" {
        "int".to_string()
    } else if export_all {
        c_ty(resolved(&f.ret))
    } else {
        format!("static {}", c_ty(resolved(&f.ret)))
    };
    let params = if cname == "main" && !export_all {
        "int argc, char **argv".to_string()
    } else if f.params.is_empty() {
        "void".to_string()
    } else {
        f.params
            .iter()
            .map(|p| format!("{} {}", c_ty(resolved(&p.ty)), c_var(&p.name)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    o.push_str(&format!("{ret} {cname}({params}) {{\n"));
    if cname == "main" && !export_all {
        // argc/argv are only read through the runtime by arg_count/arg_get;
        // keep the generated C clean under -Wall -Wextra -Werror either way.
        o.push_str("    (void)argc;\n    (void)argv;\n");
    }
    PCO_ROOT_FN.with(|active| active.set(prefix.is_empty()));
    emit_fn_body(o, f);
    PCO_ROOT_FN.with(|active| active.set(false));
    o.push_str("}\n\n");
}

struct CollectedClosure<'a> {
    id: usize,
    params: &'a [crate::ast::ClosureParam],
    ret: Ty,
    body: &'a Expr,
    captures: &'a [(String, Ty)],
}

fn collect_closures_items<'a>(items: &'a [Item], out: &mut Vec<CollectedClosure<'a>>) {
    for item in items {
        match item {
            Item::Fn(f) if f.type_params.is_empty() && !f.extern_c => {
                collect_closures_stmts(&f.body, out);
            }
            Item::Mod(m) => collect_closures_items(&m.items, out),
            _ => {}
        }
    }
}

fn collect_closures_stmts<'a>(stmts: &'a [Stmt], out: &mut Vec<CollectedClosure<'a>>) {
    for s in stmts {
        match s {
            Stmt::Let { value, .. } | Stmt::LetTuple { value, .. } | Stmt::Return { value, .. } => {
                collect_closures_expr(value, out);
            }
            Stmt::Assign { target, value, .. } => {
                collect_closures_expr(target, out);
                collect_closures_expr(value, out);
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                collect_closures_expr(cond, out);
                collect_closures_stmts(then_body, out);
                if let Some(eb) = else_body {
                    collect_closures_stmts(eb, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                collect_closures_expr(cond, out);
                collect_closures_stmts(body, out);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                collect_closures_expr(start, out);
                collect_closures_expr(end, out);
                collect_closures_stmts(body, out);
            }
            Stmt::ForEach { iter, body, .. } => {
                collect_closures_expr(iter, out);
                collect_closures_stmts(body, out);
            }
            Stmt::Match {
                scrutinee, arms, ..
            } => {
                collect_closures_expr(scrutinee, out);
                for a in arms {
                    collect_closures_expr(&a.body, out);
                }
            }
            Stmt::Expr { expr, .. } => {
                collect_closures_expr(expr, out);
            }
            Stmt::Defer { body, .. } => {
                collect_closures_stmts(body, out);
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

fn collect_closures_expr<'a>(expr: &'a Expr, out: &mut Vec<CollectedClosure<'a>>) {
    match &expr.kind {
        ExprKind::Closure {
            params,
            body,
            id,
            captures,
            ..
        } => {
            // Collect nested closures inside body first (or after — prototypes precede all bodies).
            collect_closures_expr(body, out);
            let ret = match expr.ty.as_ref() {
                Some(Ty::Fn { ret, .. }) => (**ret).clone(),
                _ => Ty::Unit,
            };
            if let Some(cid) = id {
                out.push(CollectedClosure {
                    id: *cid,
                    params,
                    ret,
                    body,
                    captures,
                });
            }
        }
        ExprKind::UnaryNeg(e)
        | ExprKind::LogicalNot(e)
        | ExprKind::Borrow { inner: e, .. }
        | ExprKind::Deref { inner: e }
        | ExprKind::Cast { expr: e, .. }
        | ExprKind::Try(e)
        | ExprKind::Return(e)
        | ExprKind::Comptime { inner: e }
        | ExprKind::Field { base: e, .. }
        | ExprKind::TupleIndex { base: e, .. }
        | ExprKind::ArrayRepeat { elem: e, .. } => collect_closures_expr(e, out),
        ExprKind::Binary { left, right, .. } => {
            collect_closures_expr(left, out);
            collect_closures_expr(right, out);
        }
        ExprKind::Index { base, index } => {
            collect_closures_expr(base, out);
            collect_closures_expr(index, out);
        }
        ExprKind::Call { args, .. } => {
            for a in args {
                collect_closures_expr(a, out);
            }
        }
        ExprKind::MethodCall { base, args, .. } => {
            collect_closures_expr(base, out);
            for a in args {
                collect_closures_expr(a, out);
            }
        }
        ExprKind::StructLit { fields, .. } => {
            for f in fields {
                collect_closures_expr(&f.value, out);
            }
        }
        ExprKind::Variant { args, fields, .. } => {
            for a in args {
                collect_closures_expr(a, out);
            }
            for f in fields {
                collect_closures_expr(&f.value, out);
            }
        }
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => {
            for e in elems {
                collect_closures_expr(e, out);
            }
        }
        ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
            collect_closures_stmts(stmts, out);
            if let Some(t) = tail {
                collect_closures_expr(t, out);
            }
        }
        ExprKind::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_closures_expr(cond, out);
            collect_closures_expr(then_expr, out);
            collect_closures_expr(else_expr, out);
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_closures_expr(scrutinee, out);
            for a in arms {
                if let Some(g) = &a.guard {
                    collect_closures_expr(g, out);
                }
                collect_closures_expr(&a.body, out);
            }
        }
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::Name(_)
        | ExprKind::Unit
        | ExprKind::Spawn { .. } => {}
    }
}

fn closure_param_list(cl: &CollectedClosure<'_>) -> String {
    let mut parts = Vec::with_capacity(cl.params.len() + 1);
    parts.push("void *_raw_env".to_string());
    for p in cl.params {
        let pty = p
            .ty
            .as_ref()
            .and_then(|t| t.resolved.as_ref())
            .expect("closure param type filled by checker");
        parts.push(format!("{} {}", c_ty(pty), c_var(&p.name)));
    }
    parts.join(", ")
}

fn closure_prototype(cl: &CollectedClosure<'_>) -> String {
    format!(
        "static {} _sting_cl_fn_{}({});",
        c_ty(&cl.ret),
        cl.id,
        closure_param_list(cl)
    )
}

fn emit_closure_fn(o: &mut String, cl: &CollectedClosure<'_>) {
    o.push_str(&format!(
        "static {} _sting_cl_fn_{}({}) {{\n",
        c_ty(&cl.ret),
        cl.id,
        closure_param_list(cl)
    ));
    if cl.captures.is_empty() {
        o.push_str("    (void)_raw_env;\n");
    } else {
        o.push_str(&format!(
            "    _sting_cl_env_{} *_cl_e = (_sting_cl_env_{} *)_raw_env;\n",
            cl.id, cl.id
        ));
        for (cname, cty) in cl.captures {
            o.push_str(&format!(
                "    {} {} = _cl_e->{};\n",
                c_ty(cty),
                c_var(cname),
                c_var(cname)
            ));
        }
    }
    for p in cl.params {
        o.push_str(&format!("    (void){};\n", c_var(&p.name)));
    }
    let prev_df = DEFER_FRAMES.with(|df| std::mem::take(&mut *df.borrow_mut()));
    let prev_lf = DEFER_LOOP_FLOORS.with(|lf| std::mem::take(&mut *lf.borrow_mut()));
    let prev_ms = MATCH_ENV_STACK.with(|ms| std::mem::take(&mut *ms.borrow_mut()));
    let prev_nd = NO_DROP_NAMES.with(|nd| std::mem::take(&mut *nd.borrow_mut()));
    let mut counter = 0usize;
    let empty = HashMap::new();
    let val_c = if expr_needs_hoist(cl.body) {
        hoist_as(o, cl.body, &cl.ret, 1, None, &cl.ret, &empty, &mut counter)
    } else {
        emit_as(cl.body, &cl.ret, &empty)
    };
    if matches!(cl.ret, Ty::Unit) {
        o.push_str(&format!("    (void)({val_c});\n"));
        o.push_str("    return STING_UNIT;\n");
    } else {
        o.push_str(&format!("    return {val_c};\n"));
    }
    DEFER_FRAMES.with(|df| *df.borrow_mut() = prev_df);
    DEFER_LOOP_FLOORS.with(|lf| *lf.borrow_mut() = prev_lf);
    MATCH_ENV_STACK.with(|ms| *ms.borrow_mut() = prev_ms);
    NO_DROP_NAMES.with(|nd| *nd.borrow_mut() = prev_nd);
    o.push_str("}\n\n");
}

struct CollectedSpawn<'a> {
    id: usize,
    callee: String,
    param_tys: &'a [Ty],
}

fn collect_spawns_items<'a>(items: &'a [Item], out: &mut Vec<CollectedSpawn<'a>>) {
    for item in items {
        match item {
            Item::Fn(f) if f.type_params.is_empty() && !f.extern_c => {
                collect_spawns_stmts(&f.body, out);
            }
            Item::Mod(m) => collect_spawns_items(&m.items, out),
            _ => {}
        }
    }
}

fn collect_spawns_stmts<'a>(stmts: &'a [Stmt], out: &mut Vec<CollectedSpawn<'a>>) {
    for s in stmts {
        match s {
            Stmt::Let { value, .. } | Stmt::LetTuple { value, .. } | Stmt::Return { value, .. } => collect_spawns_expr(value, out),
            Stmt::Assign { target, value, .. } => {
                collect_spawns_expr(target, out);
                collect_spawns_expr(value, out);
            }
            Stmt::If { cond, then_body, else_body, .. } => {
                collect_spawns_expr(cond, out);
                collect_spawns_stmts(then_body, out);
                if let Some(eb) = else_body { collect_spawns_stmts(eb, out); }
            }
            Stmt::While { cond, body, .. } => {
                collect_spawns_expr(cond, out);
                collect_spawns_stmts(body, out);
            }
            Stmt::For { start, end, body, .. } => {
                collect_spawns_expr(start, out);
                collect_spawns_expr(end, out);
                collect_spawns_stmts(body, out);
            }
            Stmt::ForEach { iter, body, .. } => {
                collect_spawns_expr(iter, out);
                collect_spawns_stmts(body, out);
            }
            Stmt::Match { scrutinee, arms, .. } => {
                collect_spawns_expr(scrutinee, out);
                for a in arms { collect_spawns_expr(&a.body, out); }
            }
            Stmt::Expr { expr, .. } => collect_spawns_expr(expr, out),
            Stmt::Defer { body, .. } => collect_spawns_stmts(body, out),
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

fn collect_spawns_expr<'a>(expr: &'a Expr, out: &mut Vec<CollectedSpawn<'a>>) {
    match &expr.kind {
        ExprKind::Spawn { args, param_tys, qual, extern_c, id, .. } => {
            for a in args { collect_spawns_expr(a, out); }
            if let (Some(sid), Some(pts), Some(q)) = (id, param_tys, qual) {
                if !args.is_empty() && !out.iter().any(|s| s.id == *sid) {
                    out.push(CollectedSpawn {
                        id: *sid,
                        callee: c_call_name(q, *extern_c),
                        param_tys: pts.as_slice(),
                    });
                }
            }
        }
        ExprKind::UnaryNeg(e) | ExprKind::LogicalNot(e) | ExprKind::Borrow { inner: e, .. }
        | ExprKind::Deref { inner: e } | ExprKind::Cast { expr: e, .. } | ExprKind::Try(e)
        | ExprKind::Return(e) | ExprKind::Comptime { inner: e } | ExprKind::Field { base: e, .. } | ExprKind::TupleIndex { base: e, .. }
        | ExprKind::ArrayRepeat { elem: e, .. } | ExprKind::Closure { body: e, .. } => {
            collect_spawns_expr(e, out);
        }
        ExprKind::Binary { left, right, .. } => {
            collect_spawns_expr(left, out);
            collect_spawns_expr(right, out);
        }
        ExprKind::Index { base, index } => {
            collect_spawns_expr(base, out);
            collect_spawns_expr(index, out);
        }
        ExprKind::Call { args, .. } => {
            for a in args { collect_spawns_expr(a, out); }
        }
        ExprKind::MethodCall { base, args, .. } => {
            collect_spawns_expr(base, out);
            for a in args { collect_spawns_expr(a, out); }
        }
        ExprKind::StructLit { fields, .. } => {
            for f in fields { collect_spawns_expr(&f.value, out); }
        }
        ExprKind::Variant { args, fields, .. } => {
            for a in args { collect_spawns_expr(a, out); }
            for f in fields { collect_spawns_expr(&f.value, out); }
        }
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => {
            for e in elems { collect_spawns_expr(e, out); }
        }
        ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
            collect_spawns_stmts(stmts, out);
            if let Some(t) = tail { collect_spawns_expr(t, out); }
        }
        ExprKind::If { cond, then_expr, else_expr } => {
            collect_spawns_expr(cond, out);
            collect_spawns_expr(then_expr, out);
            collect_spawns_expr(else_expr, out);
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_spawns_expr(scrutinee, out);
            for a in arms {
                if let Some(g) = &a.guard {
                    collect_spawns_expr(g, out);
                }
                collect_spawns_expr(&a.body, out);
            }
        }
        _ => {}
    }
}

fn emit_spawn_thunk(o: &mut String, sp: &CollectedSpawn<'_>) {
    o.push_str(&format!("static int32_t _sting_sp_run_{}(void *_raw) {{\n", sp.id));
    o.push_str(&format!("    _sting_sp_args_{} *_a = (_sting_sp_args_{} *)_raw;\n", sp.id, sp.id));
    let mut call_args = Vec::with_capacity(sp.param_tys.len());
    for (i, pty) in sp.param_tys.iter().enumerate() {
        o.push_str(&format!("    {} _a{i} = _a->a{i};\n", c_ty(pty)));
        call_args.push(format!("_a{i}"));
    }
    o.push_str("    free(_a);\n");
    o.push_str(&format!("    return {}({});\n}}\n\n", sp.callee, call_args.join(", ")));
}

fn emit_fn_body(o: &mut String, f: &Function) {
    if let Some(req) = &f.requires {
        emit_contract_check(o, req, "requires", 1);
    }
    let fn_ret = resolved(&f.ret);
    let mut counter = 0usize;
    DEFER_FRAMES.with(|df| df.borrow_mut().clear());
    DEFER_LOOP_FLOORS.with(|lf| lf.borrow_mut().clear());
    MATCH_ENV_STACK.with(|ms| ms.borrow_mut().clear());
    let no_drop = collect_non_droppable_names(&f.body);
    NO_DROP_NAMES.with(|nd| *nd.borrow_mut() = no_drop);
    emit_stmts(o, &f.body, 1, f.ensures.as_ref(), fn_ret, &mut counter);
    if matches!(fn_ret, Ty::Unit) {
        o.push_str("    return STING_UNIT;\n");
    }
}

fn emit_contract_check(o: &mut String, expr: &Expr, kind: &str, indent: usize) {
    let p = pad(indent);
    o.push_str(&format!("{p}if (!({})) {{\n", emit_expr(expr)));
    o.push_str(&format!(
        "{p}    fprintf(stderr, \"error: contract violation: {kind}\\n\");\n"
    ));
    o.push_str(&format!("{p}    exit(1);\n"));
    o.push_str(&format!("{p}}}\n"));
}

fn emit_stmts(
    o: &mut String,
    stmts: &[Stmt],
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    counter: &mut usize,
) {
    defer_push_frame();
    for stmt in stmts {
        emit_stmt(o, stmt, indent, ensures, fn_ret, counter);
    }
    let popped = defer_pop_frame();
    if !popped.is_empty() {
        let rev: Vec<DeferItem> = popped.into_iter().rev().collect();
        defer_emit_list(o, &rev, indent, ensures, fn_ret, counter);
    }
}

fn pad(n: usize) -> String {
    "    ".repeat(n)
}

/// True if C expression text mentions identifier `ident` as a standalone word
/// (used to avoid C's self-shadowing UB in `T v_x = ... v_x ...;`).
fn c_mentions_ident(code: &str, ident: &str) -> bool {
    let bytes = code.as_bytes();
    let needle = ident.as_bytes();
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut from = 0;
    while let Some(pos) = code[from..].find(ident) {
        let start = from + pos;
        let end = start + needle.len();
        let left_ok = start == 0 || !is_id(bytes[start - 1]);
        let right_ok = end == bytes.len() || !is_id(bytes[end]);
        if left_ok && right_ok {
            return true;
        }
        from = start + 1;
    }
    false
}

/// True when a `match` expression cannot be lowered to nested C ternaries
/// (`(cond ? (a) : (b))`) and must be lowered to if/else statements assigning
/// a typed result temp by `hoist_expr`.
///
/// The ternary lowering falls back to integer `(0)` for the trailing
/// unmatched path, which is only type-compatible with scalar (i32/bool) and
/// pointer (str) results. A struct/enum result â€” including a call arm such as
/// `Err(e) => remap(e, ...)` returning Result/Option â€” makes C reject the
/// conditional (`type mismatch in conditional expression`) or miscompile the
/// branch, so those matches go through the existing `ExprKind::Match` hoist
/// path instead. Scalar-result matches keep the ternary lowering.
fn match_needs_hoist(result_ty: Option<&Ty>, scrutinee: &Expr, arms: &[MatchArm]) -> bool {
    if result_ty.is_some_and(|t| !matches!(t, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Str)) {
        return true;
    }
    if arms.iter().any(|a| a.guard.is_some() || matches!(a.pat, Pat::Or(_)) || matches!(a.body.kind, ExprKind::Return(_) | ExprKind::Block { .. } | ExprKind::Unsafe { .. })) {
        return true;
    }
    if matches!(scrutinee.ty, Some(Ty::Option(_) | Ty::Result { .. } | Ty::Str | Ty::Bool))
        && !matches!(scrutinee.kind, ExprKind::Name(_))
    {
        return true;
    }
    expr_needs_hoist(scrutinee) || arms.iter().any(|a| expr_needs_hoist(&a.body))
}

/// True when re-emitting the C text of this expression cannot evaluate it
/// more than once observably: a variable or a chain of field projections from
/// one. Calls, literals, indexes, etc. are not stable and must be hoisted
/// before being used as an indexing base.
fn is_stable_place_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Name(_) => true,
        ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } => is_stable_place_expr(base),
        _ => false,
    }
}

fn is_c_lvalue(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Name(_) | ExprKind::Deref { .. } => true,
        ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } => {
            matches!(base.ty, Some(Ty::Ref { .. })) || is_c_lvalue(base)
        }
        ExprKind::Index { base, .. } => match base.ty.as_ref() {
            Some(Ty::Slice { .. } | Ty::Vec(_) | Ty::Ref { .. }) => true,
            Some(Ty::Array { .. }) => is_c_lvalue(base),
            _ => false,
        },
        _ => false,
    }
}

/// Emit a C pointer to a method receiver. For non-lvalue receivers (calls,
/// struct literals, `if`/`match` results, etc.), materialize into a fresh
/// ISO C11 temporary first so we never emit `&(rvalue)`.
fn hoist_recv_ptr(
    o: &mut String,
    base: &Expr,
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    env: &HashMap<String, String>,
    counter: &mut usize,
) -> String {
    let v = hoist_expr(o, base, indent, ensures, fn_ret, env, counter);
    if is_c_lvalue(base) {
        format!("(&({v}))")
    } else {
        let bty = base.ty.as_ref().expect("method recv ty");
        let id = *counter;
        *counter += 1;
        let tmp = format!("_sting_rcv_{id}");
        let p = pad(indent);
        o.push_str(&format!("{p}{} {tmp} = {v};\n", c_ty(bty)));
        format!("(&{tmp})")
    }
}

fn expr_needs_hoist(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Try(_)
        | ExprKind::Return(_)
        | ExprKind::Block { .. }
        | ExprKind::Unsafe { .. }
        | ExprKind::If { .. }
        | ExprKind::ArrayRepeat { .. } => true,
        ExprKind::Match { scrutinee, arms } => {
            match_needs_hoist(expr.ty.as_ref(), scrutinee, arms)
        }
        ExprKind::Cast { expr: e, .. }
        | ExprKind::UnaryNeg(e)
        | ExprKind::LogicalNot(e)
        | ExprKind::Borrow { inner: e, .. }
        | ExprKind::Deref { inner: e }
        | ExprKind::Comptime { inner: e }
        | ExprKind::Field { base: e, .. } => expr_needs_hoist(e),
        ExprKind::Binary { left, right, op } => {
            (matches!(op, BinOp::Eq | BinOp::Ne) && matches!(left.ty, Some(Ty::Tuple(_))))
                || expr_needs_hoist(left)
                || expr_needs_hoist(right)
        }
        ExprKind::Call { args, extern_c, qual, .. } => {
            let is_hoisted_builtin = qual
                .as_ref()
                .and_then(|q| q.first())
                .map(|s| s.starts_with("__sting_tcp_") || s.starts_with("__sting_udp_") || s.starts_with("__sting_str_parse_") || s == "$format")
                .unwrap_or(false);
            is_hoisted_builtin || (*extern_c && matches!(expr.ty, Some(Ty::Unit))) || args.iter().any(expr_needs_hoist)
        }
        ExprKind::Closure { captures, .. } => !captures.is_empty(),
        ExprKind::MethodCall { base, args, callee, param_tys, .. } => {
            let is_or = callee
                .as_ref()
                .and_then(|q| q.first())
                .map(|s| s == "__sting_opt_method" || s == "__sting_res_method")
                .unwrap_or(false);
            let is_vec_pipe = callee
                .as_ref()
                .map(|q| {
                    q.len() == 2
                        && q[0] == "__sting_vec_method"
                        && matches!(
                            q[1].as_str(),
                            "map" | "filter" | "fold" | "any" | "all" | "for_each"
                        )
                })
                .unwrap_or(false);
            let is_arena_void = callee
                .as_ref()
                .map(|q| q.len() == 2 && q[0] == "__sting_arena_method" && matches!(q[1].as_str(), "reset" | "free"))
                .unwrap_or(false);
            let borrows_rvalue = !is_c_lvalue(base)
                && !matches!(base.ty, Some(Ty::Ref { .. }))
                && (callee
                    .as_ref()
                    .and_then(|q| q.first())
                    .map(|s| {
                        s == "__sting_string_method"
                            || s == "__sting_arena_method"
                            || s == "__sting_vec_method"
                            || s == "__sting_map_method"
                            || s == "__sting_secret_method"
                    })
                    .unwrap_or(false)
                    || matches!(
                        param_tys.as_ref().and_then(|pt| pt.first()),
                        Some(Ty::Ref { .. })
                    ));
            is_or || is_vec_pipe || is_arena_void || borrows_rvalue || expr_needs_hoist(base) || args.iter().any(expr_needs_hoist)
        }
        ExprKind::Index { base, index } => {
            // Slice reads always go through the hoisted path so the fat
            // pointer base is evaluated exactly once, before the index.
            // Array indexes only need hoisting when the base is not a stable
            // variable/field chain (otherwise the base C text is emitted once
            // anyway) or a subexpression needs hoisting.
            expr_needs_hoist(base)
                || expr_needs_hoist(index)
                || !is_stable_place_expr(base)
                || matches!(base.ty, Some(Ty::Slice { .. }))
        }
        ExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_needs_hoist(&f.value)),
        ExprKind::Variant { args, fields, .. } => {
            args.iter().any(expr_needs_hoist) || fields.iter().any(|f| expr_needs_hoist(&f.value))
        }
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => elems.iter().any(expr_needs_hoist),
        ExprKind::TupleIndex { base, .. } => expr_needs_hoist(base),
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::Name(_)
        | ExprKind::Unit => false,
        ExprKind::Spawn { args, id, .. } => id.is_some() || args.iter().any(expr_needs_hoist),
    }
}

fn ty_needs_auto_drop(ty: &Ty) -> bool {
    match ty {
        Ty::OwnedStr | Ty::Arena | Ty::Vec(_) | Ty::Map(_, _) | Ty::Secret(_) => true,
        Ty::Tuple(elems) => elems.iter().any(ty_needs_auto_drop),
        Ty::Struct(qual) => {
            let tag = ty_tag(&Ty::Struct(qual.clone()));
            DROPPABLE_STRUCTS.with(|ds| ds.borrow().contains(&tag))
        }
        _ => false,
    }
}

fn register_tuple_drop_raw(ty: &Ty, expr_c: &str) {
    match ty {
        Ty::OwnedStr => defer_register_raw(format!("sting_string_free(&{expr_c});")),
        Ty::Arena => defer_register_raw(format!("sting_arena_free(&{expr_c});")),
        Ty::Vec(elem) => defer_register_raw(format!("sting_vec_{}_free(&{expr_c});", ty_tag(elem))),
        Ty::Map(k, v) => defer_register_raw(format!("sting_map_{}_{}_free(&{expr_c});", ty_tag(k), ty_tag(v))),
        Ty::Secret(inner) => defer_register_raw(format!("sting_secret_{}_drop(&{expr_c});", ty_tag(inner))),
        Ty::Struct(qual) => {
            let tag = ty_tag(&Ty::Struct(qual.clone()));
            if DROPPABLE_STRUCTS.with(|ds| ds.borrow().contains(&tag)) {
                defer_register_raw(format!("sting_drop_{tag}(&{expr_c});"));
            }
        }
        Ty::Tuple(elems) => {
            for (i, e) in elems.iter().enumerate().rev() {
                register_tuple_drop_raw(e, &format!("{expr_c}.f_{i}"));
            }
        }
        _ => {}
    }
}

fn emit_tuple_eq_expr(ty: &Ty, a: &str, b: &str) -> String {
    match ty {
        Ty::Tuple(elems) => {
            let parts: Vec<String> = elems
                .iter()
                .enumerate()
                .map(|(i, e)| emit_tuple_eq_expr(e, &format!("{a}.f_{i}"), &format!("{b}.f_{i}")))
                .collect();
            format!("({})", parts.join(" && "))
        }
        Ty::Str => format!("((({a}) == ({b})) || (({a}) && ({b}) && strcmp(({a}), ({b})) == 0))"),
        _ => format!("(({a}) == ({b}))"),
    }
}

fn emit_return_with_ensures(
    o: &mut String,
    val_c: &str,
    rty: &Ty,
    indent: usize,
    ensures: Option<&Expr>,
) {
    let p = pad(indent);
    if let Some(ens) = ensures {
        o.push_str(&format!("{p}{{\n"));
        o.push_str(&format!("{p}    {} v_result = {val_c};\n", c_ty(rty)));
        emit_contract_check(o, ens, "ensures", indent + 1);
        o.push_str(&format!("{p}    return v_result;\n"));
        o.push_str(&format!("{p}}}\n"));
    } else {
        o.push_str(&format!("{p}return {val_c};\n"));
    }
}

fn match_pat_tag(scrut_ty: Option<&Ty>, path: &[String]) -> String {
    match scrut_ty {
        Some(Ty::Option(_)) => {
            if path.last().map(String::as_str) == Some("None") {
                "0".to_string()
            } else {
                "1".to_string()
            }
        }
        Some(Ty::Result { .. }) => {
            if path.last().map(String::as_str) == Some("Ok") {
                "0".to_string()
            } else {
                "1".to_string()
            }
        }
        _ => c_ident(path),
    }
}

fn hoist_as(
    o: &mut String,
    expr: &Expr,
    want: &Ty,
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    env: &HashMap<String, String>,
    counter: &mut usize,
) -> String {
    let v = hoist_expr(o, expr, indent, ensures, fn_ret, env, counter);
    let got = expr.ty.as_ref();
    match (want, got) {
        (Ty::Slice { elem: w }, Some(Ty::Array { elem: g, len })) if w == g => {
            format!("({}){{ .data = ({v}).d, .len = {len} }}", c_ty(want))
        }
        _ => v,
    }
}

fn hoist_expr(
    o: &mut String,
    expr: &Expr,
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    env: &HashMap<String, String>,
    counter: &mut usize,
) -> String {
    if !expr_needs_hoist(expr) {
        return emit_expr_in(expr, env);
    }
    let p = pad(indent);
    match &expr.kind {
        ExprKind::If {
            cond,
            then_expr,
            else_expr,
        } => {
            let cv = hoist_expr(o, cond, indent, ensures, fn_ret, env, counter);
            let rty = expr.ty.as_ref().expect("if expr result type");
            let id = *counter;
            *counter += 1;
            let rtmp = format!("_sting_if_{id}");
            let is_unit = matches!(rty, Ty::Unit);
            if is_unit {
                o.push_str(&format!("{p}{} {rtmp} = STING_UNIT;\n", c_ty(rty)));
            } else {
                o.push_str(&format!("{p}{} {rtmp};\n", c_ty(rty)));
            }
            o.push_str(&format!("{p}if ({cv}) {{\n"));
            let tv = hoist_expr(o, then_expr, indent + 1, ensures, fn_ret, env, counter);
            if is_unit || (tv == "(0)" && matches!(then_expr.kind, ExprKind::Block { tail: None, .. } | ExprKind::Return(_))) {
                o.push_str(&format!("{p}    (void)({tv});\n"));
            } else {
                o.push_str(&format!("{p}    {rtmp} = {tv};\n"));
            }
            o.push_str(&format!("{p}}} else {{\n"));
            let ev = hoist_expr(o, else_expr, indent + 1, ensures, fn_ret, env, counter);
            if is_unit || (ev == "(0)" && matches!(else_expr.kind, ExprKind::Block { tail: None, .. } | ExprKind::Return(_))) {
                o.push_str(&format!("{p}    (void)({ev});\n"));
            } else {
                o.push_str(&format!("{p}    {rtmp} = {ev};\n"));
            }
            o.push_str(&format!("{p}}}\n"));
            rtmp
        }
        ExprKind::Return(inner) => {
            let dummy = Stmt::Return { value: (**inner).clone(), span: expr.span };
            emit_stmt(o, &dummy, indent, ensures, fn_ret, counter);
            "(0)".into()
        }
        ExprKind::Unsafe { stmts, tail } => {
            let rty = expr.ty.as_ref().expect("unsafe block type filled by checker");
            let is_unit = matches!(rty, Ty::Unit);
            let tmp = if is_unit {
                String::new()
            } else {
                let id = *counter;
                *counter += 1;
                let t = format!("_sting_u_{id}");
                o.push_str(&format!("{p}{} {t};\n", c_ty(rty)));
                t
            };
            o.push_str(&format!("{p}{{\n"));
            defer_push_frame();
            emit_stmts(o, stmts, indent + 1, ensures, fn_ret, counter);
            if let Some(t) = tail {
                let tv = hoist_expr(o, t, indent + 1, ensures, fn_ret, env, counter);
                if is_unit {
                    o.push_str(&format!("{p}    (void)({tv});\n"));
                } else {
                    o.push_str(&format!("{p}    {tmp} = {tv};\n"));
                }
            }
            let popped = defer_pop_frame();
            if !popped.is_empty() {
                let rev: Vec<DeferItem> = popped.into_iter().rev().collect();
                defer_emit_list(o, &rev, indent + 1, ensures, fn_ret, counter);
            }
            o.push_str(&format!("{p}}}\n"));
            if is_unit { "STING_UNIT".into() } else { tmp }
        }
        ExprKind::Block { stmts, tail } => {
            defer_push_frame();
            emit_stmts(o, stmts, indent, ensures, fn_ret, counter);
            let res = match tail {
                Some(t) => hoist_expr(o, t, indent, ensures, fn_ret, env, counter),
                None => "(0)".into(),
            };
            let popped = defer_pop_frame();
            if !popped.is_empty() {
                let rev: Vec<DeferItem> = popped.into_iter().rev().collect();
                defer_emit_list(o, &rev, indent, ensures, fn_ret, counter);
            }
            res
        }
        ExprKind::Try(inner) => {
            let iv = hoist_expr(o, inner, indent, ensures, fn_ret, env, counter);
            let inner_ty = inner.ty.as_ref().expect("try operand type filled by checker");
            let id = *counter;
            *counter += 1;
            let tmp = format!("_sting_try_{id}");
            let val = format!("_sting_val_{id}");
            o.push_str(&format!("{p}{} {tmp} = {iv};\n", c_ty(inner_ty)));
            match inner_ty {
                Ty::Option(vty) => {
                    o.push_str(&format!("{p}if ({tmp}.tag == 0) {{\n"));
                    let dlist = defer_snapshot_from(0);
                    defer_emit_list(o, &dlist, indent + 1, ensures, fn_ret, counter);
                    let early = format!("({}){{ .tag = 0 }}", c_ty(fn_ret));
                    emit_return_with_ensures(o, &early, fn_ret, indent + 1, ensures);
                    o.push_str(&format!("{p}}}\n"));
                    o.push_str(&format!("{p}{} {val} = {tmp}.u.p_Some.f_0;\n", c_ty(vty)));
                }
                Ty::Result { ok, .. } => {
                    o.push_str(&format!("{p}if ({tmp}.tag == 1) {{\n"));
                    let dlist = defer_snapshot_from(0);
                    defer_emit_list(o, &dlist, indent + 1, ensures, fn_ret, counter);
                    let early = format!(
                        "({}){{ .tag = 1, .u = {{ .p_Err = {{ .f_0 = {tmp}.u.p_Err.f_0 }} }} }}",
                        c_ty(fn_ret)
                    );
                    emit_return_with_ensures(o, &early, fn_ret, indent + 1, ensures);
                    o.push_str(&format!("{p}}}\n"));
                    o.push_str(&format!("{p}{} {val} = {tmp}.u.p_Ok.f_0;\n", c_ty(ok)));
                }
                other => unreachable!("try on non-Option/Result: {}", other.display()),
            }
            val
        }
        ExprKind::Binary {
            op: op @ (BinOp::Eq | BinOp::Ne),
            left,
            right,
        } if matches!(left.ty, Some(Ty::Tuple(_))) => {
            let lty = left.ty.as_ref().unwrap();
            let lv = hoist_expr(o, left, indent, ensures, fn_ret, env, counter);
            let rv = hoist_expr(o, right, indent, ensures, fn_ret, env, counter);
            let id = *counter;
            *counter += 1;
            let tl = format!("_sting_tl_{id}");
            let tr = format!("_sting_tr_{id}");
            o.push_str(&format!("{p}{} {tl} = {lv};\n", c_ty(lty)));
            o.push_str(&format!("{p}{} {tr} = {rv};\n", c_ty(lty)));
            let eq = emit_tuple_eq_expr(lty, &tl, &tr);
            if matches!(op, BinOp::Ne) {
                format!("(!({eq}))")
            } else {
                eq
            }
        }
        ExprKind::Binary {
            op: BinOp::And,
            left,
            right,
        } if expr_needs_hoist(right) => {
            let lv = hoist_expr(o, left, indent, ensures, fn_ret, env, counter);
            let id = *counter;
            *counter += 1;
            let tmp = format!("_sting_sc_{id}");
            o.push_str(&format!("{p}int32_t {tmp} = (({lv}) != 0);\n"));
            o.push_str(&format!("{p}if ({tmp}) {{\n"));
            let rv = hoist_expr(o, right, indent + 1, ensures, fn_ret, env, counter);
            o.push_str(&format!("{p}    {tmp} = (({rv}) != 0);\n"));
            o.push_str(&format!("{p}}}\n"));
            tmp
        }
        ExprKind::Binary {
            op: BinOp::Or,
            left,
            right,
        } if expr_needs_hoist(right) => {
            let lv = hoist_expr(o, left, indent, ensures, fn_ret, env, counter);
            let id = *counter;
            *counter += 1;
            let tmp = format!("_sting_sc_{id}");
            o.push_str(&format!("{p}int32_t {tmp} = (({lv}) != 0);\n"));
            o.push_str(&format!("{p}if (!{tmp}) {{\n"));
            let rv = hoist_expr(o, right, indent + 1, ensures, fn_ret, env, counter);
            o.push_str(&format!("{p}    {tmp} = (({rv}) != 0);\n"));
            o.push_str(&format!("{p}}}\n"));
            tmp
        }
        ExprKind::Binary { op, left, right } => {
            let l = hoist_expr(o, left, indent, ensures, fn_ret, env, counter);
            let r = hoist_expr(o, right, indent, ensures, fn_ret, env, counter);
            emit_binop_at(*op, left.ty.as_ref(), &l, &r, expr.span)
        }
        ExprKind::UnaryNeg(inner) => {
            let v = hoist_expr(o, inner, indent, ensures, fn_ret, env, counter);
            if matches!(inner.ty, Some(Ty::F64)) || matches!(expr.ty, Some(Ty::F64)) {
                format!("(-({v}))")
            } else if matches!(inner.ty, Some(Ty::I64)) || matches!(expr.ty, Some(Ty::I64)) {
                format!("sting_rt_neg64(({v}))")
            } else {
                format!("sting_rt_neg(({v}))")
            }
        }
        ExprKind::LogicalNot(inner) => {
            let v = hoist_expr(o, inner, indent, ensures, fn_ret, env, counter);
            format!("(({v}) == 0)")
        }
        ExprKind::Borrow { inner, .. } => {
            let v = hoist_expr(o, inner, indent, ensures, fn_ret, env, counter);
            format!("(&({v}))")
        }
        ExprKind::Deref { inner } => {
            let v = hoist_expr(o, inner, indent, ensures, fn_ret, env, counter);
            format!("(*({v}))")
        }
        ExprKind::Comptime { inner } => hoist_expr(o, inner, indent, ensures, fn_ret, env, counter),
        ExprKind::Field { base, field, .. } => {
            let v = hoist_expr(o, base, indent, ensures, fn_ret, env, counter);
            if matches!(base.ty, Some(Ty::Ref { .. })) {
                format!("({v})->{}", c_field(field))
            } else {
                format!("({v}).{}", c_field(field))
            }
        }
        ExprKind::Index { base, index } => {
            let b_raw = hoist_expr(o, base, indent, ensures, fn_ret, env, counter);
            let b = match base.ty.as_ref() {
                // Capture the slice fat pointer once, before evaluating the
                // index expression. This preserves base-then-index evaluation
                // order and avoids emitting the base expression twice (which
                // matters when the base is a call or other side-effecting
                // expression) and protects against the index mutating the
                // binding the slice came from.
                Some(Ty::Slice { .. }) => {
                    let bty = base.ty.as_ref().expect("index base type filled by checker");
                    let id = *counter;
                    *counter += 1;
                    let tmp = format!("_sting_slice_{id}");
                    o.push_str(&format!("{p}{} {tmp} = {b_raw};\n", c_ty(bty)));
                    tmp
                }
                _ if !is_stable_place_expr(base) => {
                    let bty = base.ty.as_ref().expect("index base type filled by checker");
                    let id = *counter;
                    *counter += 1;
                    let tmp = format!("_sting_bidx_{id}");
                    o.push_str(&format!("{p}{} {tmp} = {b_raw};\n", c_ty(bty)));
                    tmp
                }
                _ => b_raw,
            };
            let idx = hoist_expr(o, index, indent, ensures, fn_ret, env, counter);
            let idx_c = if pco_index_proved(expr.span) {
                format!("({idx})")
            } else {
                format!("sting_check_index({idx}, {})", match base.ty.as_ref() {
                    Some(Ty::Array { len, .. }) => format!("{len}"),
                    Some(Ty::Slice { .. }) | Some(Ty::Vec(_)) => format!("({b}).len"),
                    Some(Ty::Ref { inner, .. }) => match inner.as_ref() {
                        Ty::Vec(_) | Ty::Slice { .. } => format!("({b})->len"),
                        Ty::Array { len, .. } => format!("{len}"),
                        _ => "0".into(),
                    },
                    _ => "0".into(),
                })
            };
            match base.ty.as_ref() {
                Some(Ty::Array { .. }) => format!("({b}).d[{idx_c}]"),
                Some(Ty::Slice { .. }) | Some(Ty::Vec(_)) => format!("({b}).data[{idx_c}]"),
                Some(Ty::Ref { inner, .. }) => match inner.as_ref() {
                    Ty::Vec(_) | Ty::Slice { .. } => format!("({b})->data[{idx_c}]"),
                    Ty::Array { .. } => format!("({b})->d[{idx_c}]"),
                    _ => format!("({b})[{idx_c}]"),
                },
                _ => format!("({b})[{idx_c}]"),
            }
        }
        ExprKind::Call {
            args,
            qual,
            param_tys,
            extern_c,
            inst_tys,
            ..
        } => {
            let q = qual.as_ref().expect("callee filled by checker");
            if q.len() == 2 && q[0] == "__sting_fn_call" {
                let fvar = env.get(&q[1]).cloned().unwrap_or_else(|| c_var(&q[1]));
                let mut call_args = Vec::with_capacity(args.len() + 1);
                call_args.push(format!("{fvar}._env"));
                match param_tys {
                    Some(pts) => {
                        for (a, t) in args.iter().zip(pts.iter()) {
                            call_args.push(hoist_as(o, a, t, indent, ensures, fn_ret, env, counter));
                        }
                    }
                    None => {
                        for a in args {
                            call_args.push(hoist_expr(o, a, indent, ensures, fn_ret, env, counter));
                        }
                    }
                }
                return format!("{fvar}.call({})", call_args.join(", "));
            }
            if q.len() == 1 && q[0] == "__sting_vec_new" {
                let elem = &inst_tys.as_ref().expect("vec elem ty")[0];
                return format!("sting_vec_{}_new()", ty_tag(elem));
            }
            if q.len() == 1 && q[0] == "__sting_map_new" {
                let tys = inst_tys.as_ref().expect("map kv tys");
                return format!("sting_map_{}_{}_new()", ty_tag(&tys[0]), ty_tag(&tys[1]));
            }
            if q.len() == 1 && q[0] == "__sting_secret_new" {
                let inner = &inst_tys.as_ref().expect("secret inner ty")[0];
                let v = hoist_as(o, &args[0], inner, indent, ensures, fn_ret, env, counter);
                return format!("sting_secret_{}_new({v})", ty_tag(inner));
            }
            if q.len() == 1 && q[0] == "__sting_chan_new" {
                let elem = &inst_tys.as_ref().expect("chan elem ty")[0];
                let cap = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                return format!("sting_chan_{}_new({cap})", ty_tag(elem));
            }
            if q.len() == 1 && q[0] == "__sting_sizeof" {
                let t = &inst_tys.as_ref().expect("sizeof ty")[0];
                return format!("((int32_t)sizeof({}))", c_ty(t));
            }
            if q.len() == 1 && q[0] == "__sting_alignof" {
                let t = &inst_tys.as_ref().expect("alignof ty")[0];
                return format!("((int32_t)_Alignof({}))", c_ty(t));
            }
            if q.len() == 1 && q[0].starts_with("__sting_vec4") {
                let cname = q[0].trim_start_matches("__");
                let list = args
                    .iter()
                    .map(|a| hoist_expr(o, a, indent, ensures, fn_ret, env, counter))
                    .collect::<Vec<_>>()
                    .join(", ");
                return format!("{cname}({list})");
            }
            if q.len() == 1 && (q[0].starts_with("__sting_tcp_") || q[0].starts_with("__sting_udp_")) {
                let mut hargs = Vec::with_capacity(args.len());
                for a in args {
                    hargs.push(hoist_expr(o, a, indent, ensures, fn_ret, env, counter));
                }
                let raw_name = if q[0].starts_with("__sting_tcp_") {
                    format!("sting_tcp_{}_raw", q[0].trim_start_matches("__sting_tcp_"))
                } else {
                    format!("sting_udp_{}_raw", q[0].trim_start_matches("__sting_udp_"))
                };
                let call = format!("{raw_name}({})", hargs.join(", "));
                return match q[0].as_str() {
                    "__sting_tcp_local_port" | "__sting_udp_local_port" => call,
                    "__sting_tcp_close" | "__sting_udp_close" => {
                        o.push_str(&format!("{p}{call};\n"));
                        "STING_UNIT".into()
                    }
                    "__sting_tcp_set_timeout_ms" => {
                        let id = *counter;
                        *counter += 1;
                        let tr = format!("_sting_tr_{id}");
                        o.push_str(&format!("{p}int32_t {tr} = {call};\n"));
                        format!(
                            "(({tr} >= 0) ? (sting_Result_unit_i32){{ .tag = 0, .u = {{ .p_Ok = {{ .f_0 = STING_UNIT }} }} }} : (sting_Result_unit_i32){{ .tag = 1, .u = {{ .p_Err = {{ .f_0 = -{tr} }} }} }})"
                        )
                    }
                    _ => {
                        let id = *counter;
                        *counter += 1;
                        let tr = format!("_sting_tr_{id}");
                        o.push_str(&format!("{p}int32_t {tr} = {call};\n"));
                        format!(
                            "(({tr} >= 0) ? (sting_Result_i32_i32){{ .tag = 0, .u = {{ .p_Ok = {{ .f_0 = {tr} }} }} }} : (sting_Result_i32_i32){{ .tag = 1, .u = {{ .p_Err = {{ .f_0 = -{tr} }} }} }})"
                        )
                    }
                };
            }
            if q == &["$format"] {
                let dst = format!("_sting_fmt_{}", *counter);
                *counter += 1;
                o.push_str(&format!("{p}sting_string {dst} = sting_string_from(\"\");\n"));
                for a in args {
                    let value = hoist_expr(o,a,indent,ensures,fn_ret,env,counter);
                    match a.ty.as_ref().unwrap() {
                        Ty::Str => o.push_str(&format!("{p}sting_string_push_str(&{dst},{value});\n")),
                        Ty::OwnedStr => o.push_str(&format!("{p}sting_string_push_str(&{dst},sting_string_as_str(&{value}));\n")),
                        ty => {
                            let conv = match ty { Ty::I32 => "i32", Ty::I64 => "i64", Ty::U64 => "u64", _ => unreachable!() };
                            o.push_str(&format!("{p}{{ sting_string part = sting_{conv}_to_str({value}); sting_string_push_str(&{dst},sting_string_as_str(&part)); sting_string_free(&part); }}\n"));
                        }
                    }
                }
                return dst;
            }
            if q.len() == 1 && q[0].starts_with("__sting_conv_") {
                let mut hargs = Vec::with_capacity(args.len());
                for a in args {
                    hargs.push(hoist_expr(o, a, indent, ensures, fn_ret, env, counter));
                }
                return match q[0].as_str() {
                    "__sting_conv_i32_to_str" => format!("sting_i32_to_str({})", hargs[0]),
                    "__sting_conv_i64_to_str" => format!("sting_i64_to_str({})", hargs[0]),
                    "__sting_conv_u64_to_str" => format!("sting_u64_to_str({})", hargs[0]),
                    _ => unreachable!(),
                };
            }
            if q.len() == 1 && (q[0] == "__sting_str_parse_i32" || q[0] == "__sting_str_parse_i64") {
                let a0 = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                let id = *counter;
                *counter += 1;
                let pv = format!("_sting_pv_{id}");
                let pe = format!("_sting_pe_{id}");
                return if q[0] == "__sting_str_parse_i32" {
                    o.push_str(&format!("{p}int32_t {pv} = 0;\n{p}int32_t {pe} = sting_str_parse_i32_raw({a0}, &{pv});\n"));
                    format!("(({pe} == 0) ? (sting_Result_i32_i32){{ .tag = 0, .u = {{ .p_Ok = {{ .f_0 = {pv} }} }} }} : (sting_Result_i32_i32){{ .tag = 1, .u = {{ .p_Err = {{ .f_0 = {pe} }} }} }})")
                } else {
                    o.push_str(&format!("{p}int64_t {pv} = 0;\n{p}int32_t {pe} = sting_str_parse_i64_raw({a0}, &{pv});\n"));
                    format!("(({pe} == 0) ? (sting_Result_i64_i32){{ .tag = 0, .u = {{ .p_Ok = {{ .f_0 = {pv} }} }} }} : (sting_Result_i64_i32){{ .tag = 1, .u = {{ .p_Err = {{ .f_0 = {pe} }} }} }})")
                };
            }
            if q.len() == 1 && (q[0].starts_with("__sting_volatile_") || q[0].starts_with("__sting_addr_of_mut_") || q[0] == "__sting_memory_fence") {
                if q[0] == "__sting_memory_fence" {
                    o.push_str(&format!("{p}sting_memory_fence();\n"));
                    return "STING_UNIT".into();
                }
                let a0 = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                return match q[0].as_str() {
                    "__sting_volatile_read_u8" => format!("((uint32_t)(*(volatile uint8_t *)(uintptr_t)({a0})))"),
                    "__sting_volatile_read_u32" => format!("(*(volatile uint32_t *)(uintptr_t)({a0}))"),
                    "__sting_volatile_read_u64" => format!("(*(volatile uint64_t *)(uintptr_t)({a0}))"),
                    "__sting_addr_of_mut_u32" | "__sting_addr_of_mut_u64" => format!("((uint64_t)(uintptr_t)({a0}))"),
                    "__sting_volatile_write_u8" => {
                        let a1 = hoist_expr(o, &args[1], indent, ensures, fn_ret, env, counter);
                        o.push_str(&format!("{p}(*(volatile uint8_t *)(uintptr_t)({a0}) = (uint8_t)({a1}));\n"));
                        "STING_UNIT".into()
                    }
                    "__sting_volatile_write_u32" => {
                        let a1 = hoist_expr(o, &args[1], indent, ensures, fn_ret, env, counter);
                        o.push_str(&format!("{p}(*(volatile uint32_t *)(uintptr_t)({a0}) = (uint32_t)({a1}));\n"));
                        "STING_UNIT".into()
                    }
                    "__sting_volatile_write_u64" => {
                        let a1 = hoist_expr(o, &args[1], indent, ensures, fn_ret, env, counter);
                        o.push_str(&format!("{p}(*(volatile uint64_t *)(uintptr_t)({a0}) = (uint64_t)({a1}));\n"));
                        "STING_UNIT".into()
                    }
                    _ => unreachable!(),
                };
            }
            let list = match param_tys {
                Some(pts) => args
                    .iter()
                    .zip(pts.iter())
                    .map(|(a, t)| hoist_as(o, a, t, indent, ensures, fn_ret, env, counter))
                    .collect::<Vec<_>>()
                    .join(", "),
                None => args
                    .iter()
                    .map(|a| hoist_expr(o, a, indent, ensures, fn_ret, env, counter))
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            let name = match inst_tys {
                Some(inst) if !inst.is_empty() => mono_c_name(q, inst),
                _ => {
                    let raw = c_call_name(q, *extern_c);
                    if *extern_c {
                        match raw.as_str() {
                            "http_get_ctx" => "sting_http_buf_get_ctx".to_string(),
                            "http_post_ctx" => "sting_http_buf_post_ctx".to_string(),
                            _ => raw,
                        }
                    } else {
                        raw
                    }
                }
            };
            if *extern_c && matches!(expr.ty, Some(Ty::Unit)) {
                o.push_str(&format!("{p}{name}({list});\n"));
                return "STING_UNIT".to_string();
            }
            format!("{name}({list})")
        }
        ExprKind::MethodCall {
            base,
            callee,
            param_tys,
            args,
            ..
        } => {
            let q = callee.as_ref().expect("method callee filled by checker");
            if q.len() == 2 && (q[0] == "__sting_vec4i32_method" || q[0] == "__sting_vec4f64_method") {
                let prefix = if q[0] == "__sting_vec4i32_method" { "sting_vec4i32" } else { "sting_vec4f64" };
                let m = &q[1];
                let mut call_args = vec![hoist_expr(o, base, indent, ensures, fn_ret, env, counter)];
                for a in args {
                    call_args.push(hoist_expr(o, a, indent, ensures, fn_ret, env, counter));
                }
                return format!("{prefix}_{m}({})", call_args.join(", "));
            }
            if q.len() == 2 && q[0] == "__sting_arena_method" {
                let m = &q[1];
                let aptr = match base.ty.as_ref().expect("arena recv ty") {
                    Ty::Arena => hoist_recv_ptr(o, base, indent, ensures, fn_ret, env, counter),
                    Ty::Ref { inner, .. } if matches!(inner.as_ref(), Ty::Arena) => {
                        hoist_expr(o, base, indent, ensures, fn_ret, env, counter)
                    }
                    _ => unreachable!("arena method on non-Arena"),
                };
                if m == "reset" || m == "free" {
                    o.push_str(&format!("{p}sting_arena_{m}({aptr});\n"));
                    return "STING_UNIT".to_string();
                }
                let mut call_args = vec![aptr];
                for a in args {
                    call_args.push(hoist_expr(o, a, indent, ensures, fn_ret, env, counter));
                }
                return format!("sting_arena_{m}({})", call_args.join(", "));
            }
            if q.len() == 2 && q[0] == "__sting_string_method" {
                let m = &q[1];
                let sptr = match base.ty.as_ref().expect("string recv ty") {
                    Ty::OwnedStr => hoist_recv_ptr(o, base, indent, ensures, fn_ret, env, counter),
                    Ty::Ref { inner, .. } if matches!(inner.as_ref(), Ty::OwnedStr) => {
                        hoist_expr(o, base, indent, ensures, fn_ret, env, counter)
                    }
                    _ => unreachable!("string method on non-String"),
                };
                return if m == "push_str" || m == "push_byte" {
                    let a = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                    format!("sting_string_{m}({sptr}, {a})")
                } else {
                    format!("sting_string_{m}({sptr})")
                };
            }
            if q.len() == 2 && q[0] == "__sting_buf_method" {
                let fn_name = &q[1];
                let mut call_args = vec![hoist_expr(o, base, indent, ensures, fn_ret, env, counter)];
                for a in args {
                    call_args.push(hoist_expr(o, a, indent, ensures, fn_ret, env, counter));
                }
                return format!("{fn_name}({})", call_args.join(", "));
            }
            if q.len() == 2 && q[0] == "__sting_vec_method" {
                let m = &q[1];
                let (vptr, elem) = match base.ty.as_ref().expect("vec recv ty") {
                    Ty::Vec(e) => (hoist_recv_ptr(o, base, indent, ensures, fn_ret, env, counter), e.as_ref()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Vec(e) => (hoist_expr(o, base, indent, ensures, fn_ret, env, counter), e.as_ref()),
                        _ => unreachable!("vec method on non-vec ref"),
                    },
                    _ => unreachable!("vec method on non-vec"),
                };
                let tag = ty_tag(elem);
                if matches!(m.as_str(), "map" | "filter" | "fold" | "any" | "all" | "for_each") {
                    let free_rval = !is_c_lvalue(base) && !matches!(base.ty, Some(Ty::Ref { .. }));
                    let pid = *counter;
                    *counter += 1;
                    let idx = format!("_sting_vi_{pid}");
                    let rtmp = format!("_sting_vr_{pid}");
                    let ftmp = format!("_sting_vf_{pid}");
                    if free_rval {
                        o.push_str(&format!("{p}sting_vec_{tag} *{rtmp} = {vptr};\n"));
                    } else {
                        o.push_str(&format!("{p}sting_vec_{tag} const *{rtmp} = {vptr};\n"));
                    }
                    return match m.as_str() {
                        "map" => {
                            let fval = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                            let fty = args[0].ty.as_ref().expect("map cb ty");
                            let out_elem = match expr.ty.as_ref().expect("map out ty") {
                                Ty::Vec(oe) => oe.as_ref(),
                                _ => unreachable!(),
                            };
                            let otag = ty_tag(out_elem);
                            let out = format!("_sting_vp_{pid}");
                            o.push_str(&format!("{p}{} {ftmp} = {fval};\n", c_ty(fty)));
                            o.push_str(&format!("{p}sting_vec_{otag} {out} = sting_vec_{otag}_new();\n"));
                            o.push_str(&format!("{p}for (int32_t {idx} = 0; {idx} < {rtmp}->len; {idx}++) {{\n"));
                            o.push_str(&format!("{p}    sting_vec_{otag}_push(&{out}, {ftmp}.call({ftmp}._env, {rtmp}->data[{idx}]));\n"));
                            o.push_str(&format!("{p}}}\n"));
                            if free_rval {
                                o.push_str(&format!("{p}sting_vec_{tag}_free({rtmp});\n"));
                            }
                            out
                        }
                        "filter" => {
                            let fval = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                            let fty = args[0].ty.as_ref().expect("filter cb ty");
                            let out = format!("_sting_vp_{pid}");
                            let el = format!("_sting_ve_{pid}");
                            o.push_str(&format!("{p}{} {ftmp} = {fval};\n", c_ty(fty)));
                            o.push_str(&format!("{p}sting_vec_{tag} {out} = sting_vec_{tag}_new();\n"));
                            o.push_str(&format!("{p}for (int32_t {idx} = 0; {idx} < {rtmp}->len; {idx}++) {{\n"));
                            o.push_str(&format!("{p}    {} {el} = {rtmp}->data[{idx}];\n", c_ty(elem)));
                            o.push_str(&format!("{p}    if ({ftmp}.call({ftmp}._env, {el})) {{ sting_vec_{tag}_push(&{out}, {el}); }}\n"));
                            o.push_str(&format!("{p}}}\n"));
                            if free_rval {
                                o.push_str(&format!("{p}sting_vec_{tag}_free({rtmp});\n"));
                            }
                            out
                        }
                        "fold" => {
                            let init = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                            let acc_ty = args[0].ty.as_ref().expect("fold acc ty");
                            let fval = hoist_expr(o, &args[1], indent, ensures, fn_ret, env, counter);
                            let fty = args[1].ty.as_ref().expect("fold cb ty");
                            let acc = format!("_sting_va_{pid}");
                            o.push_str(&format!("{p}{} {acc} = {init};\n", c_ty(acc_ty)));
                            o.push_str(&format!("{p}{} {ftmp} = {fval};\n", c_ty(fty)));
                            o.push_str(&format!("{p}for (int32_t {idx} = 0; {idx} < {rtmp}->len; {idx}++) {{\n"));
                            o.push_str(&format!("{p}    {acc} = {ftmp}.call({ftmp}._env, {acc}, {rtmp}->data[{idx}]);\n"));
                            o.push_str(&format!("{p}}}\n"));
                            if free_rval {
                                o.push_str(&format!("{p}sting_vec_{tag}_free({rtmp});\n"));
                            }
                            acc
                        }
                        "any" => {
                            let fval = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                            let fty = args[0].ty.as_ref().expect("any cb ty");
                            let res = format!("_sting_vb_{pid}");
                            o.push_str(&format!("{p}{} {ftmp} = {fval};\n", c_ty(fty)));
                            o.push_str(&format!("{p}int32_t {res} = 0;\n"));
                            o.push_str(&format!("{p}for (int32_t {idx} = 0; {idx} < {rtmp}->len; {idx}++) {{\n"));
                            o.push_str(&format!("{p}    if ({ftmp}.call({ftmp}._env, {rtmp}->data[{idx}])) {{ {res} = 1; break; }}\n"));
                            o.push_str(&format!("{p}}}\n"));
                            if free_rval {
                                o.push_str(&format!("{p}sting_vec_{tag}_free({rtmp});\n"));
                            }
                            res
                        }
                        "all" => {
                            let fval = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                            let fty = args[0].ty.as_ref().expect("all cb ty");
                            let res = format!("_sting_vb_{pid}");
                            o.push_str(&format!("{p}{} {ftmp} = {fval};\n", c_ty(fty)));
                            o.push_str(&format!("{p}int32_t {res} = 1;\n"));
                            o.push_str(&format!("{p}for (int32_t {idx} = 0; {idx} < {rtmp}->len; {idx}++) {{\n"));
                            o.push_str(&format!("{p}    if (!({ftmp}.call({ftmp}._env, {rtmp}->data[{idx}]))) {{ {res} = 0; break; }}\n"));
                            o.push_str(&format!("{p}}}\n"));
                            if free_rval {
                                o.push_str(&format!("{p}sting_vec_{tag}_free({rtmp});\n"));
                            }
                            res
                        }
                        "for_each" => {
                            let fval = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                            let fty = args[0].ty.as_ref().expect("for_each cb ty");
                            o.push_str(&format!("{p}{} {ftmp} = {fval};\n", c_ty(fty)));
                            o.push_str(&format!("{p}for (int32_t {idx} = 0; {idx} < {rtmp}->len; {idx}++) {{\n"));
                            o.push_str(&format!("{p}    (void){ftmp}.call({ftmp}._env, {rtmp}->data[{idx}]);\n"));
                            o.push_str(&format!("{p}}}\n"));
                            if free_rval {
                                o.push_str(&format!("{p}sting_vec_{tag}_free({rtmp});\n"));
                            }
                            "STING_UNIT".to_string()
                        }
                        _ => unreachable!(),
                    };
                }
                return if m == "push" || m == "contains" || m == "remove" {
                    let a = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                    format!("sting_vec_{tag}_{m}({vptr}, {a})")
                } else {
                    format!("sting_vec_{tag}_{m}({vptr})")
                };
            }
            if q.len() == 2 && (q[0] == "__sting_opt_method" || q[0] == "__sting_res_method") {
                let m = &q[1];
                let is_opt = q[0] == "__sting_opt_method";
                let is_ref = matches!(base.ty, Some(Ty::Ref { .. }));
                let b_raw = hoist_expr(o, base, indent, ensures, fn_ret, env, counter);
                let bty = base.ty.as_ref().expect("opt/res recv ty");
                let id = *counter;
                *counter += 1;
                let tmp = format!("_sting_or_{id}");
                o.push_str(&format!("{p}{} {tmp} = {b_raw};\n", c_ty(bty)));
                let acc = if is_ref { format!("(*{tmp})") } else { tmp };
                return match (is_opt, m.as_str()) {
                    (true, "is_some") => format!("(({acc}).tag == 1)"),
                    (true, "is_none") => format!("(({acc}).tag == 0)"),
                    (false, "is_ok") => format!("(({acc}).tag == 0)"),
                    (false, "is_err") => format!("(({acc}).tag == 1)"),
                    (true, "unwrap") => {
                        o.push_str(&format!("{p}if (({acc}).tag != 1) {{ fprintf(stderr, \"error: called unwrap on None\\n\"); exit(1); }}\n"));
                        format!("(({acc}).u.p_Some.f_0)")
                    }
                    (false, "unwrap") => {
                        o.push_str(&format!("{p}if (({acc}).tag != 0) {{ fprintf(stderr, \"error: called unwrap on Err\\n\"); exit(1); }}\n"));
                        format!("(({acc}).u.p_Ok.f_0)")
                    }
                    (false, "unwrap_err") => {
                        o.push_str(&format!("{p}if (({acc}).tag != 1) {{ fprintf(stderr, \"error: called unwrap_err on Ok\\n\"); exit(1); }}\n"));
                        format!("(({acc}).u.p_Err.f_0)")
                    }
                    // M80: `unwrap_or` takes its default eagerly, exactly once
                    // (matching Rust). Previously only defaults that happened to
                    // need hoisting (block / if / match expressions) were
                    // evaluated eagerly, because `hoist_expr` emits statements
                    // for those; a plain call default stayed inline in the
                    // ternary's else-branch and was therefore lazy. Observable
                    // proof on M79:
                    //   `Some(5).unwrap_or(tick(9))`          -> "5"    (lazy)
                    //   `Some(5).unwrap_or(if c { tick(9) }…)` -> "T5"   (eager)
                    // The default is now always materialized into a temporary
                    // before the selection, so both forms evaluate it once.
                    (true, "unwrap_or") => {
                        let d = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                        let dty = args[0].ty.as_ref().expect("unwrap_or default ty");
                        let did = *counter;
                        *counter += 1;
                        let dtmp = format!("_sting_uod_{did}");
                        o.push_str(&format!("{p}{} {dtmp} = {d};\n", c_ty(dty)));
                        format!("((({acc}).tag == 1) ? ({acc}).u.p_Some.f_0 : ({dtmp}))")
                    }
                    (false, "unwrap_or") => {
                        let d = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                        let dty = args[0].ty.as_ref().expect("unwrap_or default ty");
                        let did = *counter;
                        *counter += 1;
                        let dtmp = format!("_sting_uod_{did}");
                        o.push_str(&format!("{p}{} {dtmp} = {d};\n", c_ty(dty)));
                        format!("((({acc}).tag == 0) ? ({acc}).u.p_Ok.f_0 : ({dtmp}))")
                    }
                    _ => unreachable!("opt/res method"),
                };
            }
            if q.len() == 2 && q[0] == "__sting_chan_method" {
                let m = &q[1];
                let elem = match base.ty.as_ref().expect("chan recv ty") {
                    Ty::Channel(e) => e.as_ref(),
                    Ty::Ref { inner: r, .. } => match r.as_ref() {
                        Ty::Channel(e) => e.as_ref(),
                        _ => unreachable!("chan method on non-chan ref"),
                    },
                    _ => unreachable!("chan method on non-chan"),
                };
                let b = hoist_expr(o, base, indent, ensures, fn_ret, env, counter);
                let ch = if matches!(base.ty, Some(Ty::Ref { .. })) { format!("(*({b}))") } else { b };
                let tag = ty_tag(elem);
                return if m == "send" {
                    let v = hoist_as(o, &args[0], elem, indent, ensures, fn_ret, env, counter);
                    format!("sting_chan_{tag}_send({ch}, {v})")
                } else {
                    format!("sting_chan_{tag}_{m}({ch})")
                };
            }
            if q.len() == 2 && q[0] == "__sting_secret_method" {
                let m = &q[1];
                let (sptr, inner) = match base.ty.as_ref().expect("secret recv ty") {
                    Ty::Secret(t) => (hoist_recv_ptr(o, base, indent, ensures, fn_ret, env, counter), t.as_ref()),
                    Ty::Ref { inner: r, .. } => match r.as_ref() {
                        Ty::Secret(t) => (hoist_expr(o, base, indent, ensures, fn_ret, env, counter), t.as_ref()),
                        _ => unreachable!("secret method on non-secret ref"),
                    },
                    _ => unreachable!("secret method on non-secret"),
                };
                let tag = ty_tag(inner);
                return if m == "ct_eq" {
                    let other = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                    format!("sting_secret_{tag}_ct_eq({sptr}, {other})")
                } else {
                    format!("sting_secret_{tag}_{m}({sptr})")
                };
            }
            if q.len() == 2 && q[0] == "__sting_map_method" {
                let m = &q[1];
                let (mptr, kty, vty) = match base.ty.as_ref().expect("map recv ty") {
                    Ty::Map(k, v) => (hoist_recv_ptr(o, base, indent, ensures, fn_ret, env, counter), k.as_ref(), v.as_ref()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Map(k, v) => (hoist_expr(o, base, indent, ensures, fn_ret, env, counter), k.as_ref(), v.as_ref()),
                        _ => unreachable!("map method on non-map ref"),
                    },
                    _ => unreachable!("map method on non-map"),
                };
                let ktag = ty_tag(kty);
                let vtag = ty_tag(vty);
                return if m == "insert" || m == "get_or" {
                    let a0 = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                    let a1 = hoist_expr(o, &args[1], indent, ensures, fn_ret, env, counter);
                    format!("sting_map_{ktag}_{vtag}_{m}({mptr}, {a0}, {a1})")
                } else if !args.is_empty() {
                    let a0 = hoist_expr(o, &args[0], indent, ensures, fn_ret, env, counter);
                    format!("sting_map_{ktag}_{vtag}_{m}({mptr}, {a0})")
                } else {
                    format!("sting_map_{ktag}_{vtag}_{m}({mptr})")
                };
            }
            let recv = match param_tys.as_ref().and_then(|pt| pt.first()) {
                Some(Ty::Ref { .. }) if !matches!(base.ty, Some(Ty::Ref { .. })) => {
                    hoist_recv_ptr(o, base, indent, ensures, fn_ret, env, counter)
                }
                Some(t) if !matches!(t, Ty::Ref { .. }) && matches!(base.ty, Some(Ty::Ref { .. })) => {
                    let b = hoist_expr(o, base, indent, ensures, fn_ret, env, counter);
                    format!("(*({b}))")
                }
                Some(t) => hoist_as(o, base, t, indent, ensures, fn_ret, env, counter),
                None => hoist_expr(o, base, indent, ensures, fn_ret, env, counter),
            };
            let mut call_args = vec![recv];
            for (i, a) in args.iter().enumerate() {
                let ea = match param_tys.as_ref().and_then(|pt| pt.get(i + 1)) {
                    Some(t) => hoist_as(o, a, t, indent, ensures, fn_ret, env, counter),
                    None => hoist_expr(o, a, indent, ensures, fn_ret, env, counter),
                };
                call_args.push(ea);
            }
            format!("{}({})", c_fn_name(q), call_args.join(", "))
        }
        ExprKind::StructLit { fields, qual, .. } => {
            let name = match &expr.ty {
                Some(ty) => c_ty(ty),
                None => c_ident(qual.as_ref().expect("struct path filled by checker")),
            };
            let inits = fields
                .iter()
                .map(|f| {
                    let v = match &f.field_ty {
                        Some(want) => {
                            if expr_needs_hoist(&f.value) {
                                hoist_as(o, &f.value, want, indent, ensures, fn_ret, env, counter)
                            } else {
                                emit_as(&f.value, want, env)
                            }
                        }
                        None => hoist_expr(o, &f.value, indent, ensures, fn_ret, env, counter),
                    };
                    format!(".{} = {v}", c_field(&f.name))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("({name}){{ {inits} }}")
        }
        ExprKind::Variant {
            path,
            discr,
            args,
            fields,
        } => {
            let ty = expr.ty.as_ref().expect("enum type filled by checker");
            let cname = c_ty(ty);
            let tag = match ty {
                Ty::Option(_) | Ty::Result { .. } => discr.expect("variant discriminant").to_string(),
                _ => c_ident(&path.segments),
            };
            let vname = path.segments.last().unwrap();
            if args.is_empty() && fields.is_empty() {
                format!("({cname}){{ .tag = {tag} }}")
            } else if !args.is_empty() {
                let inits = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let v = hoist_expr(o, a, indent, ensures, fn_ret, env, counter);
                        format!(".f_{i} = {v}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({cname}){{ .tag = {tag}, .u = {{ .p_{vname} = {{ {inits} }} }} }}")
            } else {
                let inits = fields
                    .iter()
                    .map(|f| {
                        let v = hoist_expr(o, &f.value, indent, ensures, fn_ret, env, counter);
                        format!(".{} = {v}", c_field(&f.name))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({cname}){{ .tag = {tag}, .u = {{ .p_{vname} = {{ {inits} }} }} }}")
            }
        }
        ExprKind::ArrayRepeat { elem, len } => {
            let ty = expr.ty.as_ref().expect("array repeat type filled by checker");
            let id = *counter;
            *counter += 1;
            let atmp = format!("_sting_ar_{id}");
            let itmp = format!("_sting_ai_{id}");
            o.push_str(&format!("{p}{} {atmp};\n", c_ty(ty)));
            o.push_str(&format!("{p}for (int32_t {itmp} = 0; {itmp} < {len}; {itmp}++) {{\n"));
            let ev = hoist_expr(o, elem, indent + 1, ensures, fn_ret, env, counter);
            o.push_str(&format!("{p}    {atmp}.d[{itmp}] = {ev};\n"));
            o.push_str(&format!("{p}}}\n"));
            atmp
        }
        ExprKind::Closure { id, captures, .. } => {
            let ty = expr.ty.as_ref().expect("closure type filled by checker");
            let cid = id.expect("closure id filled by checker");
            if captures.is_empty() {
                format!("({}){{ .call = _sting_cl_fn_{cid}, ._env = ((void *)0) }}", c_ty(ty))
            } else {
                let tmp_id = *counter;
                *counter += 1;
                let evar = format!("_sting_ce_{tmp_id}");
                let inits = captures
                    .iter()
                    .map(|(name, _)| {
                        let src = env.get(name).cloned().unwrap_or_else(|| c_var(name));
                        format!(".{} = {src}", c_var(name))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                o.push_str(&format!(
                    "{p}_sting_cl_env_{cid} {evar} = (_sting_cl_env_{cid}){{ {inits} }};\n"
                ));
                format!(
                    "({}){{ .call = _sting_cl_fn_{cid}, ._env = (void *)&{evar} }}",
                    c_ty(ty)
                )
            }
        }
        ExprKind::Tuple(elems) => {
            let ty = expr.ty.as_ref().expect("tuple type filled by checker");
            let mut inits = Vec::with_capacity(elems.len());
            for (i, e) in elems.iter().enumerate() {
                let v = hoist_expr(o, e, indent, ensures, fn_ret, env, counter);
                inits.push(format!(".f_{i} = {v}"));
            }
            format!("({}){{ {} }}", c_ty(ty), inits.join(", "))
        }
        ExprKind::TupleIndex { base, index, .. } => {
            let b = hoist_expr(o, base, indent, ensures, fn_ret, env, counter);
            if matches!(base.ty, Some(Ty::Ref { .. })) {
                format!("({b})->f_{index}")
            } else {
                format!("({b}).f_{index}")
            }
        }
        ExprKind::ArrayLit { elems } => {
            let ty = expr.ty.as_ref().expect("array type filled by checker");
            let inner = elems
                .iter()
                .map(|e| hoist_expr(o, e, indent, ensures, fn_ret, env, counter))
                .collect::<Vec<_>>()
                .join(", ");
            format!("({}){{ .d = {{ {inner} }} }}", c_ty(ty))
        }
        ExprKind::Match { scrutinee, arms } => {
            let sv = hoist_expr(o, scrutinee, indent, ensures, fn_ret, env, counter);
            let sty = scrutinee.ty.as_ref().expect("match scrutinee type");
            let rty = expr.ty.as_ref().expect("match result type");
            let id = *counter;
            *counter += 1;
            let stmp = format!("_sting_m_{id}");
            let rtmp = format!("_sting_mr_{id}");
            let is_unit = matches!(rty, Ty::Unit);
            o.push_str(&format!("{p}{} {stmp} = {sv};\n", c_ty(sty)));
            if is_unit {
                o.push_str(&format!("{p}{} {rtmp} = STING_UNIT;\n", c_ty(rty)));
            } else {
                o.push_str(&format!("{p}{} {rtmp};\n", c_ty(rty)));
            }
            let last = arms.len() - 1;
            let mut extra_closes = 0usize;
            let mut need_else = false;
            for (idx, arm) in arms.iter().enumerate() {
                let mut arm_env = env.clone();
                let pat_cond = emit_pat_cond(&arm.pat, &stmp, sty, &mut arm_env);
                if need_else {
                    o.push_str(&format!("{p}}} else {{\n"));
                    extra_closes += 1;
                }
                let cond = if idx == last && arm.guard.is_none() {
                    None
                } else {
                    match &arm.guard {
                        None => pat_cond,
                        Some(g) if !expr_needs_hoist(g) => {
                            let gc = emit_expr_in(g, &arm_env);
                            Some(match pat_cond {
                                Some(pc) => format!("({pc} && ({gc}))"),
                                None => format!("({gc})"),
                            })
                        }
                        Some(g) => {
                            let gid = *counter;
                            *counter += 1;
                            let gtmp = format!("_sting_mg_{gid}");
                            o.push_str(&format!("{p}int32_t {gtmp} = 0;\n"));
                            match pat_cond {
                                Some(pc) => {
                                    o.push_str(&format!("{p}if ({pc}) {{\n"));
                                    let gv = hoist_expr(o, g, indent + 1, ensures, fn_ret, &arm_env, counter);
                                    o.push_str(&format!("{p}    {gtmp} = ({gv}) ? 1 : 0;\n"));
                                    o.push_str(&format!("{p}}}\n"));
                                }
                                None => {
                                    let gv = hoist_expr(o, g, indent, ensures, fn_ret, &arm_env, counter);
                                    o.push_str(&format!("{p}{gtmp} = ({gv}) ? 1 : 0;\n"));
                                }
                            }
                            Some(gtmp)
                        }
                    }
                };
                match cond {
                    None => {
                        o.push_str(&format!("{p}{{\n"));
                        need_else = false;
                    }
                    Some(c) => {
                        o.push_str(&format!("{p}if ({c}) {{\n"));
                        need_else = true;
                    }
                }
                match &arm.body.kind {
                    ExprKind::Return(inner) => {
                        MATCH_ENV_STACK.with(|ms| ms.borrow_mut().push(arm_env.clone()));
                        let dummy = Stmt::Return { value: (**inner).clone(), span: arm.body.span };
                        emit_stmt(o, &dummy, indent + 1, ensures, fn_ret, counter);
                        MATCH_ENV_STACK.with(|ms| { ms.borrow_mut().pop(); });
                    }
                    ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
                        MATCH_ENV_STACK.with(|ms| ms.borrow_mut().push(arm_env.clone()));
                        defer_push_frame();
                        emit_stmts(o, stmts, indent + 1, ensures, fn_ret, counter);
                        if let Some(t) = tail {
                            let tv = hoist_expr(o, t, indent + 1, ensures, fn_ret, &arm_env, counter);
                            if is_unit {
                                o.push_str(&format!("{p}    (void)({tv});\n"));
                            } else {
                                o.push_str(&format!("{p}    {rtmp} = {tv};\n"));
                            }
                        }
                        let popped = defer_pop_frame();
                        if !popped.is_empty() {
                            let rev: Vec<DeferItem> = popped.into_iter().rev().collect();
                            defer_emit_list(o, &rev, indent + 1, ensures, fn_ret, counter);
                        }
                        MATCH_ENV_STACK.with(|ms| { ms.borrow_mut().pop(); });
                    }
                    _ => {
                        let bv = hoist_expr(o, &arm.body, indent + 1, ensures, fn_ret, &arm_env, counter);
                        if is_unit {
                            o.push_str(&format!("{p}    (void)({bv});\n"));
                        } else {
                            o.push_str(&format!("{p}    {rtmp} = {bv};\n"));
                        }
                    }
                }
                if !need_else {
                    o.push_str(&format!("{p}}}\n"));
                }
            }
            if need_else {
                o.push_str(&format!("{p}}}\n"));
            }
            for _ in 0..extra_closes {
                o.push_str(&format!("{p}}}\n"));
            }
            let _ = last;
            rtmp
        }
        ExprKind::Cast { expr: inner, ty } => {
            let v = hoist_expr(o, inner, indent, ensures, fn_ret, env, counter);
            let from = inner.ty.as_ref().expect("cast src ty");
            let to = ty.resolved.as_ref().expect("cast dst ty");
            emit_cast(from, to, &v)
        }
        ExprKind::Spawn { args, param_tys, qual, extern_c, id, .. } => {
            if let (Some(sid), Some(pts)) = (id, param_tys) {
                if !args.is_empty() {
                    let tid = *counter;
                    *counter += 1;
                    let ap = format!("_sting_sa_{tid}");
                    o.push_str(&format!("{p}_sting_sp_args_{sid} *{ap} = (_sting_sp_args_{sid} *)malloc(sizeof(_sting_sp_args_{sid}));\n"));
                    o.push_str(&format!("{p}if (!{ap}) {{ fprintf(stderr, \"error: out of memory\\n\"); exit(1); }}\n"));
                    for (i, (a, pty)) in args.iter().zip(pts.iter()).enumerate() {
                        let v = hoist_as(o, a, pty, indent, ensures, fn_ret, env, counter);
                        o.push_str(&format!("{p}{ap}->a{i} = {v};\n"));
                    }
                    return format!("sting_spawn_arg(_sting_sp_run_{sid}, (void *){ap})");
                }
            }
            let q = qual.as_ref().expect("spawn callee filled by checker");
            format!("sting_spawn({})", c_call_name(q, *extern_c))
        }
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit
        | ExprKind::Str(_)
        | ExprKind::Name(_) => emit_expr_in(expr, env),
    }
}

/// True only when a `Ty::Buf` initializer creates a fresh owning handle
/// (rather than aliasing an existing `Buf` parameter, field, or local).
fn is_fresh_buf_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Call { qual, path, .. } => {
            let name = qual
                .as_ref()
                .and_then(|q| q.last())
                .or_else(|| path.segments.last())
                .map(String::as_str);
            matches!(name, Some("buf_new" | "buf_from_file"))
        }
        _ => false,
    }
}

fn emit_stmt(
    o: &mut String,
    stmt: &Stmt,
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    counter: &mut usize,
) {
    let p = pad(indent);
    match stmt {
        Stmt::LetTuple { bindings, ty, value, .. } => {
            let want = resolved(ty);
            let empty = HashMap::new();
            let init_c = if expr_needs_hoist(value) {
                hoist_as(o, value, want, indent, ensures, fn_ret, &empty, counter)
            } else {
                emit_as(value, want, &empty)
            };
            let id = *counter;
            *counter += 1;
            let ttmp = format!("_sting_ltup_{id}");
            o.push_str(&format!("{p}{} {ttmp} = {init_c};\n", c_ty(want)));
            if let Ty::Tuple(elems) = want {
                for (i, ((_, bname, _), ety)) in bindings.iter().zip(elems.iter()).enumerate() {
                    if bname == "_" {
                        if ty_needs_auto_drop(ety) {
                            let dtmp = format!("_sting_tdrop_{id}_{i}");
                            o.push_str(&format!("{p}{} {dtmp} = {ttmp}.f_{i};\n", c_ty(ety)));
                            register_tuple_drop_raw(ety, &dtmp);
                        }
                    } else {
                        let vc = c_var(bname);
                        o.push_str(&format!("{p}{} {vc} = {ttmp}.f_{i};\n", c_ty(ety)));
                        if !NO_DROP_NAMES.with(|nd| nd.borrow().contains(bname)) {
                            register_tuple_drop_raw(ety, &vc);
                        }
                    }
                }
            }
        }
        Stmt::Let { name, ty, value, .. } => {
            let want = resolved(ty);
            let var_c = c_var(name);
            let empty = HashMap::new();
            let init_c = if expr_needs_hoist(value) {
                hoist_as(o, value, want, indent, ensures, fn_ret, &empty, counter)
            } else {
                emit_as(value, want, &empty)
            };
            if c_mentions_ident(&init_c, &var_c) {
                let tmp = format!("_sting_init_{}", o.len());
                o.push_str(&format!("{p}{} {tmp} = {init_c};\n", c_ty(want)));
                o.push_str(&format!("{p}{} {var_c} = {tmp};\n", c_ty(want)));
            } else {
                o.push_str(&format!("{p}{} {var_c} = {init_c};\n", c_ty(want)));
            }
            // M69: automatic scope-exit Drop for unmoved `Vec<T>` and `String` locals.
            let can_drop = !NO_DROP_NAMES.with(|nd| nd.borrow().contains(name));
            if can_drop {
                match want {
                    Ty::OwnedStr => defer_register_raw(format!("sting_string_free(&{var_c});")),
                    Ty::Arena => defer_register_raw(format!("sting_arena_free(&{var_c});")),
                    Ty::Vec(elem) => {
                        let tag = ty_tag(elem);
                        defer_register_raw(format!("sting_vec_{tag}_free(&{var_c});"));
                    }
                    Ty::Map(k, v) => {
                        let ktag = ty_tag(k);
                        let vtag = ty_tag(v);
                        defer_register_raw(format!("sting_map_{ktag}_{vtag}_free(&{var_c});"));
                    }
                    Ty::Secret(inner) => {
                        let tag = ty_tag(inner);
                        defer_register_raw(format!("sting_secret_{tag}_drop(&{var_c});"));
                    }
                    Ty::Buf if is_fresh_buf_expr(value) => {
                        defer_register_raw(format!("(void)buf_free({var_c});"));
                    }
                    Ty::Tuple(_) => register_tuple_drop_raw(want, &var_c),
                    Ty::Struct(qual) => {
                        let tag = ty_tag(&Ty::Struct(qual.clone()));
                        if DROPPABLE_STRUCTS.with(|ds| ds.borrow().contains(&tag)) {
                            defer_register_raw(format!("sting_drop_{tag}(&{var_c});"));
                        }
                    }
                    _ => {}
                }
            }
        }
        Stmt::Assign { target, op, value, .. } => {
            if let Some(bin_op) = *op {
                emit_compound_assign(o, target, bin_op, value, indent, ensures, fn_ret, counter);
            } else if target_has_index(target) {
                emit_indexed_assign(o, target, value, indent, ensures, fn_ret, counter);
            } else {
                let empty = HashMap::new();
                let want = target
                    .ty
                    .as_ref()
                    .expect("assignment target type filled by checker");
                if expr_needs_hoist(target) || expr_needs_hoist(value) {
                    let t = hoist_expr(o, target, indent, ensures, fn_ret, &empty, counter);
                    let v = hoist_as(o, value, want, indent, ensures, fn_ret, &empty, counter);
                    o.push_str(&format!("{p}{t} = {v};\n"));
                } else {
                    o.push_str(&format!(
                        "{p}{} = {};\n",
                        emit_expr(target),
                        emit_as(value, want, &empty)
                    ));
                }
            }
        }
        Stmt::Return { value, .. } => {
            let empty = HashMap::new();
            let v = if expr_needs_hoist(value) {
                hoist_expr(o, value, indent, ensures, fn_ret, &empty, counter)
            } else {
                emit_expr(value)
            };
            let rty = value.ty.as_ref().expect("return type filled by checker");
            let dlist = defer_snapshot_from(0);
            if dlist.is_empty() {
                emit_return_with_ensures(o, &v, rty, indent, ensures);
            } else {
                let id = *counter;
                *counter += 1;
                let rtmp = format!("_sting_dret_{id}");
                o.push_str(&format!("{p}{} {rtmp} = {v};\n", c_ty(rty)));
                defer_emit_list(o, &dlist, indent, ensures, fn_ret, counter);
                emit_return_with_ensures(o, &rtmp, rty, indent, ensures);
            }
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            let empty = HashMap::new();
            let c = if expr_needs_hoist(cond) {
                hoist_expr(o, cond, indent, ensures, fn_ret, &empty, counter)
            } else {
                emit_expr(cond)
            };
            o.push_str(&format!("{p}if ({c}) {{\n"));
            emit_stmts(o, then_body, indent + 1, ensures, fn_ret, counter);
            if let Some(else_body) = else_body {
                o.push_str(&format!("{p}}} else {{\n"));
                emit_stmts(o, else_body, indent + 1, ensures, fn_ret, counter);
            }
            o.push_str(&format!("{p}}}\n"));
        }
        Stmt::While { cond, body, .. } => {
            let floor = DEFER_FRAMES.with(|f| f.borrow().len());
            DEFER_LOOP_FLOORS.with(|lf| lf.borrow_mut().push(floor));
            if expr_needs_hoist(cond) {
                let empty = HashMap::new();
                o.push_str(&format!("{p}while (1) {{\n"));
                let c = hoist_expr(o, cond, indent + 1, ensures, fn_ret, &empty, counter);
                o.push_str(&format!("{p}    if (!({c})) {{ break; }}\n"));
                emit_stmts(o, body, indent + 1, ensures, fn_ret, counter);
                o.push_str(&format!("{p}}}\n"));
            } else {
                o.push_str(&format!("{p}while ({}) {{\n", emit_expr(cond)));
                emit_stmts(o, body, indent + 1, ensures, fn_ret, counter);
                o.push_str(&format!("{p}}}\n"));
            }
            DEFER_LOOP_FLOORS.with(|lf| { lf.borrow_mut().pop(); });
        }
        Stmt::For {
            name,
            start,
            end,
            inclusive,
            body,
            ..
        } => {
            let empty = HashMap::new();
            let id = *counter;
            *counter += 1;
            let start_c = if expr_needs_hoist(start) {
                hoist_expr(o, start, indent, ensures, fn_ret, &empty, counter)
            } else {
                emit_expr(start)
            };
            let end_c = if expr_needs_hoist(end) {
                hoist_expr(o, end, indent, ensures, fn_ret, &empty, counter)
            } else {
                emit_expr(end)
            };
            let start_tmp = format!("_sting_for_start_{id}");
            let end_tmp = format!("_sting_for_end_{id}");
            let var_c = c_var(name);
            o.push_str(&format!("{p}{{\n"));
            // Bounds are evaluated once, in source order, before the loop
            // variable is declared, so they may refer to an outer variable
            // with the same name as the loop variable.
            if *inclusive {
                // `for i in start..=end`: iterate an internal 64-bit counter
                // so `end == INT32_MAX` still terminates without overflowing
                // the `i32` loop variable. `continue` runs the for-update
                // (the counter increment), matching `while`-loop semantics.
                let k = format!("_sting_for_k_{id}");
                o.push_str(&format!("{p}    int64_t {start_tmp} = (int64_t)({start_c});\n"));
                o.push_str(&format!("{p}    int64_t {end_tmp} = (int64_t)({end_c});\n"));
                o.push_str(&format!(
                    "{p}    for (int64_t {k} = {start_tmp}; {k} <= {end_tmp}; {k} = {k} + 1) {{\n"
                ));
                o.push_str(&format!("{p}        int32_t {var_c} = (int32_t){k};\n"));
            } else {
                o.push_str(&format!("{p}    int32_t {start_tmp} = {start_c};\n"));
                o.push_str(&format!("{p}    int32_t {end_tmp} = {end_c};\n"));
                o.push_str(&format!(
                    "{p}    for (int32_t {var_c} = {start_tmp}; {var_c} < {end_tmp}; {var_c} = {var_c} + 1) {{\n"
                ));
            }
            let floor = DEFER_FRAMES.with(|f| f.borrow().len());
            DEFER_LOOP_FLOORS.with(|lf| lf.borrow_mut().push(floor));
            emit_stmts(o, body, indent + 2, ensures, fn_ret, counter);
            DEFER_LOOP_FLOORS.with(|lf| { lf.borrow_mut().pop(); });
            o.push_str(&format!("{p}    }}\n"));
            o.push_str(&format!("{p}}}\n"));
        }
        Stmt::ForEach {
            name,
            iter,
            body,
            by_ref,
            ..
        } => {
            let empty = HashMap::new();
            let id = *counter;
            *counter += 1;
            let iter_ty = iter
                .ty
                .as_ref()
                .expect("for-each iterator type filled by checker");
            let (elem_ty, is_ref_iter, fixed_len, is_arr, is_map) = match iter_ty {
                Ty::Array { elem, len } => ((**elem).clone(), false, Some(*len), true, false),
                Ty::Slice { elem } | Ty::Vec(elem) => ((**elem).clone(), false, None, false, false),
                Ty::Map(k, _) => ((**k).clone(), false, None, false, true),
                Ty::Ref { inner, .. } => match inner.as_ref() {
                    Ty::Array { elem, len } => ((**elem).clone(), true, Some(*len), true, false),
                    Ty::Slice { elem } | Ty::Vec(elem) => ((**elem).clone(), true, None, false, false),
                    Ty::Map(k, _) => ((**k).clone(), true, None, false, true),
                    _ => unreachable!("checker enforces iterable type"),
                },
                _ => unreachable!("checker enforces iterable type"),
            };
            let var_c = c_var(name);
            let idx_c = format!("_sting_fe_i_{id}");
            let len_c = format!("_sting_fe_len_{id}");
            o.push_str(&format!("{p}{{\n"));
            let base_c = if matches!(iter.kind, ExprKind::Name(_))
                && !is_ref_iter
                && matches!(iter_ty, Ty::Array { .. } | Ty::Vec(_) | Ty::Map(_, _))
            {
                emit_expr(iter)
            } else {
                let iter_raw = if expr_needs_hoist(iter) {
                    hoist_expr(o, iter, indent + 1, ensures, fn_ret, &empty, counter)
                } else {
                    emit_expr(iter)
                };
                let tmp = format!("_sting_fe_src_{id}");
                o.push_str(&format!(
                    "{p}    {} {tmp} = {iter_raw};\n",
                    c_ty(iter_ty)
                ));
                tmp
            };
            let op = if is_ref_iter { "->" } else { "." };
            if is_map {
                o.push_str(&format!("{p}    int32_t {len_c} = ({base_c}){op}cap;\n"));
                o.push_str(&format!(
                    "{p}    for (int32_t {idx_c} = 0; {idx_c} < {len_c}; {idx_c} = {idx_c} + 1) {{\n"
                ));
                o.push_str(&format!(
                    "{p}        if (({base_c}){op}states[{idx_c}] != 1) continue;\n"
                ));
                o.push_str(&format!(
                    "{p}        {} {var_c} = ({base_c}){op}keys[{idx_c}];\n",
                    c_ty(&elem_ty)
                ));
            } else {
                let len_expr = match fixed_len {
                    Some(n) => format!("{n}"),
                    None => format!("({base_c}){op}len"),
                };
                let slot_expr = if is_arr {
                    format!("({base_c}){op}d[{idx_c}]")
                } else {
                    format!("({base_c}){op}data[{idx_c}]")
                };
                o.push_str(&format!("{p}    int32_t {len_c} = {len_expr};\n"));
                o.push_str(&format!(
                    "{p}    for (int32_t {idx_c} = 0; {idx_c} < {len_c}; {idx_c} = {idx_c} + 1) {{\n"
                ));
                if *by_ref {
                    o.push_str(&format!(
                        "{p}        const {}* {var_c} = &({slot_expr});\n",
                        c_ty(&elem_ty)
                    ));
                } else {
                    o.push_str(&format!(
                        "{p}        {} {var_c} = {slot_expr};\n",
                        c_ty(&elem_ty)
                    ));
                }
            }
            let floor = DEFER_FRAMES.with(|f| f.borrow().len());
            DEFER_LOOP_FLOORS.with(|lf| lf.borrow_mut().push(floor));
            emit_stmts(o, body, indent + 2, ensures, fn_ret, counter);
            DEFER_LOOP_FLOORS.with(|lf| { lf.borrow_mut().pop(); });
            o.push_str(&format!("{p}    }}\n"));
            o.push_str(&format!("{p}}}\n"));
        }
        Stmt::Defer { body, .. } => {
            defer_register(body.clone());
        }
        Stmt::Break(_) => {
            let floor = DEFER_LOOP_FLOORS.with(|lf| lf.borrow().last().copied().unwrap_or(0));
            let dlist = defer_snapshot_from(floor);
            defer_emit_list(o, &dlist, indent, ensures, fn_ret, counter);
            o.push_str(&format!("{p}break;\n"));
        }
        Stmt::Continue(_) => {
            let floor = DEFER_LOOP_FLOORS.with(|lf| lf.borrow().last().copied().unwrap_or(0));
            let dlist = defer_snapshot_from(floor);
            defer_emit_list(o, &dlist, indent, ensures, fn_ret, counter);
            o.push_str(&format!("{p}continue;\n"));
        }
        Stmt::Match { scrutinee, arms, .. } => {
            o.push_str(&format!(
                "{p}(void)({});\n",
                emit_match(scrutinee, arms, &HashMap::new())
            ));
        }
        Stmt::Expr { expr, .. } => {
            if expr_needs_hoist(expr) {
                let empty = HashMap::new();
                let v = hoist_expr(o, expr, indent, ensures, fn_ret, &empty, counter);
                o.push_str(&format!("{p}(void)({v});\n"));
            } else {
                o.push_str(&format!("{p}(void)({});\n", emit_expr(expr)));
            }
        }
    }
}

/// True when an assignment target contains an array index anywhere in its
/// place chain (`a[i]`, `a[i].f`, `a[i][j].f`, ...).
fn target_has_index(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Index { .. } => true,
        ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } => target_has_index(base),
        _ => false,
    }
}

/// Emit the C lvalue for an assignment target that contains array indexes.
/// Each index expression is evaluated exactly once, left to right (base to
/// target), into a temporary before being bounds-checked; the returned lvalue
/// contains the `sting_check_index` call and the temporaries.
fn emit_place_lvalue(
    o: &mut String,
    expr: &Expr,
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    counter: &mut usize,
) -> String {
    let p = pad(indent);
    let empty = HashMap::new();
    match &expr.kind {
        ExprKind::Name(name) => c_var(name),
        ExprKind::Field { base, field, .. } => {
            let b = emit_place_lvalue(o, base, indent, ensures, fn_ret, counter);
            if matches!(base.ty, Some(Ty::Ref { .. })) {
                format!("({b})->{}", c_field(field))
            } else {
                format!("({b}).{}", c_field(field))
            }
        }
        ExprKind::TupleIndex { base, index, .. } => {
            let b = emit_place_lvalue(o, base, indent, ensures, fn_ret, counter);
            if matches!(base.ty, Some(Ty::Ref { .. })) {
                format!("({b})->f_{index}")
            } else {
                format!("({b}).f_{index}")
            }
        }
        ExprKind::Index { base, index } => {
            let b = emit_place_lvalue(o, base, indent, ensures, fn_ret, counter);
            // For a slice place, capture the fat pointer once before
            // evaluating the index (and before the RHS, which is emitted
            // later). The store then goes through the captured data pointer;
            // array places keep their lvalue expression.
            let base_c = if matches!(base.ty, Some(Ty::Slice { .. })) {
                let bty = base.ty.as_ref().expect("assignment base type filled by checker");
                let id = *counter;
                *counter += 1;
                let tmp = format!("_sting_sbase_{id}");
                o.push_str(&format!("{p}{} {tmp} = {b};\n", c_ty(bty)));
                tmp
            } else {
                b
            };
            let idx_c = if expr_needs_hoist(index) {
                hoist_expr(o, index, indent, ensures, fn_ret, &empty, counter)
            } else {
                emit_expr(index)
            };
            let id = *counter;
            *counter += 1;
            let tmp = format!("_sting_idx_{id}");
            o.push_str(&format!("{p}int32_t {tmp} = {idx_c};\n"));
            match base.ty.as_ref() {
                Some(Ty::Array { len, .. }) => {
                    format!("({base_c}).d[sting_check_index({tmp}, {len})]")
                }
                Some(Ty::Ref { inner, .. }) => match inner.as_ref() {
                    Ty::Array { len, .. } => {
                        format!("({base_c})->d[sting_check_index({tmp}, {len})]")
                    }
                    _ => format!("({base_c})[{tmp}]"),
                },
                Some(Ty::Slice { .. }) => {
                    format!(
                        "({base_c}).data[sting_check_index({tmp}, ({base_c}).len)]"
                    )
                }
                Some(Ty::Vec(_)) => {
                    format!(
                        "({base_c}).data[sting_check_index({tmp}, ({base_c}).len)]"
                    )
                }
                _ => format!("({base_c})[{tmp}]"),
            }
        }
        _ => unreachable!("assignment target checked by type checker"),
    }
}

/// Indexed assignment `a[i] = v;` (and field chains through an index).
/// Evaluation order is: index expression(s) left to right, RHS, then the
/// bounds check and store. Every side-effecting subexpression is evaluated
/// once into a temporary, and the store only happens after the check passes.
fn emit_indexed_assign(
    o: &mut String,
    target: &Expr,
    value: &Expr,
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    counter: &mut usize,
) {
    let p = pad(indent);
    let lvalue = emit_place_lvalue(o, target, indent, ensures, fn_ret, counter);
    let want = target.ty.as_ref().expect("assignment target type filled by checker");
    let empty = HashMap::new();
    let v = if expr_needs_hoist(value) {
        hoist_as(o, value, want, indent, ensures, fn_ret, &empty, counter)
    } else {
        emit_as(value, want, &empty)
    };
    let id = *counter;
    *counter += 1;
    let tmp = format!("_sting_asgn_{id}");
    o.push_str(&format!("{p}{} {tmp} = {v};\n", c_ty(want)));
    o.push_str(&format!("{p}{lvalue} = {tmp};\n"));
}

/// Compound assignment `target <op>= value;` (M59). Evaluates target base and
/// index expressions once left to right, then RHS once, then (for indexed
/// places) bounds-checks once via pointer capture, applies the checked binary
/// helper, and stores back.
#[allow(clippy::too_many_arguments)]
fn emit_compound_assign(
    o: &mut String,
    target: &Expr,
    op: BinOp,
    value: &Expr,
    indent: usize,
    ensures: Option<&Expr>,
    fn_ret: &Ty,
    counter: &mut usize,
) {
    let p = pad(indent);
    let empty = HashMap::new();
    let want = target
        .ty
        .as_ref()
        .expect("compound assignment target type filled by checker");
    let ctype = c_ty(want);
    if target_has_index(target) {
        let lvalue = emit_place_lvalue(o, target, indent, ensures, fn_ret, counter);
        let v = if expr_needs_hoist(value) {
            hoist_as(o, value, want, indent, ensures, fn_ret, &empty, counter)
        } else {
            emit_as(value, want, &empty)
        };
        let id = *counter;
        *counter += 1;
        let rhs_tmp = format!("_sting_crhs_{id}");
        let ptr_tmp = format!("_sting_cptr_{id}");
        o.push_str(&format!("{p}{ctype} {rhs_tmp} = {v};\n"));
        o.push_str(&format!("{p}{ctype} *{ptr_tmp} = &({lvalue});\n"));
        let res = emit_binop(op, Some(want), &format!("*{ptr_tmp}"), &rhs_tmp);
        o.push_str(&format!("{p}*{ptr_tmp} = {res};\n"));
    } else {
        let t = if expr_needs_hoist(target) {
            hoist_expr(o, target, indent, ensures, fn_ret, &empty, counter)
        } else {
            emit_expr(target)
        };
        let v = if expr_needs_hoist(value) {
            hoist_as(o, value, want, indent, ensures, fn_ret, &empty, counter)
        } else {
            emit_as(value, want, &empty)
        };
        let id = *counter;
        *counter += 1;
        let rhs_tmp = format!("_sting_crhs_{id}");
        o.push_str(&format!("{p}{ctype} {rhs_tmp} = {v};\n"));
        let res = emit_binop(op, Some(want), &t, &rhs_tmp);
        o.push_str(&format!("{p}{t} = {res};\n"));
    }
}

fn emit_c_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\0' => o.push_str("\\0"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn emit_as(expr: &Expr, want: &Ty, env: &HashMap<String, String>) -> String {
    let got = expr.ty.as_ref();
    match (want, got) {
        (Ty::Slice { elem: w }, Some(Ty::Array { elem: g, len })) if w == g => {
            format!(
                "({}){{ .data = ({}).d, .len = {len} }}",
                c_ty(want),
                emit_expr_in(expr, env)
            )
        }
        _ => emit_expr_in(expr, env),
    }
}

fn emit_expr(expr: &Expr) -> String {
    emit_expr_in(expr, &HashMap::new())
}

/// Emit a decimal integer literal. `i64` literals get an explicit `LL` suffix
/// (and `i64::MIN` is spelled as `-9223372036854775807LL - 1` so the positive
/// magnitude never exceeds `INT64_MAX`); `u64` literals get a `ULL` suffix
/// (`18446744073709551615ULL` is the full unsigned maximum; never negated);
/// `i32` literals stay unsuffixed.
fn emit_int_literal(n: i128, ty: Option<&Ty>) -> String {
    match ty {
        Some(Ty::I64) => {
            if n == i128::from(i64::MIN) {
                "((int64_t)((-9223372036854775807LL) - 1LL))".to_string()
            } else {
                format!("((int64_t){n}LL)")
            }
        }
        Some(Ty::U64) => {
            // `sting_rt_add`/`sub` etc. are typed int32_t, so comparisons and
            // arithmetic between a u64 variable and a u64 literal stay unsigned.
            format!("((uint64_t){n}ULL)")
        }
        Some(Ty::U32) => {
            // `u32` literals stay unsigned (`uint32_t`) so comparisons are
            // unsigned and helpers receive the 32-bit value directly.
            format!("((uint32_t){n}U)")
        }
        _ => n.to_string(),
    }
}

/// Emit a binary operator. `left_ty` is the checked type of the left operand
/// (both operands share it): `i32`, `i64` (M55, signed checked helpers) or
/// `u64` (M57, unsigned checked helpers; comparisons and shifts are unsigned
/// and `>>` is a logical shift, done on `uint64_t`).
fn emit_binop(op: BinOp, left_ty: Option<&Ty>, l: &str, r: &str) -> String {
    emit_binop_at(op, left_ty, l, r, crate::span::Span::point(u32::MAX as usize))
}

fn emit_binop_at(
    op: BinOp,
    left_ty: Option<&Ty>,
    l: &str,
    r: &str,
    span: crate::span::Span,
) -> String {
    if pco_arith_proved(span) && !matches!(left_ty, Some(Ty::F64 | Ty::U32 | Ty::U64 | Ty::I64)) {
        match op {
            BinOp::Add => return format!("(({l}) + ({r}))"),
            BinOp::Sub => return format!("(({l}) - ({r}))"),
            BinOp::Mul => return format!("(({l}) * ({r}))"),
            BinOp::Div => return format!("(({l}) / ({r}))"),
            BinOp::Rem => return format!("(({l}) % ({r}))"),
            _ => {}
        }
    }
    if matches!(op, BinOp::Eq | BinOp::Ne) {
        if let Some(Ty::Struct(q)) = left_ty {
            let tag = ty_tag(&Ty::Struct(q.clone()));
            return if op == BinOp::Eq {
                format!("sting_eq_{tag}(({l}), ({r}))")
            } else {
                format!("(!sting_eq_{tag}(({l}), ({r})))")
            };
        }
        if let Some(Ty::Enum { .. }) = left_ty {
            return if op == BinOp::Eq {
                format!("(({l}).tag == ({r}).tag)")
            } else {
                format!("(({l}).tag != ({r}).tag)")
            };
        }
    }
    match left_ty {
        Some(Ty::F64) => match op {
            BinOp::Add => format!("((double)({l}) + (double)({r}))"),
            BinOp::Sub => format!("((double)({l}) - (double)({r}))"),
            BinOp::Mul => format!("((double)({l}) * (double)({r}))"),
            BinOp::Div => format!("((double)({l}) / (double)({r}))"),
            BinOp::Rem => format!("fmod((double)({l}), (double)({r}))"),
            BinOp::Eq => format!("((double)({l}) == (double)({r}))"),
            BinOp::Ne => format!("((double)({l}) != (double)({r}))"),
            BinOp::Lt => format!("((double)({l}) < (double)({r}))"),
            BinOp::Le => format!("((double)({l}) <= (double)({r}))"),
            BinOp::Gt => format!("((double)({l}) > (double)({r}))"),
            BinOp::Ge => format!("((double)({l}) >= (double)({r}))"),
            _ => unreachable!("unsupported f64 binop: {}", op.as_str()),
        },
        Some(Ty::U32) => match op {
            BinOp::Add => format!("sting_rt_addu32(({l}), ({r}))"),
            BinOp::Sub => format!("sting_rt_subu32(({l}), ({r}))"),
            BinOp::Mul => format!("sting_rt_mulu32(({l}), ({r}))"),
            BinOp::Div => format!("sting_rt_divu32(({l}), ({r}))"),
            BinOp::Rem => format!("sting_rt_remu32(({l}), ({r}))"),
            BinOp::Eq => format!("(({l}) == ({r}))"),
            BinOp::Ne => format!("(({l}) != ({r}))"),
            BinOp::Lt => format!("(({l}) < ({r}))"),
            BinOp::Le => format!("(({l}) <= ({r}))"),
            BinOp::Gt => format!("(({l}) > ({r}))"),
            BinOp::Ge => format!("(({l}) >= ({r}))"),
            BinOp::And => format!("((({l}) != 0) && (({r}) != 0))"),
            BinOp::Or => format!("((({l}) != 0) || (({r}) != 0))"),
            BinOp::BitAnd => format!("((uint32_t)((uint32_t)({l}) & (uint32_t)({r})))"),
            BinOp::BitOr => format!("((uint32_t)((uint32_t)({l}) | (uint32_t)({r})))"),
            BinOp::BitXor => format!("((uint32_t)((uint32_t)({l}) ^ (uint32_t)({r})))"),
            BinOp::Shl => format!("sting_rt_shlu32(({l}), ({r}))"),
            BinOp::Shr => format!("sting_rt_shru32(({l}), ({r}))"),
        },
        Some(Ty::U64) => match op {
            BinOp::Add => format!("sting_rt_addu64(({l}), ({r}))"),
            BinOp::Sub => format!("sting_rt_subu64(({l}), ({r}))"),
            BinOp::Mul => format!("sting_rt_mulu64(({l}), ({r}))"),
            BinOp::Div => format!("sting_rt_divu64(({l}), ({r}))"),
            BinOp::Rem => format!("sting_rt_remu64(({l}), ({r}))"),
            BinOp::Eq => format!("(({l}) == ({r}))"),
            BinOp::Ne => format!("(({l}) != ({r}))"),
            BinOp::Lt => format!("(({l}) < ({r}))"),
            BinOp::Le => format!("(({l}) <= ({r}))"),
            BinOp::Gt => format!("(({l}) > ({r}))"),
            BinOp::Ge => format!("(({l}) >= ({r}))"),
            BinOp::And => format!("((({l}) != 0) && (({r}) != 0))"),
            BinOp::Or => format!("((({l}) != 0) || (({r}) != 0))"),
            BinOp::BitAnd => format!("(({l}) & ({r}))"),
            BinOp::BitOr => format!("(({l}) | ({r}))"),
            BinOp::BitXor => format!("(({l}) ^ ({r}))"),
            BinOp::Shl => format!("sting_rt_shlu64(({l}), ({r}))"),
            BinOp::Shr => format!("sting_rt_shru64(({l}), ({r}))"),
        },
        Some(Ty::I64) => match op {
            BinOp::Add => format!("sting_rt_add64(({l}), ({r}))"),
            BinOp::Sub => format!("sting_rt_sub64(({l}), ({r}))"),
            BinOp::Mul => format!("sting_rt_mul64(({l}), ({r}))"),
            BinOp::Div => format!("sting_rt_div64(({l}), ({r}))"),
            BinOp::Rem => format!("sting_rt_rem64(({l}), ({r}))"),
            BinOp::Eq => format!("(({l}) == ({r}))"),
            BinOp::Ne => format!("(({l}) != ({r}))"),
            BinOp::Lt => format!("(({l}) < ({r}))"),
            BinOp::Le => format!("(({l}) <= ({r}))"),
            BinOp::Gt => format!("(({l}) > ({r}))"),
            BinOp::Ge => format!("(({l}) >= ({r}))"),
            BinOp::And => format!("((({l}) != 0) && (({r}) != 0))"),
            BinOp::Or => format!("((({l}) != 0) || (({r}) != 0))"),
            BinOp::BitAnd => format!("(({l}) & ({r}))"),
            BinOp::BitOr => format!("(({l}) | ({r}))"),
            BinOp::BitXor => format!("(({l}) ^ ({r}))"),
            BinOp::Shl => format!("sting_rt_shl64(({l}), ({r}))"),
            BinOp::Shr => format!("sting_rt_shr64(({l}), ({r}))"),
        },
        _ => match op {
            BinOp::Add => format!("sting_rt_add(({l}), ({r}))"),
            BinOp::Sub => format!("sting_rt_sub(({l}), ({r}))"),
            BinOp::Mul => format!("sting_rt_mul(({l}), ({r}))"),
            BinOp::Div => format!("sting_rt_div(({l}), ({r}))"),
            BinOp::Rem => format!("sting_rt_rem(({l}), ({r}))"),
            BinOp::Eq => format!("(({l}) == ({r}))"),
            BinOp::Ne => format!("(({l}) != ({r}))"),
            BinOp::Lt => format!("(({l}) < ({r}))"),
            BinOp::Le => format!("(({l}) <= ({r}))"),
            BinOp::Gt => format!("(({l}) > ({r}))"),
            BinOp::Ge => format!("(({l}) >= ({r}))"),
            BinOp::And => format!("((({l}) != 0) && (({r}) != 0))"),
            BinOp::Or => format!("((({l}) != 0) || (({r}) != 0))"),
            BinOp::BitAnd => format!("(({l}) & ({r}))"),
            BinOp::BitOr => format!("(({l}) | ({r}))"),
            BinOp::BitXor => format!("(({l}) ^ ({r}))"),
            BinOp::Shl => format!("sting_rt_shl(({l}), ({r}))"),
            BinOp::Shr => format!("sting_rt_shr(({l}), ({r}))"),
        },
    }
}

fn emit_expr_in(expr: &Expr, env: &HashMap<String, String>) -> String {
    match &expr.kind {
        ExprKind::Int(n) => emit_int_literal(*n, expr.ty.as_ref()),
        ExprKind::Bool(b) => if *b { "1" } else { "0" }.to_string(),
        ExprKind::Str(s) => emit_c_string(s),
        ExprKind::Name(name) => env
            .get(name)
            .cloned()
            .or_else(|| match_env_lookup(name))
            .unwrap_or_else(|| c_var(name)),
        ExprKind::Variant {
            path,
            discr,
            args,
            fields,
        } => {
            let d = discr.expect("variant discriminant");
            let ty = expr.ty.as_ref().expect("enum type filled by checker");
            let cname = c_ty(ty);
            let tag = match ty {
                Ty::Option(_) | Ty::Result { .. } => d.to_string(),
                _ => c_ident(&path.segments),
            };
            let vname = path.segments.last().unwrap();
            if args.is_empty() && fields.is_empty() {
                format!("({cname}){{ .tag = {tag} }}")
            } else if !args.is_empty() {
                let inits = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| format!(".f_{i} = {}", emit_expr_in(a, env)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "({cname}){{ .tag = {tag}, .u = {{ .p_{vname} = {{ {inits} }} }} }}"
                )
            } else {
                let inits = fields
                    .iter()
                    .map(|f| {
                        format!(
                            ".{} = {}",
                            c_field(&f.name),
                            emit_expr_in(&f.value, env)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "({cname}){{ .tag = {tag}, .u = {{ .p_{vname} = {{ {inits} }} }} }}"
                )
            }
        }
        ExprKind::UnaryNeg(inner) => {
            let v = emit_expr_in(inner, env);
            if matches!(inner.ty, Some(Ty::F64)) || matches!(expr.ty, Some(Ty::F64)) {
                format!("(-({v}))")
            } else if matches!(inner.ty, Some(Ty::I64)) || matches!(expr.ty, Some(Ty::I64)) {
                format!("sting_rt_neg64(({v}))")
            } else {
                format!("sting_rt_neg(({v}))")
            }
        }
        ExprKind::LogicalNot(inner) => format!("(({}) == 0)", emit_expr_in(inner, env)),
        ExprKind::Borrow { inner, .. } => format!("(&({}))", emit_expr_in(inner, env)),
        ExprKind::Deref { inner } => format!("(*({}))", emit_expr_in(inner, env)),
        ExprKind::Binary { op, left, right } => {
            // M64: sound algebraic peephole for pure names:
            // `a - (a / b) * b` === `a % b` (identical div-zero & MIN/-1 traps).
            if *op == BinOp::Sub && matches!(left.ty, Some(Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64)) {
                if let (ExprKind::Name(an), ExprKind::Binary { op: BinOp::Mul, left: ml, right: mr }) =
                    (&left.kind, &right.kind)
                {
                    let div_pair = match (&ml.kind, &mr.kind) {
                        (ExprKind::Binary { op: BinOp::Div, left: da, right: db }, ExprKind::Name(bn)) => {
                            Some((da, db, bn))
                        }
                        (ExprKind::Name(bn), ExprKind::Binary { op: BinOp::Div, left: da, right: db }) => {
                            Some((da, db, bn))
                        }
                        _ => None,
                    };
                    if let Some((da, db, bn)) = div_pair {
                        if let (ExprKind::Name(dan), ExprKind::Name(dbn)) = (&da.kind, &db.kind) {
                            if dan == an && dbn == bn {
                                let l = emit_expr_in(left, env);
                                let r = emit_expr_in(db, env);
                                return emit_binop_at(BinOp::Rem, left.ty.as_ref(), &l, &r, expr.span);
                            }
                        }
                    }
                }
            }
            let l = emit_expr_in(left, env);
            let r = emit_expr_in(right, env);
            emit_binop_at(*op, left.ty.as_ref(), &l, &r, expr.span)
        }
        ExprKind::Call {
            args,
            qual,
            param_tys,
            extern_c,
            inst_tys,
            ..
        } => {
            let q = qual.as_ref().expect("callee filled by checker");
            if q.len() == 2 && q[0] == "__sting_fn_call" {
                let fvar = env.get(&q[1]).cloned().unwrap_or_else(|| c_var(&q[1]));
                let mut call_args = Vec::with_capacity(args.len() + 1);
                call_args.push(format!("{fvar}._env"));
                match param_tys {
                    Some(pts) => {
                        for (a, t) in args.iter().zip(pts.iter()) {
                            call_args.push(emit_as(a, t, env));
                        }
                    }
                    None => {
                        for a in args {
                            call_args.push(emit_expr_in(a, env));
                        }
                    }
                }
                return format!("{fvar}.call({})", call_args.join(", "));
            }
            if q.len() == 1 && q[0] == "__sting_vec_new" {
                let elem = &inst_tys.as_ref().expect("vec elem ty")[0];
                return format!("sting_vec_{}_new()", ty_tag(elem));
            }
            if q.len() == 1 && q[0] == "__sting_map_new" {
                let tys = inst_tys.as_ref().expect("map kv tys");
                return format!("sting_map_{}_{}_new()", ty_tag(&tys[0]), ty_tag(&tys[1]));
            }
            if q.len() == 1 && q[0] == "__sting_secret_new" {
                let inner = &inst_tys.as_ref().expect("secret inner ty")[0];
                return format!("sting_secret_{}_new({})", ty_tag(inner), emit_as(&args[0], inner, env));
            }
            if q.len() == 1 && q[0] == "__sting_chan_new" {
                let elem = &inst_tys.as_ref().expect("chan elem ty")[0];
                return format!("sting_chan_{}_new({})", ty_tag(elem), emit_expr_in(&args[0], env));
            }
            if q.len() == 1 && q[0] == "__sting_sizeof" {
                let t = &inst_tys.as_ref().expect("sizeof ty")[0];
                return format!("((int32_t)sizeof({}))", c_ty(t));
            }
            if q.len() == 1 && q[0] == "__sting_alignof" {
                let t = &inst_tys.as_ref().expect("alignof ty")[0];
                return format!("((int32_t)_Alignof({}))", c_ty(t));
            }
            if q.len() == 1 && q[0].starts_with("__sting_conv_") {
                let list = args.iter().map(|a| emit_expr_in(a, env)).collect::<Vec<_>>().join(", ");
                let cname = q[0].trim_start_matches("__sting_conv_");
                return format!("sting_{cname}({list})");
            }
            if q.len() == 1 && q[0].starts_with("__sting_vec4") {
                let cname = q[0].trim_start_matches("__");
                let list = args
                    .iter()
                    .map(|a| emit_expr_in(a, env))
                    .collect::<Vec<_>>()
                    .join(", ");
                return format!("{cname}({list})");
            }
            if q.len() == 1 && (q[0].starts_with("__sting_volatile_") || q[0].starts_with("__sting_addr_of_mut_") || q[0] == "__sting_memory_fence") {
                if q[0] == "__sting_memory_fence" {
                    return "(sting_memory_fence(), STING_UNIT)".into();
                }
                let a0 = emit_expr_in(&args[0], env);
                return match q[0].as_str() {
                    "__sting_volatile_read_u8" => format!("((uint32_t)(*(volatile uint8_t *)(uintptr_t)({a0})))"),
                    "__sting_volatile_read_u32" => format!("(*(volatile uint32_t *)(uintptr_t)({a0}))"),
                    "__sting_volatile_read_u64" => format!("(*(volatile uint64_t *)(uintptr_t)({a0}))"),
                    "__sting_addr_of_mut_u32" | "__sting_addr_of_mut_u64" => format!("((uint64_t)(uintptr_t)({a0}))"),
                    "__sting_volatile_write_u8" => {
                        let a1 = emit_expr_in(&args[1], env);
                        format!("((*(volatile uint8_t *)(uintptr_t)({a0}) = (uint8_t)({a1})), STING_UNIT)")
                    }
                    "__sting_volatile_write_u32" => {
                        let a1 = emit_expr_in(&args[1], env);
                        format!("((*(volatile uint32_t *)(uintptr_t)({a0}) = (uint32_t)({a1})), STING_UNIT)")
                    }
                    "__sting_volatile_write_u64" => {
                        let a1 = emit_expr_in(&args[1], env);
                        format!("((*(volatile uint64_t *)(uintptr_t)({a0}) = (uint64_t)({a1})), STING_UNIT)")
                    }
                    _ => unreachable!(),
                };
            }
            let list = match param_tys {
                Some(pts) => args
                    .iter()
                    .zip(pts.iter())
                    .map(|(a, t)| emit_as(a, t, env))
                    .collect::<Vec<_>>()
                    .join(", "),
                None => args
                    .iter()
                    .map(|a| emit_expr_in(a, env))
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            let name = match inst_tys {
                Some(inst) if !inst.is_empty() => mono_c_name(q, inst),
                _ => {
                    let raw = c_call_name(q, *extern_c);
                    if *extern_c {
                        // C-abi builtins with both a legacy and a body
                        // collecting wrapper: only the body-collecting ones
                        // read a caller-supplied context (M5 slice: const
                        // host/port/path only). Everything else is a plain
                        // extern C name such as http_get / buf_new / str_len.
                        match raw.as_str() {
                            "http_get_ctx" => "sting_http_buf_get_ctx".to_string(),
                            "http_post_ctx" => "sting_http_buf_post_ctx".to_string(),
                            _ => raw,
                        }
                    } else {
                        raw
                    }
                }
            };
            if *extern_c && matches!(expr.ty, Some(Ty::Unit)) {
                format!("({name}({list}), STING_UNIT)")
            } else {
                format!("{name}({list})")
            }
        }
        ExprKind::MethodCall {
            base,
            callee,
            param_tys,
            args,
            ..
        } => {
            let q = callee.as_ref().expect("method callee filled by checker");
            if q.len() == 2 && (q[0] == "__sting_vec4i32_method" || q[0] == "__sting_vec4f64_method") {
                let prefix = if q[0] == "__sting_vec4i32_method" { "sting_vec4i32" } else { "sting_vec4f64" };
                let m = &q[1];
                let mut call_args = vec![emit_expr_in(base, env)];
                for a in args {
                    call_args.push(emit_expr_in(a, env));
                }
                return format!("{prefix}_{m}({})", call_args.join(", "));
            }
            if q.len() == 2 && q[0] == "__sting_arena_method" {
                let m = &q[1];
                let aptr = match base.ty.as_ref().expect("arena recv ty") {
                    Ty::Arena => format!("(&({}))", emit_expr_in(base, env)),
                    Ty::Ref { inner, .. } if matches!(inner.as_ref(), Ty::Arena) => {
                        emit_expr_in(base, env)
                    }
                    _ => unreachable!("arena method on non-Arena"),
                };
                if m == "reset" || m == "free" {
                    return format!("(sting_arena_{m}({aptr}), STING_UNIT)");
                }
                let mut call_args = vec![aptr];
                for a in args {
                    call_args.push(emit_expr_in(a, env));
                }
                return format!("sting_arena_{m}({})", call_args.join(", "));
            }
            if q.len() == 2 && q[0] == "__sting_string_method" {
                let m = &q[1];
                let sptr = match base.ty.as_ref().expect("string recv ty") {
                    Ty::OwnedStr => format!("(&({}))", emit_expr_in(base, env)),
                    Ty::Ref { inner, .. } if matches!(inner.as_ref(), Ty::OwnedStr) => {
                        emit_expr_in(base, env)
                    }
                    _ => unreachable!("string method on non-String"),
                };
                return if m == "push_str" || m == "push_byte" {
                    format!("sting_string_{m}({sptr}, {})", emit_expr_in(&args[0], env))
                } else {
                    format!("sting_string_{m}({sptr})")
                };
            }
            if q.len() == 2 && q[0] == "__sting_buf_method" {
                let fn_name = &q[1];
                let mut call_args = vec![emit_expr_in(base, env)];
                for a in args {
                    call_args.push(emit_expr_in(a, env));
                }
                return format!("{fn_name}({})", call_args.join(", "));
            }
            if q.len() == 2 && q[0] == "__sting_vec_method" {
                let m = &q[1];
                let (vptr, elem) = match base.ty.as_ref().expect("vec recv ty") {
                    Ty::Vec(e) => (format!("(&({}))", emit_expr_in(base, env)), e.as_ref()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Vec(e) => (emit_expr_in(base, env), e.as_ref()),
                        _ => unreachable!("vec method on non-vec ref"),
                    },
                    _ => unreachable!("vec method on non-vec"),
                };
                let tag = ty_tag(elem);
                if matches!(m.as_str(), "map" | "filter" | "fold" | "any" | "all" | "for_each") {
                    unreachable!("Vec pipeline methods are hoisted before emission");
                }
                return if m == "push" || m == "contains" || m == "remove" {
                    format!("sting_vec_{tag}_{m}({vptr}, {})", emit_expr_in(&args[0], env))
                } else {
                    format!("sting_vec_{tag}_{m}({vptr})")
                };
            }
            if q.len() == 2 && (q[0] == "__sting_opt_method" || q[0] == "__sting_res_method") {
                let m = &q[1];
                let is_opt = q[0] == "__sting_opt_method";
                let is_ref = matches!(base.ty, Some(Ty::Ref { .. }));
                let b_raw = emit_expr_in(base, env);
                let acc = if is_ref { format!("(*({b_raw}))") } else { format!("({b_raw})") };
                return match (is_opt, m.as_str()) {
                    (true, "is_some") => format!("(({acc}).tag == 1)"),
                    (true, "is_none") => format!("(({acc}).tag == 0)"),
                    (false, "is_ok") => format!("(({acc}).tag == 0)"),
                    (false, "is_err") => format!("(({acc}).tag == 1)"),
                    (true, "unwrap_or") => {
                        let d = emit_expr_in(&args[0], env);
                        format!("((({acc}).tag == 1) ? ({acc}).u.p_Some.f_0 : ({d}))")
                    }
                    (false, "unwrap_or") => {
                        let d = emit_expr_in(&args[0], env);
                        format!("((({acc}).tag == 0) ? ({acc}).u.p_Ok.f_0 : ({d}))")
                    }
                    _ => unreachable!("opt/res method"),
                };
            }
            if q.len() == 2 && q[0] == "__sting_chan_method" {
                let m = &q[1];
                let elem = match base.ty.as_ref().expect("chan recv ty") {
                    Ty::Channel(e) => e.as_ref(),
                    Ty::Ref { inner: r, .. } => match r.as_ref() {
                        Ty::Channel(e) => e.as_ref(),
                        _ => unreachable!("chan method on non-chan ref"),
                    },
                    _ => unreachable!("chan method on non-chan"),
                };
                let b = emit_expr_in(base, env);
                let ch = if matches!(base.ty, Some(Ty::Ref { .. })) { format!("(*({b}))") } else { b };
                let tag = ty_tag(elem);
                return if m == "send" {
                    format!("sting_chan_{tag}_send({ch}, {})", emit_as(&args[0], elem, env))
                } else {
                    format!("sting_chan_{tag}_{m}({ch})")
                };
            }
            if q.len() == 2 && q[0] == "__sting_secret_method" {
                let m = &q[1];
                let (sptr, inner) = match base.ty.as_ref().expect("secret recv ty") {
                    Ty::Secret(t) => (format!("(&({}))", emit_expr_in(base, env)), t.as_ref()),
                    Ty::Ref { inner: r, .. } => match r.as_ref() {
                        Ty::Secret(t) => (emit_expr_in(base, env), t.as_ref()),
                        _ => unreachable!("secret method on non-secret ref"),
                    },
                    _ => unreachable!("secret method on non-secret"),
                };
                let tag = ty_tag(inner);
                return if m == "ct_eq" {
                    format!("sting_secret_{tag}_ct_eq({sptr}, {})", emit_expr_in(&args[0], env))
                } else {
                    format!("sting_secret_{tag}_{m}({sptr})")
                };
            }
            if q.len() == 2 && q[0] == "__sting_map_method" {
                let m = &q[1];
                let (mptr, kty, vty) = match base.ty.as_ref().expect("map recv ty") {
                    Ty::Map(k, v) => (format!("(&({}))", emit_expr_in(base, env)), k.as_ref(), v.as_ref()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Map(k, v) => (emit_expr_in(base, env), k.as_ref(), v.as_ref()),
                        _ => unreachable!("map method on non-map ref"),
                    },
                    _ => unreachable!("map method on non-map"),
                };
                let ktag = ty_tag(kty);
                let vtag = ty_tag(vty);
                return if m == "insert" || m == "get_or" {
                    format!("sting_map_{ktag}_{vtag}_{m}({mptr}, {}, {})", emit_expr_in(&args[0], env), emit_expr_in(&args[1], env))
                } else if !args.is_empty() {
                    format!("sting_map_{ktag}_{vtag}_{m}({mptr}, {})", emit_expr_in(&args[0], env))
                } else {
                    format!("sting_map_{ktag}_{vtag}_{m}({mptr})")
                };
            }
            let recv = match param_tys.as_ref().and_then(|p| p.first()) {
                Some(Ty::Ref { .. }) if !matches!(base.ty, Some(Ty::Ref { .. })) => {
                    format!("(&({}))", emit_expr_in(base, env))
                }
                Some(t) if !matches!(t, Ty::Ref { .. }) && matches!(base.ty, Some(Ty::Ref { .. })) => {
                    format!("(*({}))", emit_expr_in(base, env))
                }
                Some(t) => emit_as(base, t, env),
                None => emit_expr_in(base, env),
            };
            let mut call_args = vec![recv];
            for (i, a) in args.iter().enumerate() {
                let ea = match param_tys.as_ref().and_then(|p| p.get(i + 1)) {
                    Some(t) => emit_as(a, t, env),
                    None => emit_expr_in(a, env),
                };
                call_args.push(ea);
            }
            format!("{}({})", c_fn_name(q), call_args.join(", "))
        }
        ExprKind::Comptime { inner } => emit_expr_in(inner, env),
        ExprKind::Spawn {
            qual, extern_c, id, ..
        } => {
            assert!(id.is_none(), "spawn with args must be hoisted");
            let q = qual.as_ref().expect("spawn callee filled by checker");
            format!("sting_spawn({})", c_call_name(q, *extern_c))
        }
        ExprKind::Field { base, field, .. } => {
            if matches!(base.ty, Some(Ty::Ref { .. })) {
                format!("({})->{}", emit_expr_in(base, env), c_field(field))
            } else {
                format!("({}).{}", emit_expr_in(base, env), c_field(field))
            }
        }
        ExprKind::Index { base, index } => {
            let b = emit_expr_in(base, env);
            let idx = emit_expr_in(index, env);
            let idx_c = if pco_index_proved(expr.span) {
                format!("({idx})")
            } else {
                format!("sting_check_index({idx}, {})", match base.ty.as_ref() {
                    Some(Ty::Array { len, .. }) => format!("{len}"),
                    Some(Ty::Slice { .. }) | Some(Ty::Vec(_)) => format!("({b}).len"),
                    Some(Ty::Ref { inner, .. }) => match inner.as_ref() {
                        Ty::Vec(_) | Ty::Slice { .. } => format!("({b})->len"),
                        Ty::Array { len, .. } => format!("{len}"),
                        _ => "0".into(),
                    },
                    _ => "0".into(),
                })
            };
            match base.ty.as_ref() {
                Some(Ty::Array { .. }) => format!("({b}).d[{idx_c}]"),
                Some(Ty::Slice { .. }) | Some(Ty::Vec(_)) => format!("({b}).data[{idx_c}]"),
                Some(Ty::Ref { inner, .. }) => match inner.as_ref() {
                    Ty::Vec(_) | Ty::Slice { .. } => format!("({b})->data[{idx_c}]"),
                    Ty::Array { .. } => format!("({b})->d[{idx_c}]"),
                    _ => format!("({b})[{idx_c}]"),
                },
                _ => format!("({b})[{idx_c}]"),
            }
        }
        ExprKind::StructLit { fields, qual, .. } => {
            let name = match &expr.ty {
                Some(ty) => c_ty(ty),
                None => {
                    let q = qual.as_ref().expect("struct path filled by checker");
                    c_ident(q)
                }
            };
            let inits = fields
                .iter()
                .map(|f| {
                    let v = match &f.field_ty {
                        Some(want) => emit_as(&f.value, want, env),
                        None => emit_expr_in(&f.value, env),
                    };
                    format!(".{} = {v}", c_field(&f.name))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("({name}){{ {inits} }}")
        }
        ExprKind::ArrayRepeat { .. } => unreachable!("array repeat hoisted before emission"),
        ExprKind::Closure { id, captures, .. } => {
            assert!(captures.is_empty(), "capturing closures hoisted before emission");
            let ty = expr.ty.as_ref().expect("closure type filled by checker");
            let cid = id.expect("closure id filled by checker");
            format!("({}){{ .call = _sting_cl_fn_{cid}, ._env = ((void *)0) }}", c_ty(ty))
        }
        ExprKind::Tuple(elems) => {
            let ty = expr.ty.as_ref().expect("tuple type filled by checker");
            let inits: Vec<String> = elems
                .iter()
                .enumerate()
                .map(|(i, e)| format!(".f_{i} = {}", emit_expr_in(e, env)))
                .collect();
            format!("({}){{ {} }}", c_ty(ty), inits.join(", "))
        }
        ExprKind::TupleIndex { base, index, .. } => {
            let b = emit_expr_in(base, env);
            if matches!(base.ty, Some(Ty::Ref { .. })) {
                format!("({b})->f_{index}")
            } else {
                format!("({b}).f_{index}")
            }
        }
        ExprKind::ArrayLit { elems } => {
            let ty = expr.ty.as_ref().expect("array type filled by checker");
            let inner = elems
                .iter()
                .map(|e| emit_expr_in(e, env))
                .collect::<Vec<_>>()
                .join(", ");
            format!("({}){{ .d = {{ {inner} }} }}", c_ty(ty))
        }
        ExprKind::Float(v) => {
            let s = format!("{v:?}");
            if s.contains('.') || s.contains('e') || s.contains('E') {
                format!("((double){s})")
            } else {
                format!("((double){s}.0)")
            }
        }
        ExprKind::Unit => "STING_UNIT".into(),
        ExprKind::Cast { expr: inner, ty } => {
            let v = emit_expr_in(inner, env);
            let from = inner.ty.as_ref().expect("cast src ty");
            let to = ty.resolved.as_ref().expect("cast dst ty");
            emit_cast(from, to, &v)
        }
        ExprKind::Match { scrutinee, arms } => emit_match(scrutinee, arms, env),
        ExprKind::Try(_)
        | ExprKind::Return(_)
        | ExprKind::Block { .. }
        | ExprKind::Unsafe { .. }
        | ExprKind::If { .. } => unreachable!("try/if/return/block expressions are hoisted before emission"),
    }
}

fn emit_cast(from: &Ty, to: &Ty, v: &str) -> String {
    match (from, to) {
        (a, b) if a == b => format!("(({})({v}))", c_ty(b)),
        (Ty::Bool, dst) => format!("(({})((({v}) != 0) ? 1 : 0))", c_ty(dst)),
        (Ty::I32, Ty::I64) => format!("((int64_t)(int32_t)({v}))"),
        (Ty::I32, Ty::U32) => format!("((uint32_t)(int32_t)({v}))"),
        (Ty::I32, Ty::U64) => format!("((uint64_t)(int64_t)(int32_t)({v}))"),
        (Ty::I64, Ty::I32) => format!("((int32_t)(uint32_t)(uint64_t)(int64_t)({v}))"),
        (Ty::I64, Ty::U32) => format!("((uint32_t)(uint64_t)(int64_t)({v}))"),
        (Ty::I64, Ty::U64) => format!("((uint64_t)(int64_t)({v}))"),
        (Ty::U32, Ty::I32) => format!("((int32_t)(uint32_t)({v}))"),
        (Ty::U32, Ty::I64) => format!("((int64_t)(uint64_t)(uint32_t)({v}))"),
        (Ty::U32, Ty::U64) => format!("((uint64_t)(uint32_t)({v}))"),
        (Ty::U64, Ty::I32) => format!("((int32_t)(uint32_t)(uint64_t)({v}))"),
        (Ty::U64, Ty::I64) => format!("((int64_t)(uint64_t)({v}))"),
        (Ty::U64, Ty::U32) => format!("((uint32_t)(uint64_t)({v}))"),
        (Ty::F64, dst) => format!("(({})(double)({v}))", c_ty(dst)),
        (src, Ty::F64) => format!("((double)({})({v}))", c_ty(src)),
        _ => unreachable!("invalid cast validated by checker: {} -> {}", from.display(), to.display()),
    }
}

fn emit_pat_cond(
    pat: &Pat,
    stmp: &str,
    sty: &Ty,
    arm_env: &mut HashMap<String, String>,
) -> Option<String> {
    match pat {
        Pat::Wild { .. } => None,
        Pat::Literal { text, boolean, .. } => Some(if *boolean {
            format!("({stmp} == {})", i32::from(text == "true"))
        } else { format!("str_eq({stmp}, {})",emit_c_string(text)) }),
        Pat::Int { value, .. } => {
            Some(format!("({stmp} == {})", emit_int_literal(*value, Some(sty))))
        }
        Pat::Or(alts) => {
            let parts: Vec<String> = alts
                .iter()
                .filter_map(|a| emit_pat_cond(a, stmp, sty, arm_env))
                .collect();
            Some(format!("({})", parts.join(" || ")))
        }
        Pat::Variant { path, form, binds } => {
            let vname = path.segments.last().unwrap();
            match form {
                PatForm::Unit => {}
                PatForm::Tuple => {
                    for (bi, b) in binds.iter().enumerate() {
                        if b.name != "_" {
                            arm_env.insert(
                                b.name.clone(),
                                format!("{stmp}.u.p_{vname}.f_{bi}"),
                            );
                        }
                    }
                }
                PatForm::Struct => {
                    for b in binds {
                        if b.name != "_" {
                            let field = b.field.as_ref().expect("struct bind field");
                            arm_env.insert(
                                b.name.clone(),
                                format!("{stmp}.u.p_{vname}.{}", c_field(field)),
                            );
                        }
                    }
                }
            }
            let tag = match_pat_tag(Some(sty), &path.segments);
            Some(format!("{stmp}.tag == {tag}"))
        }
    }
}

fn emit_match(scrutinee: &Expr, arms: &[MatchArm], env: &HashMap<String, String>) -> String {
    let s = emit_expr_in(scrutinee, env);
    let mut acc = String::from("0");
    for arm in arms.iter().rev() {
        if arm.guard.is_some() {
            unreachable!("guarded match is hoisted before emission");
        }
        match &arm.pat {
            Pat::Wild { .. } => acc = emit_expr_in(&arm.body, env),
            Pat::Or(alts) => {
                let mut dummy = HashMap::new();
                let sty = scrutinee.ty.as_ref().unwrap_or(&Ty::I32);
                let c = emit_pat_cond(&Pat::Or(alts.clone()), &s, sty, &mut dummy).unwrap_or_else(|| "1".into());
                let body = emit_expr_in(&arm.body, env);
                acc = format!("(({c}) ? ({body}) : ({acc}))");
            }
            Pat::Literal { .. } => {
                let cond = emit_pat_cond(&arm.pat, &s, scrutinee.ty.as_ref().unwrap(), &mut HashMap::new()).unwrap();
                let body = emit_expr_in(&arm.body, env);
                acc = format!("(({cond}) ? ({body}) : ({acc}))");
            }
            Pat::Int { value, .. } => {
                let lit = emit_int_literal(*value, scrutinee.ty.as_ref());
                let body = emit_expr_in(&arm.body, env);
                acc = format!("((({s}) == {lit}) ? ({body}) : ({acc}))");
            }
            Pat::Variant {
                path,
                form,
                binds,
            } => {
                let cname = match_pat_tag(scrutinee.ty.as_ref(), &path.segments);
                let vname = path.segments.last().unwrap();
                let mut arm_env = env.clone();
                match form {
                    PatForm::Unit => {}
                    PatForm::Tuple => {
                        for (i, b) in binds.iter().enumerate() {
                            if b.name != "_" {
                                arm_env.insert(
                                    b.name.clone(),
                                    format!("({s}).u.p_{vname}.f_{i}"),
                                );
                            }
                        }
                    }
                    PatForm::Struct => {
                        for b in binds {
                            if b.name != "_" {
                                let field = b.field.as_ref().expect("struct bind field");
                                arm_env.insert(
                                    b.name.clone(),
                                    format!("({s}).u.p_{vname}.{}", c_field(field)),
                                );
                            }
                        }
                    }
                }
                let body = emit_expr_in(&arm.body, &arm_env);
                acc = format!("(({}).tag == ({}) ? ({}) : ({acc}))", s, cname, body);
            }
        }
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{check, lex, parse};

    fn c_for(src: &str) -> String {
        let tokens = lex::tokenize(src).unwrap();
        let mut program = parse::parse("t.sting", src, &tokens).unwrap();
        check::check("t.sting", src, &mut program).unwrap();
        emit_c(&program)
    }

    #[test]
    fn return_42_contains_return() {
        let c = c_for("fn main() -> i32 { return 42; }");
        assert!(c.contains("return 42;"));
        assert!(c.contains("int main(int argc, char **argv)"));
    }

    #[test]
    fn precedence_is_parenthesized() {
        let c = c_for("fn main() -> i32 { return 2+3*4; }");
        assert!(
            c.contains("return sting_rt_add((2), (sting_rt_mul((3), (4))));"),
            "{c}"
        );
    }

    #[test]
    fn extern_c_is_unprefixed_prototype() {
        let c = c_for(
            "extern \"C\" fn putchar(c: i32) -> i32; fn main() -> i32 { return putchar(65); }",
        );
        assert!(c.contains("putchar("), "{c}");
        assert!(!c.contains("static int32_t putchar"), "{c}");
        assert!(!c.contains("sting_putchar"), "{c}");
        assert!(c.contains("putchar(65)"), "{c}");
    }

    #[test]
    fn string_escapes_emit_c_escapes() {
        let c = c_for("fn main() -> i32 { return file_write(\"x\", \"a\\nb\"); }");
        assert!(c.contains("\"a\\nb\""), "{c}");
    }

    #[test]
    fn comptime_emits_folded_int() {
        let c = c_for("fn main() -> i32 { return comptime(2 + 3 * 4); }");
        assert!(c.contains("return 14;"), "{c}");
        assert!(!c.contains("comptime"), "{c}");
    }

    #[test]
    fn builtins_emit_runtime_helpers() {
        // Minimal program omits unused runtime helpers and platform headers.
        let hello = c_for("fn main() -> i32 { return 42; }");
        assert!(!hello.contains("winsock2.h"), "{hello}");
        assert!(!hello.contains("sys/socket.h"), "{hello}");
        assert!(!hello.contains("pthread.h"), "{hello}");
        assert!(!hello.contains("fopen"), "{hello}");
        assert!(!hello.contains("http_get("), "{hello}");
        assert!(!hello.contains("sting_spawn("), "{hello}");
        assert!(!hello.contains("sting_bufs"), "{hello}");
        assert!(!hello.contains("sting_http_listeners"), "{hello}");
        assert!(!hello.contains("sting_rt_add"), "{hello}");

        // File-only program pulls in file helpers without sockets/threads.
        let file_only = c_for("fn main() -> i32 { return file_byte(\"x\", 0); }");
        assert!(file_only.contains("fopen"), "{file_only}");
        assert!(file_only.contains("file_byte("), "{file_only}");
        assert!(file_only.contains("file_write("), "{file_only}");
        assert!(!file_only.contains("winsock2.h"), "{file_only}");
        assert!(!file_only.contains("sys/socket.h"), "{file_only}");
        assert!(!file_only.contains("pthread.h"), "{file_only}");
        assert!(!file_only.contains("http_get("), "{file_only}");
        assert!(!file_only.contains("sting_spawn("), "{file_only}");

        // Full runtime source carries all expected helpers and no hardcoded loopback IP.
        let all = ALL_RUNTIME_SECTIONS.concat();
        assert!(all.contains("fopen"), "{all}");
        assert!(all.contains("file_byte("), "{all}");
        assert!(all.contains("file_write("), "{all}");
        assert!(all.contains("tcp_ask("), "{all}");
        assert!(all.contains("http_get("), "{all}");
        assert!(all.contains("http_get_byte("), "{all}");
        assert!(all.contains("http_post("), "{all}");
        assert!(all.contains("http_post_byte("), "{all}");
        assert!(all.contains("http_get_header("), "{all}");
        assert!(all.contains("http_post_header("), "{all}");
        assert!(all.contains("invalid http header"), "{all}");
        assert!(all.contains("GET %s HTTP/1.1"), "{all}");
        assert!(all.contains("POST %s HTTP/1.1"), "{all}");
        assert!(all.contains("Content-Length: %u"), "{all}");
        assert!(all.contains("sting_http_decode_chunked"), "{all}");
        assert!(all.contains("invalid http chunk"), "{all}");
        assert!(all.contains("thread_val("), "{all}");
        assert!(all.contains("sting_spawn("), "{all}");
        assert!(all.contains("join("), "{all}");
        assert!(all.contains("inet_pton"), "{all}");
        assert!(all.contains("getaddrinfo"), "{all}");
        assert!(all.contains("sting_check_index"), "{all}");
        assert!(all.contains("sting_rt_add"), "{all}");
        assert!(all.contains("sting_rt_div"), "{all}");
        assert!(all.contains("sting_rt_shl"), "{all}");
        assert!(all.contains("sting_rt_shr"), "{all}");
        assert!(!all.contains("0x7F000001"), "{all}");
        assert!(!all.contains("127.0.0.1"), "{all}");
    }

    #[test]
    fn selective_runtime_transitive_deps() {
        let http = c_for(
            "fn main() -> i32 { return http_get(\"example.com\", 80, \"/\"); }",
        );
        assert!(http.contains("winsock2.h"), "{http}");
        assert!(http.contains("sys/socket.h"), "{http}");
        assert!(http.contains("sting_tcp_connect"), "{http}");
        assert!(http.contains("sting_http_decode_chunked"), "{http}");
        assert!(http.contains("http_get("), "{http}");
        assert!(!http.contains("pthread.h"), "{http}");
        assert!(!http.contains("sting_http_listeners"), "{http}");

        let srv = c_for(
            "fn main() -> i32 { return http_listen(0, 1024); }",
        );
        assert!(srv.contains("sys/socket.h"), "{srv}");
        assert!(srv.contains("StingBuf"), "{srv}");
        assert!(srv.contains("sting_http_listeners"), "{srv}");
        assert!(!srv.contains("pthread.h"), "{srv}");

        let th = c_for(
            "fn worker() -> i32 { return 7; } fn main() -> i32 { let h: i32 = spawn worker(); return join(h); }",
        );
        assert!(th.contains("pthread.h"), "{th}");
        assert!(th.contains("sting_spawn("), "{th}");
        assert!(!th.contains("sys/socket.h"), "{th}");
    }
}
