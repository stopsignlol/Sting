use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::ast::{
    BinOp, Capability, Expr, ExprKind, Function, ImplDef, Item, MatchArm, MonoFn, Pat, PatForm,
    Path, Program, Stmt, StructDef, TraitDef, Ty, TypeKind, TypeRef, VariantPayload,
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
    needs: Option<Vec<Capability>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecvKind {
    Val,
    Ref,
    MutRef,
}

#[derive(Clone)]
struct TraitMethodSig {
    name: String,
    recv: RecvKind,
    extra_params: Vec<Ty>,
    ret: Ty,
}

struct TraitInfo {
    qual: Vec<String>,
    vis_pub: bool,
    methods: Vec<TraitMethodSig>,
}

#[derive(Clone)]
struct ImplEntry {
    trait_qual: Vec<String>,
    method_name: String,
    self_ty: Ty,
    params: Vec<Ty>,
    ret: Ty,
    path: Vec<String>,
    is_inherent: bool,
    needs: Option<Vec<Capability>>,
}

struct StructInfo {
    repr_c: bool,
    qual: Vec<String>,
    vis_pub: bool,
    is_copy: bool,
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
    vis_pub: bool,
    variants: Vec<VariantInfo>,
    copy: bool,
}

#[derive(Clone)]
enum ConstVal {
    I32(i32),
    I64(i64),
    U32(u32),
    U64(u64),
    F64(f64),
    Bool(bool),
    Str(String),
}

impl ConstVal {
    fn ty(&self) -> Ty {
        match self {
            ConstVal::I32(_) => Ty::I32,
            ConstVal::I64(_) => Ty::I64,
            ConstVal::U32(_) => Ty::U32,
            ConstVal::U64(_) => Ty::U64,
            ConstVal::F64(_) => Ty::F64,
            ConstVal::Bool(_) => Ty::Bool,
            ConstVal::Str(_) => Ty::Str,
        }
    }

    fn to_expr_kind(&self, span: Span) -> ExprKind {
        match self {
            ConstVal::I32(v) if *v == i32::MIN => ExprKind::Binary {
                op: BinOp::Sub,
                left: Box::new(Expr {
                    kind: ExprKind::UnaryNeg(Box::new(Expr {
                        kind: ExprKind::Int(2_147_483_647),
                        span,
                        ty: Some(Ty::I32),
                    })),
                    span,
                    ty: Some(Ty::I32),
                }),
                right: Box::new(Expr {
                    kind: ExprKind::Int(1),
                    span,
                    ty: Some(Ty::I32),
                }),
            },
            ConstVal::I32(v) => ExprKind::Int(*v as i128),
            ConstVal::I64(v) if *v == i64::MIN => ExprKind::Binary {
                op: BinOp::Sub,
                left: Box::new(Expr {
                    kind: ExprKind::UnaryNeg(Box::new(Expr {
                        kind: ExprKind::Int(9_223_372_036_854_775_807),
                        span,
                        ty: Some(Ty::I64),
                    })),
                    span,
                    ty: Some(Ty::I64),
                }),
                right: Box::new(Expr {
                    kind: ExprKind::Int(1),
                    span,
                    ty: Some(Ty::I64),
                }),
            },
            ConstVal::I64(v) => ExprKind::Int(*v as i128),
            ConstVal::U32(v) => ExprKind::Int(*v as i128),
            ConstVal::U64(v) => ExprKind::Int(*v as i128),
            ConstVal::F64(v) => ExprKind::Float(*v),
            ConstVal::Bool(v) => ExprKind::Bool(*v),
            ConstVal::Str(s) => ExprKind::Str(s.clone()),
        }
    }
}

struct Tables {
    fns: HashMap<String, FnSig>,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    mods: HashSet<String>,
    extern_c_names: HashMap<String, Span>,
    consts: HashMap<String, ConstVal>,
    const_vis: HashMap<String, bool>,
    imports: HashMap<String, Vec<String>>,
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
    /// For an array binding: lifetime of its inline storage. For a slice (or
    /// a struct holding a slice): lifetime of the storage the slice points
    /// into when it is known to be local to this function. `None` means the
    /// slice is caller-owned (a slice parameter) or otherwise non-local.
    slice_depth: Option<u32>,
    /// M106: byte span of variable/param name for deterministic `mut ` auto-fix.
    decl_span: Option<Span>,
    is_param: bool,
}

#[derive(Clone)]
struct Loan {
    target: u32,
    holder: Option<u32>,
    level: u32,
    mutable: bool,
    /// M105: borrowed top-level struct field (`None` = whole binding).
    field: Option<String>,
    /// The binding that lent its pointer when the loan is an implicit
    /// reborrow; cleared whenever the pointer is moved to a new holder.
    place: Option<Place>,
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
    /// Lifetime of local storage backing an array/slice value (or a value
    /// containing a slice), or `None` when it is non-local/caller-owned.
    slice_depth: Option<u32>,
}

impl ExprInfo {
    fn of(ty: Ty) -> Self {
        Self {
            ty,
            place: None,
            borrowed: None,
            ref_from: None,
            slice_depth: None,
        }
    }

    fn with_slice_depth(mut self, depth: Option<u32>) -> Self {
        self.slice_depth = depth;
        self
    }
}

/// Keep the deepest (shortest-lived) local storage origin.
fn deeper_depth(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Value,
    Read,
    /// Evaluating the base expression of a struct field access (`s.f`);
    /// whole-variable mutable-borrow checking is deferred until the field is known.
    FieldBase,
}

thread_local! {
    static NEXT_CLOSURE_ID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static NEXT_SPAWN_ID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    /// Set while checking an argument whose parameter type is `&T` or `&mut T`:
    /// passing a `&mut T` binding there is an implicit reborrow, not a move.
    allow_reborrow: bool,
    /// Current function's return type (for `?` error propagation).
    fn_ret: Ty,
    /// M105: nesting depth inside explicit `unsafe { ... }` blocks.
    unsafe_depth: u32,
    /// Stack of active closure capture frames: `(base_scope_depth, captures)`.
    closure_frames: Vec<(u32, Vec<(String, Ty)>)>,
    /// Local variable IDs that hold a closure capturing outer stack locals.
    capturing_fn_vars: HashSet<u32>,
    /// Function-local counter for lifted closure IDs (across whole program via atomic).
    next_closure_id: usize,
    /// Enclosing function/method name for capability diagnostics.
    caller_name: String,
    /// Optional `needs(...)` capability set declared on the enclosing function/method.
    caller_caps: Option<Vec<Capability>>,
    /// M106: interior byte span of `needs(...)` for auto-fix insertion.
    caller_needs_span: Option<Span>,
    caller_needs_empty: bool,
    /// M106: unique input reference parameter `(var_id, name, is_mut)` when the
    /// enclosing function/method returns a direct `&T` or `&mut T`.
    ret_ref_source: Option<(u32, String, bool)>,
    /// Local variable IDs bound to closures created & checked inside the current function.
    local_checked_fn_vars: HashSet<u32>,
}

pub fn check(file: &str, src: &str, program: &mut Program) -> Result<(), CompileError> {
    check_program(file, src, program, true)
}

/// Check a library translation unit: same rules, except a crate-root `main`
/// is optional (used by `sting obj` to build a C-callable COFF object).
pub fn check_library(file: &str, src: &str, program: &mut Program) -> Result<(), CompileError> {
    check_program(file, src, program, false)
}

fn check_program(
    file: &str,
    src: &str,
    program: &mut Program,
    require_main: bool,
) -> Result<(), CompileError> {
    NEXT_CLOSURE_ID.with(|c| c.set(0));
    NEXT_SPAWN_ID.with(|c| c.set(0));
    let mut tables = Tables {
        fns: HashMap::new(),
        structs: HashMap::new(),
        enums: HashMap::new(),
        mods: HashSet::new(),
        extern_c_names: HashMap::new(),
        consts: HashMap::new(),
        const_vis: HashMap::new(),
        imports: HashMap::new(),
        mono_fns: RefCell::new(Vec::new()),
        seen_mono: RefCell::new(HashSet::new()),
        mono_structs: RefCell::new(Vec::new()),
        traits: HashMap::new(),
        impls: Vec::new(),
        impl_methods: RefCell::new(Vec::new()),
    };
    register_builtins(&mut tables);
    register_names(file, src, &program.items, &[], &mut tables)?;
    eval_all_consts(file, src, &mut program.items, &mut tables)?;
    resolve_imports(file, src, &program.items, &[], &mut tables)?;
    fill_signatures(file, src, &program.items, &[], &mut tables)?;

    let main_key = "main".to_string();
    match tables.fns.get(&main_key) {
        None if require_main => {
            return Err(CompileError::at(
                file,
                src,
                Span::point(0),
                "missing `main`; a program must define `fn main() -> i32`",
            ));
        }
        None => {}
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
        Ty::Option(inner) => type_contains_struct(inner, target, tables, walking),
        Ty::Vec(inner) => type_contains_struct(inner, target, tables, walking),
        Ty::Map(k, v) => {
            type_contains_struct(k, target, tables, walking)
                || type_contains_struct(v, target, tables, walking)
        }
        Ty::Secret(inner) => type_contains_struct(inner, target, tables, walking),
        Ty::Channel(inner) => type_contains_struct(inner, target, tables, walking),
        Ty::Result { ok, err } => {
            type_contains_struct(ok, target, tables, walking)
                || type_contains_struct(err, target, tables, walking)
        }
        Ty::Tuple(elems) => elems
            .iter()
            .any(|e| type_contains_struct(e, target, tables, walking)),
        Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Enum { .. } | Ty::Ref { .. } | Ty::Str | Ty::Buf | Ty::OwnedStr | Ty::Arena | Ty::HttpPath | Ty::HttpHeader | Ty::Vec4i32 | Ty::Vec4f64 | Ty::Unit => false,
        Ty::Fn { params, ret } => {
            params.iter().any(|p| type_contains_struct(p, target, tables, walking))
                || type_contains_struct(ret, target, tables, walking)
        }
    }
}

fn ty_contains_ref(ty: &Ty) -> bool {
    match ty {
        Ty::Ref { .. } => true,
        Ty::Array { elem, .. } | Ty::Slice { elem } => ty_contains_ref(elem),
        Ty::Option(inner) => ty_contains_ref(inner),
        Ty::Vec(inner) => ty_contains_ref(inner),
        Ty::Map(k, v) => ty_contains_ref(k) || ty_contains_ref(v),
        Ty::Secret(inner) => ty_contains_ref(inner),
        Ty::Channel(inner) => ty_contains_ref(inner),
        Ty::Result { ok, err } => ty_contains_ref(ok) || ty_contains_ref(err),
        Ty::Tuple(elems) => elems.iter().any(ty_contains_ref),
        Ty::Fn { params, ret } => params.iter().any(ty_contains_ref) || ty_contains_ref(ret),
        Ty::Struct(_) | Ty::Enum { .. } | Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Inst { .. } | Ty::Str | Ty::Buf | Ty::OwnedStr | Ty::Arena | Ty::HttpPath | Ty::HttpHeader | Ty::Vec4i32 | Ty::Vec4f64 | Ty::Unit => false,
    }
}

fn ty_contains_fn(ty: &Ty, tables: &Tables, walking: &mut HashSet<String>) -> bool {
    match ty {
        Ty::Fn { .. } => true,
        Ty::Array { elem, .. }
        | Ty::Slice { elem }
        | Ty::Option(elem)
        | Ty::Vec(elem)
        | Ty::Secret(elem)
        | Ty::Channel(elem) => ty_contains_fn(elem, tables, walking),
        Ty::Map(k, v) => ty_contains_fn(k, tables, walking) || ty_contains_fn(v, tables, walking),
        Ty::Result { ok, err } => {
            ty_contains_fn(ok, tables, walking) || ty_contains_fn(err, tables, walking)
        }
        Ty::Tuple(elems) => elems.iter().any(|e| ty_contains_fn(e, tables, walking)),
        Ty::Inst { args, .. } => args.iter().any(|a| ty_contains_fn(a, tables, walking)),
        Ty::Struct(q) => {
            let k = key(q);
            if !walking.insert(k.clone()) {
                return false;
            }
            let found = match tables.structs.get(&k) {
                Some(info) => info
                    .fields
                    .iter()
                    .any(|(_, t, _)| ty_contains_fn(t, tables, walking)),
                None => false,
            };
            walking.remove(&k);
            found
        }
        Ty::Enum { path, .. } => {
            let k = key(path);
            if !walking.insert(k.clone()) {
                return false;
            }
            let found = match tables.enums.get(&k) {
                Some(info) => info.variants.iter().any(|v| match &v.payload {
                    PayloadKind::Unit => false,
                    PayloadKind::Tuple(ts) => ts.iter().any(|t| ty_contains_fn(t, tables, walking)),
                    PayloadKind::Struct(fs) => fs.iter().any(|(_, t)| ty_contains_fn(t, tables, walking)),
                }),
                None => false,
            };
            walking.remove(&k);
            found
        }
        Ty::Ref { .. }
        | Ty::I32
        | Ty::I64
        | Ty::U64
        | Ty::U32
        | Ty::F64
        | Ty::Bool
        | Ty::Str
        | Ty::Buf
        | Ty::OwnedStr
        | Ty::Arena
        | Ty::HttpPath | Ty::HttpHeader
        | Ty::Vec4i32
        | Ty::Vec4f64
        | Ty::Unit => false,
    }
}

/// True when `ty` is a slice or a composite that stores a slice (directly or
/// through a named struct field). Used only for conservative dangling-slice
/// diagnostics; it does not affect the accepted type set.
fn c_abi_type(ty: &Ty, tables: &Tables) -> bool {
    match ty {
        Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64 | Ty::Bool | Ty::Str => true,
        Ty::Struct(q) => tables.structs.get(&key(q)).is_some_and(|info| info.repr_c),
        _ => false,
    }
}

fn ty_is_copy(ty: &Ty, tables: &Tables) -> bool {
    match ty {
        Ty::Struct(q) => tables.structs.get(&key(q)).is_some_and(|s| s.is_copy),
        Ty::Array { elem, .. } => ty_is_copy(elem, tables),
        Ty::Option(inner) => ty_is_copy(inner, tables),
        Ty::Result { ok, err } => ty_is_copy(ok, tables) && ty_is_copy(err, tables),
        Ty::Tuple(elems) => elems.iter().all(|e| ty_is_copy(e, tables)),
        _ => ty.is_copy(),
    }
}

fn ty_supports_struct_eq(ty: &Ty, tables: &Tables, seen: &mut HashSet<String>) -> bool {
    match ty {
        Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64 | Ty::Bool | Ty::Str => true,
        Ty::Array { elem, .. } => ty_supports_struct_eq(elem, tables, seen),
        Ty::Tuple(elems) => elems.iter().all(|e| ty_supports_struct_eq(e, tables, seen)),
        Ty::Struct(q) => {
            let k = key(q);
            if !seen.insert(k.clone()) {
                return false;
            }
            let ok = match tables.structs.get(&k) {
                Some(info) => info
                    .fields
                    .iter()
                    .all(|(_, fty, _)| ty_supports_struct_eq(fty, tables, seen)),
                None => false,
            };
            seen.remove(&k);
            ok
        }
        Ty::Enum { path, .. } => {
            let k = key(path);
            match tables.enums.get(&k) {
                Some(info) => info
                    .variants
                    .iter()
                    .all(|v| matches!(v.payload, PayloadKind::Unit)),
                None => false,
            }
        }
        _ => false,
    }
}

fn ty_contains_slice(ty: &Ty, tables: &Tables, walking: &mut HashSet<String>) -> bool {
    match ty {
        Ty::Slice { .. } => true,
        Ty::Array { elem, .. } | Ty::Option(elem) | Ty::Vec(elem) => ty_contains_slice(elem, tables, walking),
        Ty::Map(k, v) => {
            ty_contains_slice(k, tables, walking) || ty_contains_slice(v, tables, walking)
        }
        Ty::Secret(inner) => ty_contains_slice(inner, tables, walking),
        Ty::Channel(inner) => ty_contains_slice(inner, tables, walking),
        Ty::Result { ok, err } => {
            ty_contains_slice(ok, tables, walking) || ty_contains_slice(err, tables, walking)
        }
        Ty::Tuple(elems) => elems.iter().any(|e| ty_contains_slice(e, tables, walking)),
        Ty::Struct(q) => {
            let k = key(q);
            if !walking.insert(k.clone()) {
                return false;
            }
            match tables.structs.get(&k) {
                Some(info) => info
                    .fields
                    .iter()
                    .any(|(_, t, _)| ty_contains_slice(t, tables, walking)),
                None => false,
            }
        }
        Ty::Inst { .. } => true,
        Ty::Fn { params, ret } => {
            params.iter().any(|p| ty_contains_slice(p, tables, walking))
                || ty_contains_slice(ret, tables, walking)
        }
        Ty::Enum { .. } | Ty::Ref { .. } | Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Str | Ty::Buf | Ty::OwnedStr | Ty::Arena | Ty::HttpPath | Ty::HttpHeader | Ty::Vec4i32 | Ty::Vec4f64 | Ty::Unit => false,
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

fn builtin_caps(name: &str) -> Vec<Capability> {
    match name {
        "print_f64" | "print_str" | "println" | "print_i32" | "print_i64" | "print_u64"
        | "print_u32" | "eprint_str" => vec![Capability::Io],
        "buf_from_file" | "buf_write_file" | "file_exists" | "file_byte" | "file_write" => {
            vec![Capability::Fs]
        }
        "http_req_body"
        | "http_client_last_body"
        | "http_req_method"
        | "http_req_path"
        | "http_req_header"
        | "http_client_header"
        | "http_listen"
        | "http_listen_port"
        | "http_req_body_len"
        | "http_req_body_byte"
        | "http_req_close"
        | "http_respond_text"
        | "http_respond"
        | "http_listener_close"
        | "http_accept"
        | "tcp_ask"
        | "udp_bind"
        | "udp_local_port"
        | "udp_send_to"
        | "udp_recv_from"
        | "udp_close"
        | "https_get" | "https_post" | "https_get_with_header"
        | "http_get"
        | "http_get_byte"
        | "http_post"
        | "http_post_byte"
        | "http_get_header"
        | "http_post_header"
        | "http_client_set_limit"
        | "http_client_status"
        | "http_client_is_body_capped"
        | "http_client_clear"
        | "http_get_body"
        | "http_post_body"
        | "http_get_header_body"
        | "http_post_header_body" => vec![Capability::Net],
        "arg_get"
        | "arg_count"
        | "env_get"
        | "volatile_read_u8"
        | "volatile_write_u8"
        | "volatile_read_u32"
        | "volatile_write_u32"
        | "volatile_read_u64"
        | "volatile_write_u64"
        | "addr_of_mut_u32"
        | "addr_of_mut_u64"
        | "memory_fence" => vec![Capability::Proc],
        "thread_val" | "join" => vec![Capability::Concurrency],
        "time_now_ms" | "time_mono_ns" | "sleep_ms" => vec![Capability::Clock],
        "file_read_str" | "file_write_str" => vec![Capability::Fs],
        "http_serve_concurrent" => vec![Capability::Net, Capability::Concurrency],
        _ => Vec::new(),
    }
}

fn register_builtins(tables: &mut Tables) {
    let span = Span::point(0);
    let buf_builtins: [(&str, Vec<Ty>, Vec<String>, Ty); 16] = [
        (
            "buf_new",
            vec![Ty::I32],
            vec!["limit".into()],
            Ty::Buf,
        ),
        (
            "buf_to_str",
            vec![Ty::Buf, Ty::I32, Ty::I32],
            vec!["buf".into(), "start".into(), "len".into()],
            Ty::OwnedStr,
        ),
        (
            "buf_from_file",
            vec![Ty::Str, Ty::I32],
            vec!["path".into(), "limit".into()],
            Ty::Buf,
        ),
        (
            "buf_len",
            vec![Ty::Buf],
            vec!["buf".into()],
            Ty::I32,
        ),
        (
            "buf_get",
            vec![Ty::Buf, Ty::I32],
            vec!["buf".into(), "index".into()],
            Ty::I32,
        ),
        (
            "buf_push",
            vec![Ty::Buf, Ty::I32],
            vec!["buf".into(), "byte".into()],
            Ty::I32,
        ),
        (
            "buf_set",
            vec![Ty::Buf, Ty::I32, Ty::I32],
            vec!["buf".into(), "index".into(), "byte".into()],
            Ty::I32,
        ),
        (
            "buf_u16_le",
            vec![Ty::Buf, Ty::I32],
            vec!["buf".into(), "index".into()],
            Ty::I64,
        ),
        (
            "buf_put_u16_le",
            vec![Ty::Buf, Ty::I32, Ty::U32],
            vec!["buf".into(), "index".into(), "value".into()],
            Ty::I32,
        ),
        (
            "buf_u32_le",
            vec![Ty::Buf, Ty::I32],
            vec!["buf".into(), "index".into()],
            Ty::I64,
        ),
        (
            "buf_put_u32_le",
            vec![Ty::Buf, Ty::I32, Ty::U32],
            vec!["buf".into(), "index".into(), "value".into()],
            Ty::I32,
        ),
        (
            "buf_clear",
            vec![Ty::Buf],
            vec!["buf".into()],
            Ty::I32,
        ),
        (
            "buf_write_file",
            vec![Ty::Str, Ty::Buf],
            vec!["path".into(), "buf".into()],
            Ty::I32,
        ),
        (
            "buf_free",
            vec![Ty::Buf],
            vec!["buf".into()],
            Ty::I32,
        ),
        (
            "http_req_body",
            vec![Ty::I32],
            vec!["conn".into()],
            Ty::Buf,
        ),
        (
            "http_client_last_body",
            vec![],
            vec![],
            Ty::Buf,
        ),
    ];
    for (name, params, param_names, ret) in buf_builtins {
        tables.fns.insert(
            name.to_string(),
            FnSig {
                qual: vec![name.to_string()],
                vis_pub: true,
                params,
                ret,
                span,
                extern_c: true,
                type_params: Vec::new(),
                bounds: Vec::new(),
                template: None,
                param_names,
                requires: None,
                ensures: None,
                const_body: None,
                needs: Some(builtin_caps(name)),
            },
        );
    }
    // M99: OS/Clock/FS ergonomics + bounded concurrent HTTP/1.1 server (M5S).
    let hosted_builtins: [(&str, Vec<Ty>, Vec<String>, Ty); 15] = [
        ("http_path", vec![Ty::Str], vec!["path".into()], Ty::Option(Box::new(Ty::HttpPath))),
        ("http_header", vec![Ty::Str, Ty::Str], vec!["name".into(), "value".into()], Ty::Option(Box::new(Ty::HttpHeader))),
        ("http_path_str", vec![Ty::HttpPath], vec!["path".into()], Ty::Str),
        ("http_header_name", vec![Ty::HttpHeader], vec!["header".into()], Ty::Str),
        ("http_header_value", vec![Ty::HttpHeader], vec!["header".into()], Ty::Str),
        ("https_get", vec![Ty::Str, Ty::I32, Ty::Str], vec!["host".into(), "port".into(), "path".into()], Ty::I32),
        ("https_post", vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str], vec!["host".into(), "port".into(), "path".into(), "body".into()], Ty::I32),
        ("https_get_with_header", vec![Ty::Str, Ty::I32, Ty::HttpPath, Ty::HttpHeader],
            vec!["host".into(), "port".into(), "path".into(), "header".into()], Ty::I32),
        ("time_now_ms", vec![], vec![], Ty::I64),
        ("time_mono_ns", vec![], vec![], Ty::I64),
        ("sleep_ms", vec![Ty::I32], vec!["ms".into()], Ty::Unit),
        ("env_get", vec![Ty::Str], vec!["name".into()], Ty::Option(Box::new(Ty::OwnedStr))),
        (
            "file_read_str",
            vec![Ty::Str],
            vec!["path".into()],
            Ty::Result {
                ok: Box::new(Ty::OwnedStr),
                err: Box::new(Ty::I32),
            },
        ),
        (
            "file_write_str",
            vec![Ty::Str, Ty::Str],
            vec!["path".into(), "data".into()],
            Ty::Result {
                ok: Box::new(Ty::Unit),
                err: Box::new(Ty::I32),
            },
        ),
        (
            "http_serve_concurrent",
            vec![Ty::I32, Ty::I32, Ty::I32, Ty::Str],
            vec!["listener".into(), "max_requests".into(), "max_workers".into(), "reply_body".into()],
            Ty::I32,
        ),
    ];
    for (name, params, param_names, ret) in hosted_builtins {
        tables.fns.insert(
            name.to_string(),
            FnSig {
                qual: vec![name.to_string()],
                vis_pub: true,
                params,
                ret,
                span,
                extern_c: true,
                type_params: Vec::new(),
                bounds: Vec::new(),
                template: None,
                param_names,
                requires: None,
                ensures: None,
                const_body: None,
                needs: Some(builtin_caps(name)),
            },
        );
    }
    let str_builtins: [(&str, Vec<Ty>, Vec<String>); 5] = [
        (
            "arg_get",
            vec![Ty::I32],
            vec!["index".into()],
        ),
        (
            "http_req_method",
            vec![Ty::I32],
            vec!["conn".into()],
        ),
        (
            "http_req_path",
            vec![Ty::I32],
            vec!["conn".into()],
        ),
        (
            "http_req_header",
            vec![Ty::I32, Ty::Str],
            vec!["conn".into(), "name".into()],
        ),
        (
            "http_client_header",
            vec![Ty::Str],
            vec!["name".into()],
        ),
    ];
    for (name, params, param_names) in str_builtins {
        tables.fns.insert(
            name.to_string(),
            FnSig {
                qual: vec![name.to_string()],
                vis_pub: true,
                params,
                ret: Ty::Str,
                span,
                extern_c: true,
                type_params: Vec::new(),
                bounds: Vec::new(),
                template: None,
                param_names,
                requires: None,
                ensures: None,
                const_body: None,
                needs: Some(builtin_caps(name)),
            },
        );
    }
    let math_builtins: [(&str, Vec<Ty>, Vec<String>, Ty); 33] = [
        ("str_is_utf8", vec![Ty::Str], vec!["s".into()], Ty::Bool),
        ("str_char_count", vec![Ty::Str], vec!["s".into()], Ty::I32),
        ("str_find", vec![Ty::Str, Ty::Str], vec!["haystack".into(), "needle".into()], Ty::I32),
        ("str_cmp", vec![Ty::Str, Ty::Str], vec!["a".into(), "b".into()], Ty::I32),
        ("str_slice", vec![Ty::Str, Ty::I32, Ty::I32], vec!["s".into(), "start".into(), "len".into()], Ty::OwnedStr),
        ("i64_abs", vec![Ty::I64], vec!["x".into()], Ty::I64),
        ("f64_sqrt", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_abs", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_floor", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_ceil", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_sin", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_cos", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_exp", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_log", vec![Ty::F64], vec!["x".into()], Ty::F64),
        ("f64_pow", vec![Ty::F64, Ty::F64], vec!["a".into(), "b".into()], Ty::F64),
        ("f64_min", vec![Ty::F64, Ty::F64], vec!["a".into(), "b".into()], Ty::F64),
        ("f64_max", vec![Ty::F64, Ty::F64], vec!["a".into(), "b".into()], Ty::F64),
        // M62: UB-free wrapping arithmetic, bit rotations, and bit intrinsics.
        ("u32_wrapping_add", vec![Ty::U32, Ty::U32], vec!["a".into(), "b".into()], Ty::U32),
        ("u32_wrapping_sub", vec![Ty::U32, Ty::U32], vec!["a".into(), "b".into()], Ty::U32),
        ("u32_wrapping_mul", vec![Ty::U32, Ty::U32], vec!["a".into(), "b".into()], Ty::U32),
        ("u32_rotl", vec![Ty::U32, Ty::U32], vec!["x".into(), "n".into()], Ty::U32),
        ("u32_rotr", vec![Ty::U32, Ty::U32], vec!["x".into(), "n".into()], Ty::U32),
        ("u32_clz", vec![Ty::U32], vec!["x".into()], Ty::U32),
        ("u32_ctz", vec![Ty::U32], vec!["x".into()], Ty::U32),
        ("u32_popcnt", vec![Ty::U32], vec!["x".into()], Ty::U32),
        ("u64_wrapping_add", vec![Ty::U64, Ty::U64], vec!["a".into(), "b".into()], Ty::U64),
        ("u64_wrapping_sub", vec![Ty::U64, Ty::U64], vec!["a".into(), "b".into()], Ty::U64),
        ("u64_wrapping_mul", vec![Ty::U64, Ty::U64], vec!["a".into(), "b".into()], Ty::U64),
        ("u64_rotl", vec![Ty::U64, Ty::U32], vec!["x".into(), "n".into()], Ty::U64),
        ("u64_rotr", vec![Ty::U64, Ty::U32], vec!["x".into(), "n".into()], Ty::U64),
        ("u64_popcnt", vec![Ty::U64], vec!["x".into()], Ty::U32),
        ("i32_wrapping_add", vec![Ty::I32, Ty::I32], vec!["a".into(), "b".into()], Ty::I32),
        ("i32_wrapping_sub", vec![Ty::I32, Ty::I32], vec!["a".into(), "b".into()], Ty::I32),
    ];
    for (name, params, param_names, ret) in math_builtins {
        tables.fns.insert(
            name.to_string(),
            FnSig {
                qual: vec![name.to_string()],
                vis_pub: true,
                params,
                ret,
                span,
                extern_c: true,
                type_params: Vec::new(),
                bounds: Vec::new(),
                template: None,
                param_names,
                requires: None,
                ensures: None,
                const_body: None,
                needs: Some(builtin_caps(name)),
            },
        );
    }
    let builtins: [(&str, Vec<Ty>, Vec<String>); 42] = [
        (
            "print_f64",
            vec![Ty::F64],
            vec!["n".into()],
        ),
        (
            "print_str",
            vec![Ty::Str],
            vec!["s".into()],
        ),
        (
            "println",
            vec![Ty::Str],
            vec!["s".into()],
        ),
        (
            "print_i32",
            vec![Ty::I32],
            vec!["n".into()],
        ),
        (
            "print_i64",
            vec![Ty::I64],
            vec!["n".into()],
        ),
        (
            "print_u64",
            vec![Ty::U64],
            vec!["n".into()],
        ),
        (
            "print_u32",
            vec![Ty::U32],
            vec!["n".into()],
        ),
        (
            "eprint_str",
            vec![Ty::Str],
            vec!["s".into()],
        ),
        (
            "file_exists",
            vec![Ty::Str],
            vec!["path".into()],
        ),
        (
            "arg_count",
            vec![],
            vec![],
        ),
        (
            "str_len",
            vec![Ty::Str],
            vec!["s".into()],
        ),
        (
            "str_byte",
            vec![Ty::Str, Ty::I32],
            vec!["s".into(), "index".into()],
        ),
        (
            "str_eq",
            vec![Ty::Str, Ty::Str],
            vec!["a".into(), "b".into()],
        ),
        (
            "str_starts_with",
            vec![Ty::Str, Ty::Str],
            vec!["s".into(), "prefix".into()],
        ),
        (
            "http_listen",
            vec![Ty::I32, Ty::I32],
            vec!["port".into(), "body_limit".into()],
        ),
        (
            "http_listen_port",
            vec![Ty::I32],
            vec!["listener".into()],
        ),
        (
            "http_req_body_len",
            vec![Ty::I32],
            vec!["conn".into()],
        ),
        (
            "http_req_body_byte",
            vec![Ty::I32, Ty::I32],
            vec!["conn".into(), "index".into()],
        ),
        (
            "http_req_close",
            vec![Ty::I32],
            vec!["conn".into()],
        ),
        (
            "http_respond_text",
            vec![Ty::I32, Ty::I32, Ty::Str, Ty::Str],
            vec![
                "conn".into(),
                "status".into(),
                "content_type".into(),
                "body".into(),
            ],
        ),
        (
            "http_respond",
            vec![Ty::I32, Ty::I32, Ty::Str, Ty::Buf],
            vec![
                "conn".into(),
                "status".into(),
                "content_type".into(),
                "body".into(),
            ],
        ),
        (
            "http_listener_close",
            vec![Ty::I32],
            vec!["listener".into()],
        ),
        (
            "http_accept",
            vec![Ty::I32, Ty::I32],
            vec!["listener".into(), "timeout_ms".into()],
        ),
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
        (
            "http_client_set_limit",
            vec![Ty::I32],
            vec!["limit".into()],
        ),
        ("http_client_status", vec![], vec![]),
        (
            "http_client_is_body_capped",
            vec![],
            vec![],
        ),
        (
            "http_client_clear",
            vec![],
            vec![],
        ),
        (
            "http_get_body",
            vec![Ty::Str, Ty::I32, Ty::Str],
            vec!["host".into(), "port".into(), "path".into()],
        ),
        (
            "http_post_body",
            vec![Ty::Str, Ty::I32, Ty::Str, Ty::Str],
            vec!["host".into(), "port".into(), "path".into(), "body".into()],
        ),
        (
            "http_get_header_body",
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
            "http_post_header_body",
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
                needs: Some(builtin_caps(name)),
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
                        needs: if f.extern_c {
                            Some(vec![Capability::Proc])
                        } else {
                            f.needs.clone()
                        },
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
                        repr_c: s.repr_c,
                        vis_pub: s.vis_pub || prefix.is_empty(),
                        is_copy: s.is_copy,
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
                        vis_pub: e.vis_pub || prefix.is_empty(),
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
                match m.file.as_ref().and_then(|p| std::fs::read_to_string(p).ok().map(|s| (p, s))) {
                    Some((p, msrc)) => {
                        let mfile = p.display().to_string();
                        register_names(&mfile, &msrc, &m.items, &qual, tables)?;
                    }
                    None => register_names(file, src, &m.items, &qual, tables)?,
                }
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
                        methods: Vec::new(),
                        qual,
                    },
                );
            }
            Item::Impl(_) => {}
            Item::Const(c) => {
                let mut qual = prefix.to_vec();
                qual.push(c.name.clone());
                let k = key(&qual);
                claim_name(file, src, tables, &k, c.name_span)?;
                if tables.consts.contains_key(&k) {
                    return Err(CompileError::at(
                        file,
                        src,
                        c.name_span,
                        format!("duplicate constant `{k}`"),
                    ));
                }
                tables.const_vis.insert(k, c.vis_pub || prefix.is_empty());
            }
            Item::Use(_) => {}
        }
    }
    Ok(())
}

fn lookup_import<'a>(prefix: &[String], name: &str, tables: &'a Tables) -> Option<&'a Vec<String>> {
    if !prefix.is_empty() {
        let mut q = prefix.to_vec();
        q.push(name.to_string());
        if let Some(t) = tables.imports.get(&key(&q)) {
            return Some(t);
        }
    }
    tables.imports.get(name)
}

fn resolve_imports(
    file: &str,
    src: &str,
    items: &[Item],
    prefix: &[String],
    tables: &mut Tables,
) -> Result<(), CompileError> {
    for item in items {
        match item {
            Item::Use(u) => {
                for (orig, alias, span) in &u.names {
                    let local_name = alias.as_ref().unwrap_or(orig);
                    let mut local_q = prefix.to_vec();
                    local_q.push(local_name.clone());
                    let lk = key(&local_q);
                    if tables.fns.contains_key(&lk)
                        || tables.structs.contains_key(&lk)
                        || tables.enums.contains_key(&lk)
                        || tables.traits.contains_key(&lk)
                        || tables.consts.contains_key(&lk)
                        || tables.imports.contains_key(&lk)
                    {
                        return Err(CompileError::at(
                            file,
                            src,
                            *span,
                            format!("import `{local_name}` conflicts with an existing item or import"),
                        ));
                    }
                    let mut target_q = u.path.segments.clone();
                    target_q.push(orig.clone());
                    let tk = key(&target_q);
                    let vis_opt: Option<bool> = if let Some(s) = tables.fns.get(&tk) {
                        Some(s.vis_pub)
                    } else if let Some(s) = tables.structs.get(&tk) {
                        Some(s.vis_pub)
                    } else if let Some(e) = tables.enums.get(&tk) {
                        Some(e.vis_pub)
                    } else if let Some(t) = tables.traits.get(&tk) {
                        Some(t.vis_pub)
                    } else if let Some(&cv) = tables.const_vis.get(&tk) {
                        Some(cv)
                    } else {
                        None
                    };
                    let Some(is_pub) = vis_opt else {
                        return Err(CompileError::at(
                            file,
                            src,
                            *span,
                            format!("cannot resolve import `{tk}`"),
                        ));
                    };
                    if !is_pub && !visible_here(prefix, &target_q) {
                        return Err(CompileError::at(
                            file,
                            src,
                            *span,
                            format!("cannot import private item `{tk}`"),
                        ));
                    }
                    tables.imports.insert(lk, target_q);
                }
            }
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                resolve_imports(file, src, &m.items, &child, tables)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn lookup_const<'a>(prefix: &[String], segs: &[String], tables: &'a Tables) -> Option<&'a ConstVal> {
    if segs.len() == 1 {
        if !prefix.is_empty() {
            let mut q = prefix.to_vec();
            q.push(segs[0].clone());
            if let Some(v) = tables.consts.get(&key(&q)) {
                return Some(v);
            }
        }
        if let Some(v) = tables.consts.get(&segs[0]) {
            return Some(v);
        }
        if let Some(imp) = lookup_import(prefix, &segs[0], tables) {
            return tables.consts.get(&key(imp));
        }
        return None;
    }
    tables.consts.get(&key(segs))
}

fn eval_all_consts(
    file: &str,
    src: &str,
    items: &mut [Item],
    tables: &mut Tables,
) -> Result<(), CompileError> {
    struct RawConst<'a> {
        file: String,
        src: String,
        prefix: Vec<String>,
        ty: &'a crate::ast::TypeRef,
        value: &'a Expr,
        name_span: Span,
    }
    fn collect_raw<'a>(
        file: &str,
        src: &str,
        items: &'a [Item],
        prefix: &[String],
        out: &mut HashMap<String, RawConst<'a>>,
    ) -> Result<(), CompileError> {
        for item in items {
            match item {
                Item::Const(c) => {
                    let mut q = prefix.to_vec();
                    q.push(c.name.clone());
                    let k = key(&q);
                    if out.contains_key(&k) {
                        return Err(CompileError::at(
                            file,
                            src,
                            c.name_span,
                            format!("duplicate constant `{k}`"),
                        ));
                    }
                    out.insert(
                        k,
                        RawConst {
                            file: file.to_string(),
                            src: src.to_string(),
                            prefix: prefix.to_vec(),
                            ty: &c.ty,
                            value: &c.value,
                            name_span: c.name_span,
                        },
                    );
                }
                Item::Mod(m) => {
                    let mut q = prefix.to_vec();
                    q.push(m.name.clone());
                    // Inline modules share `file`/`src`.
                    collect_raw(file, src, &m.items, &q, out)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn resolve_one(
        k: &str,
        raw: &HashMap<String, RawConst<'_>>,
        tables: &mut Tables,
        visiting: &mut HashSet<String>,
    ) -> Result<ConstVal, CompileError> {
        if let Some(v) = tables.consts.get(k) {
            return Ok(v.clone());
        }
        let rc = &raw[k];
        if !visiting.insert(k.to_string()) {
            return Err(CompileError::at(
                &rc.file,
                &rc.src,
                rc.name_span,
                format!("constant cycle involving `{k}`"),
            ));
        }
        let target_ty = resolve_type(&rc.file, &rc.src, &rc.prefix, &rc.ty.kind, rc.ty.span, tables)?;
        if !matches!(
            target_ty,
            Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64 | Ty::Bool | Ty::Str
        ) {
            visiting.remove(k);
            return Err(CompileError::at(
                &rc.file,
                &rc.src,
                rc.ty.span,
                format!(
                    "`const` only supports `i32`, `i64`, `u32`, `u64`, `f64`, `bool`, or `str`, found `{}`",
                    target_ty.display()
                ),
            ));
        }
        let val = eval_cexpr(
            &rc.file,
            &rc.src,
            &rc.prefix,
            rc.value,
            Some(&target_ty),
            raw,
            tables,
            visiting,
        )?;
        visiting.remove(k);
        if val.ty() != target_ty {
            return Err(CompileError::at(
                &rc.file,
                &rc.src,
                rc.value.span,
                format!("expected `{}`, found `{}`", target_ty.display(), val.ty().display()),
            ));
        }
        tables.consts.insert(k.to_string(), val.clone());
        Ok(val)
    }
    #[allow(clippy::too_many_arguments)]
    fn eval_cexpr(
        file: &str,
        src: &str,
        prefix: &[String],
        expr: &Expr,
        hint: Option<&Ty>,
        raw: &HashMap<String, RawConst<'_>>,
        tables: &mut Tables,
        visiting: &mut HashSet<String>,
    ) -> Result<ConstVal, CompileError> {
        match &expr.kind {
            ExprKind::Bool(b) => Ok(ConstVal::Bool(*b)),
            ExprKind::Float(f) => Ok(ConstVal::F64(*f)),
            ExprKind::Str(s) => Ok(ConstVal::Str(s.clone())),
            ExprKind::Int(n) => match hint {
                Some(Ty::I64) if *n >= i64::MIN as i128 && *n <= i64::MAX as i128 => {
                    Ok(ConstVal::I64(*n as i64))
                }
                Some(Ty::U32) if *n >= 0 && *n <= u32::MAX as i128 => {
                    Ok(ConstVal::U32(*n as u32))
                }
                Some(Ty::U64) if *n >= 0 && *n <= u64::MAX as i128 => {
                    Ok(ConstVal::U64(*n as u64))
                }
                Some(Ty::I32) | None if *n >= i32::MIN as i128 && *n <= i32::MAX as i128 => {
                    Ok(ConstVal::I32(*n as i32))
                }
                _ => Err(CompileError::at(
                    file,
                    src,
                    expr.span,
                    format!("constant integer `{n}` does not fit in target type"),
                )),
            },
            ExprKind::Name(n) => {
                let mut q = prefix.to_vec();
                q.push(n.clone());
                let qk = key(&q);
                let target_k = if raw.contains_key(&qk) {
                    qk
                } else if raw.contains_key(n) {
                    n.clone()
                } else {
                    return Err(CompileError::at(
                        file,
                        src,
                        expr.span,
                        format!("unknown constant `{n}` in constant expression"),
                    ));
                };
                resolve_one(&target_k, raw, tables, visiting)
            }
            ExprKind::Variant { path, args, fields, .. } if args.is_empty() && fields.is_empty() => {
                let pk = key(&path.segments);
                if raw.contains_key(&pk) {
                    resolve_one(&pk, raw, tables, visiting)
                } else {
                    Err(CompileError::at(
                        file,
                        src,
                        expr.span,
                        format!("unknown constant `{pk}` in constant expression"),
                    ))
                }
            }
            ExprKind::UnaryNeg(inner) => {
                if let ExprKind::Int(n) = inner.kind {
                    return eval_cexpr(
                        file,
                        src,
                        prefix,
                        &Expr::new(ExprKind::Int(-n), expr.span),
                        hint,
                        raw,
                        tables,
                        visiting,
                    );
                }
                let v = eval_cexpr(file, src, prefix, inner, hint, raw, tables, visiting)?;
                match v {
                    ConstVal::I32(x) => x.checked_neg().map(ConstVal::I32).ok_or_else(|| {
                        CompileError::at(file, src, expr.span, "constant arithmetic overflow")
                    }),
                    ConstVal::I64(x) => x.checked_neg().map(ConstVal::I64).ok_or_else(|| {
                        CompileError::at(file, src, expr.span, "constant arithmetic overflow")
                    }),
                    ConstVal::F64(x) => Ok(ConstVal::F64(-x)),
                    _ => Err(CompileError::at(
                        file,
                        src,
                        expr.span,
                        "cannot negate unsigned or non-numeric constant",
                    )),
                }
            }
            ExprKind::LogicalNot(inner) => match eval_cexpr(file, src, prefix, inner, Some(&Ty::Bool), raw, tables, visiting)? {
                ConstVal::Bool(b) => Ok(ConstVal::Bool(!b)),
                _ => Err(CompileError::at(file, src, expr.span, "`!` requires `bool` constant")),
            },
            ExprKind::Cast { expr: inner, ty } => {
                let to = resolve_type(file, src, prefix, &ty.kind, ty.span, tables)?;
                let v = eval_cexpr(file, src, prefix, inner, None, raw, tables, visiting)?;
                match (v, to) {
                    (ConstVal::I32(x), Ty::I32) => Ok(ConstVal::I32(x)),
                    (ConstVal::I32(x), Ty::I64) => Ok(ConstVal::I64(x as i64)),
                    (ConstVal::I32(x), Ty::U32) => Ok(ConstVal::U32(x as u32)),
                    (ConstVal::I32(x), Ty::U64) => Ok(ConstVal::U64(x as i64 as u64)),
                    (ConstVal::I32(x), Ty::F64) => Ok(ConstVal::F64(x as f64)),
                    (ConstVal::I64(x), Ty::I32) => Ok(ConstVal::I32(x as i32)),
                    (ConstVal::I64(x), Ty::I64) => Ok(ConstVal::I64(x)),
                    (ConstVal::I64(x), Ty::U32) => Ok(ConstVal::U32(x as u32)),
                    (ConstVal::I64(x), Ty::U64) => Ok(ConstVal::U64(x as u64)),
                    (ConstVal::I64(x), Ty::F64) => Ok(ConstVal::F64(x as f64)),
                    (ConstVal::U32(x), Ty::I32) => Ok(ConstVal::I32(x as i32)),
                    (ConstVal::U32(x), Ty::I64) => Ok(ConstVal::I64(x as i64)),
                    (ConstVal::U32(x), Ty::U32) => Ok(ConstVal::U32(x)),
                    (ConstVal::U32(x), Ty::U64) => Ok(ConstVal::U64(x as u64)),
                    (ConstVal::U32(x), Ty::F64) => Ok(ConstVal::F64(x as f64)),
                    (ConstVal::U64(x), Ty::I32) => Ok(ConstVal::I32(x as i32)),
                    (ConstVal::U64(x), Ty::I64) => Ok(ConstVal::I64(x as i64)),
                    (ConstVal::U64(x), Ty::U32) => Ok(ConstVal::U32(x as u32)),
                    (ConstVal::U64(x), Ty::U64) => Ok(ConstVal::U64(x)),
                    (ConstVal::U64(x), Ty::F64) => Ok(ConstVal::F64(x as f64)),
                    (ConstVal::Bool(b), Ty::I32) => Ok(ConstVal::I32(if b { 1 } else { 0 })),
                    _ => Err(CompileError::at(file, src, expr.span, "unsupported constant cast")),
                }
            }
            ExprKind::Binary { op, left, right } => {
                let l = eval_cexpr(file, src, prefix, left, hint, raw, tables, visiting)?;
                let r = eval_cexpr(file, src, prefix, right, hint, raw, tables, visiting)?;
                match (l, r) {
                    (ConstVal::I32(a), ConstVal::I32(b)) => match op {
                        BinOp::Add => a.checked_add(b).map(ConstVal::I32),
                        BinOp::Sub => a.checked_sub(b).map(ConstVal::I32),
                        BinOp::Mul => a.checked_mul(b).map(ConstVal::I32),
                        BinOp::Div if b != 0 => a.checked_div(b).map(ConstVal::I32),
                        BinOp::Rem if b != 0 => a.checked_rem(b).map(ConstVal::I32),
                        BinOp::BitAnd => Some(ConstVal::I32(a & b)),
                        BinOp::BitOr => Some(ConstVal::I32(a | b)),
                        BinOp::BitXor => Some(ConstVal::I32(a ^ b)),
                        BinOp::Shl if (0..32).contains(&b) => Some(ConstVal::I32(a.wrapping_shl(b as u32))),
                        BinOp::Shr if (0..32).contains(&b) => Some(ConstVal::I32(a.wrapping_shr(b as u32))),
                        BinOp::Eq => Some(ConstVal::Bool(a == b)),
                        BinOp::Ne => Some(ConstVal::Bool(a != b)),
                        BinOp::Lt => Some(ConstVal::Bool(a < b)),
                        BinOp::Le => Some(ConstVal::Bool(a <= b)),
                        BinOp::Gt => Some(ConstVal::Bool(a > b)),
                        BinOp::Ge => Some(ConstVal::Bool(a >= b)),
                        _ => None,
                    }
                    .ok_or_else(|| CompileError::at(file, src, expr.span, "invalid or overflowing `i32` constant operation")),
                    (ConstVal::I64(a), ConstVal::I64(b)) => match op {
                        BinOp::Add => a.checked_add(b).map(ConstVal::I64),
                        BinOp::Sub => a.checked_sub(b).map(ConstVal::I64),
                        BinOp::Mul => a.checked_mul(b).map(ConstVal::I64),
                        BinOp::Div if b != 0 => a.checked_div(b).map(ConstVal::I64),
                        BinOp::Rem if b != 0 => a.checked_rem(b).map(ConstVal::I64),
                        BinOp::BitAnd => Some(ConstVal::I64(a & b)),
                        BinOp::BitOr => Some(ConstVal::I64(a | b)),
                        BinOp::BitXor => Some(ConstVal::I64(a ^ b)),
                        BinOp::Shl if (0..64).contains(&b) => Some(ConstVal::I64(a.wrapping_shl(b as u32))),
                        BinOp::Shr if (0..64).contains(&b) => Some(ConstVal::I64(a.wrapping_shr(b as u32))),
                        BinOp::Eq => Some(ConstVal::Bool(a == b)),
                        BinOp::Ne => Some(ConstVal::Bool(a != b)),
                        BinOp::Lt => Some(ConstVal::Bool(a < b)),
                        BinOp::Le => Some(ConstVal::Bool(a <= b)),
                        BinOp::Gt => Some(ConstVal::Bool(a > b)),
                        BinOp::Ge => Some(ConstVal::Bool(a >= b)),
                        _ => None,
                    }
                    .ok_or_else(|| CompileError::at(file, src, expr.span, "invalid or overflowing `i64` constant operation")),
                    (ConstVal::U32(a), ConstVal::U32(b)) => match op {
                        BinOp::Add => a.checked_add(b).map(ConstVal::U32),
                        BinOp::Sub => a.checked_sub(b).map(ConstVal::U32),
                        BinOp::Mul => a.checked_mul(b).map(ConstVal::U32),
                        BinOp::Div if b != 0 => Some(ConstVal::U32(a / b)),
                        BinOp::Rem if b != 0 => Some(ConstVal::U32(a % b)),
                        BinOp::BitAnd => Some(ConstVal::U32(a & b)),
                        BinOp::BitOr => Some(ConstVal::U32(a | b)),
                        BinOp::BitXor => Some(ConstVal::U32(a ^ b)),
                        BinOp::Shl if b < 32 => Some(ConstVal::U32(a << b)),
                        BinOp::Shr if b < 32 => Some(ConstVal::U32(a >> b)),
                        _ => None,
                    }
                    .ok_or_else(|| CompileError::at(file, src, expr.span, "invalid or overflowing `u32` constant operation")),
                    (ConstVal::U64(a), ConstVal::U64(b)) => match op {
                        BinOp::Add => a.checked_add(b).map(ConstVal::U64),
                        BinOp::Sub => a.checked_sub(b).map(ConstVal::U64),
                        BinOp::Mul => a.checked_mul(b).map(ConstVal::U64),
                        BinOp::Div if b != 0 => Some(ConstVal::U64(a / b)),
                        BinOp::Rem if b != 0 => Some(ConstVal::U64(a % b)),
                        BinOp::BitAnd => Some(ConstVal::U64(a & b)),
                        BinOp::BitOr => Some(ConstVal::U64(a | b)),
                        BinOp::BitXor => Some(ConstVal::U64(a ^ b)),
                        BinOp::Shl if b < 64 => Some(ConstVal::U64(a << b)),
                        BinOp::Shr if b < 64 => Some(ConstVal::U64(a >> b)),
                        _ => None,
                    }
                    .ok_or_else(|| CompileError::at(file, src, expr.span, "invalid or overflowing `u64` constant operation")),
                    (ConstVal::F64(a), ConstVal::F64(b)) => match op {
                        BinOp::Add => Ok(ConstVal::F64(a + b)),
                        BinOp::Sub => Ok(ConstVal::F64(a - b)),
                        BinOp::Mul => Ok(ConstVal::F64(a * b)),
                        BinOp::Div => Ok(ConstVal::F64(a / b)),
                        _ => Err(CompileError::at(file, src, expr.span, "unsupported `f64` constant operation")),
                    },
                    (ConstVal::Bool(a), ConstVal::Bool(b)) => match op {
                        BinOp::And => Ok(ConstVal::Bool(a && b)),
                        BinOp::Or => Ok(ConstVal::Bool(a || b)),
                        BinOp::Eq => Ok(ConstVal::Bool(a == b)),
                        BinOp::Ne => Ok(ConstVal::Bool(a != b)),
                        _ => Err(CompileError::at(file, src, expr.span, "unsupported `bool` constant operation")),
                    },
                    _ => Err(CompileError::at(file, src, expr.span, "mismatched or unsupported constant operand types")),
                }
            }
            _ => Err(CompileError::at(
                file,
                src,
                expr.span,
                "expression is not a compile-time constant",
            )),
        }
    }
    let mut raw: HashMap<String, RawConst<'_>> = HashMap::new();
    collect_raw(file, src, items, &[], &mut raw)?;
    let mut keys: Vec<String> = raw.keys().cloned().collect();
    keys.sort();
    for k in keys {
        let mut visiting = HashSet::new();
        resolve_one(&k, &raw, tables, &mut visiting)?;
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
                let nested_or_wrapped_ref = match &ret {
                    Ty::Ref { inner, .. } if !f.extern_c => ty_contains_ref(inner),
                    _ => ty_contains_ref(&ret),
                };
                if nested_or_wrapped_ref {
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
                        if !c_abi_type(ty, tables) {
                            return Err(CompileError::at(
                                file,
                                src,
                                p.ty.span,
                                format!(
                                    "extern \"C\" parameter `{}` must be `i32`, `i64`, `u32`, `u64`, `f64`, `bool`, or `str`, found `{}`",
                                    p.name,
                                    ty.display()
                                ),
                            ));
                        }
                    }
                    if !c_abi_type(&ret, tables) && ret != Ty::Unit {
                        return Err(CompileError::at(
                            file,
                            src,
                            f.ret.span,
                            format!(
                                "extern \"C\" return type must be `i32`, `i64`, `u32`, `u64`, `f64`, `bool`, `str`, or `()`, found `{}`",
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
                    if s.repr_c && !c_abi_type(&ty, tables) {
                        return Err(CompileError::at(file, src, f.ty.span,
                            "repr(C) fields require C scalars or repr(C) structs"));
                    }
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
                match m.file.as_ref().and_then(|p| std::fs::read_to_string(p).ok().map(|s| (p, s))) {
                    Some((p, msrc)) => {
                        let mfile = p.display().to_string();
                        fill_signatures(&mfile, &msrc, &m.items, &qual, tables)?;
                    }
                    None => fill_signatures(file, src, &m.items, &qual, tables)?,
                }
            }
            Item::Trait(t) => fill_trait(file, src, t, prefix, tables)?,
            Item::Impl(imp) => fill_impl(file, src, imp, prefix, tables)?,
            Item::Const(_) | Item::Use(_) => {}
        }
    }
    Ok(())
}

fn recv_kind_of(param: &crate::ast::Param) -> RecvKind {
    match &param.ty.kind {
        TypeKind::Ref { mutable: true, .. } => RecvKind::MutRef,
        TypeKind::Ref { mutable: false, .. } => RecvKind::Ref,
        _ => RecvKind::Val,
    }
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
    let mut sigs = Vec::with_capacity(t.methods.len());
    for m in &t.methods {
        if sigs.iter().any(|s: &TraitMethodSig| s.name == m.name) {
            return Err(CompileError::at(
                file,
                src,
                m.name_span,
                format!("duplicate method `{}` in trait `{}`", m.name, t.name),
            ));
        }
        if matches!(m.ret.kind, TypeKind::SelfType) {
            return Err(CompileError::at(
                file,
                src,
                m.ret.span,
                "`Self` is not allowed as a trait method return type in this compiler slice",
            ));
        }
        let recv = recv_kind_of(&m.params[0]);
        let mut extra_params = Vec::with_capacity(m.params.len() - 1);
        for p in &m.params[1..] {
            extra_params.push(resolve_type(file, src, prefix, &p.ty.kind, p.ty.span, tables)?);
        }
        let ret = resolve_type(file, src, prefix, &m.ret.kind, m.ret.span, tables)?;
        sigs.push(TraitMethodSig {
            name: m.name.clone(),
            recv,
            extra_params,
            ret,
        });
    }
    tables.traits.get_mut(&k).unwrap().methods = sigs;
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
    let self_kind = ty_to_kind(&for_ty);
    // M68: inherent `impl Type { fn ...; ... }`
    if imp.trait_name.is_empty() {
        let base_qual: Vec<String> = match &for_ty {
            Ty::Struct(q) => q.clone(),
            Ty::Enum { path, .. } => path.clone(),
            _ => {
                let mut q = prefix.to_vec();
                q.push(ty_path_seg(&for_ty));
                q
            }
        };
        for raw_m in &imp.methods {
            let mut method = raw_m.clone();
            subst_self_in_types(&mut method, &self_kind);
            let mut param_tys = Vec::with_capacity(method.params.len());
            let mut param_names = Vec::with_capacity(method.params.len());
            for p in &method.params {
                param_tys.push(resolve_type(file, src, prefix, &p.ty.kind, p.ty.span, tables)?);
                param_names.push(p.name.clone());
            }
            let ret = resolve_type(
                file,
                src,
                prefix,
                &method.ret.kind,
                method.ret.span,
                tables,
            )?;
            let has_self = method.params.first().map(|p| p.name.as_str()) == Some("self");
            if has_self {
                if tables
                    .impls
                    .iter()
                    .any(|e| e.self_ty == for_ty && e.method_name == method.name)
                {
                    return Err(CompileError::at(
                        file,
                        src,
                        method.name_span,
                        format!(
                            "duplicate inherent method `{}` for `{}`",
                            method.name,
                            for_ty.display()
                        ),
                    ));
                }
                let mut path = base_qual.clone();
                path.push("__m".into());
                path.push(method.name.clone());
                tables.impls.push(ImplEntry {
                    trait_qual: Vec::new(),
                    method_name: method.name.clone(),
                    self_ty: for_ty.clone(),
                    params: param_tys,
                    ret,
                    path,
                    is_inherent: true,
                    needs: method.needs.clone(),
                });
            } else {
                let mut path = base_qual.clone();
                path.push(method.name.clone());
                let k = key(&path);
                if tables.fns.contains_key(&k) {
                    return Err(CompileError::at(
                        file,
                        src,
                        method.name_span,
                        format!(
                            "duplicate associated function `{}`",
                            path.join("::")
                        ),
                    ));
                }
                tables.fns.insert(
                    k,
                    FnSig {
                        qual: path,
                        vis_pub: method.vis_pub,
                        params: param_tys,
                        ret,
                        span: method.name_span,
                        extern_c: false,
                        type_params: Vec::new(),
                        bounds: Vec::new(),
                        template: None,
                        param_names,
                        requires: method.requires.clone(),
                        ensures: method.ensures.clone(),
                        const_body: None,
                        needs: method.needs.clone(),
                    },
                );
            }
        }
        return Ok(());
    }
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
    let trait_methods = tinfo.methods.clone();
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
    let mut seen_methods: HashSet<String> = HashSet::new();
    for imp_method in &imp.methods {
        if !seen_methods.insert(imp_method.name.clone()) {
            return Err(CompileError::at(
                file,
                src,
                imp_method.name_span,
                format!("duplicate method `{}` in impl of trait `{}`", imp_method.name, trait_qual.join("::")),
            ));
        }
        let Some(tsig) = trait_methods.iter().find(|m| m.name == imp_method.name) else {
            return Err(CompileError::at(
                file,
                src,
                imp_method.name_span,
                format!(
                    "impl method `{}` is not a member of trait `{}`",
                    imp_method.name,
                    trait_qual.join("::")
                ),
            ));
        };
        let mut method = imp_method.clone();
        subst_self_in_types(&mut method, &self_kind);
        let got_recv = recv_kind_of(&method.params[0]);
        if got_recv != tsig.recv {
            return Err(CompileError::at(
                file,
                src,
                method.params[0].span,
                format!(
                    "impl method `{}` receiver kind does not match trait `{}`",
                    method.name,
                    trait_qual.join("::")
                ),
            ));
        }
        if method.params.len() - 1 != tsig.extra_params.len() {
            return Err(CompileError::at(
                file,
                src,
                method.name_span,
                format!(
                    "impl method `{}` parameter count does not match trait `{}` (expected {}, found {})",
                    method.name,
                    trait_qual.join("::"),
                    tsig.extra_params.len() + 1,
                    method.params.len()
                ),
            ));
        }
        let mut param_tys = Vec::with_capacity(method.params.len());
        param_tys.push(resolve_type(file, src, prefix, &method.params[0].ty.kind, method.params[0].ty.span, tables)?);
        for (p, want_ty) in method.params[1..].iter().zip(tsig.extra_params.iter()) {
            let got_ty = resolve_type(file, src, prefix, &p.ty.kind, p.ty.span, tables)?;
            if got_ty != *want_ty {
                return Err(CompileError::at(
                    file,
                    src,
                    p.ty.span,
                    format!(
                        "impl method `{}` parameter `{}` type `{}` does not match trait `{}` (`{}`)",
                        method.name,
                        p.name,
                        got_ty.display(),
                        trait_qual.join("::"),
                        want_ty.display()
                    ),
                ));
            }
            param_tys.push(got_ty);
        }
        let ret = resolve_type(file, src, prefix, &method.ret.kind, method.ret.span, tables)?;
        if ret != tsig.ret {
            return Err(CompileError::at(
                file,
                src,
                method.ret.span,
                format!(
                    "impl method return type `{}` does not match trait `{}` (`{}`)",
                    ret.display(),
                    trait_qual.join("::"),
                    tsig.ret.display()
                ),
            ));
        }
        let mut path = trait_qual.clone();
        path.push(ty_path_seg(&for_ty));
        path.push(method.name.clone());
        tables.impls.push(ImplEntry {
            trait_qual: trait_qual.clone(),
            method_name: method.name.clone(),
            self_ty: for_ty.clone(),
            params: param_tys,
            ret,
            path,
            is_inherent: false,
            needs: imp_method.needs.clone(),
        });
    }
    for tsig in &trait_methods {
        if !seen_methods.contains(&tsig.name) {
            return Err(CompileError::at(
                file,
                src,
                imp.span,
                format!(
                    "missing method `{}` in impl of trait `{}` for `{}`",
                    tsig.name,
                    trait_qual.join("::"),
                    for_ty.display()
                ),
            ));
        }
    }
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
    if let Some(imp) = lookup_import(prefix, name, tables) {
        if tables.traits.contains_key(&key(imp)) {
            return Ok(imp.clone());
        }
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
        Ty::I64 => "i64".into(),
        Ty::U64 => "u64".into(),
        Ty::U32 => "u32".into(),
        Ty::F64 => "f64".into(),
        Ty::Unit => "unit".into(),
        Ty::Bool => "bool".into(),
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
        Ty::Buf => "buf".into(),
        Ty::Option(t) => format!("Option_{}", ty_path_seg(t)),
        Ty::Vec(t) => format!("Vec_{}", ty_path_seg(t)),
        Ty::Map(k, v) => format!("Map_{}_{}", ty_path_seg(k), ty_path_seg(v)),
        Ty::Secret(t) => format!("Secret_{}", ty_path_seg(t)),
        Ty::Channel(t) => format!("Channel_{}", ty_path_seg(t)),
        Ty::OwnedStr => "String".into(),
        Ty::Arena => "Arena".into(),
        Ty::HttpPath => "HttpPath".into(),
        Ty::HttpHeader => "HttpHeader".into(),
        Ty::Vec4i32 => "vec4i32".into(),
        Ty::Vec4f64 => "vec4f64".into(),
        Ty::Tuple(elems) => {
            let inner = elems.iter().map(ty_path_seg).collect::<Vec<_>>().join("_");
            format!("tup_{}_{}", elems.len(), inner)
        }
        Ty::Fn { params, ret } => {
            if params.is_empty() {
                format!("fn_r_{}", ty_path_seg(ret))
            } else {
                let ps = params.iter().map(ty_path_seg).collect::<Vec<_>>().join("_");
                format!("fn_{ps}_r_{}", ty_path_seg(ret))
            }
        }
        Ty::Result { ok, err } => format!("Result_{}_{}", ty_path_seg(ok), ty_path_seg(err)),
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
        TypeKind::I64 => Ok(Ty::I64),
        TypeKind::U64 => Ok(Ty::U64),
        TypeKind::U32 => Ok(Ty::U32),
        TypeKind::F64 => Ok(Ty::F64),
        TypeKind::Unit => Ok(Ty::Unit),
        TypeKind::Tuple(elems) => {
            if elems.len() < 2 || elems.len() > 8 {
                return Err(CompileError::at(
                    file,
                    src,
                    span,
                    format!("tuples support 2..=8 elements, found {}", elems.len()),
                ));
            }
            let mut out = Vec::with_capacity(elems.len());
            for e in elems {
                let et = resolve_type(file, src, prefix, e, span, tables)?;
                if ty_contains_ref(&et) {
                    return Err(CompileError::at(
                        file,
                        src,
                        span,
                        "tuples containing references are not supported",
                    ));
                }
                if ty_contains_slice(&et, tables, &mut HashSet::new()) {
                    return Err(CompileError::at(
                        file,
                        src,
                        span,
                        "tuples containing slices are not supported",
                    ));
                }
                out.push(et);
            }
            Ok(Ty::Tuple(out))
        }
        TypeKind::Fn { params, ret } => {
            let mut ps = Vec::with_capacity(params.len());
            for p in params {
                ps.push(resolve_type(file, src, prefix, p, span, tables)?);
            }
            let r = resolve_type(file, src, prefix, ret, span, tables)?;
            Ok(Ty::Fn {
                params: ps,
                ret: Box::new(r),
            })
        }
        TypeKind::Infer => Err(CompileError::at(
            file,
            src,
            span,
            "type placeholder `_` is only allowed on `let` bindings",
        )),
        TypeKind::Bool => Ok(Ty::Bool),
        TypeKind::Str => Ok(Ty::Str),
        TypeKind::Buf => Ok(Ty::Buf),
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
            if path.segments.len() == 1 && path.segments[0] == "String" {
                return Ok(Ty::OwnedStr);
            }
            if path.segments == ["HttpPath"] { return Ok(Ty::HttpPath); }
            if path.segments == ["HttpHeader"] { return Ok(Ty::HttpHeader); }
            if path.segments.len() == 1 && path.segments[0] == "Arena" {
                return Ok(Ty::Arena);
            }
            if path.segments.len() == 1 && path.segments[0] == "vec4i32" {
                return Ok(Ty::Vec4i32);
            }
            if path.segments.len() == 1 && path.segments[0] == "vec4f64" {
                return Ok(Ty::Vec4f64);
            }
            if path.segments.len() == 1 && path.segments[0] == "Option" {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    "missing type argument for `Option`; expected `Option<T>`",
                ));
            }
            if path.segments.len() == 1 && path.segments[0] == "Vec" {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    "missing type argument for `Vec`; expected `Vec<T>`",
                ));
            }
            if path.segments.len() == 1 && path.segments[0] == "Map" {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    "missing type arguments for `Map`; expected `Map<K, V>`",
                ));
            }
            if path.segments.len() == 1 && path.segments[0] == "Result" {
                return Err(CompileError::at(
                    file,
                    src,
                    path.span,
                    "missing type argument for `Result`; expected `Result<T, E>`",
                ));
            }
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
            if path.segments.len() == 1 {
                let name = path.segments[0].as_str();
                if matches!(name, "i32" | "i64" | "u64" | "u32" | "bool" | "str" | "Buf") {
                    return Err(CompileError::at(
                        file,
                        src,
                        path.span,
                        format!("type `{name}` takes 0 type argument(s)"),
                    ));
                }
                if name == "Vec" {
                    if args.len() != 1 {
                        return Err(CompileError::at(
                            file,
                            src,
                            path.span,
                            format!(
                                "type `Vec` takes 1 type argument(s), but {} were given",
                                args.len()
                            ),
                        ));
                    }
                    let inner = resolve_type(file, src, prefix, &args[0], span, tables)?;
                    if ty_contains_ref(&inner) {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            "`Vec` of references is not supported",
                        ));
                    }
                    return Ok(Ty::Vec(Box::new(inner)));
                }
                if name == "Map" {
                    if args.len() != 2 {
                        return Err(CompileError::at(
                            file,
                            src,
                            path.span,
                            format!(
                                "type `Map` takes 2 type argument(s), but {} were given",
                                args.len()
                            ),
                        ));
                    }
                    let k = resolve_type(file, src, prefix, &args[0], span, tables)?;
                    let v = resolve_type(file, src, prefix, &args[1], span, tables)?;
                    if !matches!(k, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::Str) {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            format!(
                                "`Map` key type must be `i32`, `i64`, `u32`, `u64`, or `str`, found `{}`",
                                k.display()
                            ),
                        ));
                    }
                    if ty_contains_ref(&v) {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            "`Map` value type cannot contain references",
                        ));
                    }
                    return Ok(Ty::Map(Box::new(k), Box::new(v)));
                }
                if name == "Secret" {
                    if args.len() != 1 {
                        return Err(CompileError::at(
                            file,
                            src,
                            path.span,
                            format!(
                                "type `Secret` takes 1 type argument(s), but {} were given",
                                args.len()
                            ),
                        ));
                    }
                    let inner = resolve_type(file, src, prefix, &args[0], span, tables)?;
                    let ok = match &inner {
                        Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::Bool | Ty::Str | Ty::OwnedStr | Ty::Buf => true,
                        Ty::Array { elem, .. } => matches!(elem.as_ref(), Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::Bool),
                        _ => false,
                    };
                    if !ok {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            format!(
                                "`Secret<{}>` is not supported; allowed inner types are `i32`, `i64`, `u32`, `u64`, `bool`, `str`, `String`, `Buf`, and scalar fixed arrays",
                                inner.display()
                            ),
                        ));
                    }
                    return Ok(Ty::Secret(Box::new(inner)));
                }
                if name == "Channel" {
                    if args.len() != 1 {
                        return Err(CompileError::at(
                            file,
                            src,
                            path.span,
                            format!(
                                "type `Channel` takes 1 type argument(s), but {} were given",
                                args.len()
                            ),
                        ));
                    }
                    let inner = resolve_type(file, src, prefix, &args[0], span, tables)?;
                    if !ty_is_copy(&inner, tables)
                        || ty_contains_ref(&inner)
                        || ty_contains_fn(&inner, tables, &mut HashSet::new())
                        || ty_contains_slice(&inner, tables, &mut HashSet::new())
                    {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            format!(
                                "`Channel<{}>` requires a `Copy` non-reference, non-closure element type",
                                inner.display()
                            ),
                        ));
                    }
                    return Ok(Ty::Channel(Box::new(inner)));
                }
                if name == "Option" {
                    if args.len() != 1 {
                        return Err(CompileError::at(
                            file,
                            src,
                            path.span,
                            format!(
                                "type `Option` takes 1 type argument(s), but {} were given",
                                args.len()
                            ),
                        ));
                    }
                    let inner = resolve_type(file, src, prefix, &args[0], span, tables)?;
                    if ty_contains_ref(&inner) || matches!(inner, Ty::Slice { .. }) {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            format!("`Option<{}>` is not supported (references and slices cannot be stored in `Option`)", inner.display()),
                        ));
                    }
                    return Ok(Ty::Option(Box::new(inner)));
                }
                if name == "Result" {
                    if args.len() != 2 {
                        return Err(CompileError::at(
                            file,
                            src,
                            path.span,
                            format!(
                                "type `Result` takes 2 type argument(s), but {} were given",
                                args.len()
                            ),
                        ));
                    }
                    let ok = resolve_type(file, src, prefix, &args[0], span, tables)?;
                    let err = resolve_type(file, src, prefix, &args[1], span, tables)?;
                    if ty_contains_ref(&ok) || matches!(ok, Ty::Slice { .. }) {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            format!("`Result<{}, {}>` is not supported (references and slices cannot be stored in `Result`)", ok.display(), err.display()),
                        ));
                    }
                    if ty_contains_ref(&err) || matches!(err, Ty::Slice { .. }) {
                        return Err(CompileError::at(
                            file,
                            src,
                            span,
                            format!("`Result<{}, {}>` is not supported (references and slices cannot be stored in `Result`)", ok.display(), err.display()),
                        ));
                    }
                    return Ok(Ty::Result {
                        ok: Box::new(ok),
                        err: Box::new(err),
                    });
                }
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
        if let Some(imp) = lookup_import(prefix, &path.segments[0], tables) {
            let ik = key(imp);
            if tables.structs.contains_key(&ik) || tables.enums.contains_key(&ik) {
                return Ok(imp.clone());
            }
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
        TypeKind::Fn { params, ret } => TypeKind::Fn {
            params: params.iter().map(|p| subst_kind(p, map)).collect(),
            ret: Box::new(subst_kind(ret, map)),
        },
        TypeKind::I32 => TypeKind::I32,
        TypeKind::I64 => TypeKind::I64,
        TypeKind::U64 => TypeKind::U64,
        TypeKind::U32 => TypeKind::U32,
        TypeKind::F64 => TypeKind::F64,
        TypeKind::Unit => TypeKind::Unit,
        TypeKind::Tuple(elems) => {
            TypeKind::Tuple(elems.iter().map(|e| subst_kind(e, map)).collect())
        }
        TypeKind::Infer => TypeKind::Infer,
        TypeKind::Bool => TypeKind::Bool,
        TypeKind::Str => TypeKind::Str,
        TypeKind::Buf => TypeKind::Buf,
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
            Stmt::LetTuple { ty, value, .. } => {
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
            Stmt::For {
                start,
                end,
                body,
                ..
            } => {
                subst_expr(start, map);
                subst_expr(end, map);
                subst_stmts(body, map);
            }
            Stmt::ForEach { iter, body, .. } => {
                subst_expr(iter, map);
                subst_stmts(body, map);
            }
            Stmt::Defer { body, .. } => subst_stmts(body, map),
            Stmt::Break(_) | Stmt::Continue(_) => {}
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
        | ExprKind::LogicalNot(inner)
        | ExprKind::Borrow { inner, .. }
        | ExprKind::Deref { inner }
        | ExprKind::Try(inner)
        | ExprKind::Return(inner) => subst_expr(inner, map),
        ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
            subst_stmts(stmts, map);
            if let Some(t) = tail {
                subst_expr(t, map);
            }
        }
        ExprKind::If {
            cond,
            then_expr,
            else_expr,
        } => {
            subst_expr(cond, map);
            subst_expr(then_expr, map);
            subst_expr(else_expr, map);
        }
        ExprKind::Cast { expr: inner, ty } => {
            subst_expr(inner, map);
            subst_typeref(ty, map);
        }
        ExprKind::Binary { left, right, .. } => {
            subst_expr(left, map);
            subst_expr(right, map);
        }
        ExprKind::Call {
            path,
            args,
            type_args,
            ..
        } => {
            if path.segments.first().map(|s| s.as_str()) == Some("Self") {
                if let Some(TypeKind::Named(np)) = map.get("Self") {
                    let mut segs = np.segments.clone();
                    segs.extend_from_slice(&path.segments[1..]);
                    path.segments = segs;
                }
            }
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
        ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } => subst_expr(base, map),
        ExprKind::Index { base, index } => {
            subst_expr(base, map);
            subst_expr(index, map);
        }
        ExprKind::StructLit {
            path,
            fields,
            type_args,
            ..
        } => {
            if path.segments.len() == 1 && path.segments[0] == "Self" {
                if let Some(TypeKind::Named(np)) = map.get("Self") {
                    path.segments = np.segments.clone();
                }
            }
            for f in fields {
                subst_expr(&mut f.value, map);
            }
            for t in type_args {
                subst_typeref(t, map);
            }
        }
        ExprKind::ArrayRepeat { elem, .. } => subst_expr(elem, map),
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => {
            for e in elems {
                subst_expr(e, map);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            subst_expr(scrutinee, map);
            for a in arms {
                if let Some(g) = &mut a.guard {
                    subst_expr(g, map);
                }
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
        ExprKind::Closure {
            params,
            ret,
            body,
            ..
        } => {
            for p in params {
                if let Some(t) = &mut p.ty {
                    subst_typeref(t, map);
                }
            }
            if let Some(r) = ret {
                subst_typeref(r, map);
            }
            subst_expr(body, map);
        }
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Unit | ExprKind::Str(_) | ExprKind::Name(_) | ExprKind::Spawn { .. } => {}
    }
}

fn ty_to_kind(ty: &Ty) -> TypeKind {
    match ty {
        Ty::I32 => TypeKind::I32,
        Ty::I64 => TypeKind::I64,
        Ty::U64 => TypeKind::U64,
        Ty::U32 => TypeKind::U32,
        Ty::F64 => TypeKind::F64,
        Ty::Bool => TypeKind::Bool,
        Ty::Str => TypeKind::Str,
        Ty::Buf => TypeKind::Buf,
        Ty::OwnedStr => TypeKind::Named(Path {
            segments: vec!["String".into()],
            span: Span::point(0),
        }),
        Ty::Arena => TypeKind::Named(Path {
            segments: vec!["Arena".into()],
            span: Span::point(0),
        }),
        Ty::HttpPath | Ty::HttpHeader => TypeKind::Named(Path {
            segments: vec![ty.display()],
            span: Span::point(0),
        }),
        Ty::Vec4i32 => TypeKind::Named(Path {
            segments: vec!["vec4i32".into()],
            span: Span::point(0),
        }),
        Ty::Vec4f64 => TypeKind::Named(Path {
            segments: vec!["vec4f64".into()],
            span: Span::point(0),
        }),
        Ty::Unit => TypeKind::Unit,
        Ty::Tuple(elems) => TypeKind::Tuple(elems.iter().map(ty_to_kind).collect()),
        Ty::Fn { params, ret } => TypeKind::Fn {
            params: params.iter().map(ty_to_kind).collect(),
            ret: Box::new(ty_to_kind(ret)),
        },
        Ty::Option(inner) => TypeKind::App {
            path: Path {
                segments: vec!["Option".into()],
                span: Span::point(0),
            },
            args: vec![ty_to_kind(inner)],
        },
        Ty::Vec(inner) => TypeKind::App {
            path: Path {
                segments: vec!["Vec".into()],
                span: Span::point(0),
            },
            args: vec![ty_to_kind(inner)],
        },
        Ty::Map(k, v) => TypeKind::App {
            path: Path {
                segments: vec!["Map".into()],
                span: Span::point(0),
            },
            args: vec![ty_to_kind(k), ty_to_kind(v)],
        },
        Ty::Secret(inner) => TypeKind::App {
            path: Path {
                segments: vec!["Secret".into()],
                span: Span::point(0),
            },
            args: vec![ty_to_kind(inner)],
        },
        Ty::Channel(inner) => TypeKind::App {
            path: Path {
                segments: vec!["Channel".into()],
                span: Span::point(0),
            },
            args: vec![ty_to_kind(inner)],
        },
        Ty::Result { ok, err } => TypeKind::App {
            path: Path {
                segments: vec!["Result".into()],
                span: Span::point(0),
            },
            args: vec![ty_to_kind(ok), ty_to_kind(err)],
        },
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
            Item::Const(_) | Item::Use(_) => {}
            Item::Mod(m) => {
                let mut child = prefix.to_vec();
                child.push(m.name.clone());
                // A file module's item spans are offsets into that module's
                // source, not the crate root. Read the same file here so
                // diagnostics inside it point at the right file and line.
                match m.file.as_ref().and_then(|p| std::fs::read_to_string(p).ok().map(|s| (p, s))) {
                    Some((p, msrc)) => {
                        let mfile = p.display().to_string();
                        check_items(&mfile, &msrc, &mut m.items, &child, tables)?;
                    }
                    None => check_items(file, src, &mut m.items, &child, tables)?,
                }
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
    let base_qual: Vec<String> = match &for_ty {
        Ty::Struct(q) => q.clone(),
        Ty::Enum { path, .. } => path.clone(),
        _ => {
            let mut q = prefix.to_vec();
            q.push(ty_path_seg(&for_ty));
            q
        }
    };
    for method in &mut imp.methods {
        subst_self_in_types(method, &self_kind);
        check_fn(file, src, method, prefix, tables)?;
        let has_self = method.params.first().map(|p| p.name.as_str()) == Some("self");
        let path = if !imp.trait_name.is_empty() || has_self {
            tables
                .impls
                .iter()
                .find(|e| e.self_ty == for_ty && e.method_name == method.name)
                .expect("impl registered in fill_signatures")
                .path
                .clone()
        } else {
            let mut p = base_qual.clone();
            p.push(method.name.clone());
            p
        };
        tables.impl_methods.borrow_mut().push(MonoFn {
            path,
            inst: Vec::new(),
            func: method.clone(),
        });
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
    if !s.type_params.is_empty() {
        return Ok(());
    }
    for f in &mut s.fields {
        let fty = resolve_type(file, src, prefix, &f.ty.kind, f.ty.span, tables)?;
        if s.is_copy && !ty_is_copy(&fty, tables) {
            return Err(CompileError::at(
                file,
                src,
                f.ty.span,
                format!(
                    "`copy struct {}` field `{}` has non-Copy type `{}`",
                    s.name,
                    f.name,
                    fty.display()
                ),
            ));
        }
        f.ty.resolved = Some(fty);
    }
    Ok(())
}

fn payload_type_ok(ty: &Ty) -> bool {
    matches!(ty, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::Bool | Ty::Struct(_))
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
                "enum variant payload must be `i32`, `i64`, `u64`, `u32`, or a named struct, found `{}`",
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
                    if !ty_is_copy(&ty, tables) {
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
                    if !ty_is_copy(&ty, tables) {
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
        allow_reborrow: false,
        fn_ret: Ty::I32,
        unsafe_depth: 0,
        closure_frames: Vec::new(),
        capturing_fn_vars: HashSet::new(),
        next_closure_id: NEXT_CLOSURE_ID.with(|c| {
            let v = c.get();
            v
        }),
        caller_name: f.name.clone(),
        caller_caps: f.needs.clone(),
        caller_needs_span: f.needs_span,
        caller_needs_empty: f.needs.as_ref().is_some_and(|v| v.is_empty()),
        ret_ref_source: None,
        local_checked_fn_vars: HashSet::new(),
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
        if matches!(ty, Ty::Fn { .. }) {
            // Sound v1 escape rule: a function parameter of fn type may hold a
            // capturing closure from the caller, so prevent it from escaping.
            cx.capturing_fn_vars.insert(id);
        }
        // An array parameter is a by-value local copy; a slice parameter
        // points at the caller's storage (non-local).
        let slice_depth = if matches!(ty, Ty::Array { .. }) { Some(0) } else { None };
        cx.scopes[0].insert(
            p.name.clone(),
            Var {
                id,
                mutable: p.mutable,
                ty,
                moved: false,
                moved_fields: HashSet::new(),
                scope_depth: 0,
                ref_lifetime,
                slice_depth,
                decl_span: Some(p.span),
                is_param: true,
            },
        );
    }
    let ret = f.ret.resolved.clone().unwrap();
    if let Ty::Ref { mutable: ret_mut, .. } = &ret {
        let ref_params: Vec<(u32, String, bool)> = f
            .params
            .iter()
            .filter_map(|p| {
                let v = cx.scopes[0].get(&p.name)?;
                match v.ty {
                    Ty::Ref { mutable, .. } => Some((v.id, p.name.clone(), mutable)),
                    _ => None,
                }
            })
            .collect();
        let src_info = if f.params.first().is_some_and(|p| p.name == "self") {
            let sv = cx.scopes[0].get("self").unwrap();
            match sv.ty {
                Ty::Ref { mutable, .. } => (sv.id, "self".to_string(), mutable),
                _ => {
                    return Err(CompileError::at(
                        file,
                        src,
                        f.ret.span,
                        format!(
                            "method `{}` returning reference `{}` must borrow `&self` or `&mut self`",
                            f.name,
                            ret.display()
                        ),
                    ));
                }
            }
        } else if ref_params.is_empty() {
            return Err(CompileError::at(
                file,
                src,
                f.ret.span,
                format!(
                    "cannot return reference `{}`: function `{}` has no reference parameter to borrow from",
                    ret.display(),
                    f.name
                ),
            ));
        } else if ref_params.len() > 1 {
            return Err(CompileError::at(
                file,
                src,
                f.ret.span,
                format!(
                    "cannot return reference `{}`: ambiguous lifetime across multiple reference parameters in `{}`",
                    ret.display(),
                    f.name
                ),
            ));
        } else {
            ref_params[0].clone()
        };
        if *ret_mut && !src_info.2 {
            return Err(CompileError::at(
                file,
                src,
                f.ret.span,
                format!(
                    "cannot return mutable reference `{}` from shared reference parameter `{}`",
                    ret.display(),
                    src_info.1
                ),
            ));
        }
        cx.ret_ref_source = Some(src_info);
    }
    if let Some(req) = &mut f.requires {
        // M57: contract conditions keep the default literal typing (a literal
        // is i32/i64); comparing a `u64` value with a literal types the
        // literal from the compared value, and the condition itself must be
        // an `i32` boolean.
        let info = cx.check_expr(req, None, Access::Read)?;
        if !matches!(info.ty, Ty::I32 | Ty::Bool) {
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
                slice_depth: None,
                decl_span: None,
                is_param: false,
            },
        );
        let info = cx.check_expr(ens, None, Access::Read)?;
        cx.scopes[0].remove("result");
        if !matches!(info.ty, Ty::I32 | Ty::Bool) {
            return Err(cx.error(
                ens.span,
                format!(
                    "`ensures` must be an `i32` condition, found `{}`",
                    info.ty.display()
                ),
            ));
        }
    }
    cx.fn_ret = ret.clone();
    cx.check_stmts(&mut f.body, &ret)?;
    if ret != Ty::Unit && !stmts_always_return(&f.body) {
        return Err(CompileError::at(
            file,
            src,
            f.name_span,
            format!("function `{}` may finish without `return`", f.name),
        ));
    }
    Ok(())
}

fn stmts_always_diverge(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Return { .. } | Stmt::Break(_) | Stmt::Continue(_) => true,
        Stmt::If { then_body, else_body: Some(else_body), .. } => {
            stmts_always_diverge(then_body) && stmts_always_diverge(else_body)
        }
        _ => false,
    })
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
        | Stmt::LetTuple { .. }
        | Stmt::Assign { .. }
        | Stmt::While { .. }
        | Stmt::For { .. }
        | Stmt::ForEach { .. }
        | Stmt::Defer { .. }
        | Stmt::Break(_)
        | Stmt::Continue(_)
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

    fn check_callee_caps(
        &self,
        span: Span,
        callee: &str,
        callee_needs: Option<&[Capability]>,
    ) -> Result<(), CompileError> {
        let Some(allowed) = &self.caller_caps else {
            return Ok(());
        };
        match callee_needs {
            None => Err(self
                .error(
                    span,
                    format!(
                        "cannot call unannotated function `{callee}` from capability-checked function `{}`; add `needs(...)` to `{callee}`",
                        self.caller_name
                    ),
                )
                .with_hint(format!("add `needs(...)` to `{callee}`"))),
            Some(required) => {
                for cap in required {
                    if !allowed.contains(cap) {
                        let cn = cap.as_str();
                        let mut err = self
                            .error(
                                span,
                                format!(
                                    "capability `{cn}` required by `{callee}` is not declared on `{}`; add `{cn}` to `needs(...)`",
                                    self.caller_name
                                ),
                            )
                            .with_hint(format!(
                                "add `{cn}` to `needs(...)` on `{}`",
                                self.caller_name
                            ));
                        if let Some(ns) = self.caller_needs_span {
                            let (fs, fe, rep) = if self.caller_needs_empty {
                                (ns.start, ns.end, cn.to_string())
                            } else {
                                (ns.end, ns.end, format!(", {cn}"))
                            };
                            err = err.with_fix(crate::diag::Fix {
                                label: format!("add `{cn}` to `needs(...)`"),
                                start: fs,
                                end: fe,
                                replacement: rep,
                            });
                        }
                        return Err(err);
                    }
                }
                Ok(())
            }
        }
    }

    fn check_pipeline_cb(
        &mut self,
        arg: &mut Expr,
        param_tys: &[Ty],
        ret_hint: Option<&Ty>,
        label: &str,
    ) -> Result<Ty, CompileError> {
        // Fill unannotated closure params contextually so `v.map(|x| x * 2)` and
        // `v.fold(0, |acc, x| acc + x)` infer param AND return types cleanly.
        if let ExprKind::Closure { params, .. } = &mut arg.kind {
            if params.len() != param_tys.len() {
                return Err(self.error(
                    arg.span,
                    format!(
                        "`{label}` closure expects {} parameter(s), found {}",
                        param_tys.len(),
                        params.len()
                    ),
                ));
            }
            for (p, pty) in params.iter_mut().zip(param_tys.iter()) {
                if p.ty.is_none() {
                    p.ty = Some(TypeRef {
                        kind: ty_to_kind(pty),
                        span: p.name_span,
                        resolved: Some(pty.clone()),
                    });
                }
            }
            let info = self.check_expr(arg, None, Access::Value)?;
            if let Ty::Fn { params: got_ps, ret } = info.ty.clone() {
                for (w, g) in param_tys.iter().zip(got_ps.iter()) {
                    if !assignable(w, g) {
                        return Err(self.error(
                            arg.span,
                            format!(
                                "`{label}` closure parameter expected `{}`, found `{}`",
                                w.display(),
                                g.display()
                            ),
                        ));
                    }
                }
                if let Some(rh) = ret_hint {
                    if !assignable(rh, &ret) {
                        return Err(self.error(
                            arg.span,
                            format!(
                                "`{label}` closure expected return type `{}`, found `{}`",
                                rh.display(),
                                ret.display()
                            ),
                        ));
                    }
                }
                return Ok(info.ty);
            }
        }
        let info = self.check_expr(arg, None, Access::Value)?;
        let Ty::Fn { params: got_ps, ret } = info.ty.clone() else {
            return Err(self.error(
                arg.span,
                format!("`{label}` expects a closure or function value, found `{}`", info.ty.display()),
            ));
        };
        if got_ps.len() != param_tys.len() {
            return Err(self.error(
                arg.span,
                format!(
                    "`{label}` callback expects {} parameter(s), found {}",
                    param_tys.len(),
                    got_ps.len()
                ),
            ));
        }
        for (w, g) in param_tys.iter().zip(got_ps.iter()) {
            if !assignable(w, g) {
                return Err(self.error(
                    arg.span,
                    format!("`{label}` callback parameter expected `{}`, found `{}`", w.display(), g.display()),
                ));
            }
        }
        if self.caller_caps.is_some() {
            if let ExprKind::Name(n) = &arg.kind {
                if let Some(v) = self.lookup(n) {
                    if !self.local_checked_fn_vars.contains(&v.id) {
                        self.check_callee_caps(arg.span, n, None)?;
                    }
                }
            } else {
                self.check_callee_caps(arg.span, label, None)?;
            }
        }
        if let Some(rh) = ret_hint {
            if !assignable(rh, &ret) {
                return Err(self.error(
                    arg.span,
                    format!("`{label}` callback expected return type `{}`, found `{}`", rh.display(), ret.display()),
                ));
            }
        }
        Ok(info.ty)
    }

    fn error(&self, span: Span, message: impl Into<String>) -> CompileError {
        CompileError::at(self.file, self.src, span, message)
    }

    /// Type of a non-negative integer literal in the given expected-type
    /// context. Literals that fit `i32` default to `i32`; larger literals up
    /// to `i64::MAX` are `i64`; literals above `i64::MAX` (up to `u64::MAX`)
    /// are only valid as `u64`; `i64::MIN` (stored negative for
    /// `-9223372036854775808`) is only valid as `i64`. An expected `u64`
    /// context types any literal in `0..=u64::MAX` as `u64` (M57).
    fn int_literal_ty(
        &self,
        n: i128,
        expected: Option<&Ty>,
        span: Span,
    ) -> Result<Ty, CompileError> {
        if n < 0 {
            if matches!(expected, Some(Ty::U32)) {
                return Err(self.error(
                    span,
                    "cannot negate a `u32` value: unsigned `u32` has no negation",
                ));
            }
            // Only `i64::MIN`, folded by the parser from `-9223372036854775808`.
            if n == i128::from(i64::MIN) {
                return match expected {
                    Some(Ty::I32) => Err(self.error(
                        span,
                        format!("integer literal `{n}` does not fit in `i32`"),
                    )),
                    _ => Ok(Ty::I64),
                };
            }
            return Err(self.error(span, format!("integer literal `{n}` out of range")));
        }
        match expected {
            Some(Ty::I64) => {
                // M55: `9223372036854775808` in an `i64` context is rejected
                // here ("does not fit in `i64`"); only `u64` takes larger.
                if !fits_i64(n) {
                    return Err(self.error(
                        span,
                        format!("integer literal `{n}` does not fit in `i64`"),
                    ));
                }
                Ok(Ty::I64)
            }
            Some(Ty::I32) => {
                if !fits_i32(n) {
                    return Err(self.error(
                        span,
                        format!("integer literal `{n}` does not fit in `i32`"),
                    ));
                }
                Ok(Ty::I32)
            }
            Some(Ty::U64) => {
                if !fits_u64(n) {
                    return Err(self.error(
                        span,
                        format!("integer literal `{n}` does not fit in `u64`"),
                    ));
                }
                Ok(Ty::U64)
            }
            Some(Ty::U32) => {
                if !fits_u32(n) {
                    return Err(self.error(
                        span,
                        format!("integer literal `{n}` does not fit in `u32`"),
                    ));
                }
                Ok(Ty::U32)
            }
            _ => {
                // Without an expected type a literal is `i32` when it fits and
                // `i64` otherwise (M55). Literals above `i64::MAX` are `i64`
                // here so a bare one is rejected as "does not fit in `i64`";
                // only an expected `u64` types them as `u64`.
                if fits_i32(n) {
                    Ok(Ty::I32)
                } else {
                    Ok(Ty::I64)
                }
            }
        }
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
        self.is_borrowed_field(id, None)
    }

    fn is_borrowed_field(&self, id: u32, field: Option<&str>) -> bool {
        self.loans.iter().any(|l| {
            (l.target == id && fields_overlap(l.field.as_deref(), field))
                || l.place.as_ref().map_or(false, |p| {
                    p.var_id == id && fields_overlap(p.field.as_deref(), field)
                })
        })
    }

    fn is_mutably_borrowed(&self, id: u32) -> bool {
        self.is_mutably_borrowed_field(id, None)
    }

    fn is_mutably_borrowed_field(&self, id: u32, field: Option<&str>) -> bool {
        self.loans.iter().any(|l| {
            l.mutable
                && ((l.target == id && fields_overlap(l.field.as_deref(), field))
                    || l.place.as_ref().map_or(false, |p| {
                        p.var_id == id && fields_overlap(p.field.as_deref(), field)
                    }))
        })
    }

    /// An implicit reborrow holds a `&mut T` binding alive for as long as the
    /// loan exists; moving that binding away (e.g. inside a loop body) would
    /// leave a dangling pointer behind it.
    fn is_reborrow_lender(&self, id: u32) -> bool {
        self.loans.iter().any(|l| {
            l.holder.is_none() && l.place.as_ref().map_or(false, |p| p.var_id == id)
        })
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

    fn expr_is_capturing(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Closure { captures, .. } => !captures.is_empty(),
            ExprKind::Name(n) => self
                .lookup(n)
                .map(|v| self.capturing_fn_vars.contains(&v.id))
                .unwrap_or(false),
            ExprKind::If {
                then_expr,
                else_expr,
                ..
            } => self.expr_is_capturing(then_expr) || self.expr_is_capturing(else_expr),
            ExprKind::Match { arms, .. } => arms.iter().any(|a| self.expr_is_capturing(&a.body)),
            ExprKind::Block { tail: Some(t), .. } => self.expr_is_capturing(t),
            _ => false,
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
        if ty_is_copy(ty, self.tables) {
            return Ok(());
        }
        // Implicit reborrow: a `&mut T` binding that is already handed out is
        // passed on (a new loan held by the callee for the call's temporary
        // level) without marking the binding moved. Overlapping aliases are
        // still rejected by the loan rules; explicit `&mut r` of such a
        // binding remains an error (`reborrows are not in this slice`).
        if place.field.is_none()
            && matches!(ty, Ty::Ref { mutable: true, .. })
            && (self.allow_reborrow || self.is_reborrow_lender(place.var_id))
        {
            self.loans.push(Loan {
                target: place.var_id,
                holder: None,
                level: self.temp_level,
                mutable: false,
                field: None,
                place: Some(place.clone()),
            });
            return Ok(());
        }
        if self.is_reborrow_lender(place.var_id) {
            return Err(self.error(
                span,
                format!(
                    "cannot move `{}` while it is reborrowed by a call",
                    place.name
                ),
            ));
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
        if self.is_borrowed_field(place.var_id, place.field.as_deref()) {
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
            // A binding that takes ownership of the pointer ends any implicit
            // reborrow session on the lending binding: handing the pointer
            // over again is a real move, not another reborrow.
            self.loans.retain(|l| l.holder.is_some() || l.place.is_none());
            self.loans.push(Loan {
                target: place.var_id,
                holder: Some(holder),
                level: 0,
                mutable: matches!(info.ty, Ty::Ref { mutable: true, .. }),
                field: place.field.clone(),
                place: Some(place.clone()),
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
                    l.level = 0;
                    l.place = None;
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

    fn mut_fix(&self, name: &str, decl_span: Option<Span>, is_param: bool) -> Option<crate::diag::Fix> {
        let sp = decl_span?;
        let label = if is_param {
            format!("make parameter `{name}` mutable")
        } else {
            format!("make `{name}` mutable")
        };
        Some(crate::diag::Fix {
            label,
            start: sp.start,
            end: sp.start,
            replacement: "mut ".into(),
        })
    }

    fn var_rooted_at(&self, id: u32, src_id: u32) -> bool {
        let mut stack = vec![id];
        let mut visited = HashSet::new();
        let mut saw_root = false;
        while let Some(cur) = stack.pop() {
            if !visited.insert(cur) {
                continue;
            }
            if cur == src_id {
                saw_root = true;
                continue;
            }
            let holders: Vec<u32> = self
                .loans
                .iter()
                .filter(|l| l.holder == Some(cur))
                .map(|l| l.target)
                .collect();
            if holders.is_empty() {
                return false;
            }
            for t in holders {
                stack.push(t);
            }
        }
        saw_root
    }

    fn ref_origin_matches(&self, info: &ExprInfo, src_id: u32) -> bool {
        if let Some(place) = &info.borrowed {
            return place.var_id == src_id || self.var_rooted_at(place.var_id, src_id);
        }
        if let Some(from) = info.ref_from {
            return from == src_id || self.var_rooted_at(from, src_id);
        }
        false
    }

    fn check_assign_target(&mut self, target: &mut Expr) -> Result<Ty, CompileError> {
        match &mut target.kind {
            ExprKind::Name(name) => {
                let var = self.lookup(name).ok_or_else(|| {
                    if lookup_const(self.prefix, std::slice::from_ref(name), self.tables).is_some() {
                        self.error(target.span, format!("cannot assign to constant `{name}`"))
                    } else {
                        self.error(target.span, format!("undefined variable `{name}`"))
                    }
                })?;
                if !var.mutable {
                    let mut err = self
                        .error(
                            target.span,
                            format!("cannot assign to immutable variable `{name}`; use `let mut`"),
                        )
                        .with_hint(format!("declare `{name}` as `let mut {name}` (or `mut {name}` if it is a parameter)"));
                    if let Some(fix) = self.mut_fix(name, var.decl_span, var.is_param) {
                        err = err.with_fix(fix);
                    }
                    return Err(err);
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
            ExprKind::Deref { inner } => {
                let info = self.check_expr(inner, None, Access::Read)?;
                match info.ty {
                    Ty::Ref { inner: pointee, mutable: true } => {
                        if !ty_is_copy(&pointee, self.tables) {
                            return Err(self.error(
                                target.span,
                                format!(
                                    "cannot assign through `*` to non-Copy type `{}`",
                                    pointee.display()
                                ),
                            ));
                        }
                        target.ty = Some((*pointee).clone());
                        Ok(*pointee)
                    }
                    Ty::Ref { mutable: false, .. } => Err(self.error(
                        target.span,
                        "cannot assign through a shared reference `&T`; use `&mut T`",
                    )),
                    other => Err(self.error(
                        target.span,
                        format!("cannot dereference `{}` for assignment", other.display()),
                    )),
                }
            }
            ExprKind::Field {
                base,
                field,
                field_span,
            } => {
                let (base_ty, writable, root_id, root_name) =
                    self.check_place_writable_field(base, target.span, Some(field.as_str()))?;
                if !writable {
                    return Err(self
                        .error(
                            target.span,
                            format!(
                                "cannot assign to field `{field}` of immutable binding `{root_name}`; use `let mut` or `&mut`"
                            ),
                        )
                        .with_hint(format!("declare `{root_name}` with `let mut` or pass `&mut`")));
                }
                let (peeled, through_mut) = peel_ref(&base_ty);
                if matches!(through_mut, Some(false)) {
                    return Err(self.error(
                        target.span,
                        format!("cannot assign to field `{field}` through a shared reference"),
                    ));
                }
                let top_field = top_struct_field(base, field);
                if through_mut.is_none() && self.is_borrowed_field(root_id, Some(top_field)) {
                    return Err(self.error(
                        target.span,
                        format!("cannot assign to `{root_name}.{top_field}` because it is borrowed"),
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
            ExprKind::Index { base, index } => {
                let (base_ty, writable, root_id, root_name) =
                    self.check_place_writable(base, target.span)?;
                let (peeled, through_mut) = peel_ref(&base_ty);
                if matches!(through_mut, Some(false)) {
                    return Err(self.error(
                        target.span,
                        "cannot assign to array element through a shared reference",
                    ));
                }
                if matches!(through_mut, Some(true)) && !matches!(peeled, Ty::Array { .. }) {
                    return Err(self.error(
                        target.span,
                        format!(
                            "cannot assign to an element through reference `{}`; indexing through references is not supported",
                            base_ty.display()
                        ),
                    ));
                }
                match &peeled {
                    Ty::Array { .. } | Ty::Slice { .. } | Ty::Vec(_) => {}
                    other => {
                        return Err(self.error(
                            target.span,
                            format!("cannot index `{}`", other.display()),
                        ));
                    }
                }
                if !writable {
                    if matches!(peeled, Ty::Slice { .. }) {
                        return Err(self
                            .error(
                                target.span,
                                format!(
                                    "cannot assign to a slice element of immutable binding `{root_name}`; use `let mut` (element assignment for slices and fixed arrays requires a mutable base)"
                                ),
                            )
                            .with_hint(format!("declare `{root_name}` with `let mut`")));
                    }
                    return Err(self
                        .error(
                            target.span,
                            format!(
                                "cannot assign to array element of immutable binding `{root_name}`; use `let mut`"
                            ),
                        )
                        .with_hint(format!("declare `{root_name}` with `let mut`")));
                }
                let elem_ty = self.check_index_assign_ty(&peeled, target.span, index)?;
                if through_mut.is_none() && self.is_borrowed(root_id) {
                    return Err(self.error(
                        target.span,
                        format!("cannot assign to element of `{root_name}` because it is borrowed"),
                    ));
                }
                target.ty = Some(elem_ty.clone());
                Ok(elem_ty)
            }
            _ => Err(self.error(target.span, "invalid assignment target")),
        }
    }

    /// Validate the index of an element-assignment target and return the
    /// element type. Fixed-array constant indexes are bounds-checked here,
    /// reusing the read-index diagnostics; dynamic indexes are checked at run
    /// time by the emitted `sting_check_index` call.
    fn check_index_assign_ty(
        &mut self,
        base_ty: &Ty,
        base_span: Span,
        index: &mut Expr,
    ) -> Result<Ty, CompileError> {
        let it = self.check_expr(index, Some(&Ty::I32), Access::Value)?;
        if it.ty != Ty::I32 {
            return Err(self.error(index.span, "array index must be `i32`"));
        }
        match base_ty {
            Ty::Array { elem, len } => {
                if let ExprKind::Int(n) = index.kind {
                    if n < 0 || n >= i128::from(*len) {
                        return Err(self.error(
                            index.span,
                            format!("index `{n}` is out of bounds for array of length {len}"),
                        ));
                    }
                }
                Ok(*elem.clone())
            }
            // A slice's length is only known at run time, so constant-index
            // checking is not possible here; codegen bounds-checks the
            // dynamic index with `sting_check_index` before the store.
            Ty::Slice { elem } => Ok(*elem.clone()),
            Ty::Vec(elem) => Ok(*elem.clone()),
            other => Err(self.error(
                base_span,
                format!("cannot index `{}`", other.display()),
            )),
        }
    }

    fn check_place_writable(
        &mut self,
        expr: &mut Expr,
        span: Span,
    ) -> Result<(Ty, bool, u32, String), CompileError> {
        self.check_place_writable_field(expr, span, None)
    }

    fn check_place_writable_field(
        &mut self,
        expr: &mut Expr,
        span: Span,
        outer_field: Option<&str>,
    ) -> Result<(Ty, bool, u32, String), CompileError> {
        match &mut expr.kind {
            ExprKind::Name(name) => {
                let var = self.lookup(name).ok_or_else(|| {
                    self.error(span, format!("undefined variable `{name}`"))
                })?;
                if self.is_mutably_borrowed_field(var.id, outer_field) {
                    return Err(self
                        .error(span, format!("use of mutably borrowed `{name}`"))
                        .with_hint(format!(
                            "avoid overlapping `&mut` borrows of `{name}` in the same call or scope"
                        )));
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
                    self.check_place_writable_field(base, span, Some(field.as_str()))?;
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
            ExprKind::Index { base, index } => {
                let (base_ty, writable, root_id, root_name) =
                    self.check_place_writable(base, span)?;
                let (peeled, through_mut) = peel_ref(&base_ty);
                if matches!(through_mut, Some(false)) {
                    return Err(self.error(
                        span,
                        "cannot assign to array element through a shared reference",
                    ));
                }
                if matches!(through_mut, Some(true)) && !matches!(peeled, Ty::Array { .. }) {
                    return Err(self.error(
                        span,
                        format!(
                            "cannot assign to an element through reference `{}`; indexing through references is not supported",
                            base_ty.display()
                        ),
                    ));
                }
                let elem_ty = self.check_index_assign_ty(&peeled, span, index)?;
                expr.ty = Some(elem_ty.clone());
                Ok((elem_ty, writable, root_id, root_name))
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
            Stmt::LetTuple {
                bindings,
                ty,
                value,
                span,
            } => {
                let (want, info) = if matches!(ty.kind, TypeKind::Infer) {
                    let info = self.check_expr(value, None, Access::Value)?;
                    let want = info.ty.clone();
                    ty.resolved = Some(want.clone());
                    (want, info)
                } else {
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
                    (want, info)
                };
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
                let elems = match &want {
                    Ty::Tuple(elems) => elems,
                    other => {
                        return Err(self.error(
                            *span,
                            format!(
                                "tuple destructuring requires a tuple type, found `{}`",
                                other.display()
                            ),
                        ));
                    }
                };
                if elems.len() != bindings.len() {
                    return Err(self.error(
                        *span,
                        format!(
                            "tuple pattern has {} binding(s), but value has {} element(s)",
                            bindings.len(),
                            elems.len()
                        ),
                    ));
                }
                let mut seen_pat = HashSet::new();
                let depth = self.depth();
                for ((bmut, bname, bspan), ety) in bindings.iter().zip(elems.iter()) {
                    if bname == "_" {
                        continue;
                    }
                    if !seen_pat.insert(bname.clone()) {
                        return Err(self.error(
                            *bspan,
                            format!("duplicate binding `{bname}` in tuple pattern"),
                        ));
                    }
                    if self.scopes.last().unwrap().contains_key(bname) {
                        return Err(self.error(
                            *bspan,
                            format!("duplicate variable `{bname}` in this scope"),
                        ));
                    }
                    let id = self.alloc_id();
                    self.scopes.last_mut().unwrap().insert(
                        bname.clone(),
                        Var {
                            id,
                            mutable: *bmut,
                            ty: ety.clone(),
                            moved: false,
                            moved_fields: HashSet::new(),
                            scope_depth: depth,
                            ref_lifetime: None,
                            slice_depth: None,
                            decl_span: Some(*bspan),
                            is_param: false,
                        },
                    );
                }
                self.drop_temps();
                Ok(())
            }
            Stmt::Let {
                mutable,
                name,
                name_span,
                ty,
                value,
                ..
            } => {
                let (want, info) = if matches!(ty.kind, TypeKind::Infer) {
                    let info = self.check_expr(value, None, Access::Value)?;
                    let want = info.ty.clone();
                    ty.resolved = Some(want.clone());
                    (want, info)
                } else {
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
                    (want, info)
                };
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
                let contains_slice =
                    ty_contains_slice(&want, self.tables, &mut HashSet::new());
                if contains_slice {
                    if let Some(origin) = info.slice_depth {
                        if origin > depth {
                            return Err(self.error(
                                value.span,
                                "slice does not live long enough; it points to storage from an inner scope",
                            ));
                        }
                    }
                }
                let slice_depth = if matches!(want, Ty::Array { .. }) {
                    Some(depth)
                } else if contains_slice {
                    info.slice_depth
                } else {
                    None
                };
                let var_id_new = id;
                if matches!(want, Ty::Fn { .. }) && self.expr_is_capturing(value) {
                    self.capturing_fn_vars.insert(var_id_new);
                }
                if matches!(want, Ty::Fn { .. })
                    && (matches!(value.kind, ExprKind::Closure { .. })
                        || matches!(&value.kind, ExprKind::Name(src_n) if self.lookup(src_n).map(|v| self.local_checked_fn_vars.contains(&v.id)).unwrap_or(false)))
                {
                    self.local_checked_fn_vars.insert(var_id_new);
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
                        slice_depth,
                        decl_span: Some(*name_span),
                        is_param: false,
                    },
                );
                self.drop_temps();
                Ok(())
            }
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => {
                let want = self.check_assign_target(target)?;
                if let Some(bin_op) = *op {
                    if matches!(want, Ty::F64) {
                        if !matches!(
                            bin_op,
                            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
                        ) {
                            return Err(self.error(
                                *span,
                                format!("compound assignment `{}=` is not supported on `f64`", bin_op.as_str()),
                            ));
                        }
                        let info = self.check_expr(value, Some(&want), Access::Value)?;
                        if info.ty != Ty::F64 {
                            return Err(self.error(
                                value.span,
                                format!("expected `f64`, found `{}`", info.ty.display()),
                            ));
                        }
                        self.drop_temps();
                        return Ok(());
                    }
                    if !matches!(want, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32) {
                        return Err(self.error(
                            *span,
                            format!(
                                "compound assignment `{}=` is only supported on integer types, found `{}`",
                                bin_op.as_str(),
                                want.display()
                            ),
                        ));
                    }
                    let info = self.check_expr(value, Some(&want), Access::Value)?;
                    if info.ty != want {
                        return Err(self.error(
                            value.span,
                            format!(
                                "expected `{}`, found `{}`",
                                want.display(),
                                info.ty.display()
                            ),
                        ));
                    }
                    // Validate constant RHS for division/remainder by zero and
                    // shift-count range even when the LHS place is not constant.
                    match want {
                        Ty::I32 => {
                            if let Fold::Value(rv) = fold_arith(value, None) {
                                if matches!(bin_op, BinOp::Div | BinOp::Rem) && rv == 0 {
                                    return Err(self.error(*span, "division by zero"));
                                }
                                if matches!(bin_op, BinOp::Shl | BinOp::Shr)
                                    && !(0..=31).contains(&rv)
                                {
                                    return Err(self.error(*span, "shift count out of range"));
                                }
                            }
                        }
                        Ty::I64 => {
                            if let Fold::Value(rv) = fold_arith(value, Some(64)) {
                                if matches!(bin_op, BinOp::Div | BinOp::Rem) && rv == 0 {
                                    return Err(self.error(*span, "division by zero"));
                                }
                                if matches!(bin_op, BinOp::Shl | BinOp::Shr)
                                    && !(0..=63).contains(&rv)
                                {
                                    return Err(self.error(*span, "shift count out of range"));
                                }
                            }
                        }
                        Ty::U64 => {
                            if let Fold::Value(rv) = fold_arith_u64(value) {
                                if matches!(bin_op, BinOp::Div | BinOp::Rem) && rv == 0 {
                                    return Err(self.error(*span, "division by zero"));
                                }
                                if matches!(bin_op, BinOp::Shl | BinOp::Shr) && rv > 63 {
                                    return Err(self.error(*span, "shift count out of range"));
                                }
                            }
                        }
                        Ty::U32 => {
                            if let Fold::Value(rv) = fold_arith_u32(value) {
                                if matches!(bin_op, BinOp::Div | BinOp::Rem) && rv == 0 {
                                    return Err(self.error(*span, "division by zero"));
                                }
                                if matches!(bin_op, BinOp::Shl | BinOp::Shr) && rv > 31 {
                                    return Err(self.error(*span, "shift count out of range"));
                                }
                            }
                        }
                        _ => unreachable!(),
                    }
                    self.drop_temps();
                    return Ok(());
                }
                let info = self.check_expr(value, Some(&want), Access::Value)?;
                if matches!(want, Ty::Fn { .. }) && self.expr_is_capturing(value) {
                    match &target.kind {
                        ExprKind::Name(n) => {
                            let d = self.lookup(n).map(|v| v.scope_depth).unwrap_or(0);
                            if d < self.depth() {
                                return Err(self.error(
                                    value.span,
                                    "cannot assign a capturing closure to an outer-scope variable",
                                ));
                            }
                            if let Some(vid) = self.lookup(n).map(|v| v.id) {
                                self.capturing_fn_vars.insert(vid);
                            }
                        }
                        _ => {
                            return Err(self.error(
                                value.span,
                                "cannot store a capturing closure outside its local scope",
                            ));
                        }
                    }
                }
                if matches!(want, Ty::Fn { .. }) {
                    let is_checked = matches!(value.kind, ExprKind::Closure { .. })
                        || matches!(&value.kind, ExprKind::Name(src_n) if self.lookup(src_n).map(|v| self.local_checked_fn_vars.contains(&v.id)).unwrap_or(false));
                    if let ExprKind::Name(n) = &target.kind {
                        if let Some(vid) = self.lookup(n).map(|v| v.id) {
                            // A write in one branch cannot establish provenance
                            // for the other branch (or for a zero-trip loop).
                            if !is_checked {
                                self.local_checked_fn_vars.remove(&vid);
                            }
                        }
                    }
                }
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
                let want_slice = ty_contains_slice(&want, self.tables, &mut HashSet::new());
                if want_slice {
                    if let Some(origin) = info.slice_depth {
                        let holder_depth = place_root_name(target)
                            .and_then(|n| self.lookup(&n))
                            .map(|v| v.scope_depth)
                            .unwrap_or_else(|| self.depth());
                        if origin > holder_depth {
                            return Err(self.error(
                                value.span,
                                "slice does not live long enough; it points to storage from an inner scope",
                            ));
                        }
                    }
                }
                if let ExprKind::Name(name) = &target.kind {
                    let var_id = self.lookup(name).unwrap().id;
                    let holder_depth = self.lookup(name).unwrap().scope_depth;
                    self.loans.retain(|l| l.holder != Some(var_id));
                    let mut new_lt = None;
                    if matches!(want, Ty::Ref { .. }) {
                        new_lt = self.bind_ref(var_id, &info, holder_depth, value.span)?;
                    } else {
                        self.loans
                            .retain(|l| l.place.as_ref().map_or(true, |p| p.var_id != var_id));
                    }
                    if let Some(var) = self.lookup_mut(name) {
                        var.moved = false;
                        var.moved_fields.clear();
                        var.ref_lifetime = new_lt;
                        if want_slice {
                            var.slice_depth = info.slice_depth;
                        } else if !matches!(want, Ty::Array { .. }) {
                            var.slice_depth = None;
                        }
                    }
                } else if let ExprKind::Field { field, .. } = &target.kind {
                    if let Some(root) = assign_root_name(target) {
                        if let Some(var) = self.lookup_mut(&root) {
                            var.moved_fields.remove(field);
                            if want_slice {
                                // Conservative: keep the deeper provenance
                                // of the old and new slice values.
                                var.slice_depth =
                                    deeper_depth(var.slice_depth, info.slice_depth);
                            }
                        }
                    }
                } else if want_slice {
                    if let Some(root) = place_root_name(target) {
                        if let Some(var) = self.lookup_mut(&root) {
                            var.slice_depth = deeper_depth(var.slice_depth, info.slice_depth);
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
                if ty_contains_ref(fn_ret) && !matches!(fn_ret, Ty::Ref { .. }) {
                    return Err(self.error(
                        *span,
                        format!(
                            "cannot return reference `{}`; a reference must not outlive its referent",
                            fn_ret.display()
                        ),
                    ));
                }
                if matches!(fn_ret, Ty::Ref { .. }) && self.ret_ref_source.is_none() {
                    return Err(self.error(
                        *span,
                        format!(
                            "cannot return reference `{}`; a reference must not outlive its referent",
                            fn_ret.display()
                        ),
                    ));
                }
                let info = self.check_expr(value, Some(fn_ret), Access::Value)?;
                if matches!(fn_ret, Ty::Ref { .. }) {
                    let (src_id, src_name, _) = self.ret_ref_source.clone().unwrap();
                    if !self.ref_origin_matches(&info, src_id) {
                        return Err(self.error(
                            value.span,
                            format!(
                                "cannot return reference `{}`: returned reference must borrow from `{src_name}` (not a local variable)",
                                fn_ret.display()
                            ),
                        ));
                    }
                }
                if matches!(info.ty, Ty::Fn { .. }) && self.expr_is_capturing(value) {
                    return Err(self.error(
                        value.span,
                        "cannot return a closure that captures local variables",
                    ));
                }
                if matches!(info.ty, Ty::Slice { .. }) {
                    return Err(self.error(
                        value.span,
                        format!(
                            "cannot return slice `{}`; returning a slice is not allowed (it would dangle)",
                            info.ty.display()
                        ),
                    ));
                }
                if info.slice_depth.is_some()
                    && ty_contains_slice(fn_ret, self.tables, &mut HashSet::new())
                {
                    return Err(self.error(
                        value.span,
                        format!(
                            "cannot return `{}` with a slice that points to local storage; returning a slice is not allowed (it would dangle)",
                            fn_ret.display()
                        ),
                    ));
                }
                if !assignable(fn_ret, &info.ty) {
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
                let info = self.check_expr(cond, None, Access::Value)?;
                if !matches!(info.ty, Ty::I32 | Ty::Bool) {
                    return Err(self.error(
                        cond.span,
                        format!(
                            "if condition must be `bool` or `i32`, found `{}`",
                            info.ty.display()
                        ),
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
                // Dead-branch move narrowing (M63): if one branch always
                // returns/diverges, moves inside it cannot affect execution
                // after the `if`.
                let then_div = stmts_always_diverge(then_body);
                let else_div = else_body.as_deref().is_some_and(stmts_always_diverge);
                match (then_div, else_div) {
                    (true, false) => {}
                    (false, true) => self.scopes = then_scopes,
                    _ => self.merge_moved(&then_scopes),
                }
                Ok(())
            }
            Stmt::While { cond, body, .. } => {
                let info = self.check_expr(cond, None, Access::Value)?;
                if !matches!(info.ty, Ty::I32 | Ty::Bool) {
                    return Err(self.error(
                        cond.span,
                        format!(
                            "while condition must be `bool` or `i32`, found `{}`",
                            info.ty.display()
                        ),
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
            Stmt::For {
                name,
                start,
                end,
                body,
                ..
            } => {
                // The bounds are evaluated once in the enclosing scope: the
                // loop variable is not in scope yet, so `for i in 0..i` reads
                // an outer `i`. START > END (for either `..` or `..=`) runs
                // the body zero times. The loop variable is an immutable
                // `i32` binding in the body's new scope; `for` never counts
                // as a guaranteed return path (the body may run zero times).
                let info = self.check_expr(start, None, Access::Value)?;
                if info.ty != Ty::I32 {
                    return Err(self.error(
                        start.span,
                        format!(
                            "`for` range start must be `i32`, found `{}`",
                            info.ty.display()
                        ),
                    ));
                }
                self.drop_temps();
                let info = self.check_expr(end, None, Access::Value)?;
                if info.ty != Ty::I32 {
                    return Err(self.error(
                        end.span,
                        format!(
                            "`for` range end must be `i32`, found `{}`",
                            info.ty.display()
                        ),
                    ));
                }
                self.drop_temps();
                self.loop_floors.push(self.scopes.len() as u32);
                self.push_scope();
                let id = self.alloc_id();
                let depth = self.depth();
                self.scopes.last_mut().unwrap().insert(
                    name.clone(),
                    Var {
                        id,
                        mutable: false,
                        ty: Ty::I32,
                        moved: false,
                        moved_fields: HashSet::new(),
                        scope_depth: depth,
                        ref_lifetime: None,
                        slice_depth: None,
                        decl_span: None,
                        is_param: false,
                    },
                );
                self.check_stmts(body, fn_ret)?;
                self.pop_scope();
                self.loop_floors.pop();
                Ok(())
            }
            Stmt::ForEach {
                name,
                iter,
                body,
                by_ref,
                ..
            } => {
                let iter_var_id = if let ExprKind::Name(vname) = &iter.kind {
                    self.lookup(vname).map(|v| v.id)
                } else {
                    None
                };
                let info = self.check_expr(iter, None, Access::Read)?;
                let (elem_ty, is_ref_iter) = match &info.ty {
                    Ty::Array { elem, .. } | Ty::Slice { elem } | Ty::Vec(elem) => {
                        ((**elem).clone(), false)
                    }
                    Ty::Map(k, _) => ((**k).clone(), false),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Array { elem, .. } | Ty::Slice { elem } | Ty::Vec(elem) => {
                            ((**elem).clone(), true)
                        }
                        Ty::Map(k, _) => ((**k).clone(), true),
                        _ => {
                            return Err(self.error(
                                iter.span,
                                format!(
                                    "`for ... in` requires an array, slice, `Vec`, or `Map`, found `{}`",
                                    info.ty.display()
                                ),
                            ));
                        }
                    },
                    _ => {
                        return Err(self.error(
                            iter.span,
                            format!(
                                "`for ... in` requires an array, slice, `Vec`, or `Map`, found `{}`",
                                info.ty.display()
                            ),
                        ));
                    }
                };
                let bind_ty = if ty_is_copy(&elem_ty, self.tables) {
                    *by_ref = false;
                    elem_ty
                } else if is_ref_iter {
                    *by_ref = true;
                    Ty::Ref {
                        mutable: false,
                        inner: Box::new(elem_ty),
                    }
                } else {
                    return Err(self.error(
                        iter.span,
                        format!(
                            "cannot iterate non-Copy element type `{}` by value; borrow with `&`",
                            elem_ty.display()
                        ),
                    ));
                };
                self.drop_temps();
                self.loop_floors.push(self.scopes.len() as u32);
                self.push_scope();
                let id = self.alloc_id();
                let depth = self.depth();
                if let Some(target_id) = iter_var_id {
                    self.loans.push(Loan {
                        target: target_id,
                        holder: Some(id),
                        level: depth,
                        mutable: false,
                        field: None,
                        place: None,
                    });
                }
                self.scopes.last_mut().unwrap().insert(
                    name.clone(),
                    Var {
                        id,
                        mutable: false,
                        ty: bind_ty,
                        moved: false,
                        moved_fields: HashSet::new(),
                        scope_depth: depth,
                        ref_lifetime: if is_ref_iter { info.slice_depth } else { None },
                        slice_depth: None,
                        decl_span: None,
                        is_param: false,
                    },
                );
                self.check_stmts(body, fn_ret)?;
                self.pop_scope();
                self.loop_floors.pop();
                Ok(())
            }
            Stmt::Defer { body, .. } => {
                fn check_no_defer_ctrl(file: &str, src: &str, stmts: &[Stmt]) -> Result<(), CompileError> {
                    for s in stmts {
                        match s {
                            Stmt::Return { span, .. } | Stmt::Break(span) | Stmt::Continue(span) => {
                                return Err(CompileError::at(
                                    file,
                                    src,
                                    *span,
                                    "control flow (`return`/`break`/`continue`) is not allowed inside `defer`",
                                ));
                            }
                            Stmt::If { then_body, else_body, .. } => {
                                check_no_defer_ctrl(file, src, then_body)?;
                                if let Some(eb) = else_body {
                                    check_no_defer_ctrl(file, src, eb)?;
                                }
                            }
                            Stmt::While { body, .. } | Stmt::For { body, .. } | Stmt::ForEach { body, .. } | Stmt::Defer { body, .. } => {
                                check_no_defer_ctrl(file, src, body)?;
                            }
                            _ => {}
                        }
                    }
                    Ok(())
                }
                check_no_defer_ctrl(self.file, self.src, body)?;
                self.push_scope();
                self.check_stmts(body, fn_ret)?;
                self.pop_scope();
                Ok(())
            }
            Stmt::Break(span) => {
                if self.loop_floors.is_empty() {
                    return Err(self.error(*span, "`break` outside of a loop"));
                }
                Ok(())
            }
            Stmt::Continue(span) => {
                if self.loop_floors.is_empty() {
                    return Err(self.error(*span, "`continue` outside of a loop"));
                }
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
            expr.kind = ExprKind::Int(i128::from(n));
            expr.ty = Some(Ty::I32);
            return Ok(ExprInfo::of(Ty::I32));
        }
        if let Some(info) = self.check_builtin_unit_variant(expr, expected)? {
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
        if let Some(info) = self.check_variant_ctor_if_any(expr, expected)? {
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
        // Keep recursive debug frames small. Only the selected family of
        // expressions needs space for its temporaries and error paths.
        let info = match &expr.kind {
            ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Str(_) | ExprKind::Name(_) | ExprKind::Variant { .. } => self.check_literal_expr(expr, expected, access)?,
            ExprKind::UnaryNeg(_) | ExprKind::Borrow { .. } | ExprKind::Deref { .. } | ExprKind::LogicalNot(_) => self.check_unary_expr(expr, expected, access)?,
            ExprKind::Binary { .. } => self.check_binary_expr(expr, expected)?,
            ExprKind::Call { .. } => self.check_call_expr(expr, expected)?,
            ExprKind::Spawn { .. } => self.check_spawn_expr(expr)?,
            ExprKind::MethodCall { .. } => self.check_method_expr(expr, expected)?,
            ExprKind::Field { .. } | ExprKind::TupleIndex { .. } | ExprKind::Index { .. } => self.check_place_expr(expr, access)?,
            ExprKind::StructLit { .. } | ExprKind::ArrayRepeat { .. } | ExprKind::ArrayLit { .. } | ExprKind::Tuple(_) => self.check_aggregate_expr(expr, expected)?,
            ExprKind::Comptime { .. } | ExprKind::Match { .. } | ExprKind::Float(_) | ExprKind::If { .. } => self.check_branch_expr(expr, expected)?,
            ExprKind::Closure { .. } => self.check_closure_expr(expr, expected)?,
            ExprKind::Unit | ExprKind::Cast { .. } | ExprKind::Return(_) | ExprKind::Block { .. } | ExprKind::Unsafe { .. } | ExprKind::Try(_) => self.check_other_expr(expr, expected)?,
        };
        expr.ty = Some(info.ty.clone());
        if let Some(want) = expected {
            if !assignable(want, &info.ty) {
                let err = self.error(
                    expr.span,
                    format!("expected `{}`, found `{}`", want.display(), info.ty.display()),
                );
                let is_num = |t: &Ty| matches!(t, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64);
                let err = if is_num(want) && is_num(&info.ty) {
                    err.with_hint(format!("try an explicit `as {}` cast", want.display()))
                } else {
                    err
                };
                return Err(err);
            }
        }
        Ok(info)
    }

    fn check_literal_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
        access: Access,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Int(n) => {
                let ty = self.int_literal_ty(*n, expected, expr.span)?;
                ExprInfo::of(ty)
            }
            ExprKind::Bool(_) => ExprInfo::of(Ty::Bool),
            ExprKind::Str(_) => ExprInfo::of(Ty::Str),
            ExprKind::Name(name) => {
                let Some(var) = self.lookup(name) else {
                    if let Some(cv) = lookup_const(self.prefix, std::slice::from_ref(name), self.tables) {
                        let cty = cv.ty();
                        let ck = cv.to_expr_kind(expr.span);
                        expr.kind = ck;
                        expr.ty = Some(cty.clone());
                        return Ok(ExprInfo::of(cty));
                    }
                    return Err(self.error(expr.span, format!("undefined variable `{name}`")));
                };
                // A `&mut T` binding that has lent its pointer to a call
                // without taking ownership back (`reborrow session`) is still
                // usable by the next call: that use is another implicit
                // reborrow handled by `consume_place`. Every other use of a
                // mutably borrowed binding is rejected.
                let place = Place {
                    var_id: var.id,
                    name: name.clone(),
                    field: None,
                    lifetime: var.scope_depth,
                };
                let reborrow_pass = access == Access::Value
                    && matches!(var.ty, Ty::Ref { mutable: true, .. })
                    && (self.allow_reborrow || self.is_reborrow_lender(var.id));
                if access != Access::FieldBase && self.is_mutably_borrowed(var.id) && !reborrow_pass {
                    return Err(self
                        .error(expr.span, format!("use of mutably borrowed `{name}`"))
                        .with_hint(format!(
                            "avoid overlapping `&mut` borrows of `{name}` in the same call or scope"
                        )));
                }
                let ty = var.ty.clone();
                let id = var.id;
                let var_depth = var.scope_depth;
                let var_slice_depth = var.slice_depth;
                if !self.closure_frames.is_empty() {
                    let deepest_base = self.closure_frames.last().unwrap().0;
                    if var_depth < deepest_base && !ty_is_copy(&ty, self.tables) {
                        return Err(self.error(
                            expr.span,
                            format!("closure cannot capture non-Copy type `{}`", ty.display()),
                        ));
                    }
                    for (base_depth, caps) in self.closure_frames.iter_mut() {
                        if var_depth < *base_depth && !caps.iter().any(|(cn, _)| cn == name) {
                            caps.push((name.clone(), ty.clone()));
                        }
                    }
                }
                let is_ref = matches!(ty, Ty::Ref { .. });
                let slice_depth = if matches!(ty, Ty::Array { .. }) {
                    Some(var_depth)
                } else {
                    var_slice_depth
                };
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
                    slice_depth,
                }
            }
            ExprKind::Variant {
                path,
                discr,
                args,
                fields,
            } => {
                if args.is_empty() && fields.is_empty() {
                    if let Some(cv) = lookup_const(self.prefix, &path.segments, self.tables) {
                        let cty = cv.ty();
                        let ck = cv.to_expr_kind(expr.span);
                        expr.kind = ck;
                        expr.ty = Some(cty.clone());
                        return Ok(ExprInfo::of(cty));
                    }
                }
                let (enum_ty, info) = lookup_variant(
                    self.file,
                    self.src,
                    self.prefix,
                    path,
                    self.tables,
                )?;
                if let Ty::Enum { path: eq, .. } = &enum_ty {
                    if let Some(vn) = path.segments.last().cloned() {
                        let mut q = eq.clone();
                        q.push(vn);
                        path.segments = q;
                    }
                }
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
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_unary_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
        access: Access,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::UnaryNeg(inner) => {
                // A literal operand is typed directly from the expected type
                // and magnitude: `-9223372036854775807` is an i64 literal, and
                // `i64::MIN` (folded by the parser into the inner literal) is
                // already a valid i64 value. Unsigned `u64` values have no
                // negation (M57).
                // M57: `-(-9223372036854775808)` reaches this branch with
                // `inner` the parser's folded `Int(i64::MIN)` (its span is
                // `-9223372036854775808`, so the outer written `-` cannot fold
                // it): as a negation of `i64::MIN` it overflows `i64`, while
                // the folded literal on its own (`-9223372036854775808`,
                // `i64::MIN + 1`) stays the valid `i64::MIN` value.
                if let ExprKind::Int(m) = inner.kind {
                    if matches!(expected, Some(Ty::U32)) {
                        return Err(self.error(
                            expr.span,
                            "cannot negate a `u32` value: unsigned `u32` has no negation",
                        ));
                    }
                    if m == i128::from(i64::MIN) {
                        return Err(self.error(
                            expr.span,
                            "arithmetic overflowed `i64` (cannot negate `i64::MIN`)",
                        ));
                    }
                    if matches!(expected, Some(Ty::U64)) {
                        return Err(self.error(
                            expr.span,
                            "cannot negate a `u64` value: unsigned `u64` has no negation",
                        ));
                    }
                    if m > i128::from(i64::MAX) {
                        // M57: magnitudes above `i64::MAX` are only positive
                        // `u64` literals; unsigned values have no negation.
                        if let Fold::Overflow = fold_arith_neg(inner, Some(64)) {
                            return Err(self.error(
                                expr.span,
                                "arithmetic overflowed `u64` (unsigned `u64` has no negation)",
                            ));
                        }
                        return Err(self.error(
                            expr.span,
                            "cannot negate a `u64` value: unsigned `u64` has no negation",
                        ));
                    }
                    let Some(v) = m.checked_neg() else {
                        return Err(self.error(expr.span, "arithmetic overflowed `i64`"));
                    };
                    let ty = match expected {
                        Some(Ty::I64) => Ty::I64,
                        Some(Ty::I32) => {
                            if !fits_i32(m) {
                                return Err(self.error(
                                    expr.span,
                                    format!("integer literal `{m}` does not fit in `i32`"),
                                ));
                            }
                            Ty::I32
                        }
                        _ => {
                            if fits_i32(m) && fits_i32(v) {
                                Ty::I32
                            } else {
                                Ty::I64
                            }
                        }
                    };
                    inner.ty = Some(ty.clone());
                    ExprInfo::of(ty)
                } else {
                    let hint = match expected {
                        Some(t) if matches!(t, Ty::I32 | Ty::I64 | Ty::U32) => Some(t),
                        _ => None,
                    };
                    let t = self.check_expr(inner, hint, Access::Value)?;
                    match t.ty {
                        Ty::I32 => {
                            // `fold_arith` folds the operand's value; a
                            // constant `i32::MIN` operand (`i32::MIN` itself,
                            // or `-2147483647 - 1`) cannot be negated.
                            match fold_arith(inner, None) {
                                Fold::Overflow => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `i32`",
                                    ));
                                }
                                Fold::Value(v) if v == i128::from(i32::MIN) => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `i32`",
                                    ));
                                }
                                _ => {}
                            }
                            ExprInfo::of(Ty::I32)
                        }
                        Ty::I64 => {
                            // Constant folding for unary negation (M55/M57): a
                            // constant operand that is not a valid `i64` value
                            // or whose negation leaves `i64` is an overflow.
                            // `-9223372036854775808` folded by the parser is
                            // `i64::MIN` and is a valid operand; `-(-9223...)`
                            // or `-(-9223372036854775807 - 1)` overflow.
                            match fold_arith_neg(inner, Some(64)) {
                                Fold::Overflow => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `i64`",
                                    ));
                                }
                                Fold::Value(v) if v == i128::from(i64::MIN) => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `i64`",
                                    ));
                                }
                                _ => {}
                            }
                            ExprInfo::of(Ty::I64)
                        }
                        Ty::F64 => ExprInfo::of(Ty::F64),
                        Ty::U64 => {
                            // M57: unsigned values have no negation. Constants
                            // are rejected by the same fold check first with an
                            // explicit overflow message (e.g. `-(1 << 63)`).
                            if let Fold::Overflow = fold_arith_neg(inner, Some(64)) {
                                return Err(self.error(
                                    expr.span,
                                    "arithmetic overflowed `u64` (unsigned `u64` has no negation)",
                                ));
                            }
                            return Err(self.error(
                                expr.span,
                                "cannot negate a `u64` value: unsigned `u64` has no negation",
                            ));
                        }
                        Ty::U32 => {
                            // M58: unsigned 32-bit values have no negation.
                            if let Fold::Overflow = fold_arith_u32(inner) {
                                return Err(self.error(
                                    expr.span,
                                    "arithmetic overflowed `u32` (unsigned `u32` has no negation)",
                                ));
                            }
                            return Err(self.error(
                                expr.span,
                                "cannot negate a `u32` value: unsigned `u32` has no negation",
                            ));
                        }
                        other => {
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "unary `-` requires `i32` or `i64`, found `{}`",
                                    other.display()
                                ),
                            ));
                        }
                    }
                }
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
                        if !var.mutable
                            && !(matches!(var.ty, Ty::Ref { mutable: true, .. })
                                && matches!(inner.kind, ExprKind::Field { .. } | ExprKind::TupleIndex { .. } | ExprKind::Deref { .. }))
                        {
                            let mut err = self.error(
                                expr.span,
                                format!(
                                    "cannot borrow `{}` as `&mut`, it is not `let mut`",
                                    place.name
                                ),
                            );
                            if let Some(fix) = self.mut_fix(&place.name, var.decl_span, var.is_param) {
                                err = err.with_fix(fix);
                            }
                            return Err(err);
                        }
                        if self.is_borrowed_field(place.var_id, place.field.as_deref()) {
                            return Err(self
                                .error(
                                    expr.span,
                                    format!(
                                        "cannot borrow `{}` as `&mut` because it is already borrowed",
                                        place.name
                                    ),
                                )
                                .with_hint(format!(
                                    "avoid overlapping `&mut` borrows of `{}` in the same call or scope",
                                    place.name
                                )));
                        }
                    } else if self.is_mutably_borrowed_field(place.var_id, place.field.as_deref()) {
                        return Err(self
                            .error(
                                expr.span,
                                format!(
                                    "cannot borrow `{}` because it is mutably borrowed",
                                    place.name
                                ),
                            )
                            .with_hint(format!(
                                "avoid overlapping `&mut` borrows of `{}` in the same call or scope",
                                place.name
                            )));
                    }
                    self.loans.push(Loan {
                        target: place.var_id,
                        holder: None,
                        level: self.temp_level,
                        mutable: *mutable,
                        field: place.field.clone(),
                        place: None,
                    });
                    ExprInfo {
                        ty,
                        place: None,
                        borrowed: Some(place.clone()),
                        ref_from: None,
                        slice_depth: None,
                    }
                } else {
                    ExprInfo {
                        ty,
                        place: None,
                        borrowed: None,
                        ref_from: None,
                        slice_depth: None,
                    }
                }
            }
            ExprKind::Deref { inner } => {
                let inner_info = self.check_expr(inner, None, Access::Read)?;
                match inner_info.ty {
                    Ty::Ref { inner: t, mutable } => {
                        if access == Access::Value && !ty_is_copy(&t, self.tables) {
                            return Err(self.error(
                                expr.span,
                                if mutable {
                                    "cannot move out of a mutable reference"
                                } else {
                                    "cannot move out of a shared reference"
                                },
                            ));
                        }
                        let p = inner_info.place.clone().or_else(|| {
                            inner_info.ref_from.and_then(|id| {
                                self.lookup_id(id).map(|v| Place {
                                    var_id: id,
                                    name: String::new(),
                                    field: None,
                                    lifetime: v.scope_depth,
                                })
                            })
                        });
                        ExprInfo {
                            ty: *t,
                            place: p,
                            borrowed: None,
                            ref_from: None,
                            slice_depth: None,
                        }
                    }
                    other => {
                        return Err(self.error(
                            expr.span,
                            format!("cannot dereference `{}`", other.display()),
                        ));
                    }
                }
            }
            ExprKind::LogicalNot(inner) => {
                let it = self.check_expr(inner, None, Access::Value)?;
                match it.ty {
                    Ty::Bool => ExprInfo::of(Ty::Bool),
                    Ty::I32 => ExprInfo::of(Ty::I32),
                    other => {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "operator `!` requires a `bool` or `i32` operand, found `{}`",
                                other.display()
                            ),
                        ));
                    }
                }
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_binary_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Binary { op, left, right } => {
                let left_lit = is_int_literal_expr(left);
                let right_lit = is_int_literal_expr(right);
                // For arithmetic/bitwise/shift operators, a surrounding
                // expected `i64`/`i32` flows into literal operands. Comparison
                // and logical operators produce their own result type.
                let lit_hint: Option<&Ty> = match op {
                    BinOp::And
                    | BinOp::Or
                    | BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge => None,
                    _ => expected.filter(|t| matches!(t, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32)),
                };
                let (lt, rt) = if left_lit && right_lit {
                    if let (Some(lv), Some(rv)) =
                        (literal_int_value(left), literal_int_value(right))
                    {
                        // Both operands are integer literals: the expected type
                        // decides their type, otherwise i32 when both fit, i64
                        // when either needs the 64-bit range (M55) and u64 when
                        // the expected type is `u64` (M57).
                        let ty = match lit_hint {
                            Some(t) => t.clone(),
                            None if fits_i32(lv) && fits_i32(rv) => Ty::I32,
                            None if fits_i64(lv) && fits_i64(rv) => Ty::I64,
                            None => {
                                // M57: literal operands that only fit `u64`
                                // with no `u64` context have no type; keep the
                                // M55 diagnostic for the left operand.
                                return Err(self.error(
                                    left.span,
                                    format!(
                                        "integer literal `{lv}` does not fit in `i64` (write `-9223372036854775808` for the minimum)"
                                    ),
                                ));
                            }
                        };
                        let lt = self.check_expr(left, Some(&ty), Access::Value)?;
                        let rt = self.check_expr(right, Some(&ty), Access::Value)?;
                        (lt, rt)
                    } else if let Some(t) = lit_hint {
                        let lt = self.check_expr(left, Some(t), Access::Value)?;
                        let rt = self.check_expr(right, Some(t), Access::Value)?;
                        (lt, rt)
                    } else {
                        let lt = self.check_expr(left, None, Access::Value)?;
                        let hint = if matches!(lt.ty, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32) {
                            Some(lt.ty.clone())
                        } else {
                            None
                        };
                        let rt = self.check_expr(right, hint.as_ref(), Access::Value)?;
                        (lt, rt)
                    }
                } else if left_lit {
                    // Check the non-literal side first so the literal can
                    // adopt its type (`1 + x64` is an i64 operation, `1 + xu`
                    // a u64 operation).
                    let rt = self.check_expr(right, None, Access::Value)?;
                    if !matches!(rt.ty, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32)
                        && matches!(op, BinOp::And | BinOp::Or | BinOp::Eq | BinOp::Ne)
                    {
                        // Preserve the usual diagnostic for a logical/equality
                        // operator with a non-integer right operand: the left
                        // literal defaults to `i32`, which is the expected type
                        // reported on the right operand.
                        let lt = self.check_expr(left, None, Access::Value)?;
                        if lt.ty == Ty::I32 {
                            return Err(self.error(
                                right.span,
                                format!("expected `i32`, found `{}`", rt.ty.display()),
                            ));
                        }
                        (lt, rt)
                    } else {
                        let hint = if matches!(rt.ty, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32) {
                            Some(rt.ty.clone())
                        } else {
                            lit_hint.cloned()
                        };
                        let lt = self.check_expr(left, hint.as_ref(), Access::Value)?;
                        (lt, rt)
                    }
                } else if right_lit {
                    // A literal on the right adopts the left operand's type
                    // (`x64 == 0`, `xu > 0`); a comparison is not given a
                    // literal hint from the condition context: comparisons
                    // produce i32, so `x64 >= 0` keeps the M55 mixed-type
                    // diagnostic, while in a contract `result >= x` types
                    // `x: u64` as u64 through the left side.
                    let lt = self.check_expr(left, None, Access::Value)?;
                    let hint = if matches!(lt.ty, Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32) {
                        Some(lt.ty.clone())
                    } else if lt.ty == Ty::Bool
                        && matches!(op, BinOp::And | BinOp::Or | BinOp::Eq | BinOp::Ne)
                    {
                        Some(Ty::Bool)
                    } else {
                        lit_hint.cloned()
                    };
                    let rt = self.check_expr(right, hint.as_ref(), Access::Value)?;
                    (lt, rt)
                } else {
                    let eq_access = if matches!(op, BinOp::Eq | BinOp::Ne) {
                        Access::Read
                    } else {
                        Access::Value
                    };
                    let lt = self.check_expr(left, None, eq_access)?;
                    let right_want =
                        if matches!(op, BinOp::And | BinOp::Or | BinOp::Eq | BinOp::Ne)
                            && matches!(lt.ty, Ty::Bool | Ty::I32)
                        {
                            Some(&lt.ty)
                        } else {
                            None
                        };
                    let rt = self.check_expr(right, right_want, eq_access)?;
                    (lt, rt)
                };
                match op {
                    BinOp::And | BinOp::Or => match (&lt.ty, &rt.ty) {
                        (Ty::Bool, Ty::Bool) => ExprInfo::of(Ty::Bool),
                        (Ty::I32, Ty::I32) => ExprInfo::of(Ty::I32),
                        _ => {
                            let extra = if matches!(lt.ty, Ty::I64)
                                || matches!(rt.ty, Ty::I64)
                            {
                                " (`i64` does not support `&&`/`||`; compare with `!= 0` first)"
                            } else if matches!(lt.ty, Ty::U64) || matches!(rt.ty, Ty::U64) {
                                " (`u64` does not support `&&`/`||`; compare with `!= 0` first)"
                            } else if matches!(lt.ty, Ty::U32) || matches!(rt.ty, Ty::U32) {
                                " (`u32` does not support `&&`/`||`; compare with `!= 0` first)"
                            } else {
                                ""
                            };
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "operator `{}` requires matching `bool` or `i32` operands{extra}, found `{}` and `{}`",
                                    op.as_str(),
                                    lt.ty.display(),
                                    rt.ty.display()
                                ),
                            ));
                        }
                    },
                    BinOp::Eq | BinOp::Ne => match (&lt.ty, &rt.ty) {
                        (Ty::Bool, Ty::Bool) => ExprInfo::of(Ty::Bool),
                        (Ty::I32, Ty::I32) => ExprInfo::of(Ty::Bool),
                        (Ty::I64, Ty::I64) => ExprInfo::of(Ty::Bool),
                        (Ty::U64, Ty::U64) => ExprInfo::of(Ty::Bool),
                        (Ty::F64, Ty::F64) => ExprInfo::of(Ty::Bool),
                        (Ty::U32, Ty::U32) => ExprInfo::of(Ty::Bool),
                        (a, b)
                            if a == b
                                && matches!(a, Ty::Struct(_) | Ty::Enum { .. } | Ty::Tuple(_))
                                && ty_supports_struct_eq(a, self.tables, &mut HashSet::new()) =>
                        {
                            ExprInfo::of(Ty::Bool)
                        }
                        (a, b) if matches!(a, Ty::Secret(_)) || matches!(b, Ty::Secret(_)) => {
                            return Err(self
                                .error(
                                    expr.span,
                                    "cannot compare `Secret<T>` with `==` or `!=`",
                                )
                                .with_hint("use `.ct_eq(&other)` for constant-time comparison or `.expose()` explicitly"));
                        }
                        (a, b) if matches!(a, Ty::I64 | Ty::U64 | Ty::U32) || matches!(b, Ty::I64 | Ty::U64 | Ty::U32) => {
                            return Err(self
                                .error(expr.span, mixed_int_operands_msg(*op, a, b))
                                .with_hint(format!("try an explicit `as {}` cast", a.display())));
                        }
                        _ => {
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "operator `{}` requires matching `bool` or `i32` operands, found `{}` and `{}`",
                                    op.as_str(),
                                    lt.ty.display(),
                                    rt.ty.display()
                                ),
                            ));
                        }
                    },
                    _ => match (&lt.ty, &rt.ty) {
                        (Ty::I32, Ty::I32) => {
                            match fold_binary(*op, left, right, None) {
                                Fold::Overflow => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `i32`",
                                    ));
                                }
                                Fold::DivZero => {
                                    return Err(self.error(expr.span, "division by zero"));
                                }
                                Fold::ShiftRange => {
                                    return Err(self.error(
                                        expr.span,
                                        "shift count out of range",
                                    ));
                                }
                                Fold::Value(_) | Fold::NotConst => {}
                            }
                            ExprInfo::of(if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) { Ty::Bool } else { Ty::I32 })
                        }
                        (Ty::I64, Ty::I64) => {
                            match fold_binary(*op, left, right, Some(64)) {
                                Fold::Overflow => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `i64`",
                                    ));
                                }
                                Fold::DivZero => {
                                    return Err(self.error(expr.span, "division by zero"));
                                }
                                Fold::ShiftRange => {
                                    return Err(self.error(
                                        expr.span,
                                        "shift count out of range",
                                    ));
                                }
                                Fold::Value(_) | Fold::NotConst => {}
                            }
                            if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
                                ExprInfo::of(Ty::Bool)
                            } else {
                                ExprInfo::of(Ty::I64)
                            }
                        }
                        (Ty::U64, Ty::U64) => {
                            match fold_binary_u64(*op, left, right) {
                                Fold::Overflow => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `u64`",
                                    ));
                                }
                                Fold::DivZero => {
                                    return Err(self.error(expr.span, "division by zero"));
                                }
                                Fold::ShiftRange => {
                                    return Err(self.error(
                                        expr.span,
                                        "shift count out of range",
                                    ));
                                }
                                Fold::Value(_) | Fold::NotConst => {}
                            }
                            if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
                                ExprInfo::of(Ty::Bool)
                            } else {
                                ExprInfo::of(Ty::U64)
                            }
                        }
                        (Ty::F64, Ty::F64) => {
                            if matches!(
                                op,
                                BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr
                            ) {
                                return Err(self.error(
                                    expr.span,
                                    format!("operator `{}` is not supported on `f64`", op.as_str()),
                                ));
                            }
                            if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
                                ExprInfo::of(Ty::Bool)
                            } else {
                                ExprInfo::of(Ty::F64)
                            }
                        }
                        (Ty::U32, Ty::U32) => {
                            match fold_binary_u32(*op, left, right) {
                                Fold::Overflow => {
                                    return Err(self.error(
                                        expr.span,
                                        "arithmetic overflowed `u32`",
                                    ));
                                }
                                Fold::DivZero => {
                                    return Err(self.error(expr.span, "division by zero"));
                                }
                                Fold::ShiftRange => {
                                    return Err(self.error(
                                        expr.span,
                                        "shift count out of range",
                                    ));
                                }
                                Fold::Value(_) | Fold::NotConst => {}
                            }
                            if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
                                ExprInfo::of(Ty::Bool)
                            } else {
                                ExprInfo::of(Ty::U32)
                            }
                        }
                        (a, b) if matches!(a, Ty::Secret(_)) || matches!(b, Ty::Secret(_)) => {
                            return Err(self
                                .error(
                                    expr.span,
                                    "cannot compare `Secret<T>` with `==` or `!=`",
                                )
                                .with_hint("use `.ct_eq(&other)` for constant-time comparison or `.expose()` explicitly"));
                        }
                        (a, b) if matches!(a, Ty::I64 | Ty::U64 | Ty::U32) || matches!(b, Ty::I64 | Ty::U64 | Ty::U32) => {
                            return Err(self
                                .error(expr.span, mixed_int_operands_msg(*op, a, b))
                                .with_hint(format!("try an explicit `as {}` cast", a.display())));
                        }
                        _ => {
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "operator `{}` requires `i32` operands, found `{}` and `{}`",
                                    op.as_str(),
                                    lt.ty.display(),
                                    rt.ty.display()
                                ),
                            ));
                        }
                    },
                }
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_call_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Call {
                path,
                args,
                qual,
                param_tys,
                extern_c,
                type_args,
                inst_tys,
            } => {
                if path.segments == ["$format"] {
                    let mut types = Vec::new();
                    for arg in args {
                        let ty = self.check_expr(arg,None,Access::Read)?.ty;
                        if !matches!(ty, Ty::Str | Ty::OwnedStr | Ty::I32 | Ty::I64 | Ty::U64) {
                            return Err(self.error(arg.span,"interpolation requires str, String, i32, i64 or u64"));
                        }
                        types.push(ty);
                    }
                    *param_tys = Some(types);
                    *qual = Some(vec!["$format".into()]);
                    return Ok(ExprInfo::of(Ty::OwnedStr));
                }
                // M96: compile-time layout builtins `sizeof::<T>()` and `alignof::<T>()`.
                if path.segments.len() == 1
                    && (path.segments[0] == "sizeof" || path.segments[0] == "alignof")
                    && !self.tables.fns.contains_key(&path.segments[0])
                {
                    let bname = &path.segments[0];
                    if !args.is_empty() {
                        return Err(self.error(
                            args[0].span,
                            format!("`{bname}` takes no value arguments; use `{bname}::<T>()`"),
                        ));
                    }
                    if type_args.len() != 1 {
                        return Err(self.error(
                            path.span,
                            format!("`{bname}` takes exactly 1 type argument: `{bname}::<T>()`"),
                        ));
                    }
                    let t = resolve_type(
                        self.file,
                        self.src,
                        self.prefix,
                        &type_args[0].kind,
                        type_args[0].span,
                        self.tables,
                    )?;
                    fn is_layout_ty(ty: &Ty) -> bool {
                        match ty {
                            Ty::I32
                            | Ty::I64
                            | Ty::U32
                            | Ty::U64
                            | Ty::F64
                            | Ty::Bool
                            | Ty::Str
                            | Ty::Vec4i32
                            | Ty::Vec4f64
                            | Ty::Struct(_) => true,
                            Ty::Array { elem, .. } => is_layout_ty(elem),
                            _ => false,
                        }
                    }
                    if !is_layout_ty(&t) {
                        return Err(self.error(
                            type_args[0].span,
                            format!(
                                "`{bname}::<{}>()` only supports `i32`, `i64`, `u32`, `u64`, `f64`, `bool`, `str`, `vec4i32`, `vec4f64`, `[T; N]`, and structs",
                                t.display()
                            ),
                        ));
                    }
                    type_args[0].resolved = Some(t.clone());
                    *qual = Some(vec![if bname == "sizeof" {
                        "__sting_sizeof"
                    } else {
                        "__sting_alignof"
                    }
                    .into()]);
                    *param_tys = Some(Vec::new());
                    *extern_c = false;
                    *inst_tys = Some(vec![t]);
                    expr.ty = Some(Ty::I32);
                    if let Some(want) = expected {
                        if !assignable(want, &Ty::I32) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `i32`", want.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(Ty::I32));
                }
                // M66: `assert(cond)` accepting `bool` or `i32`, returning `()`.
                if path.segments.len() == 1 && path.segments[0] == "assert" {
                    if args.len() != 1 {
                        return Err(self.error(path.span, format!("`assert` expects 1 argument, found {}", args.len())));
                    }
                    let ci = self.check_expr(&mut args[0], None, Access::Value)?;
                    if !matches!(ci.ty, Ty::Bool | Ty::I32) {
                        return Err(self.error(
                            args[0].span,
                            format!("`assert` condition must be `bool` or `i32`, found `{}`", ci.ty.display()),
                        ));
                    }
                    let (line, col) = crate::span::line_col(self.src, expr.span.start as usize);
                    let loc = format!("{}:{line}:{col}", self.file);
                    args.push(Expr::new(ExprKind::Str(loc), expr.span));
                    *qual = Some(vec!["sting_assert_at".into()]);
                    *param_tys = Some(vec![ci.ty, Ty::Str]);
                    *extern_c = true;
                    expr.ty = Some(Ty::Unit);
                    if let Some(want) = expected {
                        if !assignable(want, &Ty::Unit) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `()`", want.display())));
                        }
                    }
                    return Ok(ExprInfo::of(Ty::Unit));
                }
                // M97: `Arena::new(cap_bytes)` (pure, zero capabilities, auto-Drop).
                if path.segments.len() == 2 && path.segments[0] == "Arena" && path.segments[1] == "new" {
                    if args.len() != 1 {
                        return Err(self.error(
                            path.span,
                            format!("`Arena::new` expects 1 capacity argument, found {}", args.len()),
                        ));
                    }
                    let ai = self.check_expr(&mut args[0], Some(&Ty::I32), Access::Value)?;
                    if ai.ty != Ty::I32 {
                        return Err(self.error(
                            args[0].span,
                            format!("`Arena::new` capacity must be `i32`, found `{}`", ai.ty.display()),
                        ));
                    }
                    *qual = Some(vec!["sting_arena_new".into()]);
                    *param_tys = Some(vec![Ty::I32]);
                    *extern_c = true;
                    expr.ty = Some(Ty::Arena);
                    if let Some(want) = expected {
                        if !assignable(want, &Ty::Arena) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `Arena`", want.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(Ty::Arena));
                }
                // M101: portable SIMD constructors `vec4i32::{new,splat}` and `vec4f64::{new,splat}`.
                if path.segments.len() == 2
                    && (path.segments[0] == "vec4i32" || path.segments[0] == "vec4f64")
                {
                    let is_i32 = path.segments[0] == "vec4i32";
                    let ty_name = path.segments[0].as_str();
                    let ret = if is_i32 { Ty::Vec4i32 } else { Ty::Vec4f64 };
                    let elem_ty = if is_i32 { Ty::I32 } else { Ty::F64 };
                    let m = path.segments[1].as_str();
                    let arity = match m {
                        "new" => 4,
                        "splat" => 1,
                        _ => {
                            return Err(self.error(
                                path.span,
                                format!("unknown associated function `{ty_name}::{m}`"),
                            ));
                        }
                    };
                    if args.len() != arity {
                        return Err(self.error(
                            path.span,
                            format!(
                                "`{ty_name}::{m}` expects {arity} argument(s), found {}",
                                args.len()
                            ),
                        ));
                    }
                    for arg in args.iter_mut() {
                        let ai = self.check_expr(arg, Some(&elem_ty), Access::Value)?;
                        if ai.ty != elem_ty {
                            return Err(self.error(
                                arg.span,
                                format!(
                                    "expected `{}`, found `{}`",
                                    elem_ty.display(),
                                    ai.ty.display()
                                ),
                            ));
                        }
                    }
                    *qual = Some(vec![format!("__sting_{ty_name}_{m}")]);
                    *param_tys = Some(vec![elem_ty; arity]);
                    *extern_c = false;
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `{}`", want.display(), ret.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                // M67: `String::new()` and `String::from(s)`.
                if path.segments.len() == 2 && path.segments[0] == "String" {
                    if path.segments[1] == "new" {
                        if !args.is_empty() {
                            return Err(self.error(args[0].span, "`String::new` takes no arguments"));
                        }
                        *qual = Some(vec!["sting_string_new".into()]);
                        *param_tys = Some(Vec::new());
                        *extern_c = true;
                        expr.ty = Some(Ty::OwnedStr);
                        if let Some(want) = expected {
                            if !assignable(want, &Ty::OwnedStr) {
                                return Err(self.error(expr.span, format!("expected `{}`, found `String`", want.display())));
                            }
                        }
                        return Ok(ExprInfo::of(Ty::OwnedStr));
                    }
                    if path.segments[1] == "from" {
                        if args.len() != 1 {
                            return Err(self.error(path.span, format!("`String::from` expects 1 argument, found {}", args.len())));
                        }
                        let ai = self.check_expr(&mut args[0], Some(&Ty::Str), Access::Value)?;
                        if ai.ty != Ty::Str {
                            return Err(self.error(
                                args[0].span,
                                format!("expected `str`, found `{}`", ai.ty.display()),
                            ));
                        }
                        *qual = Some(vec!["sting_string_from".into()]);
                        *param_tys = Some(vec![Ty::Str]);
                        *extern_c = true;
                        expr.ty = Some(Ty::OwnedStr);
                        if let Some(want) = expected {
                            if !assignable(want, &Ty::OwnedStr) {
                                return Err(self.error(expr.span, format!("expected `{}`, found `String`", want.display())));
                            }
                        }
                        return Ok(ExprInfo::of(Ty::OwnedStr));
                    }
                }
                // M63: `Vec::new()` (type-directed) and `Vec::new::<T>()`.
                if path.segments.len() == 2 && path.segments[0] == "Vec" && path.segments[1] == "new" {
                    if !args.is_empty() {
                        return Err(self.error(args[0].span, "`Vec::new` takes no arguments"));
                    }
                    let elem = if !type_args.is_empty() {
                        if type_args.len() != 1 {
                            return Err(self.error(
                                path.span,
                                format!("`Vec::new` takes 1 type argument, found {}", type_args.len()),
                            ));
                        }
                        let t = resolve_type(
                            self.file,
                            self.src,
                            self.prefix,
                            &type_args[0].kind,
                            type_args[0].span,
                            self.tables,
                        )?;
                        type_args[0].resolved = Some(t.clone());
                        t
                    } else if let Some(Ty::Vec(inner)) = expected {
                        (**inner).clone()
                    } else {
                        return Err(self.error(
                            path.span,
                            "cannot infer element type for `Vec::new()`; add a `: Vec<T>` annotation or use `Vec::new::<T>()`",
                        ));
                    };
                    if ty_contains_ref(&elem) {
                        return Err(self.error(path.span, "`Vec` of references is not supported"));
                    }
                    let vty = Ty::Vec(Box::new(elem.clone()));
                    *qual = Some(vec!["__sting_vec_new".into()]);
                    *param_tys = Some(Vec::new());
                    *extern_c = false;
                    *inst_tys = Some(vec![elem]);
                    expr.ty = Some(vty.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &vty) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), vty.display())));
                        }
                    }
                    return Ok(ExprInfo::of(vty));
                }
                // M105: explicit `unsafe`-only volatile MMIO intrinsics (`Capability::Proc`).
                if path.segments.len() == 1
                    && matches!(
                        path.segments[0].as_str(),
                        "volatile_read_u8"
                            | "volatile_write_u8"
                            | "volatile_read_u32"
                            | "volatile_write_u32"
                            | "volatile_read_u64"
                            | "volatile_write_u64"
                            | "addr_of_mut_u32"
                            | "addr_of_mut_u64"
                            | "memory_fence"
                    )
                {
                    let bname = path.segments[0].as_str();
                    if self.unsafe_depth == 0 {
                        return Err(self
                            .error(
                                path.span,
                                format!("`{bname}` requires an `unsafe` block"),
                            )
                            .with_hint("wrap volatile MMIO operations in an `unsafe { ... }` block"));
                    }
                    self.check_callee_caps(path.span, bname, Some(&[Capability::Proc]))?;
                    let (arg_tys, ret): (Vec<Ty>, Ty) = match bname {
                        "memory_fence" => (vec![], Ty::Unit),
                        "volatile_read_u8" | "volatile_read_u32" => (vec![Ty::U64], Ty::U32),
                        "volatile_write_u8" | "volatile_write_u32" => (vec![Ty::U64, Ty::U32], Ty::Unit),
                        "volatile_read_u64" => (vec![Ty::U64], Ty::U64),
                        "volatile_write_u64" => (vec![Ty::U64, Ty::U64], Ty::Unit),
                        "addr_of_mut_u32" => (
                            vec![Ty::Ref { inner: Box::new(Ty::U32), mutable: true }],
                            Ty::U64,
                        ),
                        "addr_of_mut_u64" => (
                            vec![Ty::Ref { inner: Box::new(Ty::U64), mutable: true }],
                            Ty::U64,
                        ),
                        _ => unreachable!(),
                    };
                    if args.len() != arg_tys.len() {
                        return Err(self.error(
                            path.span,
                            format!(
                                "`{bname}` expects {} argument(s), found {}",
                                arg_tys.len(),
                                args.len()
                            ),
                        ));
                    }
                    for (arg, want) in args.iter_mut().zip(arg_tys.iter()) {
                        let ai = self.check_expr(arg, Some(want), Access::Value)?;
                        if ai.ty != *want {
                            return Err(self.error(
                                arg.span,
                                format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                            ));
                        }
                    }
                    *qual = Some(vec![format!("__sting_{bname}")]);
                    *param_tys = Some(arg_tys);
                    *extern_c = false;
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `{}`", want.display(), ret.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                // M107: bounded thread-safe TCP socket builtins (`Capability::Net`).
                if path.segments.len() == 1
                    && matches!(
                        path.segments[0].as_str(),
                        "tcp_listen"
                            | "tcp_local_port"
                            | "tcp_accept"
                            | "tcp_connect"
                            | "tcp_read"
                            | "tcp_write"
                            | "tcp_set_timeout_ms"
                            | "tcp_close"
                    )
                {
                    let bname = path.segments[0].as_str();
                    self.check_callee_caps(path.span, bname, Some(&[Capability::Net]))?;
                    let res_i32 = Ty::Result { ok: Box::new(Ty::I32), err: Box::new(Ty::I32) };
                    let res_unit = Ty::Result { ok: Box::new(Ty::Unit), err: Box::new(Ty::I32) };
                    let (arg_tys, ret): (Vec<Ty>, Ty) = match bname {
                        "tcp_listen" => (vec![Ty::I32], res_i32),
                        "tcp_local_port" => (vec![Ty::I32], Ty::I32),
                        "tcp_accept" => (vec![Ty::I32], res_i32),
                        "tcp_connect" => (vec![Ty::Str, Ty::I32], res_i32),
                        "tcp_read" => (vec![Ty::I32, Ty::Buf, Ty::I32], res_i32),
                        "tcp_write" => (vec![Ty::I32, Ty::Buf, Ty::I32, Ty::I32], res_i32),
                        "tcp_set_timeout_ms" => (vec![Ty::I32, Ty::I32], res_unit),
                        "tcp_close" => (vec![Ty::I32], Ty::Unit),
                        _ => unreachable!(),
                    };
                    if args.len() != arg_tys.len() {
                        return Err(self.error(
                            path.span,
                            format!("`{bname}` expects {} argument(s), found {}", arg_tys.len(), args.len()),
                        ));
                    }
                    for (arg, want) in args.iter_mut().zip(arg_tys.iter()) {
                        let ai = self.check_expr(arg, Some(want), Access::Value)?;
                        if ai.ty != *want {
                            return Err(self.error(
                                arg.span,
                                format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                            ));
                        }
                    }
                    *qual = Some(vec![format!("__sting_{bname}")]);
                    *param_tys = Some(arg_tys);
                    *extern_c = true;
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `{}`", want.display(), ret.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                // M108: bounded UDP datagram builtins (`Capability::Net`, hosted C backend only).
                if path.segments.len() == 1
                    && matches!(
                        path.segments[0].as_str(),
                        "udp_bind" | "udp_local_port" | "udp_send_to" | "udp_recv_from" | "udp_close"
                    )
                {
                    let bname = path.segments[0].as_str();
                    self.check_callee_caps(path.span, bname, Some(&[Capability::Net]))?;
                    let res_i32 = Ty::Result { ok: Box::new(Ty::I32), err: Box::new(Ty::I32) };
                    let (arg_tys, ret): (Vec<Ty>, Ty) = match bname {
                        "udp_bind" => (vec![Ty::I32], res_i32),
                        "udp_local_port" => (vec![Ty::I32], Ty::I32),
                        "udp_send_to" => (vec![Ty::I32, Ty::Str, Ty::I32, Ty::Buf, Ty::I32, Ty::I32], res_i32),
                        "udp_recv_from" => (vec![Ty::I32, Ty::Buf, Ty::I32], res_i32),
                        "udp_close" => (vec![Ty::I32], Ty::Unit),
                        _ => unreachable!(),
                    };
                    if args.len() != arg_tys.len() {
                        return Err(self.error(
                            path.span,
                            format!("`{bname}` expects {} argument(s), found {}", arg_tys.len(), args.len()),
                        ));
                    }
                    for (arg, want) in args.iter_mut().zip(arg_tys.iter()) {
                        let ai = self.check_expr(arg, Some(want), Access::Value)?;
                        if ai.ty != *want {
                            return Err(self.error(
                                arg.span,
                                format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                            ));
                        }
                    }
                    *qual = Some(vec![format!("__sting_{bname}")]);
                    *param_tys = Some(arg_tys);
                    *extern_c = true;
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `{}`", want.display(), ret.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                // M108: pure `needs()` int/str conversion builtins (hosted C backend only).
                if path.segments.len() == 1
                    && matches!(
                        path.segments[0].as_str(),
                        "str_contains" | "i32_to_str" | "i64_to_str" | "u64_to_str" | "str_parse_i32" | "str_parse_i64"
                    )
                {
                    let bname = path.segments[0].as_str();
                    self.check_callee_caps(path.span, bname, Some(&[]))?;
                    let res_i32 = Ty::Result { ok: Box::new(Ty::I32), err: Box::new(Ty::I32) };
                    let res_i64 = Ty::Result { ok: Box::new(Ty::I64), err: Box::new(Ty::I32) };
                    let (arg_tys, ret, qname): (Vec<Ty>, Ty, &str) = match bname {
                        "str_contains" => (vec![Ty::Str, Ty::Str], Ty::Bool, "str_contains"),
                        "i32_to_str" => (vec![Ty::I32], Ty::OwnedStr, "__sting_conv_i32_to_str"),
                        "i64_to_str" => (vec![Ty::I64], Ty::OwnedStr, "__sting_conv_i64_to_str"),
                        "u64_to_str" => (vec![Ty::U64], Ty::OwnedStr, "__sting_conv_u64_to_str"),
                        "str_parse_i32" => (vec![Ty::Str], res_i32, "__sting_str_parse_i32"),
                        "str_parse_i64" => (vec![Ty::Str], res_i64, "__sting_str_parse_i64"),
                        _ => unreachable!(),
                    };
                    if args.len() != arg_tys.len() {
                        return Err(self.error(
                            path.span,
                            format!("`{bname}` expects {} argument(s), found {}", arg_tys.len(), args.len()),
                        ));
                    }
                    for (arg, want) in args.iter_mut().zip(arg_tys.iter()) {
                        let ai = self.check_expr(arg, Some(want), Access::Value)?;
                        if ai.ty != *want {
                            return Err(self.error(
                                arg.span,
                                format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                            ));
                        }
                    }
                    *qual = Some(vec![qname.into()]);
                    *param_tys = Some(arg_tys);
                    *extern_c = true;
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `{}`", want.display(), ret.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                // M94: `Channel::new(cap)` and `Channel::new::<T>(cap)`.
                if path.segments.len() == 2 && path.segments[0] == "Channel" && path.segments[1] == "new" {
                    self.check_callee_caps(
                        path.span,
                        "Channel::new",
                        Some(&[Capability::Concurrency]),
                    )?;
                    if args.len() != 1 {
                        return Err(self.error(expr.span, format!("`Channel::new` expects 1 capacity argument, found {}", args.len())));
                    }
                    let elem = if !type_args.is_empty() {
                        if type_args.len() != 1 {
                            return Err(self.error(path.span, format!("`Channel::new` takes 1 type argument, found {}", type_args.len())));
                        }
                        let t = resolve_type(self.file, self.src, self.prefix, &type_args[0].kind, type_args[0].span, self.tables)?;
                        type_args[0].resolved = Some(t.clone());
                        t
                    } else if let Some(Ty::Channel(inner)) = expected {
                        (**inner).clone()
                    } else {
                        return Err(self.error(
                            path.span,
                            "cannot infer element type for `Channel::new(...)`; add a `: Channel<T>` annotation or use `Channel::new::<T>(cap)`",
                        ));
                    };
                    if !ty_is_copy(&elem, self.tables)
                        || ty_contains_ref(&elem)
                        || ty_contains_fn(&elem, self.tables, &mut HashSet::new())
                        || ty_contains_slice(&elem, self.tables, &mut HashSet::new())
                    {
                        return Err(self.error(path.span, format!("`Channel<{}>` requires a `Copy` non-reference, non-closure element type", elem.display())));
                    }
                    let ci = self.check_expr(&mut args[0], Some(&Ty::I32), Access::Value)?;
                    if ci.ty != Ty::I32 {
                        return Err(self.error(args[0].span, format!("`Channel::new` capacity must be `i32`, found `{}`", ci.ty.display())));
                    }
                    let cty = Ty::Channel(Box::new(elem.clone()));
                    *qual = Some(vec!["__sting_chan_new".into()]);
                    *param_tys = Some(vec![Ty::I32]);
                    *extern_c = false;
                    *inst_tys = Some(vec![elem]);
                    expr.ty = Some(cty.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &cty) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), cty.display())));
                        }
                    }
                    return Ok(ExprInfo::of(cty));
                }
                // M93: `Secret::new(val)` and `Secret::new::<T>(val)`.
                if path.segments.len() == 2 && path.segments[0] == "Secret" && path.segments[1] == "new" {
                    if args.len() != 1 {
                        return Err(self.error(expr.span, format!("`Secret::new` expects 1 argument, found {}", args.len())));
                    }
                    let hint_ty = if !type_args.is_empty() {
                        if type_args.len() != 1 {
                            return Err(self.error(path.span, format!("`Secret::new` takes 1 type argument, found {}", type_args.len())));
                        }
                        let t = resolve_type(self.file, self.src, self.prefix, &type_args[0].kind, type_args[0].span, self.tables)?;
                        type_args[0].resolved = Some(t.clone());
                        Some(t)
                    } else if let Some(Ty::Secret(inner)) = expected {
                        Some((**inner).clone())
                    } else {
                        None
                    };
                    let ai = self.check_expr(&mut args[0], hint_ty.as_ref(), Access::Value)?;
                    let inner = hint_ty.unwrap_or(ai.ty.clone());
                    if !assignable(&inner, &ai.ty) {
                        return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", inner.display(), ai.ty.display())));
                    }
                    let ok = match &inner {
                        Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::Bool | Ty::Str | Ty::OwnedStr | Ty::Buf => true,
                        Ty::Array { elem, .. } => matches!(elem.as_ref(), Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::Bool),
                        _ => false,
                    };
                    if !ok {
                        return Err(self.error(args[0].span, format!("`Secret<{}>` is not supported", inner.display())));
                    }
                    let sty = Ty::Secret(Box::new(inner.clone()));
                    *qual = Some(vec!["__sting_secret_new".into()]);
                    *param_tys = Some(vec![inner.clone()]);
                    *extern_c = false;
                    *inst_tys = Some(vec![inner]);
                    expr.ty = Some(sty.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &sty) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), sty.display())));
                        }
                    }
                    return Ok(ExprInfo::of(sty));
                }
                // M74: `Map::new()` (type-directed) and `Map::new::<K, V>()`.
                if path.segments.len() == 2 && path.segments[0] == "Map" && path.segments[1] == "new" {
                    if !args.is_empty() {
                        return Err(self.error(args[0].span, "`Map::new` takes no arguments"));
                    }
                    let (kty, vty) = if !type_args.is_empty() {
                        if type_args.len() != 2 {
                            return Err(self.error(
                                path.span,
                                format!("`Map::new` takes 2 type arguments, found {}", type_args.len()),
                            ));
                        }
                        let k = resolve_type(
                            self.file,
                            self.src,
                            self.prefix,
                            &type_args[0].kind,
                            type_args[0].span,
                            self.tables,
                        )?;
                        let v = resolve_type(
                            self.file,
                            self.src,
                            self.prefix,
                            &type_args[1].kind,
                            type_args[1].span,
                            self.tables,
                        )?;
                        type_args[0].resolved = Some(k.clone());
                        type_args[1].resolved = Some(v.clone());
                        (k, v)
                    } else if let Some(Ty::Map(k, v)) = expected {
                        ((**k).clone(), (**v).clone())
                    } else {
                        return Err(self.error(
                            path.span,
                            "cannot infer types for `Map::new()`; add a `: Map<K, V>` annotation or use `Map::new::<K, V>()`",
                        ));
                    };
                    if !matches!(kty, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::Str) {
                        return Err(self.error(
                            path.span,
                            format!(
                                "`Map` key type must be `i32`, `i64`, `u32`, `u64`, or `str`, found `{}`",
                                kty.display()
                            ),
                        ));
                    }
                    if ty_contains_ref(&vty) {
                        return Err(self.error(path.span, "`Map` value type cannot contain references"));
                    }
                    let mty = Ty::Map(Box::new(kty.clone()), Box::new(vty.clone()));
                    *qual = Some(vec!["__sting_map_new".into()]);
                    *param_tys = Some(Vec::new());
                    *extern_c = false;
                    *inst_tys = Some(vec![kty, vty]);
                    expr.ty = Some(mty.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &mty) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), mty.display())));
                        }
                    }
                    return Ok(ExprInfo::of(mty));
                }
                if path.segments.len() == 1 {
                    if let Some(var) = self.lookup(&path.segments[0]) {
                        if let Ty::Fn { params, ret } = var.ty.clone() {
                            let fname = path.segments[0].clone();
                            let var_id = var.id;
                            let var_depth = var.scope_depth;
                            let var_ty = var.ty.clone();
                            if !self.closure_frames.is_empty() {
                                for (base_depth, caps) in self.closure_frames.iter_mut() {
                                    if var_depth < *base_depth && !caps.iter().any(|(cn, _)| cn == &fname) {
                                        caps.push((fname.clone(), var_ty.clone()));
                                    }
                                }
                            }
                            if params.len() != args.len() {
                                return Err(self.error(
                                    expr.span,
                                    format!(
                                        "closure `{fname}` takes {} argument(s), but {} were given",
                                        params.len(),
                                        args.len()
                                    ),
                                ));
                            }
                            self.temp_level += 1;
                            for (arg, want) in args.iter_mut().zip(params.iter()) {
                                let prev_allow = self.allow_reborrow;
                                self.allow_reborrow = matches!(want, Ty::Ref { .. });
                                let got = self.check_expr(arg, Some(want), Access::Value);
                                self.allow_reborrow = prev_allow;
                                let got = match got {
                                    Ok(v) => v,
                                    Err(e) => {
                                        self.temp_level -= 1;
                                        self.drop_temps_to(self.temp_level);
                                        return Err(e);
                                    }
                                };
                                if !assignable(want, &got.ty) {
                                    self.temp_level -= 1;
                                    self.drop_temps_to(self.temp_level);
                                    return Err(self.error(
                                        arg.span,
                                        format!("expected `{}`, found `{}`", want.display(), got.ty.display()),
                                    ));
                                }
                            }
                            self.temp_level -= 1;
                            self.drop_temps_to(self.temp_level);
                            check_call_reborrow_aliasing(self.file, self.src, args, &params)?;
                            if self.caller_caps.is_some()
                                && !self.local_checked_fn_vars.contains(&var_id)
                            {
                                self.check_callee_caps(path.span, &fname, None)?;
                            }
                            *qual = Some(vec!["__sting_fn_call".into(), fname]);
                            *param_tys = Some(params);
                            *extern_c = false;
                            *inst_tys = None;
                            let ret_ty = *ret;
                            expr.ty = Some(ret_ty.clone());
                            if let Some(want) = expected {
                                if !assignable(want, &ret_ty) {
                                    return Err(self.error(
                                        expr.span,
                                        format!("expected `{}`, found `{}`", want.display(), ret_ty.display()),
                                    ));
                                }
                            }
                            return Ok(ExprInfo::of(ret_ty));
                        }
                    }
                }
                let sig = resolve_fn(self.file, self.src, self.prefix, path, self.tables)?;
                let is_local_assoc = sig.qual.len() >= 2 && {
                    let owner = &sig.qual[..sig.qual.len() - 1];
                    let ok = key(owner);
                    (self.tables.structs.contains_key(&ok) || self.tables.enums.contains_key(&ok))
                        && visible_here(self.prefix, owner)
                };
                if !sig.vis_pub && !visible_here(self.prefix, &sig.qual) && !is_local_assoc {
                    return Err(self.error(
                        path.span,
                        format!("function `{}` is private", path.join()),
                    ));
                }
                self.check_callee_caps(path.span, &path.join(), sig.needs.as_deref())?;
                // The callback runs on multiple worker threads. Its environment
                // must be empty and the checker must see the entire closure.
                if sig.qual == ["http_serve_concurrent"] && args.len() == 4
                    && matches!(args[3].kind, ExprKind::Closure { .. })
                {
                    if !type_args.is_empty() {
                        return Err(self.error(path.span, "http_serve_concurrent is not generic"));
                    }
                    for a in &mut args[..3] {
                        self.check_expr(a, Some(&Ty::I32), Access::Value)?;
                    }
                    let cb = Ty::Fn { params: vec![Ty::Str, Ty::Str], ret: Box::new(Ty::Str) };
                    let prev = self.caller_caps.replace(Vec::new());
                    let result = self.check_expr(&mut args[3], Some(&cb), Access::Value);
                    self.caller_caps = prev;
                    result?;
                    if self.expr_is_capturing(&args[3]) {
                        return Err(self.error(args[3].span, "HTTP route callback cannot capture variables"));
                    }
                    *qual = Some(vec!["sting_http_serve_routes".into()]);
                    *param_tys = Some(vec![Ty::I32, Ty::I32, Ty::I32, cb]);
                    *extern_c = true;
                    *inst_tys = None;
                    return Ok(ExprInfo::of(Ty::I32));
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
                let mut prechecked_args: Option<Vec<ExprInfo>> = None;
                let (params, ret, inst) = if !sig.type_params.is_empty() {
                    let tmpl = sig.template.as_ref().unwrap().clone();
                    let inst = if type_args.is_empty() {
                        // M100: turbofish-free generic type inference from argument types.
                        fn unify_tk(
                            pat: &TypeKind,
                            actual: &Ty,
                            tps: &[String],
                            out: &mut HashMap<String, Ty>,
                        ) -> Result<(), (String, Ty, Ty)> {
                            match (pat, actual) {
                                (TypeKind::Named(p), act)
                                    if p.segments.len() == 1 && tps.contains(&p.segments[0]) =>
                                {
                                    let tp = &p.segments[0];
                                    if let Some(prev) = out.get(tp) {
                                        if prev != act {
                                            return Err((tp.clone(), prev.clone(), act.clone()));
                                        }
                                    } else {
                                        out.insert(tp.clone(), act.clone());
                                    }
                                    Ok(())
                                }
                                (TypeKind::Ref { inner: pi, .. }, Ty::Ref { inner: ai, .. }) => {
                                    unify_tk(pi, ai, tps, out)
                                }
                                (TypeKind::Array { elem: pe, .. }, Ty::Array { elem: ae, .. }) => {
                                    unify_tk(pe, ae, tps, out)
                                }
                                (TypeKind::Slice { elem: pe }, Ty::Slice { elem: ae }) => {
                                    unify_tk(pe, ae, tps, out)
                                }
                                (TypeKind::App { path: pp, args: pa }, Ty::Option(ai))
                                    if pp.segments.len() == 1 && pp.segments[0] == "Option" && pa.len() == 1 =>
                                {
                                    unify_tk(&pa[0], ai, tps, out)
                                }
                                (TypeKind::App { path: pp, args: pa }, Ty::Vec(ai))
                                    if pp.segments.len() == 1 && pp.segments[0] == "Vec" && pa.len() == 1 =>
                                {
                                    unify_tk(&pa[0], ai, tps, out)
                                }
                                (TypeKind::App { path: pp, args: pa }, Ty::Channel(ai))
                                    if pp.segments == ["Channel"] && pa.len() == 1 =>
                                {
                                    unify_tk(&pa[0], ai, tps, out)
                                }
                                (TypeKind::App { path: pp, args: pa }, Ty::Secret(ai))
                                    if pp.segments == ["Secret"] && pa.len() == 1 =>
                                {
                                    unify_tk(&pa[0], ai, tps, out)
                                }
                                (TypeKind::App { path: pp, args: pa }, Ty::Result { ok, err })
                                    if pp.segments.len() == 1 && pp.segments[0] == "Result" && pa.len() == 2 =>
                                {
                                    unify_tk(&pa[0], ok, tps, out)?;
                                    unify_tk(&pa[1], err, tps, out)
                                }
                                (TypeKind::App { path: pp, args: pa }, Ty::Map(k, v))
                                    if pp.segments.len() == 1 && pp.segments[0] == "Map" && pa.len() == 2 =>
                                {
                                    unify_tk(&pa[0], k, tps, out)?;
                                    unify_tk(&pa[1], v, tps, out)
                                }
                                (TypeKind::App { path: pp, args: pa }, Ty::Inst { path: ap, args: aa })
                                    if pp.segments.last() == ap.last() && pa.len() == aa.len() =>
                                {
                                    for (pt, at) in pa.iter().zip(aa.iter()) {
                                        unify_tk(pt, at, tps, out)?;
                                    }
                                    Ok(())
                                }
                                (TypeKind::Fn { params: pp, ret: pr }, Ty::Fn { params: ap, ret: ar })
                                    if pp.len() == ap.len() =>
                                {
                                    for (pt, at) in pp.iter().zip(ap.iter()) {
                                        unify_tk(pt, at, tps, out)?;
                                    }
                                    unify_tk(pr, ar, tps, out)
                                }
                                _ => Ok(()),
                            }
                        }
                        self.temp_level += 1;
                        let mut got_infos = Vec::with_capacity(args.len());
                        for (arg, p) in args.iter_mut().zip(tmpl.params.iter()) {
                            let prev_allow = self.allow_reborrow;
                            self.allow_reborrow = matches!(p.ty.kind, TypeKind::Ref { .. });
                            let got = self.check_expr(arg, None, Access::Value);
                            self.allow_reborrow = prev_allow;
                            got_infos.push(got?);
                        }
                        let mut bindings: HashMap<String, Ty> = HashMap::new();
                        for (info, p) in got_infos.iter().zip(tmpl.params.iter()) {
                            if let Err((tp, prev, act)) = unify_tk(&p.ty.kind, &info.ty, &sig.type_params, &mut bindings) {
                                self.temp_level -= 1;
                                return Err(self
                                    .error(
                                        path.span,
                                        format!(
                                            "conflicting inferred types for type parameter `{tp}`: `{}` vs `{}`",
                                            prev.display(),
                                            act.display()
                                        ),
                                    )
                                    .with_hint("specify explicit type arguments with `::<...>`"));
                            }
                        }
                        let mut inferred = Vec::with_capacity(sig.type_params.len());
                        for tp in &sig.type_params {
                            let Some(ty) = bindings.get(tp) else {
                                self.temp_level -= 1;
                                return Err(self
                                    .error(
                                        path.span,
                                        format!(
                                            "missing type argument for `{}`; expected `{}::<{}>`",
                                            path.join(),
                                            path.join(),
                                            sig.type_params.join(", ")
                                        ),
                                    )
                                    .with_hint("specify explicit type arguments with `::<...>`"));
                            };
                            inferred.push(ty.clone());
                        }
                        prechecked_args = Some(got_infos);
                        inferred
                    } else {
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
                        inst
                    };
                    let mut map = HashMap::new();
                    for (p, a) in sig.type_params.iter().zip(inst.iter()) {
                        map.insert(p.clone(), ty_to_kind(a));
                    }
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
                let had_prechecked = prechecked_args.is_some();
                if !had_prechecked {
                    self.temp_level += 1;
                }
                let mut call_slice: Option<u32> = None;
                let mut ref_arg_place: Option<Place> = None;
                let mut ref_arg_mut: bool = false;
                let mut pre_iter = prechecked_args.into_iter().flatten();
                for (arg, want) in args.iter_mut().zip(params.iter()) {
                    let got = if had_prechecked {
                        pre_iter.next().expect("prechecked arg")
                    } else {
                        let prev_allow = self.allow_reborrow;
                        self.allow_reborrow = matches!(want, Ty::Ref { .. });
                        let g = self.check_expr(arg, Some(want), Access::Value);
                        self.allow_reborrow = prev_allow;
                        g?
                    };
                    if let Ty::Ref { mutable: pm, .. } = want {
                        if ref_arg_place.is_none() {
                            ref_arg_mut = *pm;
                            ref_arg_place = got.borrowed.clone().or_else(|| {
                                got.ref_from.and_then(|fid| {
                                    self.loans
                                        .iter()
                                        .find(|l| l.holder == Some(fid))
                                        .and_then(|l| {
                                            self.lookup_id(l.target).map(|v| Place {
                                                var_id: l.target,
                                                name: String::new(),
                                                field: l.field.clone(),
                                                lifetime: v.scope_depth,
                                            })
                                        })
                                        .or_else(|| {
                                            self.lookup_id(fid).map(|v| Place {
                                                var_id: fid,
                                                name: String::new(),
                                                field: None,
                                                lifetime: v.scope_depth,
                                            })
                                        })
                                })
                            });
                        }
                    }
                    if !assignable(want, &got.ty) {
                        self.temp_level -= 1;
                        if matches!(got.ty, Ty::Secret(_))
                            && sig.needs.as_deref().is_some_and(|cs| {
                                cs.iter().any(|c| matches!(c, Capability::Io | Capability::Fs | Capability::Net))
                            })
                        {
                            return Err(self
                                .error(
                                    arg.span,
                                    format!(
                                        "cannot pass `{}` to I/O, filesystem, or network function `{}`",
                                        got.ty.display(),
                                        path.join()
                                    ),
                                )
                                .with_hint("call `.expose()` explicitly only at an audited boundary"));
                        }
                        return Err(self.error(
                            arg.span,
                            format!(
                                "expected `{}`, found `{}`",
                                want.display(),
                                got.ty.display()
                            ),
                        ));
                    }
                    // A callee can only return a slice derived from its
                    // arguments (returning local storage is rejected in the
                    // callee); propagate the deepest argument origin.
                    call_slice = deeper_depth(call_slice, got.slice_depth);
                }
                self.temp_level -= 1;
                self.drop_temps_to(self.temp_level);
                check_call_reborrow_aliasing(self.file, self.src, args, &params)?;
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
                let slice_depth = if matches!(ret, Ty::Array { .. }) {
                    Some(self.depth())
                } else if ty_contains_slice(&ret, self.tables, &mut HashSet::new()) {
                    call_slice
                } else {
                    None
                };
                let mut ret_info = ExprInfo::of(ret.clone()).with_slice_depth(slice_depth);
                if let Ty::Ref { mutable: ret_mut, .. } = &ret {
                    if let Some(src_place) = ref_arg_place {
                        self.loans.push(Loan {
                            target: src_place.var_id,
                            holder: None,
                            level: self.temp_level,
                            mutable: *ret_mut || ref_arg_mut,
                            field: src_place.field.clone(),
                            place: None,
                        });
                        ret_info.borrowed = Some(src_place);
                    }
                }
                ret_info
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_spawn_expr(
        &mut self,
        expr: &mut Expr,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Spawn {
                path,
                args,
                param_tys,
                qual,
                extern_c,
                id: spawn_id,
            } => {
                if path.segments.len() == 1 {
                    if let Some(var) = self.lookup(&path.segments[0]) {
                        if matches!(var.ty, Ty::Fn { .. }) {
                            return Err(self.error(
                                path.span,
                                "cannot spawn a closure; pass a top-level function",
                            ));
                        }
                    }
                }
                let sig = resolve_fn(self.file, self.src, self.prefix, path, self.tables)?;
                let is_local_assoc = sig.qual.len() >= 2 && {
                    let owner = &sig.qual[..sig.qual.len() - 1];
                    let ok = key(owner);
                    (self.tables.structs.contains_key(&ok) || self.tables.enums.contains_key(&ok))
                        && visible_here(self.prefix, owner)
                };
                if !sig.vis_pub && !visible_here(self.prefix, &sig.qual) && !is_local_assoc {
                    return Err(self.error(
                        path.span,
                        format!("function `{}` is private", path.join()),
                    ));
                }
                if path.join() == "main" || sig.qual == ["main"] {
                    return Err(self.error(path.span, "cannot spawn `main`"));
                }
                self.check_callee_caps(
                    path.span,
                    "spawn",
                    Some(&[Capability::Concurrency]),
                )?;
                self.check_callee_caps(path.span, &path.join(), sig.needs.as_deref())?;
                if !sig.type_params.is_empty() {
                    return Err(self.error(
                        path.span,
                        format!("cannot spawn generic function `{}`", path.join()),
                    ));
                }
                let nparams = sig.params.len();
                if nparams != args.len() {
                    return Err(self.error(
                        expr.span,
                        format!(
                            "spawn function `{}` expects {} argument(s), found {}",
                            path.join(),
                            nparams,
                            args.len()
                        ),
                    ));
                }
                for (arg, want) in args.iter_mut().zip(sig.params.iter()) {
                    let got = self.check_expr(arg, Some(want), Access::Value)?;
                    if !assignable(want, &got.ty) {
                        return Err(self.error(
                            arg.span,
                            format!("expected `{}`, found `{}`", want.display(), got.ty.display()),
                        ));
                    }
                    if !ty_is_copy(want, self.tables)
                        || ty_contains_ref(want)
                        || ty_contains_fn(want, self.tables, &mut HashSet::new())
                        || ty_contains_slice(want, self.tables, &mut HashSet::new())
                    {
                        return Err(self.error(
                            arg.span,
                            format!(
                                "spawn argument must be a `Copy` non-reference, non-closure type, found `{}`",
                                want.display()
                            ),
                        ));
                    }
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
                *param_tys = Some(sig.params.clone());
                *qual = Some(sig.qual.clone());
                *extern_c = sig.extern_c;
                *spawn_id = if args.is_empty() {
                    None
                } else {
                    Some(NEXT_SPAWN_ID.with(|c| {
                        let v = c.get();
                        c.set(v + 1);
                        v
                    }))
                };
                ExprInfo::of(Ty::I32)
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_method_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::MethodCall {
                base,
                method,
                method_span,
                args,
                callee,
                param_tys,
            } => {
                // M63: built-in methods on `Vec<T>` (`push`, `pop`, `len`,
                // `is_empty`, `clear`, `free`).
                let is_str_method = matches!(
                    method.as_str(),
                    "push_str" | "push_byte" | "as_str" | "len" | "is_empty" | "clear" | "free" | "is_utf8" | "char_count"
                );
                let is_vec_method = matches!(
                    method.as_str(),
                    "push" | "pop" | "remove" | "len" | "is_empty" | "clear" | "free"
                        | "contains" | "sum" | "min" | "max"
                        | "map" | "filter" | "fold" | "any" | "all" | "for_each"
                );
                let is_secret_method = matches!(method.as_str(), "expose" | "wipe" | "ct_eq");
                let is_arena_method = matches!(
                    method.as_str(),
                    "used"
                        | "cap"
                        | "remaining"
                        | "reset"
                        | "free"
                        | "push_u8"
                        | "push_i32_le"
                        | "push_u32_le"
                        | "push_i64_le"
                        | "push_str"
                        | "get_u8"
                        | "get_i32_le"
                        | "get_u32_le"
                        | "get_i64_le"
                        | "slice_str"
                );
                let is_chan_method = matches!(method.as_str(), "send" | "recv" | "close" | "free");
                let is_opt_res_method = matches!(
                    method.as_str(),
                    "unwrap" | "unwrap_err" | "unwrap_or" | "is_some" | "is_none" | "is_ok" | "is_err"
                );
                let is_map_method = matches!(
                    method.as_str(),
                    "insert" | "get" | "get_or" | "contains" | "remove" | "len" | "is_empty" | "clear" | "free"
                );
                let is_buf_method = matches!(
                    method.as_str(),
                    "len" | "get" | "set" | "push" | "clear" | "free"
                        | "u16_le" | "u32_le" | "put_u16_le" | "put_u32_le"
                );
                let is_inherent_method = self
                    .tables
                    .impls
                    .iter()
                    .any(|e| e.is_inherent && e.method_name == *method);
                let recv = if is_vec_method || is_opt_res_method || is_map_method || is_str_method || is_buf_method || is_secret_method || is_chan_method || is_arena_method || is_inherent_method {
                    self.check_expr(base, None, Access::Read)?
                } else {
                    self.check_expr(base, None, Access::Value)?
                };
                // M70: built-in methods on `Buf`, forwarding directly to `buf_*` C runtime.
                if recv.ty == Ty::Buf && is_buf_method {
                    let (fn_name, arg_tys, ret): (&str, Vec<Ty>, Ty) = match method.as_str() {
                        "len" => ("buf_len", vec![], Ty::I32),
                        "clear" => ("buf_clear", vec![], Ty::I32),
                        "free" => ("buf_free", vec![], Ty::I32),
                        "get" => ("buf_get", vec![Ty::I32], Ty::I32),
                        "push" => ("buf_push", vec![Ty::I32], Ty::I32),
                        "set" => ("buf_set", vec![Ty::I32, Ty::I32], Ty::I32),
                        "u16_le" => ("buf_u16_le", vec![Ty::I32], Ty::I64),
                        "u32_le" => ("buf_u32_le", vec![Ty::I32], Ty::I64),
                        "put_u16_le" => ("buf_put_u16_le", vec![Ty::I32, Ty::U32], Ty::I32),
                        "put_u32_le" => ("buf_put_u32_le", vec![Ty::I32, Ty::U32], Ty::I32),
                        _ => unreachable!(),
                    };
                    if args.len() != arg_tys.len() {
                        return Err(self.error(
                            *method_span,
                            format!("`Buf::{method}` expects {} argument(s), found {}", arg_tys.len(), args.len()),
                        ));
                    }
                    for (arg, want) in args.iter_mut().zip(arg_tys.iter()) {
                        let ai = self.check_expr(arg, Some(want), Access::Value)?;
                        if ai.ty != *want {
                            return Err(self.error(
                                arg.span,
                                format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                            ));
                        }
                    }
                    let mut pts = vec![Ty::Buf];
                    pts.extend(arg_tys);
                    *callee = Some(vec!["__sting_buf_method".into(), fn_name.into()]);
                    *param_tys = Some(pts);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                // M101: portable SIMD methods on `vec4i32` / `vec4f64` (by value).
                if matches!(&recv.ty, Ty::Vec4i32 | Ty::Vec4f64) {
                    let is_i32 = matches!(&recv.ty, Ty::Vec4i32);
                    let ty_name = if is_i32 { "vec4i32" } else { "vec4f64" };
                    let elem_ty = if is_i32 { Ty::I32 } else { Ty::F64 };
                    let vec_ty = if is_i32 { Ty::Vec4i32 } else { Ty::Vec4f64 };
                    let (arg_tys, ret): (Vec<Ty>, Ty) = match method.as_str() {
                        "add" | "sub" | "mul" => (vec![vec_ty.clone()], vec_ty),
                        "div" if !is_i32 => (vec![vec_ty.clone()], vec_ty),
                        "lane" => (vec![Ty::I32], elem_ty),
                        "sum" => (vec![], elem_ty),
                        "dot" => (vec![vec_ty], elem_ty),
                        _ => {
                            return Err(self.error(
                                *method_span,
                                format!("no method `{method}` on type `{ty_name}`"),
                            ));
                        }
                    };
                    if args.len() != arg_tys.len() {
                        return Err(self.error(
                            *method_span,
                            format!(
                                "`{ty_name}::{method}` expects {} argument(s), found {}",
                                arg_tys.len(),
                                args.len()
                            ),
                        ));
                    }
                    for (arg, want) in args.iter_mut().zip(arg_tys.iter()) {
                        let ai = self.check_expr(arg, Some(want), Access::Value)?;
                        if ai.ty != *want {
                            return Err(self.error(
                                arg.span,
                                format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                            ));
                        }
                    }
                    *callee = Some(vec![format!("__sting_{ty_name}_method"), method.clone()]);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(
                                expr.span,
                                format!("expected `{}`, found `{}`", want.display(), ret.display()),
                            ));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                let is_arena_recv = match &recv.ty {
                    Ty::Arena => true,
                    Ty::Ref { inner, .. } => matches!(inner.as_ref(), Ty::Arena),
                    _ => false,
                };
                if is_arena_recv {
                    let needs_mut = matches!(
                        method.as_str(),
                        "reset"
                            | "free"
                            | "push_u8"
                            | "push_i32_le"
                            | "push_u32_le"
                            | "push_i64_le"
                            | "push_str"
                    );
                    if needs_mut {
                        match &recv.ty {
                            Ty::Ref { mutable: false, .. } => {
                                return Err(self.error(*method_span, format!("cannot call mutating method `{method}` on `&Arena`")));
                            }
                            Ty::Ref { mutable: true, .. } => {}
                            _ => {
                                let (_, writable, root_id, root_name) = self.check_place_writable(base, *method_span)?;
                                if !writable {
                                    return Err(self.error(*method_span, format!("cannot call mutating method `{method}` on immutable `{root_name}`; use `let mut`")));
                                }
                                if self.is_borrowed(root_id) {
                                    return Err(self.error(*method_span, format!("cannot call `{method}` on `{root_name}` because it is borrowed")));
                                }
                            }
                        }
                    }
                    let (arg_tys, ret): (Vec<Ty>, Ty) = match method.as_str() {
                        "used" | "cap" | "remaining" => (vec![], Ty::I32),
                        "reset" | "free" => (vec![], Ty::Unit),
                        "push_u8" | "push_i32_le" => (vec![Ty::I32], Ty::I32),
                        "push_u32_le" => (vec![Ty::U32], Ty::I32),
                        "push_i64_le" => (vec![Ty::I64], Ty::I32),
                        "push_str" => (vec![Ty::Str], Ty::I32),
                        "get_u8" | "get_i32_le" => (vec![Ty::I32], Ty::I32),
                        "get_u32_le" => (vec![Ty::I32], Ty::U32),
                        "get_i64_le" => (vec![Ty::I32], Ty::I64),
                        "slice_str" => (vec![Ty::I32, Ty::I32], Ty::OwnedStr),
                        _ => {
                            return Err(self.error(*method_span, format!("no method `{method}` on type `Arena`")));
                        }
                    };
                    if args.len() != arg_tys.len() {
                        return Err(self.error(
                            *method_span,
                            format!("`Arena::{method}` expects {} argument(s), found {}", arg_tys.len(), args.len()),
                        ));
                    }
                    for (arg, want) in args.iter_mut().zip(arg_tys.iter()) {
                        let ai = self.check_expr(arg, Some(want), Access::Value)?;
                        if ai.ty != *want {
                            return Err(self.error(
                                arg.span,
                                format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                            ));
                        }
                    }
                    *callee = Some(vec!["__sting_arena_method".into(), method.clone()]);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                let is_owned_str = match &recv.ty {
                    Ty::OwnedStr => true,
                    Ty::Ref { inner, .. } => matches!(inner.as_ref(), Ty::OwnedStr),
                    _ => false,
                };
                if is_owned_str {
                    let needs_mut = matches!(method.as_str(), "push_str" | "push_byte" | "clear" | "free");
                    if needs_mut {
                        match &recv.ty {
                            Ty::Ref { mutable: false, .. } => {
                                return Err(self.error(*method_span, format!("cannot call mutating method `{method}` on `&String`")));
                            }
                            Ty::Ref { mutable: true, .. } => {}
                            _ => {
                                let (_, writable, root_id, root_name) = self.check_place_writable(base, *method_span)?;
                                if !writable {
                                    return Err(self.error(*method_span, format!("cannot call mutating method `{method}` on immutable `{root_name}`; use `let mut`")));
                                }
                                if self.is_borrowed(root_id) {
                                    return Err(self.error(*method_span, format!("cannot call `{method}` on `{root_name}` because it is borrowed")));
                                }
                            }
                        }
                    }
                    let ret = match method.as_str() {
                        "push_str" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, "`String::push_str` expects 1 argument"));
                            }
                            let ai = self.check_expr(&mut args[0], Some(&Ty::Str), Access::Value)?;
                            if ai.ty != Ty::Str {
                                return Err(self.error(args[0].span, format!("expected `str`, found `{}`", ai.ty.display())));
                            }
                            Ty::Unit
                        }
                        "push_byte" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, "`String::push_byte` expects 1 argument"));
                            }
                            let ai = self.check_expr(&mut args[0], Some(&Ty::I32), Access::Value)?;
                            if ai.ty != Ty::I32 {
                                return Err(self.error(args[0].span, format!("expected `i32`, found `{}`", ai.ty.display())));
                            }
                            Ty::Unit
                        }
                        "as_str" => {
                            if !args.is_empty() { return Err(self.error(args[0].span, "`String::as_str` takes no arguments")); }
                            Ty::Str
                        }
                        "len" | "char_count" => {
                            if !args.is_empty() { return Err(self.error(args[0].span, format!("`String::{method}` takes no arguments"))); }
                            Ty::I32
                        }
                        "is_empty" | "is_utf8" => {
                            if !args.is_empty() { return Err(self.error(args[0].span, format!("`String::{method}` takes no arguments"))); }
                            Ty::Bool
                        }
                        "clear" | "free" => {
                            if !args.is_empty() { return Err(self.error(args[0].span, format!("`String::{method}` takes no arguments"))); }
                            Ty::Unit
                        }
                        _ => {
                            return Err(self.error(*method_span, format!("no method `{method}` on type `String`")));
                        }
                    };
                    *callee = Some(vec!["__sting_string_method".into(), method.clone()]);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                let vec_elem = match &recv.ty {
                    Ty::Vec(e) => Some((**e).clone()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Vec(e) => Some((**e).clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(elem) = vec_elem {
                    // Pipelines read through &Vec and pass each element by value.
                    // A shallow copy of an owner would alias the source allocation.
                    if matches!(method.as_str(), "map" | "filter" | "fold" | "any" | "all" | "for_each")
                        && !ty_is_copy(&elem, self.tables)
                    {
                        return Err(self.error(*method_span, format!("Vec::{method} requires a `Copy` element type")));
                    }
                    let needs_mut = matches!(method.as_str(), "push" | "pop" | "remove" | "clear" | "free");
                    if needs_mut {
                        match &recv.ty {
                            Ty::Ref { mutable: false, .. } => {
                                return Err(self.error(
                                    *method_span,
                                    format!("cannot call mutating method `{method}` on shared reference `&Vec<{}>`", elem.display()),
                                ));
                            }
                            Ty::Ref { mutable: true, .. } => {}
                            _ => {
                                let (_, writable, root_id, root_name) =
                                    self.check_place_writable(base, *method_span)?;
                                if !writable {
                                    return Err(self.error(
                                        *method_span,
                                        format!("cannot call mutating method `{method}` on immutable `{root_name}`; use `let mut`"),
                                    ));
                                }
                                if self.is_borrowed(root_id) {
                                    return Err(self.error(
                                        *method_span,
                                        format!("cannot call `{method}` on `{root_name}` because it is borrowed"),
                                    ));
                                }
                            }
                        }
                    }
                    let ret = match method.as_str() {
                        "push" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Vec::push` expects 1 argument, found {}", args.len())));
                            }
                            let ai = self.check_expr(&mut args[0], Some(&elem), Access::Value)?;
                            if matches!(ai.ty, Ty::Fn { .. }) && self.expr_is_capturing(&args[0]) {
                                return Err(self.error(
                                    args[0].span,
                                    "cannot store a capturing closure in a composite type",
                                ));
                            }
                            if !assignable(&elem, &ai.ty) {
                                return Err(self.error(
                                    args[0].span,
                                    format!("expected `{}`, found `{}`", elem.display(), ai.ty.display()),
                                ));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: true }, elem.clone()]);
                            Ty::Unit
                        }
                        "pop" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Vec::pop` takes no arguments"));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: true }]);
                            Ty::Option(Box::new(elem.clone()))
                        }
                        "remove" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Vec::remove` expects 1 argument, found {}", args.len())));
                            }
                            let ai = self.check_expr(&mut args[0], Some(&Ty::I32), Access::Value)?;
                            if ai.ty != Ty::I32 {
                                return Err(self.error(
                                    args[0].span,
                                    format!("expected `i32`, found `{}`", ai.ty.display()),
                                ));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: true }, Ty::I32]);
                            elem.clone()
                        }
                        "len" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Vec::len` takes no arguments"));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }]);
                            Ty::I32
                        }
                        "is_empty" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Vec::is_empty` takes no arguments"));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }]);
                            Ty::Bool
                        }
                        "clear" | "free" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, format!("`Vec::{method}` takes no arguments")));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: true }]);
                            Ty::Unit
                        }
                        "contains" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Vec::contains` expects 1 argument, found {}", args.len())));
                            }
                            if !matches!(elem, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64 | Ty::Bool | Ty::Str) {
                                return Err(self.error(
                                    *method_span,
                                    format!("`Vec::contains` is supported for scalar/str elements, found `{}`", elem.display()),
                                ));
                            }
                            let ai = self.check_expr(&mut args[0], Some(&elem), Access::Value)?;
                            if !assignable(&elem, &ai.ty) {
                                return Err(self.error(
                                    args[0].span,
                                    format!("expected `{}`, found `{}`", elem.display(), ai.ty.display()),
                                ));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }, elem.clone()]);
                            Ty::Bool
                        }
                        "sum" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Vec::sum` takes no arguments"));
                            }
                            if !matches!(elem, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64) {
                                return Err(self.error(
                                    *method_span,
                                    format!("`Vec::sum` requires a numeric element type, found `{}`", elem.display()),
                                ));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }]);
                            elem.clone()
                        }
                        "min" | "max" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, format!("`Vec::{method}` takes no arguments")));
                            }
                            if !matches!(elem, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::F64) {
                                return Err(self.error(
                                    *method_span,
                                    format!("`Vec::{method}` requires a numeric element type, found `{}`", elem.display()),
                                ));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }]);
                            Ty::Option(Box::new(elem.clone()))
                        }
                        "map" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Vec::map` expects 1 argument, found {}", args.len())));
                            }
                            let fn_ty = self.check_pipeline_cb(&mut args[0], &[elem.clone()], None, "Vec::map")?;
                            let ret_elem = match &fn_ty {
                                Ty::Fn { ret, .. } => (**ret).clone(),
                                _ => unreachable!(),
                            };
                            if ty_contains_ref(&ret_elem) {
                                return Err(self.error(args[0].span, "`Vec::map` cannot produce a `Vec` of references"));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }, fn_ty]);
                            Ty::Vec(Box::new(ret_elem))
                        }
                        "filter" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Vec::filter` expects 1 argument, found {}", args.len())));
                            }
                            let fn_ty = self.check_pipeline_cb(&mut args[0], &[elem.clone()], None, "Vec::filter")?;
                            let pred_ret = match &fn_ty {
                                Ty::Fn { ret, .. } => (**ret).clone(),
                                _ => unreachable!(),
                            };
                            if !matches!(pred_ret, Ty::Bool | Ty::I32) {
                                return Err(self.error(args[0].span, format!("`Vec::filter` predicate must return `bool` or `i32`, found `{}`", pred_ret.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }, fn_ty]);
                            Ty::Vec(Box::new(elem.clone()))
                        }
                        "fold" => {
                            if args.len() != 2 {
                                return Err(self.error(*method_span, format!("`Vec::fold` expects 2 arguments, found {}", args.len())));
                            }
                            let init_info = self.check_expr(&mut args[0], expected, Access::Value)?;
                            let acc_ty = init_info.ty;
                            let fn_ty = self.check_pipeline_cb(&mut args[1], &[acc_ty.clone(), elem.clone()], Some(&acc_ty), "Vec::fold")?;
                            let fold_ret = match &fn_ty {
                                Ty::Fn { ret, .. } => (**ret).clone(),
                                _ => unreachable!(),
                            };
                            if !assignable(&acc_ty, &fold_ret) {
                                return Err(self.error(args[1].span, format!("`Vec::fold` closure must return `{}`, found `{}`", acc_ty.display(), fold_ret.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }, acc_ty.clone(), fn_ty]);
                            acc_ty
                        }
                        "any" | "all" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Vec::{method}` expects 1 argument, found {}", args.len())));
                            }
                            let fn_ty = self.check_pipeline_cb(&mut args[0], &[elem.clone()], None, &format!("Vec::{method}"))?;
                            let pred_ret = match &fn_ty {
                                Ty::Fn { ret, .. } => (**ret).clone(),
                                _ => unreachable!(),
                            };
                            if !matches!(pred_ret, Ty::Bool | Ty::I32) {
                                return Err(self.error(args[0].span, format!("`Vec::{method}` predicate must return `bool` or `i32`, found `{}`", pred_ret.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }, fn_ty]);
                            Ty::Bool
                        }
                        "for_each" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Vec::for_each` expects 1 argument, found {}", args.len())));
                            }
                            let fn_ty = self.check_pipeline_cb(&mut args[0], &[elem.clone()], Some(&Ty::Unit), "Vec::for_each")?;
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(Ty::Vec(Box::new(elem.clone()))), mutable: false }, fn_ty]);
                            Ty::Unit
                        }
                        _ => {
                            return Err(self.error(
                                *method_span,
                                format!("no method `{method}` on type `Vec<{}>`", elem.display()),
                            ));
                        }
                    };
                    *callee = Some(vec!["__sting_vec_method".into(), method.clone()]);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                let chan_elem = match &recv.ty {
                    Ty::Channel(e) => Some((**e).clone()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Channel(e) => Some((**e).clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(elem) = chan_elem {
                    self.check_callee_caps(
                        *method_span,
                        &format!("Channel::{method}"),
                        Some(&[Capability::Concurrency]),
                    )?;
                    let cty = Ty::Channel(Box::new(elem.clone()));
                    let ret = match method.as_str() {
                        "send" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Channel::send` expects 1 argument, found {}", args.len())));
                            }
                            let ai = self.check_expr(&mut args[0], Some(&elem), Access::Value)?;
                            if !assignable(&elem, &ai.ty) {
                                return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", elem.display(), ai.ty.display())));
                            }
                            *param_tys = Some(vec![cty, elem]);
                            Ty::Bool
                        }
                        "recv" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Channel::recv` takes no arguments"));
                            }
                            *param_tys = Some(vec![cty]);
                            Ty::Option(Box::new(elem))
                        }
                        "close" | "free" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, format!("`Channel::{method}` takes no arguments")));
                            }
                            *param_tys = Some(vec![cty]);
                            Ty::Unit
                        }
                        _ => {
                            return Err(self.error(*method_span, format!("no method `{method}` on type `Channel<{}>`", elem.display())));
                        }
                    };
                    *callee = Some(vec!["__sting_chan_method".into(), method.clone()]);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                let secret_inner = match &recv.ty {
                    Ty::Secret(inner) => Some((**inner).clone()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Secret(t) => Some((**t).clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(inner) = secret_inner {
                    let sty = Ty::Secret(Box::new(inner.clone()));
                    let ret = match method.as_str() {
                        "expose" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Secret::expose` takes no arguments"));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(sty), mutable: false }]);
                            if matches!(inner, Ty::OwnedStr | Ty::Array { .. }) {
                                Ty::Ref { inner: Box::new(inner), mutable: false }
                            } else {
                                inner
                            }
                        }
                        "wipe" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Secret::wipe` takes no arguments"));
                            }
                            match &recv.ty {
                                Ty::Ref { mutable: false, .. } => {
                                    return Err(self.error(*method_span, "cannot call `Secret::wipe` on shared reference `&Secret<T>`"));
                                }
                                Ty::Ref { mutable: true, .. } => {}
                                _ => {
                                    let (_, writable, root_id, root_name) = self.check_place_writable(base, *method_span)?;
                                    if !writable {
                                        return Err(self
                                            .error(*method_span, format!("cannot call mutating method `wipe` on immutable `{root_name}`; use `let mut`"))
                                            .with_hint(format!("declare `{root_name}` with `let mut`")));
                                    }
                                    if self.is_borrowed(root_id) {
                                        return Err(self.error(*method_span, format!("cannot call `wipe` on `{root_name}` because it is borrowed")));
                                    }
                                }
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(sty), mutable: true }]);
                            Ty::Unit
                        }
                        "ct_eq" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Secret::ct_eq` expects 1 argument, found {}", args.len())));
                            }
                            let want_ref = Ty::Ref { inner: Box::new(sty.clone()), mutable: false };
                            let ai = self.check_expr(&mut args[0], Some(&want_ref), Access::Value)?;
                            if !assignable(&want_ref, &ai.ty) {
                                return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", want_ref.display(), ai.ty.display())));
                            }
                            *param_tys = Some(vec![want_ref.clone(), want_ref]);
                            Ty::Bool
                        }
                        _ => {
                            return Err(self.error(*method_span, format!("no method `{method}` on type `Secret<{}>`", inner.display())));
                        }
                    };
                    *callee = Some(vec!["__sting_secret_method".into(), method.clone()]);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                let map_kv = match &recv.ty {
                    Ty::Map(k, v) => Some(((**k).clone(), (**v).clone())),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Map(k, v) => Some(((**k).clone(), (**v).clone())),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some((kty, vty)) = map_kv {
                    let needs_mut = matches!(method.as_str(), "insert" | "remove" | "clear" | "free");
                    if needs_mut {
                        match &recv.ty {
                            Ty::Ref { mutable: false, .. } => {
                                return Err(self.error(
                                    *method_span,
                                    format!(
                                        "cannot call mutating method `{method}` on shared reference `&Map<{}, {}>`",
                                        kty.display(),
                                        vty.display()
                                    ),
                                ));
                            }
                            Ty::Ref { mutable: true, .. } => {}
                            _ => {
                                let (_, writable, root_id, root_name) =
                                    self.check_place_writable(base, *method_span)?;
                                if !writable {
                                    return Err(self.error(
                                        *method_span,
                                        format!("cannot call mutating method `{method}` on immutable `{root_name}`; use `let mut`"),
                                    ));
                                }
                                if self.is_borrowed(root_id) {
                                    return Err(self.error(
                                        *method_span,
                                        format!("cannot call `{method}` on `{root_name}` because it is borrowed"),
                                    ));
                                }
                            }
                        }
                    }
                    let mty = Ty::Map(Box::new(kty.clone()), Box::new(vty.clone()));
                    let ret = match method.as_str() {
                        "insert" => {
                            if args.len() != 2 {
                                return Err(self.error(*method_span, format!("`Map::insert` expects 2 arguments, found {}", args.len())));
                            }
                            let ki = self.check_expr(&mut args[0], Some(&kty), Access::Value)?;
                            if !assignable(&kty, &ki.ty) {
                                return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", kty.display(), ki.ty.display())));
                            }
                            let vi = self.check_expr(&mut args[1], Some(&vty), Access::Value)?;
                            if matches!(vi.ty, Ty::Fn { .. }) && self.expr_is_capturing(&args[1]) {
                                return Err(self.error(
                                    args[1].span,
                                    "cannot store a capturing closure in a composite type",
                                ));
                            }
                            if !assignable(&vty, &vi.ty) {
                                return Err(self.error(args[1].span, format!("expected `{}`, found `{}`", vty.display(), vi.ty.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: true }, kty, vty]);
                            Ty::Unit
                        }
                        "get" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Map::get` expects 1 argument, found {}", args.len())));
                            }
                            if !ty_is_copy(&vty, self.tables) {
                                return Err(self.error(
                                    *method_span,
                                    format!("`Map::get` requires a `Copy` value type, found `{}`", vty.display()),
                                ));
                            }
                            let ki = self.check_expr(&mut args[0], Some(&kty), Access::Value)?;
                            if !assignable(&kty, &ki.ty) {
                                return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", kty.display(), ki.ty.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: false }, kty]);
                            Ty::Option(Box::new(vty))
                        }
                        "get_or" => {
                            if args.len() != 2 {
                                return Err(self.error(*method_span, format!("`Map::get_or` expects 2 arguments, found {}", args.len())));
                            }
                            if !ty_is_copy(&vty, self.tables) {
                                return Err(self.error(
                                    *method_span,
                                    format!("`Map::get_or` requires a `Copy` value type, found `{}`", vty.display()),
                                ));
                            }
                            let ki = self.check_expr(&mut args[0], Some(&kty), Access::Value)?;
                            if !assignable(&kty, &ki.ty) {
                                return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", kty.display(), ki.ty.display())));
                            }
                            let di = self.check_expr(&mut args[1], Some(&vty), Access::Value)?;
                            if !assignable(&vty, &di.ty) {
                                return Err(self.error(args[1].span, format!("expected `{}`, found `{}`", vty.display(), di.ty.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: false }, kty, vty.clone()]);
                            vty
                        }
                        "contains" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Map::contains` expects 1 argument, found {}", args.len())));
                            }
                            let ki = self.check_expr(&mut args[0], Some(&kty), Access::Value)?;
                            if !assignable(&kty, &ki.ty) {
                                return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", kty.display(), ki.ty.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: false }, kty]);
                            Ty::Bool
                        }
                        "remove" => {
                            if args.len() != 1 {
                                return Err(self.error(*method_span, format!("`Map::remove` expects 1 argument, found {}", args.len())));
                            }
                            let ki = self.check_expr(&mut args[0], Some(&kty), Access::Value)?;
                            if !assignable(&kty, &ki.ty) {
                                return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", kty.display(), ki.ty.display())));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: true }, kty]);
                            Ty::Bool
                        }
                        "len" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Map::len` takes no arguments"));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: false }]);
                            Ty::I32
                        }
                        "is_empty" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, "`Map::is_empty` takes no arguments"));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: false }]);
                            Ty::Bool
                        }
                        "clear" | "free" => {
                            if !args.is_empty() {
                                return Err(self.error(args[0].span, format!("`Map::{method}` takes no arguments")));
                            }
                            *param_tys = Some(vec![Ty::Ref { inner: Box::new(mty), mutable: true }]);
                            Ty::Unit
                        }
                        _ => {
                            return Err(self.error(
                                *method_span,
                                format!("no method `{method}` on type `Map<{}, {}>`", kty.display(), vty.display()),
                            ));
                        }
                    };
                    *callee = Some(vec!["__sting_map_method".into(), method.clone()]);
                    expr.ty = Some(ret.clone());
                    if let Some(want) = expected {
                        if !assignable(want, &ret) {
                            return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                        }
                    }
                    return Ok(ExprInfo::of(ret));
                }
                // M79: built-in methods on `Option<T>` and `Result<T, E>`.
                let opt_inner = match &recv.ty {
                    Ty::Option(t) => Some((**t).clone()),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Option(t) => Some((**t).clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(inner) = opt_inner {
                    if is_opt_res_method {
                        let ret = match method.as_str() {
                            "is_some" | "is_none" => {
                                if !args.is_empty() {
                                    return Err(self.error(args[0].span, format!("`Option::{method}` takes no arguments")));
                                }
                                Ty::Bool
                            }
                            "unwrap" => {
                                if !args.is_empty() {
                                    return Err(self.error(args[0].span, "`Option::unwrap` takes no arguments"));
                                }
                                inner.clone()
                            }
                            "unwrap_or" => {
                                if args.len() != 1 {
                                    return Err(self.error(*method_span, format!("`Option::unwrap_or` expects 1 argument, found {}", args.len())));
                                }
                                let ai = self.check_expr(&mut args[0], Some(&inner), Access::Value)?;
                                if !assignable(&inner, &ai.ty) {
                                    return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", inner.display(), ai.ty.display())));
                                }
                                inner.clone()
                            }
                            _ => {
                                return Err(self.error(*method_span, format!("no method `{method}` on `Option<{}>`", inner.display())));
                            }
                        };
                        *callee = Some(vec!["__sting_opt_method".into(), method.clone()]);
                        expr.ty = Some(ret.clone());
                        if let Some(want) = expected {
                            if !assignable(want, &ret) {
                                return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                            }
                        }
                        return Ok(ExprInfo::of(ret));
                    }
                }
                let res_pair = match &recv.ty {
                    Ty::Result { ok, err } => Some(((**ok).clone(), (**err).clone())),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Result { ok, err } => Some(((**ok).clone(), (**err).clone())),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some((ok_ty, err_ty)) = res_pair {
                    if is_opt_res_method {
                        let ret = match method.as_str() {
                            "is_ok" | "is_err" => {
                                if !args.is_empty() {
                                    return Err(self.error(args[0].span, format!("`Result::{method}` takes no arguments")));
                                }
                                Ty::Bool
                            }
                            "unwrap" => {
                                if !args.is_empty() {
                                    return Err(self.error(args[0].span, "`Result::unwrap` takes no arguments"));
                                }
                                ok_ty.clone()
                            }
                            "unwrap_err" => {
                                if !args.is_empty() {
                                    return Err(self.error(args[0].span, "`Result::unwrap_err` takes no arguments"));
                                }
                                err_ty.clone()
                            }
                            "unwrap_or" => {
                                if args.len() != 1 {
                                    return Err(self.error(*method_span, format!("`Result::unwrap_or` expects 1 argument, found {}", args.len())));
                                }
                                let ai = self.check_expr(&mut args[0], Some(&ok_ty), Access::Value)?;
                                if !assignable(&ok_ty, &ai.ty) {
                                    return Err(self.error(args[0].span, format!("expected `{}`, found `{}`", ok_ty.display(), ai.ty.display())));
                                }
                                ok_ty.clone()
                            }
                            _ => {
                                return Err(self.error(*method_span, format!("no method `{method}` on `Result`")));
                            }
                        };
                        *callee = Some(vec!["__sting_res_method".into(), method.clone()]);
                        expr.ty = Some(ret.clone());
                        if let Some(want) = expected {
                            if !assignable(want, &ret) {
                                return Err(self.error(expr.span, format!("expected `{}`, found `{}`", want.display(), ret.display())));
                            }
                        }
                        return Ok(ExprInfo::of(ret));
                    }
                }
                let recv_base = match &recv.ty {
                    Ty::Ref { inner, .. } => inner.as_ref().clone(),
                    other => other.clone(),
                };
                let found = self
                    .tables
                    .impls
                    .iter()
                    .find(|e| (e.self_ty == recv.ty || e.self_ty == recv_base) && e.method_name == *method)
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
                let self_param_ty = &entry.params[0];
                match self_param_ty {
                    Ty::Ref { mutable: true, .. } => match &recv.ty {
                        Ty::Ref { mutable: false, .. } => {
                            return Err(self.error(
                                *method_span,
                                format!(
                                    "cannot call `&mut self` method `{method}` on shared reference `&{}`",
                                    recv_base.display()
                                ),
                            ));
                        }
                        Ty::Ref { mutable: true, .. } => {}
                        _ => {
                            let (_, writable, root_id, root_name) =
                                self.check_place_writable(base, *method_span)?;
                            if !writable {
                                return Err(self.error(
                                    *method_span,
                                    format!(
                                        "cannot call `&mut self` method `{method}` on immutable `{root_name}`; use `let mut`"
                                    ),
                                ));
                            }
                            if self.is_borrowed(root_id) {
                                return Err(self.error(
                                    *method_span,
                                    format!(
                                        "cannot call `{method}` on `{root_name}` because it is borrowed"
                                    ),
                                ));
                            }
                        }
                    },
                    Ty::Ref { mutable: false, .. } => {}
                    _ => {}
                }
                let expected_args = &entry.params[1..];
                if args.len() != expected_args.len() {
                    return Err(self.error(
                        *method_span,
                        format!(
                            "method `{method}` expects {} argument(s), found {}",
                            expected_args.len(),
                            args.len()
                        ),
                    ));
                }
                self.temp_level += 1;
                for (arg, want) in args.iter_mut().zip(expected_args.iter()) {
                    let prev_allow = self.allow_reborrow;
                    self.allow_reborrow = matches!(want, Ty::Ref { .. });
                    let ai = self.check_expr(arg, Some(want), Access::Value);
                    self.allow_reborrow = prev_allow;
                    let ai = match ai {
                        Ok(v) => v,
                        Err(e) => {
                            self.temp_level -= 1;
                            self.drop_temps_to(self.temp_level);
                            return Err(e);
                        }
                    };
                    if !assignable(want, &ai.ty) {
                        self.temp_level -= 1;
                        self.drop_temps_to(self.temp_level);
                        return Err(self.error(
                            arg.span,
                            format!("expected `{}`, found `{}`", want.display(), ai.ty.display()),
                        ));
                    }
                }
                self.temp_level -= 1;
                self.drop_temps_to(self.temp_level);
                check_call_reborrow_aliasing(self.file, self.src, args, expected_args)?;
                self.check_callee_caps(*method_span, method, entry.needs.as_deref())?;
                let self_param_ty = entry.params[0].clone();
                *callee = Some(entry.path);
                *param_tys = Some(entry.params);
                let slice_depth = if matches!(entry.ret, Ty::Array { .. }) {
                    Some(self.depth())
                } else if ty_contains_slice(&entry.ret, self.tables, &mut HashSet::new()) {
                    recv.slice_depth
                } else {
                    None
                };
                let mut ret_info = ExprInfo::of(entry.ret.clone()).with_slice_depth(slice_depth);
                if let (Ty::Ref { mutable: ret_mut, .. }, Ty::Ref { mutable: self_mut, .. }) =
                    (&entry.ret, &self_param_ty)
                {
                    let src_place = recv
                        .borrowed
                        .clone()
                        .or_else(|| recv.place.clone())
                        .or_else(|| {
                            recv.ref_from.and_then(|fid| {
                                self.loans
                                    .iter()
                                    .find(|l| l.holder == Some(fid))
                                    .and_then(|l| {
                                        self.lookup_id(l.target).map(|v| Place {
                                            var_id: l.target,
                                            name: String::new(),
                                            field: l.field.clone(),
                                            lifetime: v.scope_depth,
                                        })
                                    })
                                    .or_else(|| {
                                        self.lookup_id(fid).map(|v| Place {
                                            var_id: fid,
                                            name: String::new(),
                                            field: None,
                                            lifetime: v.scope_depth,
                                        })
                                    })
                            })
                        });
                    if let Some(sp) = src_place {
                        self.loans.push(Loan {
                            target: sp.var_id,
                            holder: None,
                            level: self.temp_level,
                            mutable: *ret_mut || *self_mut,
                            field: sp.field.clone(),
                            place: None,
                        });
                        ret_info.borrowed = Some(sp);
                    }
                }
                ret_info
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_place_expr(
        &mut self,
        expr: &mut Expr,
        access: Access,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Field {
                base,
                field,
                field_span,
            } => {
                let base_info = self.check_expr(base, None, Access::FieldBase)?;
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
                        if through_ref && access == Access::Value && !ty_is_copy(&field_ty, self.tables) {
                            return Err(self.error(
                                expr.span,
                                "cannot move out of a shared reference",
                            ));
                        }
                        if access == Access::Value {
                            if let Some(p) = &place {
                                if !through_ref && self.is_mutably_borrowed_field(p.var_id, p.field.as_deref()) {
                                    return Err(self
                                        .error(expr.span, format!("use of mutably borrowed `{}`", p.name))
                                        .with_hint(format!(
                                            "avoid overlapping `&mut` borrows of `{}` in the same call or scope",
                                            p.name
                                        )));
                                }
                                self.consume_place(p, &field_ty, expr.span)?;
                            }
                        } else if access == Access::Read {
                            if let Some(p) = &place {
                                if !through_ref && self.is_mutably_borrowed_field(p.var_id, p.field.as_deref()) {
                                    return Err(self
                                        .error(expr.span, format!("use of mutably borrowed `{}`", p.name))
                                        .with_hint(format!(
                                            "avoid overlapping `&mut` borrows of `{}` in the same call or scope",
                                            p.name
                                        )));
                                }
                                self.check_live(p, expr.span)?;
                            }
                        } else if let Some(p) = &place {
                            self.check_live(p, expr.span)?;
                        }
                        let slice_depth = if matches!(field_ty, Ty::Slice { .. })
                            || ty_contains_slice(&field_ty, self.tables, &mut HashSet::new())
                        {
                            base_info.slice_depth
                        } else if matches!(field_ty, Ty::Array { .. }) {
                            Some(
                                base_info
                                    .place
                                    .as_ref()
                                    .map(|p| p.lifetime)
                                    .unwrap_or_else(|| self.depth()),
                            )
                        } else {
                            None
                        };
                        ExprInfo {
                            ty: field_ty,
                            place,
                            borrowed: None,
                            ref_from: None,
                            slice_depth,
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
            ExprKind::TupleIndex {
                base,
                index,
                index_span,
            } => {
                let base_info = self.check_expr(base, None, Access::FieldBase)?;
                let mut bt = base_info.ty.clone();
                let mut through_ref = false;
                if let Ty::Ref { inner, .. } = bt {
                    through_ref = true;
                    bt = *inner;
                }
                match &bt {
                    Ty::Tuple(elems) => {
                        if *index >= elems.len() {
                            return Err(self.error(
                                *index_span,
                                format!(
                                    "tuple index `.{index}` out of bounds for tuple of length {}",
                                    elems.len()
                                ),
                            ));
                        }
                        let field_ty = elems[*index].clone();
                        let field_key = index.to_string();
                        let mut place = base_info.place.clone();
                        if let Some(p) = &mut place {
                            if p.field.is_none() {
                                p.field = Some(field_key);
                            }
                        }
                        if through_ref && access == Access::Value && !ty_is_copy(&field_ty, self.tables) {
                            return Err(self.error(
                                expr.span,
                                "cannot move out of a shared reference",
                            ));
                        }
                        if access == Access::Value {
                            if let Some(p) = &place {
                                if !through_ref && self.is_mutably_borrowed_field(p.var_id, p.field.as_deref()) {
                                    return Err(self
                                        .error(expr.span, format!("use of mutably borrowed `{}`", p.name))
                                        .with_hint(format!(
                                            "avoid overlapping `&mut` borrows of `{}` in the same call or scope",
                                            p.name
                                        )));
                                }
                                self.consume_place(p, &field_ty, expr.span)?;
                            }
                        } else if access == Access::Read {
                            if let Some(p) = &place {
                                if !through_ref && self.is_mutably_borrowed_field(p.var_id, p.field.as_deref()) {
                                    return Err(self
                                        .error(expr.span, format!("use of mutably borrowed `{}`", p.name))
                                        .with_hint(format!(
                                            "avoid overlapping `&mut` borrows of `{}` in the same call or scope",
                                            p.name
                                        )));
                                }
                                self.check_live(p, expr.span)?;
                            }
                        } else if let Some(p) = &place {
                            self.check_live(p, expr.span)?;
                        }
                        ExprInfo {
                            ty: field_ty,
                            place,
                            borrowed: None,
                            ref_from: None,
                            slice_depth: None,
                        }
                    }
                    other => {
                        return Err(self.error(
                            base.span,
                            format!("tuple indexing requires a tuple, found `{}`", other.display()),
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
                            if n < 0 || n >= i128::from(*len) {
                                return Err(self.error(
                                    index.span,
                                    format!("index `{n}` is out of bounds for array of length {len}"),
                                ));
                            }
                        }
                        *elem.clone()
                    }
                    Ty::Slice { elem } => *elem.clone(),
                    Ty::Vec(elem) => *elem.clone(),
                    Ty::Ref { inner, .. } => match inner.as_ref() {
                        Ty::Vec(elem) => *elem.clone(),
                        Ty::Array { elem, len } => {
                            if let ExprKind::Int(n) = index.kind {
                                if n < 0 || n >= i128::from(*len) {
                                    return Err(self.error(
                                        index.span,
                                        format!("index `{n}` is out of bounds for array of length {len}"),
                                    ));
                                }
                            }
                            *elem.clone()
                        }
                        Ty::Slice { elem } => *elem.clone(),
                        _ => {
                            return Err(self.error(
                                base.span,
                                format!("cannot index `{}`", bt.ty.display()),
                            ));
                        }
                    },
                    other => {
                        return Err(self.error(
                            base.span,
                            format!("cannot index `{}`", other.display()),
                        ));
                    }
                };
                if access == Access::Value && !ty_is_copy(&elem, self.tables) {
                    return Err(self.error(expr.span, "cannot move out of index"));
                }
                if let Some(p) = &bt.place {
                    self.check_live(p, base.span)?;
                }
                ExprInfo::of(elem)
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_aggregate_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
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
                let mut struct_slice = None;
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
                    f.field_ty = Some(want.clone());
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
                    if ty_contains_slice(&want, self.tables, &mut HashSet::new()) {
                        struct_slice = deeper_depth(struct_slice, got.slice_depth);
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
                for f in fields.iter() {
                    if matches!(f.value.ty, Some(Ty::Fn { .. })) && self.expr_is_capturing(&f.value) {
                        return Err(self.error(
                            f.value.span,
                            "cannot store a capturing closure in a struct",
                        ));
                    }
                }
                *qual = Some(resolved.clone());
                *inst_tys = if inst.is_empty() { None } else { Some(inst.clone()) };
                if inst.is_empty() {
                    ExprInfo::of(Ty::Struct(resolved)).with_slice_depth(struct_slice)
                } else {
                    let ty = Ty::Inst {
                        path: resolved,
                        args: inst,
                    };
                    record_mono_struct(self.tables, &ty, &resolved_fields);
                    ExprInfo::of(ty).with_slice_depth(struct_slice)
                }
            }
            ExprKind::ArrayRepeat { elem, len } => {
                if *len <= 0 {
                    return Err(self.error(expr.span, "array repeat length must be positive"));
                }
                let hint = match expected {
                    Some(Ty::Array { elem: e, len: wlen }) => {
                        if *wlen != *len {
                            return Err(self.error(
                                expr.span,
                                format!("expected array of length {wlen}, found length {len}"),
                            ));
                        }
                        Some(e.as_ref())
                    }
                    Some(Ty::Slice { elem: e }) => Some(e.as_ref()),
                    _ => None,
                };
                let ei = self.check_expr(elem, hint, Access::Value)?;
                if matches!(ei.ty, Ty::Fn { .. }) && self.expr_is_capturing(elem) {
                    return Err(self.error(elem.span, "cannot store a capturing closure in an array"));
                }
                if ty_contains_ref(&ei.ty) {
                    return Err(self.error(expr.span, "arrays of references are not in this compiler slice"));
                }
                ExprInfo::of(Ty::Array {
                    elem: Box::new(ei.ty),
                    len: *len,
                })
            }
            ExprKind::ArrayLit { elems } => {
                let mut elem_slice = None;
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
                        elem_slice = deeper_depth(elem_slice, first.slice_depth);
                        (first.ty, elems.len() as i32)
                    }
                };
                let range_start = if expected.is_none() { 1 } else { 0 };
                for elem in elems.iter_mut().skip(range_start) {
                    let got = self.check_expr(elem, Some(&elem_ty), Access::Value)?;
                    elem_slice = deeper_depth(elem_slice, got.slice_depth);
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
                let arr_depth = deeper_depth(Some(self.depth()), elem_slice);
                for e in elems.iter() {
                    if matches!(e.ty, Some(Ty::Fn { .. })) && self.expr_is_capturing(e) {
                        return Err(self.error(e.span, "cannot store a capturing closure in an array"));
                    }
                }
                ExprInfo::of(Ty::Array {
                    elem: Box::new(elem_ty),
                    len,
                })
                .with_slice_depth(arr_depth)
            }
            ExprKind::Tuple(elems) => {
                if elems.len() < 2 || elems.len() > 8 {
                    return Err(self.error(
                        expr.span,
                        format!("tuples support 2..=8 elements, found {}", elems.len()),
                    ));
                }
                let exp_elems = match expected {
                    Some(Ty::Tuple(ts)) if ts.len() == elems.len() => Some(ts),
                    Some(Ty::Tuple(ts)) => {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "expected tuple of length {}, found {} element(s)",
                                ts.len(),
                                elems.len()
                            ),
                        ));
                    }
                    _ => None,
                };
                let mut out_tys = Vec::with_capacity(elems.len());
                for (i, e) in elems.iter_mut().enumerate() {
                    let want_i = exp_elems.map(|ts| &ts[i]);
                    let got = self.check_expr(e, want_i, Access::Value)?;
                    if ty_contains_ref(&got.ty) {
                        return Err(self.error(
                            e.span,
                            "tuples containing references are not supported",
                        ));
                    }
                    if ty_contains_slice(&got.ty, self.tables, &mut HashSet::new()) {
                        return Err(self.error(
                            e.span,
                            "tuples containing slices are not supported",
                        ));
                    }
                    if matches!(e.ty, Some(Ty::Fn { .. })) && self.expr_is_capturing(e) {
                        return Err(self.error(e.span, "cannot store a capturing closure in a tuple"));
                    }
                    out_tys.push(got.ty);
                }
                ExprInfo::of(Ty::Tuple(out_tys))
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_branch_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Comptime { .. } => unreachable!("folded before match"),
            ExprKind::Match { scrutinee, arms } => {
                let ty = self.check_match(expr.span, scrutinee, arms, expected)?;
                let slice_depth = if matches!(ty, Ty::Array { .. })
                    || ty_contains_slice(&ty, self.tables, &mut HashSet::new())
                {
                    // Conservative: a match result that carries a slice is
                    // treated as a temporary of the current scope.
                    Some(self.depth())
                } else {
                    None
                };
                ExprInfo::of(ty).with_slice_depth(slice_depth)
            }
            ExprKind::Float(_) => ExprInfo::of(Ty::F64),
            ExprKind::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let ci = self.check_expr(cond, None, Access::Value)?;
                if !matches!(ci.ty, Ty::Bool | Ty::I32) {
                    return Err(self.error(
                        cond.span,
                        format!("if condition must be `bool` or `i32`, found `{}`", ci.ty.display()),
                    ));
                }
                let ti = self.check_expr(then_expr, expected, Access::Value)?;
                if matches!(ti.ty, Ty::Fn { .. }) && expr_has_fresh_capturing_closure(then_expr) {
                    return Err(self.error(
                        then_expr.span,
                        "cannot return a fresh capturing closure from an `if` branch; bind it to a local first",
                    ));
                }
                let t_div = expr_always_diverges(then_expr);
                let ei = self.check_expr(
                    else_expr,
                    if t_div { expected } else { Some(&ti.ty) },
                    Access::Value,
                )?;
                if matches!(ei.ty, Ty::Fn { .. }) && expr_has_fresh_capturing_closure(else_expr) {
                    return Err(self.error(
                        else_expr.span,
                        "cannot return a fresh capturing closure from an `if` branch; bind it to a local first",
                    ));
                }
                let e_div = expr_always_diverges(else_expr);
                let out_ty = if t_div {
                    ei.ty.clone()
                } else if e_div {
                    ti.ty.clone()
                } else if ti.ty != ei.ty {
                    return Err(self.error(
                        else_expr.span,
                        format!(
                            "`if` branches have incompatible types: `{}` vs `{}`",
                            ti.ty.display(),
                            ei.ty.display()
                        ),
                    ));
                } else {
                    ti.ty.clone()
                };
                let mut res = ExprInfo::of(out_ty.clone());
                if matches!(out_ty, Ty::Ref { .. }) {
                    if let Some((src_id, src_name, _)) = self.ret_ref_source.clone() {
                        let t_ok = t_div || self.ref_origin_matches(&ti, src_id);
                        let e_ok = e_div || self.ref_origin_matches(&ei, src_id);
                        if t_ok && e_ok {
                            res.borrowed = Some(Place {
                                var_id: src_id,
                                name: src_name,
                                field: None,
                                lifetime: 0,
                            });
                        }
                    }
                }
                res
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_closure_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Closure {
                params,
                ret,
                body,
                id: slot_id,
                captures: slot_caps,
            } => {
                let (exp_params, exp_ret): (Option<&[Ty]>, Option<&Ty>) = match expected {
                    Some(Ty::Fn { params: ep, ret: er }) => (Some(ep.as_slice()), Some(er.as_ref())),
                    _ => (None, None),
                };
                if let Some(ep) = exp_params {
                    if ep.len() != params.len() {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "closure expects {} parameter(s), found {}",
                                ep.len(),
                                params.len()
                            ),
                        ));
                    }
                }
                let mut param_tys = Vec::with_capacity(params.len());
                for (i, p) in params.iter_mut().enumerate() {
                    let ty = if let Some(tref) = &mut p.ty {
                        let resolved = resolve_type(
                            self.file,
                            self.src,
                            self.prefix,
                            &tref.kind,
                            tref.span,
                            self.tables,
                        )?;
                        tref.resolved = Some(resolved.clone());
                        resolved
                    } else if let Some(ep) = exp_params {
                        let inferred = ep[i].clone();
                        p.ty = Some(TypeRef {
                            kind: ty_to_kind(&inferred),
                            span: p.name_span,
                            resolved: Some(inferred.clone()),
                        });
                        inferred
                    } else {
                        return Err(self.error(
                            p.name_span,
                            format!(
                                "cannot infer type for closure parameter `{}`; add a type annotation",
                                p.name
                            ),
                        ));
                    };
                    param_tys.push(ty);
                }
                let explicit_ret = if let Some(rtref) = ret {
                    let resolved = resolve_type(
                        self.file,
                        self.src,
                        self.prefix,
                        &rtref.kind,
                        rtref.span,
                        self.tables,
                    )?;
                    rtref.resolved = Some(resolved.clone());
                    Some(resolved)
                } else {
                    None
                };
                let body_expected = explicit_ret.as_ref().or(exp_ret);
                self.push_scope();
                let base_depth = self.depth();
                for (p, ty) in params.iter().zip(param_tys.iter()) {
                    if self.scopes.last().unwrap().contains_key(&p.name) {
                        self.pop_scope();
                        return Err(self.error(
                            p.name_span,
                            format!("duplicate closure parameter `{}`", p.name),
                        ));
                    }
                    let pid = self.alloc_id();
                    if matches!(ty, Ty::Fn { .. }) {
                        self.capturing_fn_vars.insert(pid);
                    }
                    self.scopes.last_mut().unwrap().insert(
                        p.name.clone(),
                        Var {
                            id: pid,
                            mutable: false,
                            ty: ty.clone(),
                            moved: false,
                            moved_fields: HashSet::new(),
                            scope_depth: base_depth,
                            ref_lifetime: if matches!(ty, Ty::Ref { .. }) { Some(base_depth) } else { None },
                            slice_depth: if matches!(ty, Ty::Array { .. }) { Some(base_depth) } else { None },
                            decl_span: None,
                            is_param: true,
                        },
                    );
                }
                let prev_loops = std::mem::take(&mut self.loop_floors);
                let prev_fn_ret = std::mem::replace(
                    &mut self.fn_ret,
                    body_expected.cloned().unwrap_or(Ty::Unit),
                );
                self.closure_frames.push((base_depth, Vec::new()));
                let b_res = self.check_expr(body, body_expected, Access::Value);
                let body_escapes_cap = match &b_res {
                    Ok(bi) => matches!(bi.ty, Ty::Fn { .. }) && self.expr_is_capturing(body),
                    Err(_) => false,
                };
                let (_, caps) = self.closure_frames.pop().unwrap();
                self.fn_ret = prev_fn_ret;
                self.loop_floors = prev_loops;
                self.pop_scope();
                let b_info = b_res?;
                if body_escapes_cap {
                    return Err(self.error(
                        body.span,
                        "cannot return a closure that captures local variables",
                    ));
                }
                let ret_ty = match explicit_ret {
                    Some(r) => {
                        if !assignable(&r, &b_info.ty) {
                            return Err(self.error(
                                body.span,
                                format!(
                                    "closure body has type `{}`, expected `{}`",
                                    b_info.ty.display(),
                                    r.display()
                                ),
                            ));
                        }
                        r
                    }
                    None => b_info.ty,
                };
                if ty_contains_ref(&ret_ty) || ty_contains_slice(&ret_ty, self.tables, &mut HashSet::new()) {
                    return Err(self.error(body.span, "cannot return a reference or slice from a closure"));
                }
                let cid = NEXT_CLOSURE_ID.with(|c| {
                    let v = c.get();
                    c.set(v + 1);
                    v
                });
                self.next_closure_id = cid + 1;
                *slot_id = Some(cid);
                *slot_caps = caps;
                let fn_ty = Ty::Fn {
                    params: param_tys,
                    ret: Box::new(ret_ty),
                };
                ExprInfo::of(fn_ty)
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }

    fn check_other_expr(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<ExprInfo, CompileError> {
        let info = match &mut expr.kind {
            ExprKind::Unit => ExprInfo::of(Ty::Unit),
            ExprKind::Cast { expr: inner, ty } => {
                let to = resolve_type(
                    self.file,
                    self.src,
                    self.prefix,
                    &ty.kind,
                    ty.span,
                    self.tables,
                )?;
                ty.resolved = Some(to.clone());
                let info = self.check_expr(inner, None, Access::Value)?;
                let from = &info.ty;
                let is_int = |t: &Ty| matches!(t, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64);
                let is_num = |t: &Ty| is_int(t) || matches!(t, Ty::F64);
                let ok = (is_num(from) && is_num(&to))
                    || (matches!(from, Ty::Bool) && (is_num(&to) || matches!(to, Ty::Bool)));
                if !ok {
                    return Err(self.error(
                        expr.span,
                        format!("cannot cast `{}` as `{}`", from.display(), to.display()),
                    ));
                }
                ExprInfo::of(to)
            }
            ExprKind::Return(inner) => {
                let fn_ret = self.fn_ret.clone();
                let info = self.check_expr(inner, Some(&fn_ret), Access::Value)?;
                if matches!(info.ty, Ty::Fn { .. }) && self.expr_is_capturing(inner) {
                    return Err(self.error(
                        inner.span,
                        "cannot return a closure that captures local variables",
                    ));
                }
                if info.ty != fn_ret {
                    return Err(self.error(
                        inner.span,
                        format!(
                            "expected return type `{}`, found `{}`",
                            fn_ret.display(),
                            info.ty.display()
                        ),
                    ));
                }
                ExprInfo::of(expected.cloned().unwrap_or(Ty::Unit))
            }
            ExprKind::Unsafe { stmts, tail } => {
                let fn_ret = self.fn_ret.clone();
                self.push_scope();
                self.unsafe_depth += 1;
                let res = (|| -> Result<ExprInfo, CompileError> {
                    self.check_stmts(stmts, &fn_ret)?;
                    match tail {
                        Some(t) => {
                            let ti = self.check_expr(t, expected, Access::Value)?;
                            if matches!(ti.ty, Ty::Fn { .. }) && self.expr_is_capturing(t) {
                                return Err(self.error(
                                    t.span,
                                    "cannot return a capturing closure from an `unsafe` block; bind it in an enclosing scope first",
                                ));
                            }
                            Ok(ti)
                        }
                        None if stmts_always_diverge(stmts) => {
                            Ok(ExprInfo::of(expected.cloned().unwrap_or(Ty::Unit)))
                        }
                        None => Ok(ExprInfo::of(Ty::Unit)),
                    }
                })();
                self.unsafe_depth -= 1;
                self.pop_scope();
                res?
            }
            ExprKind::Block { stmts, tail } => {
                let fn_ret = self.fn_ret.clone();
                self.push_scope();
                self.check_stmts(stmts, &fn_ret)?;
                let info = match tail {
                    Some(t) => {
                        let ti = self.check_expr(t, expected, Access::Value)?;
                        if matches!(ti.ty, Ty::Fn { .. }) && self.expr_is_capturing(t) {
                            self.pop_scope();
                            return Err(self.error(
                                t.span,
                                "cannot return a capturing closure from a block expression; bind it in an enclosing scope first",
                            ));
                        }
                        ti
                    }
                    None if stmts_always_diverge(stmts) => {
                        ExprInfo::of(expected.cloned().unwrap_or(Ty::Unit))
                    }
                    None => ExprInfo::of(Ty::Unit),
                };
                self.pop_scope();
                info
            }
            ExprKind::Try(inner) => {
                let info = self.check_expr(inner, None, Access::Value)?;
                match (&info.ty, &self.fn_ret) {
                    (Ty::Option(val_ty), Ty::Option(_)) => {
                        let ty = (**val_ty).clone();
                        let d = if matches!(ty, Ty::Array { .. })
                            || ty_contains_slice(&ty, self.tables, &mut HashSet::new())
                        {
                            Some(self.depth())
                        } else {
                            None
                        };
                        ExprInfo::of(ty).with_slice_depth(d)
                    }
                    (Ty::Result { ok, err }, Ty::Result { err: fn_err, .. }) => {
                        if err != fn_err {
                            return Err(self.error(
                                expr.span,
                                format!(
                                    "cannot use `?` to propagate error type `{}` in function returning error type `{}`",
                                    err.display(),
                                    fn_err.display()
                                ),
                            ));
                        }
                        let ty = (**ok).clone();
                        let d = if matches!(ty, Ty::Array { .. })
                            || ty_contains_slice(&ty, self.tables, &mut HashSet::new())
                        {
                            Some(self.depth())
                        } else {
                            None
                        };
                        ExprInfo::of(ty).with_slice_depth(d)
                    }
                    (Ty::Option(_), other) => {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "cannot use `?` on `Option` in a function returning `{}`",
                                other.display()
                            ),
                        ));
                    }
                    (Ty::Result { .. }, other) => {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "cannot use `?` on `Result` in a function returning `{}`",
                                other.display()
                            ),
                        ));
                    }
                    (other, _) => {
                        return Err(self.error(
                            expr.span,
                            format!(
                                "cannot apply `?` to `{}`; expected `Option<T>` or `Result<T, E>`",
                                other.display()
                            ),
                        ));
                    }
                }
            }
            _ => unreachable!("dispatched by check_expr"),
        };
        Ok(info)
    }


    fn check_builtin_unit_variant(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
    ) -> Result<Option<ExprInfo>, CompileError> {
        let is_opt_none = match &expr.kind {
            ExprKind::Name(name) if name == "None" && self.lookup("None").is_none() => true,
            ExprKind::Variant { path, args, fields, .. }
                if path.segments.len() == 2
                    && path.segments[0] == "Option"
                    && path.segments[1] == "None"
                    && args.is_empty()
                    && fields.is_empty() =>
            {
                true
            }
            _ => return Ok(None),
        };
        if !is_opt_none {
            return Ok(None);
        }
        let Some(Ty::Option(inner)) = expected else {
            return Err(self.error(
                expr.span,
                "cannot infer type of `Option::None`; add a type annotation such as `Option<i32>`",
            ));
        };
        let ty = Ty::Option(inner.clone());
        expr.kind = ExprKind::Variant {
            path: Path {
                segments: vec!["Option".into(), "None".into()],
                span: expr.span,
            },
            discr: Some(0),
            args: Vec::new(),
            fields: Vec::new(),
        };
        Ok(Some(ExprInfo::of(ty)))
    }

    fn is_builtin_ctor_path(&self, path: &Path) -> Option<(&'static str, &'static str)> {
        match path.segments.as_slice() {
            [e, v] if e == "Option" && (v == "Some" || v == "None") => {
                Some(("Option", if v == "Some" { "Some" } else { "None" }))
            }
            [e, v] if e == "Result" && (v == "Ok" || v == "Err") => {
                Some(("Result", if v == "Ok" { "Ok" } else { "Err" }))
            }
            [v] if v == "Some" && !self.has_user_fn_or_enum_local(v) => Some(("Option", "Some")),
            [v] if v == "None" && !self.has_user_fn_or_enum_local(v) => Some(("Option", "None")),
            [v] if v == "Ok" && !self.has_user_fn_or_enum_local(v) => Some(("Result", "Ok")),
            [v] if v == "Err" && !self.has_user_fn_or_enum_local(v) => Some(("Result", "Err")),
            _ => None,
        }
    }

    fn has_user_fn_or_enum_local(&self, name: &str) -> bool {
        let mut local = self.prefix.to_vec();
        local.push(name.to_string());
        self.tables.fns.contains_key(&key(&local)) || self.tables.fns.contains_key(name)
    }

    fn check_builtin_ctor(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
        enum_name: &'static str,
        variant_name: &'static str,
        is_struct_form: bool,
    ) -> Result<ExprInfo, CompileError> {
        let qual_label = format!("{enum_name}::{variant_name}");
        if is_struct_form {
            return Err(self.error(
                expr.span,
                if variant_name == "None" {
                    format!("variant `{qual_label}` has no payload")
                } else {
                    format!("variant `{qual_label}` has a tuple payload; use `{qual_label}(expr)`")
                },
            ));
        }
        let (path, mut args) = match &mut expr.kind {
            ExprKind::Call { path, args, type_args, .. } => {
                if !type_args.is_empty() {
                    return Err(self.error(
                        path.span,
                        "type arguments are not allowed on `Option`/`Result` variant constructors",
                    ));
                }
                (path.clone(), std::mem::take(args))
            }
            _ => unreachable!(),
        };
        if variant_name == "None" {
            return Err(self.error(
                expr.span,
                format!("variant `{qual_label}` has no payload"),
            ));
        }
        if args.len() != 1 {
            return Err(self.error(
                expr.span,
                format!("variant `{qual_label}` takes 1 field(s), but {} were given", args.len()),
            ));
        }
        let (ty, discr) = match (enum_name, variant_name) {
            ("Option", "Some") => {
                let want_inner = match expected {
                    Some(Ty::Option(t)) => Some(t.as_ref()),
                    _ => None,
                };
                let got = self.check_expr(&mut args[0], want_inner, Access::Value)?;
                if matches!(got.ty, Ty::Fn { .. }) && self.expr_is_capturing(&args[0]) {
                    return Err(self.error(
                        args[0].span,
                        "cannot store a capturing closure in a composite type",
                    ));
                }
                if ty_contains_ref(&got.ty) || matches!(got.ty, Ty::Slice { .. }) {
                    return Err(self.error(
                        args[0].span,
                        format!("`Option<{}>` is not supported (references and slices cannot be stored in `Option`)", got.ty.display()),
                    ));
                }
                if let Some(w) = want_inner {
                    if !assignable(w, &got.ty) {
                        return Err(self.error(
                            args[0].span,
                            format!("expected `{}`, found `{}`", w.display(), got.ty.display()),
                        ));
                    }
                }
                (Ty::Option(Box::new(got.ty)), 1)
            }
            ("Result", "Ok") => {
                let Some(Ty::Result { ok, err }) = expected else {
                    return Err(self.error(
                        expr.span,
                        "cannot infer error type of `Result::Ok`; add a type annotation such as `Result<T, E>`",
                    ));
                };
                let ok_t = ok.clone();
                let err_t = err.clone();
                let got = self.check_expr(&mut args[0], Some(&ok_t), Access::Value)?;
                if matches!(got.ty, Ty::Fn { .. }) && self.expr_is_capturing(&args[0]) {
                    return Err(self.error(
                        args[0].span,
                        "cannot store a capturing closure in a composite type",
                    ));
                }
                if !assignable(&ok_t, &got.ty) {
                    return Err(self.error(
                        args[0].span,
                        format!("expected `{}`, found `{}`", ok_t.display(), got.ty.display()),
                    ));
                }
                (Ty::Result { ok: ok_t, err: err_t }, 0)
            }
            ("Result", "Err") => {
                let Some(Ty::Result { ok, err }) = expected else {
                    return Err(self.error(
                        expr.span,
                        "cannot infer ok type of `Result::Err`; add a type annotation such as `Result<T, E>`",
                    ));
                };
                let ok_t = ok.clone();
                let err_t = err.clone();
                let got = self.check_expr(&mut args[0], Some(&err_t), Access::Value)?;
                if matches!(got.ty, Ty::Fn { .. }) && self.expr_is_capturing(&args[0]) {
                    return Err(self.error(
                        args[0].span,
                        "cannot store a capturing closure in a composite type",
                    ));
                }
                if !assignable(&err_t, &got.ty) {
                    return Err(self.error(
                        args[0].span,
                        format!("expected `{}`, found `{}`", err_t.display(), got.ty.display()),
                    ));
                }
                (Ty::Result { ok: ok_t, err: err_t }, 1)
            }
            _ => unreachable!(),
        };
        expr.kind = ExprKind::Variant {
            path: Path {
                segments: vec![enum_name.into(), variant_name.into()],
                span: path.span,
            },
            discr: Some(discr),
            args,
            fields: Vec::new(),
        };
        Ok(ExprInfo::of(ty))
    }

    fn check_variant_ctor_if_any(
        &mut self,
        expr: &mut Expr,
        expected: Option<&Ty>,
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
        if let Some((enum_name, variant_name)) = self.is_builtin_ctor_path(&path) {
            return self
                .check_builtin_ctor(
                    expr,
                    expected,
                    enum_name,
                    variant_name,
                    matches!(form, CtorForm::Struct),
                )
                .map(Some);
        }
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
        let mut variant_slice = None;
        for (arg, want) in args.iter_mut().zip(tys.iter()) {
            let got = self.check_expr(arg, Some(want), Access::Value)?;
            if matches!(got.ty, Ty::Fn { .. }) && self.expr_is_capturing(arg) {
                return Err(self.error(
                    arg.span,
                    "cannot store a capturing closure in a composite type",
                ));
            }
            if !assignable(want, &got.ty) {
                return Err(self.error(
                    arg.span,
                    format!("expected `{}`, found `{}`", want.display(), got.ty.display()),
                ));
            }
            if ty_contains_slice(want, self.tables, &mut HashSet::new()) {
                variant_slice = deeper_depth(variant_slice, got.slice_depth);
            }
        }
        let mut canon_path = path;
        if let Ty::Enum { path: eq, .. } = &enum_ty {
            if let Some(vn) = canon_path.segments.last().cloned() {
                let mut q = eq.clone();
                q.push(vn);
                canon_path.segments = q;
            }
        }
        expr.kind = ExprKind::Variant {
            path: canon_path,
            discr: Some(info.discr),
            args,
            fields: Vec::new(),
        };
        Ok(ExprInfo::of(enum_ty).with_slice_depth(variant_slice))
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
        let mut variant_slice = None;
        for (name, want) in &expected {
            let Some(f) = fields.iter_mut().find(|f| &f.name == name) else {
                return Err(self.error(
                    expr.span,
                    format!("missing field `{name}` on variant `{}`", path.join()),
                ));
            };
            f.field_ty = Some(want.clone());
            let got = self.check_expr(&mut f.value, Some(want), Access::Value)?;
            if matches!(got.ty, Ty::Fn { .. }) && self.expr_is_capturing(&f.value) {
                return Err(self.error(
                    f.value.span,
                    "cannot store a capturing closure in a composite type",
                ));
            }
            if !assignable(want, &got.ty) {
                return Err(self.error(
                    f.value.span,
                    format!("expected `{}`, found `{}`", want.display(), got.ty.display()),
                ));
            }
            if ty_contains_slice(want, self.tables, &mut HashSet::new()) {
                variant_slice = deeper_depth(variant_slice, got.slice_depth);
            }
        }
        let mut canon_path = path;
        if let Ty::Enum { path: eq, .. } = &enum_ty {
            if let Some(vn) = canon_path.segments.last().cloned() {
                let mut q = eq.clone();
                q.push(vn);
                canon_path.segments = q;
            }
        }
        expr.kind = ExprKind::Variant {
            path: canon_path,
            discr: Some(info.discr),
            args: Vec::new(),
            fields,
        };
        Ok(ExprInfo::of(enum_ty).with_slice_depth(variant_slice))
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
                slice_depth: None,
                decl_span: None,
                is_param: false,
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
        let is_int_match = matches!(st.ty, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64);
        let (enum_label, variants) = match &st.ty {
            Ty::Bool | Ty::Str | Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 => (st.ty.display(), Vec::new()),
            Ty::Enum { path, .. } => {
                let info = self.tables.enums.get(&key(path)).unwrap();
                (
                    path.join("::"),
                    info.variants
                        .iter()
                        .map(|v| (v.name.clone(), v.payload.clone()))
                        .collect::<Vec<_>>(),
                )
            }
            Ty::Option(inner) => (
                st.ty.display(),
                vec![
                    ("None".into(), PayloadKind::Unit),
                    ("Some".into(), PayloadKind::Tuple(vec![(**inner).clone()])),
                ],
            ),
            Ty::Result { ok, err } => (
                st.ty.display(),
                vec![
                    ("Ok".into(), PayloadKind::Tuple(vec![(**ok).clone()])),
                    ("Err".into(), PayloadKind::Tuple(vec![(**err).clone()])),
                ],
            ),
            other => {
                return Err(self.error(
                    scrutinee.span,
                    format!("`match` requires an enum, integer, `Option`, or `Result`, found `{}`", other.display()),
                ));
            }
        };
        if arms.is_empty() {
            return Err(self.error(match_span, "`match` needs at least one arm"));
        }
        let mut covered: HashSet<String> = HashSet::new();
        let mut covered_ints: HashSet<i128> = HashSet::new();
        let mut has_wild = false;
        let mut arm_ty: Option<Ty> = expected.cloned();
        for arm in arms.iter_mut() {
            let is_guarded = arm.guard.is_some();
            let payload = match &mut arm.pat {
                Pat::Wild { span } => {
                    if has_wild {
                        return Err(self.error(*span, "unreachable `_` pattern"));
                    }
                    if !is_guarded {
                        has_wild = true;
                    }
                    None
                }
                Pat::Literal { text, boolean, span } => {
                    if st.ty != if *boolean {Ty::Bool} else {Ty::Str} {
                        return Err(self.error(*span,"literal pattern does not match scrutinee type"));
                    }
                    if has_wild || covered.contains(text) { return Err(self.error(*span,"unreachable literal pattern")); }
                    if !is_guarded { covered.insert(text.clone()); }
                    None
                }
                Pat::Int { value, span } => {
                    if !is_int_match {
                        return Err(self.error(
                            *span,
                            format!("integer pattern does not match scrutinee type `{}`", st.ty.display()),
                        ));
                    }
                    if has_wild || covered_ints.contains(value) {
                        return Err(self.error(*span, format!("unreachable pattern `{value}`")));
                    }
                    match st.ty {
                        Ty::I32 if *value < i32::MIN as i128 || *value > i32::MAX as i128 => {
                            return Err(self.error(*span, format!("pattern `{value}` does not fit in `i32`")));
                        }
                        Ty::I64 if *value < i64::MIN as i128 || *value > i64::MAX as i128 => {
                            return Err(self.error(*span, format!("pattern `{value}` does not fit in `i64`")));
                        }
                        Ty::U32 if *value < 0 || *value > u32::MAX as i128 => {
                            return Err(self.error(*span, format!("pattern `{value}` does not fit in `u32`")));
                        }
                        Ty::U64 if *value < 0 || *value > u64::MAX as i128 => {
                            return Err(self.error(*span, format!("pattern `{value}` does not fit in `u64`")));
                        }
                        _ => {}
                    }
                    if !is_guarded {
                        covered_ints.insert(*value);
                    }
                    None
                }
                Pat::Or(alts) => {
                    let mut seen_ints: HashSet<i128> = HashSet::new();
                    let mut seen_vars: HashSet<String> = HashSet::new();
                    for alt in alts.iter_mut() {
                        match alt {
                            Pat::Wild { span } => {
                                return Err(self.error(*span, "wildcard `_` is not allowed inside OR-patterns"));
                            }
                            Pat::Or(_) => {
                                return Err(self.error(arm.span, "nested OR-patterns are not supported"));
                            }
                            Pat::Literal { span, .. } => return Err(self.error(*span,"literal alternatives require separate arms")),
                            Pat::Int { value, span } => {
                                if !is_int_match {
                                    return Err(self.error(
                                        *span,
                                        format!("integer pattern does not match scrutinee type `{}`", st.ty.display()),
                                    ));
                                }
                                if has_wild || covered_ints.contains(value) || !seen_ints.insert(*value) {
                                    return Err(self.error(*span, format!("duplicate or unreachable pattern `{value}`")));
                                }
                            }
                            Pat::Variant { path, form, binds } => {
                                if binds.iter().any(|b| b.name != "_") {
                                    return Err(self.error(
                                        path.span,
                                        "bindings are not allowed inside OR-patterns",
                                    ));
                                }
                                let (vname, vpayload) = match &st.ty {
                                    Ty::Option(_) => {
                                        let vn = match path.segments.as_slice() {
                                            [e, v] if e == "Option" && (v == "Some" || v == "None") => v.clone(),
                                            [v] if v == "Some" || v == "None" => v.clone(),
                                            _ => {
                                                return Err(self.error(
                                                    path.span,
                                                    format!("pattern `{}` does not match scrutinee type `{}`", path.join(), st.ty.display()),
                                                ));
                                            }
                                        };
                                        let p = variants.iter().find(|(n, _)| n == &vn).unwrap().1.clone();
                                        (vn, p)
                                    }
                                    Ty::Result { .. } => {
                                        let vn = match path.segments.as_slice() {
                                            [e, v] if e == "Result" && (v == "Ok" || v == "Err") => v.clone(),
                                            [v] if v == "Ok" || v == "Err" => v.clone(),
                                            _ => {
                                                return Err(self.error(
                                                    path.span,
                                                    format!("pattern `{}` does not match scrutinee type `{}`", path.join(), st.ty.display()),
                                                ));
                                            }
                                        };
                                        let p = variants.iter().find(|(n, _)| n == &vn).unwrap().1.clone();
                                        (vn, p)
                                    }
                                    _ => {
                                        let (ty, vinfo) = lookup_variant(self.file, self.src, self.prefix, path, self.tables)?;
                                        if ty != st.ty {
                                            return Err(self.error(
                                                path.span,
                                                format!("pattern `{}` does not match scrutinee type `{}`", path.join(), st.ty.display()),
                                            ));
                                        }
                                        if let Ty::Enum { path: eq, .. } = &ty {
                                            if let Some(vn) = path.segments.last().cloned() {
                                                let mut q = eq.clone();
                                                q.push(vn);
                                                path.segments = q;
                                            }
                                        }
                                        (path.segments.last().unwrap().clone(), vinfo.payload)
                                    }
                                };
                                if has_wild || covered.contains(&vname) || !seen_vars.insert(vname) {
                                    return Err(self.error(path.span, format!("duplicate or unreachable pattern `{}`", path.join())));
                                }
                                self.check_pat_shape(path, *form, binds, &vpayload)?;
                            }
                        }
                    }
                    if !is_guarded {
                        covered_ints.extend(seen_ints);
                        covered.extend(seen_vars);
                    }
                    None
                }
                Pat::Variant { path, form, binds } => {
                    let (vname, vpayload) = match &st.ty {
                        Ty::Option(_) => {
                            let vn = match path.segments.as_slice() {
                                [e, v] if e == "Option" && (v == "Some" || v == "None") => v.clone(),
                                [v] if v == "Some" || v == "None" => v.clone(),
                                _ => {
                                    return Err(self.error(
                                        path.span,
                                        format!(
                                            "pattern `{}` does not match scrutinee type `{}`",
                                            path.join(),
                                            st.ty.display()
                                        ),
                                    ));
                                }
                            };
                            let p = variants.iter().find(|(n, _)| n == &vn).unwrap().1.clone();
                            (vn, p)
                        }
                        Ty::Result { .. } => {
                            let vn = match path.segments.as_slice() {
                                [e, v] if e == "Result" && (v == "Ok" || v == "Err") => v.clone(),
                                [v] if v == "Ok" || v == "Err" => v.clone(),
                                _ => {
                                    return Err(self.error(
                                        path.span,
                                        format!(
                                            "pattern `{}` does not match scrutinee type `{}`",
                                            path.join(),
                                            st.ty.display()
                                        ),
                                    ));
                                }
                            };
                            let p = variants.iter().find(|(n, _)| n == &vn).unwrap().1.clone();
                            (vn, p)
                        }
                        _ => {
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
                            if let Ty::Enum { path: eq, .. } = &ty {
                                if let Some(vn) = path.segments.last().cloned() {
                                    let mut q = eq.clone();
                                    q.push(vn);
                                    path.segments = q;
                                }
                            }
                            (path.segments.last().unwrap().clone(), vinfo.payload)
                        }
                    };
                    if has_wild || covered.contains(&vname) {
                        return Err(self.error(
                            path.span,
                            format!("unreachable pattern `{}`", path.join()),
                        ));
                    }
                    if !is_guarded {
                        covered.insert(vname);
                    }
                    self.check_pat_shape(path, *form, binds, &vpayload)?;
                    Some((vpayload, binds.clone()))
                }
            };
            self.push_scope();
            if let Some((payload, binds)) = payload {
                self.bind_pat_payload(&payload, &binds)?;
            }
            if let Some(guard) = &mut arm.guard {
                let gi = self.check_expr(guard, None, Access::Value)?;
                if !matches!(gi.ty, Ty::Bool | Ty::I32) {
                    self.pop_scope();
                    return Err(self.error(
                        guard.span,
                        format!("match guard must be `bool` or `i32`, found `{}`", gi.ty.display()),
                    ));
                }
            }
            let bt = self.check_expr(&mut arm.body, arm_ty.as_ref(), Access::Value)?;
            self.pop_scope();
            if matches!(bt.ty, Ty::Fn { .. }) && expr_has_fresh_capturing_closure(&arm.body) {
                return Err(self.error(
                    arm.body.span,
                    "cannot return a fresh capturing closure from a `match` arm; bind it to a local first",
                ));
            }
            let arm_diverges = expr_always_diverges(&arm.body);
            if !arm_diverges {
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
        }
        if !has_wild {
            if st.ty == Ty::Str || (st.ty == Ty::Bool && covered.len() != 2) {
                return Err(self.error(match_span,"non-exhaustive literal match, add a wildcard arm"));
            }
            if is_int_match {
                return Err(self.error(
                    match_span,
                    format!("non-exhaustive integer `match` on `{}`: add a `_ => ...` arm", st.ty.display()),
                ));
            }
            for (v, _) in &variants {
                if !covered.contains(v) {
                    return Err(self.error(
                        match_span,
                        format!(
                            "non-exhaustive `match`: variant `{}` of `{}` is not covered",
                            v,
                            enum_label
                        ),
                    ));
                }
            }
        }
        Ok(arm_ty.unwrap_or_else(|| expected.cloned().unwrap_or(Ty::Unit)))
    }
}

fn expr_has_fresh_capturing_closure(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Closure { captures, .. } => !captures.is_empty(),
        ExprKind::If {
            then_expr,
            else_expr,
            ..
        } => {
            expr_has_fresh_capturing_closure(then_expr)
                || expr_has_fresh_capturing_closure(else_expr)
        }
        ExprKind::Match { arms, .. } => {
            arms.iter().any(|a| expr_has_fresh_capturing_closure(&a.body))
        }
        ExprKind::Block { tail: Some(t), .. } | ExprKind::Unsafe { tail: Some(t), .. } => expr_has_fresh_capturing_closure(t),
        _ => false,
    }
}

fn expr_always_diverges(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Return(_) => true,
        ExprKind::Block { stmts, tail: None } | ExprKind::Unsafe { stmts, tail: None } => stmts_always_diverge(stmts),
        ExprKind::Block { tail: Some(t), .. } | ExprKind::Unsafe { tail: Some(t), .. } => expr_always_diverges(t),
        _ => false,
    }
}

fn fields_overlap(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(fa), Some(fb)) => fa == fb,
        _ => true,
    }
}

fn top_struct_field<'a>(base: &'a Expr, outer: &'a str) -> &'a str {
    let mut cur = base;
    let mut f = outer;
    while let ExprKind::Field { base: b, field, .. } = &cur.kind {
        f = field.as_str();
        cur = b;
    }
    f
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
        ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } => assign_root_name(base),
        _ => None,
    }
}

/// Root variable of any place expression (names, fields, and indexed places).
fn place_root_name(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Name(n) => Some(n.clone()),
        ExprKind::Field { base, .. } | ExprKind::TupleIndex { base, .. } | ExprKind::Index { base, .. } => place_root_name(base),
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

/// Reject passing the same binding directly to two reference parameters of
/// the same call when either parameter is `&mut T`, without holding a blanket
/// mutable loan across unrelated sibling field reads or nested calls.
fn check_call_reborrow_aliasing(
    file: &str,
    src: &str,
    args: &[Expr],
    params: &[Ty],
) -> Result<(), CompileError> {
    let mut seen: Vec<(&str, bool)> = Vec::new();
    for (arg, want) in args.iter().zip(params.iter()) {
        if !matches!(want, Ty::Ref { .. }) {
            continue;
        }
        let name = match &arg.kind {
            ExprKind::Name(n) => Some(n.as_str()),
            ExprKind::Borrow { inner, .. } => match &inner.kind {
                ExprKind::Name(n) => Some(n.as_str()),
                _ => None,
            },
            _ => None,
        };
        let Some(name) = name else { continue };
        let is_mut = matches!(want, Ty::Ref { mutable: true, .. });
        if seen.iter().any(|(prev, prev_mut)| *prev == name && (*prev_mut || is_mut)) {
            return Err(CompileError::at(
                file,
                src,
                arg.span,
                format!("cannot reborrow `{name}` because it is borrowed"),
            )
            .with_hint(format!(
                "avoid passing two overlapping `&mut` borrows of `{name}` in the same call"
            )));
        }
        seen.push((name, is_mut));
    }
    Ok(())
}

fn assignable(want: &Ty, got: &Ty) -> bool {
    if want == got {
        return true;
    }
    match (want, got) {
        (Ty::Slice { elem: w }, Ty::Array { elem: g, .. }) => w == g,
        // M63: auto-reborrow `&mut T` where `&T` is expected.
        (Ty::Ref { inner: w, mutable: false }, Ty::Ref { inner: g, mutable: true }) => w == g,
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
        if let Some(imp) = lookup_import(prefix, &path.segments[0], tables) {
            if let Some(s) = tables.fns.get(&key(imp)) {
                return Ok(s);
            }
        }
    } else {
        let mut local = prefix.to_vec();
        local.extend(path.segments.iter().cloned());
        if let Some(s) = tables.fns.get(&key(&local)) {
            return Ok(s);
        }
        if let Some(s) = tables.fns.get(&path.join()) {
            return Ok(s);
        }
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
        if let Some(imp) = lookup_import(prefix, &enum_path.segments[0], tables) {
            if tables.enums.contains_key(&key(imp)) {
                return Some(imp.clone());
            }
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

/// True when the checked expression is typed `u64` or contains an integer
/// literal that is only valid as `u64` (above `i64::MAX`). Used to keep the
/// `i32` constant contract evaluator away from `u64` expressions (M57).
fn expr_uses_u64(expr: &Expr) -> bool {
    if matches!(expr.ty, Some(Ty::U64)) {
        return true;
    }
    match &expr.kind {
        ExprKind::Int(n) => !fits_i64(*n),
        ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Unit | ExprKind::Str(_) | ExprKind::Name(_) | ExprKind::Spawn { .. } => false,
        ExprKind::UnaryNeg(inner)
        | ExprKind::LogicalNot(inner)
        | ExprKind::Comptime { inner }
        | ExprKind::Borrow { inner, .. }
        | ExprKind::Deref { inner }
        | ExprKind::Cast { expr: inner, .. }
        | ExprKind::Try(inner)
        | ExprKind::Return(inner) => expr_uses_u64(inner),
        ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
            stmts.iter().any(|s| match s { Stmt::Expr { expr, .. } | Stmt::Return { value: expr, .. } | Stmt::Let { value: expr, .. } | Stmt::LetTuple { value: expr, .. } => expr_uses_u64(expr), _ => false })
                || tail.as_ref().is_some_and(|t| expr_uses_u64(t))
        }
        ExprKind::Field { base: inner, .. } | ExprKind::TupleIndex { base: inner, .. } => expr_uses_u64(inner),
        ExprKind::Binary { left, right, .. } => expr_uses_u64(left) || expr_uses_u64(right),
        ExprKind::Call { args, .. } => args.iter().any(expr_uses_u64),
        ExprKind::MethodCall { base, args, .. } => {
            expr_uses_u64(base) || args.iter().any(expr_uses_u64)
        }
        ExprKind::Index { base, index } => expr_uses_u64(base) || expr_uses_u64(index),
        ExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_uses_u64(&f.value)),
        ExprKind::ArrayRepeat { elem, .. } => expr_uses_u64(elem),
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => elems.iter().any(expr_uses_u64),
        ExprKind::Variant { args, fields, .. } => {
            args.iter().any(expr_uses_u64) || fields.iter().any(|f| expr_uses_u64(&f.value))
        }
        ExprKind::If {
            cond,
            then_expr,
            else_expr,
        } => expr_uses_u64(cond) || expr_uses_u64(then_expr) || expr_uses_u64(else_expr),
        ExprKind::Closure { body, .. } => expr_uses_u64(body),
        ExprKind::Match { scrutinee, arms } => {
            expr_uses_u64(scrutinee)
                || arms.iter().any(|a| {
                    a.guard.as_ref().is_some_and(expr_uses_u64) || expr_uses_u64(&a.body)
                })
        }
    }
}

/// True when the checked expression is typed `u32` or contains a `u32`
/// literal in its subtree. Used to keep the `i32` constant contract evaluator
/// away from `u32` expressions (M58), mirroring `expr_uses_u64`.
fn expr_uses_u32(expr: &Expr) -> bool {
    if matches!(expr.ty, Some(Ty::U32)) {
        return true;
    }
    match &expr.kind {
        ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Unit | ExprKind::Str(_) | ExprKind::Name(_) | ExprKind::Spawn { .. } => false,
        ExprKind::Int(n) => !fits_i32(*n),
        ExprKind::UnaryNeg(inner)
        | ExprKind::LogicalNot(inner)
        | ExprKind::Comptime { inner }
        | ExprKind::Borrow { inner, .. }
        | ExprKind::Deref { inner }
        | ExprKind::Cast { expr: inner, .. }
        | ExprKind::Try(inner)
        | ExprKind::Return(inner) => expr_uses_u32(inner),
        ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
            stmts.iter().any(|s| match s { Stmt::Expr { expr, .. } | Stmt::Return { value: expr, .. } | Stmt::Let { value: expr, .. } | Stmt::LetTuple { value: expr, .. } => expr_uses_u32(expr), _ => false })
                || tail.as_ref().is_some_and(|t| expr_uses_u32(t))
        }
        ExprKind::Field { base: inner, .. } | ExprKind::TupleIndex { base: inner, .. } => expr_uses_u32(inner),
        ExprKind::Binary { left, right, .. } => expr_uses_u32(left) || expr_uses_u32(right),
        ExprKind::Call { args, .. } => args.iter().any(expr_uses_u32),
        ExprKind::MethodCall { base, args, .. } => {
            expr_uses_u32(base) || args.iter().any(expr_uses_u32)
        }
        ExprKind::Index { base, index } => expr_uses_u32(base) || expr_uses_u32(index),
        ExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_uses_u32(&f.value)),
        ExprKind::ArrayRepeat { elem, .. } => expr_uses_u32(elem),
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => elems.iter().any(expr_uses_u32),
        ExprKind::Variant { args, fields, .. } => {
            args.iter().any(expr_uses_u32) || fields.iter().any(|f| expr_uses_u32(&f.value))
        }
        ExprKind::If {
            cond,
            then_expr,
            else_expr,
        } => expr_uses_u32(cond) || expr_uses_u32(then_expr) || expr_uses_u32(else_expr),
        ExprKind::Closure { body, .. } => expr_uses_u32(body),
        ExprKind::Match { scrutinee, arms } => {
            expr_uses_u32(scrutinee)
                || arms.iter().any(|a| {
                    a.guard.as_ref().is_some_and(expr_uses_u32) || expr_uses_u32(&a.body)
                })
        }
    }
}

/// Diagnostic for an operator applied to mixed integer types (`i32`/`i64`/
/// `u64`/`u32`). Keeps the M55/M57 wording when no `u32` operand is involved.
fn mixed_int_operands_msg(op: BinOp, a: &Ty, b: &Ty) -> String {
    if matches!(a, Ty::U32) || matches!(b, Ty::U32) {
        format!(
            "operator `{}` requires both operands to be `i32`, both `i64`, both `u64`, or both `u32`, found `{}` and `{}`",
            op.as_str(),
            a.display(),
            b.display()
        )
    } else if matches!(a, Ty::U64) || matches!(b, Ty::U64) {
        format!(
            "operator `{}` requires both operands to be `i32`, both `i64`, or both `u64`, found `{}` and `{}`",
            op.as_str(),
            a.display(),
            b.display()
        )
    } else {
        format!(
            "operator `{}` requires both operands to be `i32` or both `i64`, found `{}` and `{}`",
            op.as_str(),
            a.display(),
            b.display()
        )
    }
}

fn fits_i32(v: i128) -> bool {
    v >= i128::from(i32::MIN) && v <= i128::from(i32::MAX)
}

/// Fits in a signed 64-bit integer.
pub fn fits_i64(v: i128) -> bool {
    v >= i128::from(i64::MIN) && v <= i128::from(i64::MAX)
}

/// Fits in an unsigned 64-bit integer.
fn fits_u64(v: i128) -> bool {
    v >= 0 && v <= i128::from(u64::MAX)
}

/// Fits in an unsigned 32-bit integer.
fn fits_u32(v: i128) -> bool {
    v >= 0 && v <= i128::from(u32::MAX)
}

/// True for an expression built only from integer literals (optionally under
/// unary `-`) and arithmetic/bitwise/shift operators. Such an expression can
/// adopt `i64`/`u64` from its context (`let x: i64 = (1 + 2) * 3;`,
/// `1 + x64`, `let x: u64 = (1 + 2) * 3;`, `1 + xu`).
fn is_int_literal_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int(_) => true,
        ExprKind::UnaryNeg(inner) => is_int_literal_expr(inner),
        ExprKind::Binary { op, left, right }
            if !matches!(
                op,
                BinOp::And
                    | BinOp::Or
                    | BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
            ) =>
        {
            is_int_literal_expr(left) && is_int_literal_expr(right)
        }
        _ => false,
    }
}

/// Folded value of an integer literal expression, or `None` if the expression
/// is not a literal or negation of a literal overflows `i64`.
fn literal_int_value(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Int(n) => Some(*n),
        ExprKind::UnaryNeg(inner) => match &inner.kind {
            ExprKind::Int(m) => m.checked_neg(),
            _ => None,
        },
        _ => None,
    }
}

enum Fold {
    NotConst,
    Value(i128),
    Overflow,
    DivZero,
    ShiftRange,
}

/// Fit a folded signed value into the operation's width: `bits == None` is
/// `i32`, `Some(64)` is the signed 64-bit family (`i64`).
fn fold_fit(v: i128, bits: Option<u32>) -> Fold {
    match bits {
        Some(64) => {
            if fits_i64(v) {
                Fold::Value(v)
            } else {
                Fold::Overflow
            }
        }
        _ => {
            if fits_i32(v) {
                Fold::Value(v)
            } else {
                Fold::Overflow
            }
        }
    }
}

fn fold_arith(expr: &Expr, bits: Option<u32>) -> Fold {
    match &expr.kind {
        ExprKind::Int(n) => Fold::Value(*n),
        ExprKind::UnaryNeg(inner) => match fold_arith(inner, bits) {
            Fold::Value(v) => match v.checked_neg() {
                Some(r) => fold_fit(r, bits),
                None => Fold::Overflow,
            },
            other => other,
        },
        ExprKind::LogicalNot(inner) => match fold_arith(inner, bits) {
            Fold::Value(v) => Fold::Value(if v == 0 { 1 } else { 0 }),
            other => other,
        },
        ExprKind::Binary { op, left, right } => fold_binary(*op, left, right, bits),
        _ => Fold::NotConst,
    }
}

/// Fold `-expr` (`expr` is the operand of a written unary `-`) for the signed
/// families: `i32` when `bits == None`, `i64` when `Some(64)`. The operand's
/// folded value must lie inside the family's range and its negation must too.
/// In `i64`, `-(-9223372036854775807 - 1)` is `+9223372036854775808` and
/// overflows, and `-(... )` of a folded `i64::MIN` overflow too. (A written
/// `-9223372036854775808` is the parser's own folded `Int(i64::MIN)` or a
/// `UnaryNeg(Int(9223372036854775807))`, both handled in `UnaryNeg` checking.)
fn fold_arith_neg(expr: &Expr, bits: Option<u32>) -> Fold {
    match fold_arith(expr, bits) {
        Fold::Value(v) => {
            let in_range = if bits == Some(64) {
                fits_i64(v)
            } else {
                fits_i32(v)
            };
            if !in_range {
                return Fold::Overflow;
            }
            match v.checked_neg() {
                Some(r) => fold_fit(r, bits),
                None => Fold::Overflow,
            }
        }
        other => other,
    }
}

fn fold_binary(op: BinOp, left: &Expr, right: &Expr, bits: Option<u32>) -> Fold {
    let is64 = bits == Some(64);
    let l = fold_arith(left, bits);
    let r = fold_arith(right, bits);
    if matches!(op, BinOp::And | BinOp::Or) {
        return match (l, r) {
            (Fold::Value(a), Fold::Value(b)) => {
                let truth = if matches!(op, BinOp::And) {
                    a != 0 && b != 0
                } else {
                    a != 0 || b != 0
                };
                Fold::Value(if truth { 1 } else { 0 })
            }
            _ => Fold::NotConst,
        };
    }
    if matches!(op, BinOp::Div | BinOp::Rem) {
        if let Fold::Value(0) = r {
            return Fold::DivZero;
        }
    }
    let shift_limit: i128 = if is64 { 64 } else { 32 };
    if matches!(op, BinOp::Shl | BinOp::Shr) {
        if let Fold::Value(b) = r {
            if !(0..shift_limit).contains(&b) {
                return Fold::ShiftRange;
            }
        }
    }
    match (l, r) {
        (Fold::Overflow, _) | (_, Fold::Overflow) => Fold::Overflow,
        (Fold::DivZero, _) | (_, Fold::DivZero) => Fold::DivZero,
        (Fold::ShiftRange, _) | (_, Fold::ShiftRange) => Fold::ShiftRange,
        (Fold::Value(a), Fold::Value(b)) => match op {
            BinOp::Add => a.checked_add(b).map(|v| fold_fit(v, bits)).unwrap_or(Fold::Overflow),
            BinOp::Sub => a.checked_sub(b).map(|v| fold_fit(v, bits)).unwrap_or(Fold::Overflow),
            BinOp::Mul => a.checked_mul(b).map(|v| fold_fit(v, bits)).unwrap_or(Fold::Overflow),
            BinOp::Div => {
                if !is64 && a == i128::from(i32::MIN) && b == -1 {
                    return Fold::Overflow;
                }
                // M57: `i64::MIN / -1` folds as an overflow even when the
                // operands come from folded expressions (M55 semantics).
                if is64 && a == i128::from(i64::MIN) && b == -1 {
                    return Fold::Overflow;
                }
                a.checked_div(b).map(|v| fold_fit(v, bits)).unwrap_or(Fold::Overflow)
            }
            BinOp::Rem => {
                if !is64 && a == i128::from(i32::MIN) && b == -1 {
                    return Fold::Overflow;
                }
                if is64 && a == i128::from(i64::MIN) && b == -1 {
                    return Fold::Overflow;
                }
                a.checked_rem(b).map(|v| fold_fit(v, bits)).unwrap_or(Fold::Overflow)
            }
            BinOp::BitAnd => fold_fit(a & b, bits),
            BinOp::BitOr => fold_fit(a | b, bits),
            BinOp::BitXor => fold_fit(a ^ b, bits),
            BinOp::Shl => {
                let sh = b as u32;
                let v = if is64 {
                    i128::from(((a as i64 as u64) << sh) as i64)
                } else {
                    i128::from((((a as i32) as u32) << sh) as i32 as i64)
                };
                fold_fit(v, bits)
            }
            BinOp::Shr => {
                let sh = b as u32;
                let v = if is64 {
                    i128::from((a as i64) >> sh)
                } else {
                    i128::from(((a as i32) >> sh) as i64)
                };
                fold_fit(v, bits)
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
            | BinOp::And | BinOp::Or => Fold::NotConst,
        },
        _ => Fold::NotConst,
    }
}

/// Unsigned 64-bit constant folding (M57). Mirrors `fold_binary` with
/// unsigned semantics: values are `0..=u64::MAX`, arithmetic wraps into
/// overflow, `>>` is logical and shifts are `0..=63`. A negative literal,
/// unary negation or a shift count outside `0..=63` is a front-end error
/// (`Fold::Overflow` / `Fold::ShiftRange`), and an untyped result that falls
/// outside `u64` is `Fold::Overflow`, keeping every folded `u64` value in range.
fn fold_arith_u64(expr: &Expr) -> Fold {
    match &expr.kind {
        ExprKind::Int(n) => {
            if fits_u64(*n) {
                Fold::Value(*n)
            } else if fits_i64(*n) {
                // A negative magnitude is typed `i64` by the front end; in a
                // mixed u64 expression it is a type error, not a fold.
                Fold::NotConst
            } else {
                Fold::Overflow
            }
        }
        ExprKind::UnaryNeg(_) => Fold::Overflow,
        ExprKind::LogicalNot(inner) => match fold_arith_u64(inner) {
            Fold::Value(v) => Fold::Value(if v == 0 { 1 } else { 0 }),
            other => other,
        },
        ExprKind::Binary { op, left, right } => fold_binary_u64(*op, left, right),
        _ => Fold::NotConst,
    }
}

fn fold_binary_u64(op: BinOp, left: &Expr, right: &Expr) -> Fold {
    let l = fold_arith_u64(left);
    let r = fold_arith_u64(right);
    if matches!(op, BinOp::And | BinOp::Or) {
        return match (l, r) {
            (Fold::Value(a), Fold::Value(b)) => {
                let truth = if matches!(op, BinOp::And) {
                    a != 0 && b != 0
                } else {
                    a != 0 || b != 0
                };
                Fold::Value(if truth { 1 } else { 0 })
            }
            _ => Fold::NotConst,
        };
    }
    if matches!(op, BinOp::Div | BinOp::Rem) {
        if let Fold::Value(0) = r {
            return Fold::DivZero;
        }
    }
    if matches!(op, BinOp::Shl | BinOp::Shr) {
        if let Fold::Value(b) = r {
            if !(0..64).contains(&b) {
                return Fold::ShiftRange;
            }
        }
    }
    match (l, r) {
        (Fold::Overflow, _) | (_, Fold::Overflow) => Fold::Overflow,
        (Fold::DivZero, _) | (_, Fold::DivZero) => Fold::DivZero,
        (Fold::ShiftRange, _) | (_, Fold::ShiftRange) => Fold::ShiftRange,
        (Fold::NotConst, _) | (_, Fold::NotConst) => Fold::NotConst,
        (Fold::Value(a), Fold::Value(b)) => {
            let (a, b) = (a as u64, b as u64);
            match op {
                BinOp::Add => a
                    .checked_add(b)
                    .map(|v| Fold::Value(i128::from(v)))
                    .unwrap_or(Fold::Overflow),
                BinOp::Sub => a
                    .checked_sub(b)
                    .map(|v| Fold::Value(i128::from(v)))
                    .unwrap_or(Fold::Overflow),
                BinOp::Mul => a
                    .checked_mul(b)
                    .map(|v| Fold::Value(i128::from(v)))
                    .unwrap_or(Fold::Overflow),
                BinOp::Div => Fold::Value(i128::from(a / b)),
                BinOp::Rem => Fold::Value(i128::from(a % b)),
                BinOp::BitAnd => Fold::Value(i128::from(a & b)),
                BinOp::BitOr => Fold::Value(i128::from(a | b)),
                BinOp::BitXor => Fold::Value(i128::from(a ^ b)),
                BinOp::Shl => Fold::Value(i128::from(a << (b as u32))),
                BinOp::Shr => Fold::Value(i128::from(a >> (b as u32))),
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                | BinOp::And | BinOp::Or => Fold::NotConst,
            }
        }
    }
}

/// Unsigned 32-bit constant folding (M58). Mirrors `fold_binary_u64` with
/// `u32` semantics: values are `0..=4294967295`, arithmetic overflow and
/// underflow are `Fold::Overflow`, `>>` is logical and shift counts are
/// `0..=31`. Unary `-` is always rejected (`Fold::Overflow`).
fn fold_arith_u32(expr: &Expr) -> Fold {
    match &expr.kind {
        ExprKind::Int(n) => {
            if fits_u32(*n) {
                Fold::Value(*n)
            } else if fits_i64(*n) {
                Fold::NotConst
            } else {
                Fold::Overflow
            }
        }
        ExprKind::UnaryNeg(_) => Fold::Overflow,
        ExprKind::LogicalNot(inner) => match fold_arith_u32(inner) {
            Fold::Value(v) => Fold::Value(if v == 0 { 1 } else { 0 }),
            other => other,
        },
        ExprKind::Binary { op, left, right } => fold_binary_u32(*op, left, right),
        _ => Fold::NotConst,
    }
}

fn fold_binary_u32(op: BinOp, left: &Expr, right: &Expr) -> Fold {
    let l = fold_arith_u32(left);
    let r = fold_arith_u32(right);
    if matches!(op, BinOp::And | BinOp::Or) {
        return match (l, r) {
            (Fold::Value(a), Fold::Value(b)) => {
                let truth = if matches!(op, BinOp::And) {
                    a != 0 && b != 0
                } else {
                    a != 0 || b != 0
                };
                Fold::Value(if truth { 1 } else { 0 })
            }
            _ => Fold::NotConst,
        };
    }
    if matches!(op, BinOp::Div | BinOp::Rem) {
        if let Fold::Value(0) = r {
            return Fold::DivZero;
        }
    }
    if matches!(op, BinOp::Shl | BinOp::Shr) {
        if let Fold::Value(b) = r {
            if !(0..32).contains(&b) {
                return Fold::ShiftRange;
            }
        }
    }
    match (l, r) {
        (Fold::Overflow, _) | (_, Fold::Overflow) => Fold::Overflow,
        (Fold::DivZero, _) | (_, Fold::DivZero) => Fold::DivZero,
        (Fold::ShiftRange, _) | (_, Fold::ShiftRange) => Fold::ShiftRange,
        (Fold::NotConst, _) | (_, Fold::NotConst) => Fold::NotConst,
        (Fold::Value(a), Fold::Value(b)) => {
            let (a, b) = (a as u32, b as u32);
            match op {
                BinOp::Add => a
                    .checked_add(b)
                    .map(|v| Fold::Value(i128::from(v)))
                    .unwrap_or(Fold::Overflow),
                BinOp::Sub => a
                    .checked_sub(b)
                    .map(|v| Fold::Value(i128::from(v)))
                    .unwrap_or(Fold::Overflow),
                BinOp::Mul => a
                    .checked_mul(b)
                    .map(|v| Fold::Value(i128::from(v)))
                    .unwrap_or(Fold::Overflow),
                BinOp::Div => Fold::Value(i128::from(a / b)),
                BinOp::Rem => Fold::Value(i128::from(a % b)),
                BinOp::BitAnd => Fold::Value(i128::from(a & b)),
                BinOp::BitOr => Fold::Value(i128::from(a | b)),
                BinOp::BitXor => Fold::Value(i128::from(a ^ b)),
                BinOp::Shl => Fold::Value(i128::from(a << (b as u32))),
                BinOp::Shr => Fold::Value(i128::from(a >> (b as u32))),
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                | BinOp::And | BinOp::Or => Fold::NotConst,
            }
        }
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
        ExprKind::Int(n) => {
            if !fits_i32(*n) {
                let what = if fits_i64(*n) { "i64" } else { "u64" };
                return Err(CompileError::at(
                    file,
                    src,
                    expr.span,
                    format!(
                        "comptime expression uses `{what}` literal `{n}`; `comptime` supports only `i32` expressions"
                    ),
                ));
            }
            Ok(*n as i32)
        }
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
        ExprKind::LogicalNot(inner) => {
            let v = eval_const_i32_env(file, src, inner, env, allow_cmp)?;
            Ok(if v == 0 { 1 } else { 0 })
        }
        ExprKind::Binary { op, left, right } => {
            if matches!(op, BinOp::And | BinOp::Or) {
                let l = eval_const_i32_env(file, src, left, env, allow_cmp)?;
                if matches!(op, BinOp::And) && l == 0 {
                    return Ok(0);
                }
                if matches!(op, BinOp::Or) && l != 0 {
                    return Ok(1);
                }
                let r = eval_const_i32_env(file, src, right, env, allow_cmp)?;
                return Ok(if r == 0 { 0 } else { 1 });
            }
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
                BinOp::Rem => {
                    if r == 0 {
                        Err(CompileError::at(
                            file,
                            src,
                            expr.span,
                            "division by zero in comptime expression",
                        ))
                    } else {
                        l.checked_rem(r).ok_or_else(|| {
                            CompileError::at(file, src, expr.span, overflow)
                        })
                    }
                }
                BinOp::BitAnd => Ok(l & r),
                BinOp::BitOr => Ok(l | r),
                BinOp::BitXor => Ok(l ^ r),
                BinOp::Shl | BinOp::Shr => {
                    if !(0..32).contains(&r) {
                        Err(CompileError::at(
                            file,
                            src,
                            expr.span,
                            "shift count out of range in comptime expression",
                        ))
                    } else if matches!(op, BinOp::Shl) {
                        Ok(((l as u32) << r) as i32)
                    } else {
                        Ok(l >> r)
                    }
                }
                BinOp::And | BinOp::Or => unreachable!("handled before this match"),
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
                        BinOp::And | BinOp::Or => false,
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
    // M57: constant contract folding is an `i32` evaluator. Arguments or a
    // contract expression that mention `u64` values (a `u64`-typed literal
    // argument, or a comparison with `u64` operands) are not folded here;
    // the runtime contract check still covers them.
    let mut uses_u64 = requires.is_some_and(expr_uses_u64)
        || ensures.is_some_and(expr_uses_u64)
        || const_body.is_some_and(expr_uses_u64);
    if !uses_u64 {
        for a in args {
            if expr_uses_u64(a) || matches!(a.ty, Some(Ty::U64)) {
                uses_u64 = true;
                break;
            }
        }
    }
    if uses_u64 {
        return Ok(());
    }
    // M58: `u32` expressions are likewise left to the runtime contract check;
    // the constant evaluator only folds `i32`.
    let mut uses_u32 = requires.is_some_and(expr_uses_u32)
        || ensures.is_some_and(expr_uses_u32)
        || const_body.is_some_and(expr_uses_u32);
    if !uses_u32 {
        for a in args {
            if expr_uses_u32(a) || matches!(a.ty, Some(Ty::U32)) {
                uses_u32 = true;
                break;
            }
        }
    }
    if uses_u32 {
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

/// Freestanding object subset (M8 slice): pure `i32` functions with `if`,
/// `while`, calls, arithmetic, comparisons and logical operators. It excludes
/// every hosted facility (builtins, extern C, files, sockets, threads),
/// strings, `Buf`, references, structs, enums, arrays, contracts, generics and
/// traits so the emitted object needs no CRT, Win32 or socket imports.
/// Excluded constructs fail here with a Sting diagnostic and no object.
pub fn check_freestanding(
    file: &str,
    src: &str,
    program: &Program,
) -> Result<(), CompileError> {
    if !program.mono_fns.is_empty() {
        return Err(CompileError::at(
            file,
            src,
            program.mono_fns[0].func.span,
            "freestanding object does not support generic functions",
        ));
    }
    check_free_items(file, src, &program.items)?;
    Ok(())
}

fn free_err(file: &str, src: &str, span: Span, msg: &str) -> CompileError {
    CompileError::at(file, src, span, format!("freestanding object: {msg}"))
}

fn check_free_items(file: &str, src: &str, items: &[Item]) -> Result<(), CompileError> {
    for item in items {
        match item {
            Item::Fn(f) => check_free_fn(file, src, f)?,
            Item::Mod(m) => check_free_items(file, src, &m.items)?,
            Item::Struct(s) => {
                if !s.repr_c {
                    return Err(free_err(file, src, s.span, "structs are not in the pure i32 subset"));
                }
            }
            Item::Enum(e) => {
                return Err(free_err(file, src, e.span, "enums are not in the pure i32 subset"));
            }
            Item::Trait(t) => {
                return Err(free_err(file, src, t.span, "traits are not in the pure i32 subset"));
            }
            Item::Impl(i) => {
                return Err(free_err(file, src, i.span, "impls are not in the pure i32 subset"));
            }
            Item::Const(_) | Item::Use(_) => {}
        }
    }
    Ok(())
}

fn check_free_fn(file: &str, src: &str, f: &Function) -> Result<(), CompileError> {
    if f.extern_c {
        return Err(free_err(file, src, f.span, "extern \"C\" declarations are not allowed"));
    }
    if !f.type_params.is_empty() {
        return Err(free_err(file, src, f.span, "generic functions are not allowed"));
    }
    if f.requires.is_some() || f.ensures.is_some() {
        return Err(free_err(file, src, f.span, "contracts are not allowed"));
    }
    for p in &f.params {
        if !matches!(p.ty.resolved.as_ref(), Some(Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Vec4i32 | Ty::Vec4f64)) {
            return Err(free_err(
                file,
                src,
                p.span,
                "only `i32`, `i64`, `u32`, `u64`, `f64`, `vec4i32`, and `vec4f64` parameters are allowed",
            ));
        }
    }
    if !matches!(f.ret.resolved.as_ref(), Some(Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Vec4i32 | Ty::Vec4f64)) {
        return Err(free_err(
            file,
            src,
            f.ret.span,
            "only `i32`, `i64`, `u32`, `u64`, `f64`, `vec4i32`, and `vec4f64` returns are allowed",
        ));
    }
    check_free_stmts(file, src, &f.body)
}

fn check_free_stmts(file: &str, src: &str, stmts: &[Stmt]) -> Result<(), CompileError> {
    for stmt in stmts {
        match stmt {
            Stmt::LetTuple { span, .. } => {
                return Err(free_err(
                    file,
                    src,
                    *span,
                    "tuples are not allowed in the pure i32 subset",
                ));
            }
            Stmt::Let { ty, value, span, .. } => {
                if !matches!(ty.resolved.as_ref(), Some(Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Vec4i32 | Ty::Vec4f64)) {
                    return Err(free_err(
                        file,
                        src,
                        *span,
                        "only `i32` locals are allowed in the pure i32 subset (or scalar `i64`/`u32`/`u64`/`f64`/`vec4i32`/`vec4f64`)",
                    ));
                }
                check_free_expr(file, src, value)?;
            }
            Stmt::Assign { target, op, value, span } => {
                if op.is_some() {
                    return Err(free_err(
                        file,
                        src,
                        *span,
                        "compound assignment is not supported in the pure i32 subset",
                    ));
                }
                if matches!(target.kind, ExprKind::Index { .. }) {
                    return Err(free_err(
                        file,
                        src,
                        *span,
                        "array element assignment is not supported in the pure i32 subset",
                    ));
                }
                if !matches!(target.kind, ExprKind::Name(_)) {
                    return Err(free_err(file, src, *span, "only whole-variable assignment is allowed"));
                }
                check_free_expr(file, src, value)?;
            }
            Stmt::Return { value, .. } => check_free_expr(file, src, value)?,
            Stmt::If { cond, then_body, else_body, .. } => {
                check_free_expr(file, src, cond)?;
                check_free_stmts(file, src, then_body)?;
                if let Some(e) = else_body {
                    check_free_stmts(file, src, e)?;
                }
            }
            Stmt::While { cond, body, .. } => {
                check_free_expr(file, src, cond)?;
                check_free_stmts(file, src, body)?;
            }
            Stmt::For { span, .. } | Stmt::ForEach { span, .. } => {
                return Err(free_err(file, src, *span, "`for` loops are not in the pure i32 subset"));
            }
            Stmt::Defer { span, .. } => {
                return Err(free_err(file, src, *span, "`defer` is not supported in the pure i32 subset"));
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Expr { expr, span } => {
                if !matches!(expr.kind, ExprKind::Call { .. } | ExprKind::Unsafe { .. }) {
                    return Err(free_err(file, src, *span, "only call expression statements are allowed"));
                }
                check_free_expr(file, src, expr)?;
            }
            Stmt::Match { span, .. } => {
                return Err(free_err(file, src, *span, "match is not in the pure i32 subset"));
            }
        }
    }
    Ok(())
}

fn check_free_expr(file: &str, src: &str, expr: &Expr) -> Result<(), CompileError> {
    match &expr.kind {
        ExprKind::Cast { expr: inner, .. } if inner.ty == Some(Ty::Bool) && expr.ty == Some(Ty::I32) => check_free_expr(file, src, inner),
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Name(_) | ExprKind::Unit => Ok(()),
        ExprKind::Unsafe { stmts, tail } => {
            check_free_stmts(file, src, stmts)?;
            if let Some(t) = tail {
                check_free_expr(file, src, t)?;
            }
            Ok(())
        }
        ExprKind::MethodCall { base, args, callee, .. } => {
            let is_simd = callee
                .as_ref()
                .and_then(|q| q.first())
                .map(|s| s == "__sting_vec4i32_method" || s == "__sting_vec4f64_method")
                .unwrap_or(false);
            if !is_simd {
                return Err(free_err(
                    file,
                    src,
                    expr.span,
                    "this expression is not in the pure i32 subset",
                ));
            }
            check_free_expr(file, src, base)?;
            for a in args {
                check_free_expr(file, src, a)?;
            }
            Ok(())
        }
        ExprKind::UnaryNeg(e) | ExprKind::LogicalNot(e) => check_free_expr(file, src, e),
        ExprKind::Binary { left, right, .. } => {
            check_free_expr(file, src, left)?;
            check_free_expr(file, src, right)
        }
        ExprKind::Call { extern_c, args, .. } => {
            if *extern_c {
                return Err(free_err(
                    file,
                    src,
                    expr.span,
                    "hosted builtins and extern calls are not allowed",
                ));
            }
            for a in args {
                check_free_expr(file, src, a)?;
            }
            Ok(())
        }
        _ => Err(free_err(
            file,
            src,
            expr.span,
            "this expression is not in the pure i32 subset",
        )),
    }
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
        let err = check_src("fn make<T>() -> i32 { return 0; } fn main() -> i32 { return make(); }")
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

    #[test]
    fn constant_shift_out_of_range_is_compile_error() {
        for src in [
            "fn main() -> i32 { return 1 << 32; }",
            "fn main() -> i32 { return 1 >> 32; }",
            "fn main() -> i32 { return 1 << -1; }",
            "fn main() -> i32 { let x: i32 = 1; return x >> 33; }",
        ] {
            let err = check_src(src).unwrap_err();
            assert!(err.message.contains("shift count out of range"), "{}", err.message);
        }
    }

    #[test]
    fn comptime_shift_out_of_range_is_compile_error() {
        let err = check_src("fn main() -> i32 { return comptime(1 << 32); }").unwrap_err();
        assert!(
            err.message.contains("shift count out of range in comptime expression"),
            "{}",
            err.message
        );
    }

    #[test]
    fn bitwise_requires_i32_operands() {
        for src in [
            "fn main() -> i32 { let b: bool = true; return b & 1; }",
            "fn main() -> i32 { let b: bool = true; return 1 | b; }",
            "fn main() -> i32 { let b: bool = true; return 1 ^ b; }",
            "fn main() -> i32 { let b: bool = true; return 1 << b; }",
            "fn main() -> i32 { let b: bool = true; return 1 >> b; }",
        ] {
            let err = check_src(src).unwrap_err();
            assert!(err.message.contains("requires `i32` operands"), "{}", err.message);
        }
    }
}
