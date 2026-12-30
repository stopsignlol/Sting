use crate::span::Span;

#[derive(Debug, Clone)]
pub struct Program {
    pub items: Vec<Item>,
    /// Files loaded by `mod name;`, not including the crate root.
    pub loaded_mods: Vec<std::path::PathBuf>,
    /// Monomorphized generic functions. Provisional (D6 is open).
    pub mono_fns: Vec<MonoFn>,
    /// Instantiated generic structs: (Wrapper<i32>, fields).
    pub mono_structs: Vec<(Ty, Vec<(String, Ty)>)>,
    /// Trait impl methods, monomorphized as ordinary functions.
    pub impl_methods: Vec<MonoFn>,
}

/// One instantiation of a generic `fn`. Not the final Sting generics ABI.
#[derive(Debug, Clone)]
pub struct MonoFn {
    pub path: Vec<String>,
    pub inst: Vec<Ty>,
    pub func: Function,
}

#[derive(Debug, Clone)]
pub enum Item {
    Fn(Function),
    Struct(StructDef),
    Enum(EnumDef),
    Mod(ModDef),
    Trait(TraitDef),
    Impl(ImplDef),
    Const(ConstDef),
    Use(UseItem),
}

/// Top-level or module-level import (`use mod::item;`, `use mod::{a, b};`, `use mod::item as alias;`, M100).
#[derive(Debug, Clone)]
pub struct UseItem {
    pub path: Path,
    pub names: Vec<(String, Option<String>, Span)>,
    pub span: Span,
}

/// Top-level or module-level compile-time constant (`[pub] const NAME: T = EXPR;`, M98).
#[derive(Debug, Clone)]
pub struct ConstDef {
    pub vis_pub: bool,
    pub name: String,
    pub name_span: Span,
    pub ty: TypeRef,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    Io,
    Fs,
    Net,
    Proc,
    Concurrency,
    Clock,
}

impl Capability {
    pub fn as_str(self) -> &'static str {
        match self {
            Capability::Io => "io",
            Capability::Fs => "fs",
            Capability::Net => "net",
            Capability::Proc => "proc",
            Capability::Concurrency => "concurrency",
            Capability::Clock => "clock",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "io" => Some(Capability::Io),
            "fs" => Some(Capability::Fs),
            "net" => Some(Capability::Net),
            "proc" => Some(Capability::Proc),
            "concurrency" => Some(Capability::Concurrency),
            "clock" => Some(Capability::Clock),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Function {
    pub vis_pub: bool,
    /// `extern "C"` declaration (no body). C linkage uses `name` unprefixed.
    pub extern_c: bool,
    pub name: String,
    pub name_span: Span,
    pub type_params: Vec<String>,
    /// Parallel to `type_params`: `T: Answer` stores `Some("Answer")`.
    pub bounds: Vec<Option<String>>,
    pub params: Vec<Param>,
    pub ret: TypeRef,
    /// Optional zero-cost capability declaration: `needs(io, fs, ...)`.
    /// `None` means ambient (unannotated, backwards-compatible default).
    pub needs: Option<Vec<Capability>>,
    /// M106: interior byte span between `(` and `)` of `needs(...)`.
    pub needs_span: Option<Span>,
    /// `requires expr` — i32, nonzero means hold. Optional.
    pub requires: Option<Expr>,
    /// `ensures expr` — i32; `result` is the return value. Optional.
    pub ensures: Option<Expr>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructDef {
    pub repr_c: bool,
    pub alignment: Option<u32>,
    pub vis_pub: bool,
    /// Opt-in value-copy semantics: `copy struct Name { ... }` (M72).
    pub is_copy: bool,
    pub name: String,
    pub name_span: Span,
    pub type_params: Vec<String>,
    pub fields: Vec<StructField>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructField {
    pub name: String,
    pub name_span: Span,
    pub ty: TypeRef,
}

#[derive(Debug, Clone)]
pub struct EnumDef {
    pub vis_pub: bool,
    pub name: String,
    pub name_span: Span,
    pub variants: Vec<EnumVariant>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct EnumVariant {
    pub name: String,
    pub span: Span,
    pub payload: VariantPayload,
}

/// Payload on an enum variant. Unit variants remain valid.
#[derive(Debug, Clone)]
pub enum VariantPayload {
    Unit,
    /// `A(i32, Point)`
    Tuple(Vec<TypeRef>),
    /// `B { x: i32 }`
    Struct(Vec<StructField>),
}

#[derive(Debug, Clone)]
pub struct ModDef {
    pub vis_pub: bool,
    pub name: String,
    pub name_span: Span,
    pub items: Vec<Item>,
    pub span: Span,
    /// `Some` when this came from `mod name;` (keep it as a file module in fmt).
    pub file: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone)]
pub struct TraitDef {
    pub vis_pub: bool,
    pub name: String,
    pub name_span: Span,
    pub methods: Vec<TraitMethod>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TraitMethod {
    pub name: String,
    pub name_span: Span,
    pub params: Vec<Param>,
    pub ret: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ImplDef {
    /// Empty string for inherent `impl Type { ... }` (M68).
    pub trait_name: String,
    pub trait_span: Span,
    pub for_ty: TypeRef,
    pub methods: Vec<Function>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub mutable: bool,
    pub ty: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TypeRef {
    pub kind: TypeKind,
    pub span: Span,
    pub resolved: Option<Ty>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind {
    I32,
    /// First-class 64-bit signed integer (M55).
    I64,
    /// First-class 64-bit unsigned integer (M57).
    U64,
    /// First-class 32-bit unsigned integer (M58).
    U32,
    /// First-class 64-bit IEEE-754 floating-point (M61).
    F64,
    Bool,
    Str,
    Buf,
    Named(Path),
    /// `Wrapper<i32>`. Args are required when the type is generic.
    App { path: Path, args: Vec<TypeKind> },
    Array { elem: Box<TypeKind>, len: i32 },
    Slice { elem: Box<TypeKind> },
    /// `&T` or `&mut T`.
    Ref { inner: Box<TypeKind>, mutable: bool },
    /// Receiver type in `fn get(self)`. Resolved in an `impl`.
    SelfType,
    /// First-class function/closure fat-pointer type `fn(T1, T2) -> R` (M87).
    Fn {
        params: Vec<TypeKind>,
        ret: Box<TypeKind>,
    },
    /// First-class tuple type `(T0, T1, ...)` (M108, 2..=8 elements).
    Tuple(Vec<TypeKind>),
    /// Unit type `()` (M60).
    Unit,
    /// Omitted type annotation on `let` (M59 local type inference).
    Infer,
}

/// Resolved type, filled by the checker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    HttpPath,
    HttpHeader,
    I32,
    /// First-class 64-bit signed integer (M55).
    I64,
    /// First-class 64-bit unsigned integer (M57).
    U64,
    /// First-class 32-bit unsigned integer (M58).
    U32,
    /// First-class 64-bit IEEE-754 floating-point (M61).
    F64,
    Bool,
    Struct(Vec<String>),
    Enum { path: Vec<String>, copy: bool },
    Array { elem: Box<Ty>, len: i32 },
    Slice { elem: Box<Ty> },
    /// Shared or mutable reference. Lifetime is tracked by the checker, not this type.
    Ref { inner: Box<Ty>, mutable: bool },
    /// Generic struct instantiation `Wrapper<i32>`. Provisional (D6 is open).
    Inst { path: Vec<String>, args: Vec<Ty> },
    /// String literals and the user-written `str` type (pointer to static bytes).
    Str,
    /// Owned, bounded byte buffer. A Copy handle that refers to one runtime
    /// allocation; the runtime owns its storage until `bytes_free`.
    Buf,
    /// Unit type `()` (M60).
    Unit,
    /// Built-in `Option<T>`.
    Option(Box<Ty>),
    /// Built-in growable dynamic array `Vec<T>` (M63).
    Vec(Box<Ty>),
    /// Built-in open-addressing hash map `Map<K, V>` (M74).
    Map(Box<Ty>, Box<Ty>),
    /// Built-in sensitive data wrapper `Secret<T>` (M93): non-Copy, anti-leak,
    /// volatile zeroed on `.wipe()` and scope-exit `Drop`.
    Secret(Box<Ty>),
    /// Built-in thread-safe bounded channel handle `Channel<T>` (M94): `Copy` handle.
    Channel(Box<Ty>),
    /// Built-in owned heap-allocated NUL-terminated UTF-8 string `String` (M67).
    OwnedStr,
    /// Built-in non-Copy bump region allocator `Arena` with auto-Drop (M97).
    Arena,
    /// Built-in portable SIMD 4-lane `i32` vector `vec4i32` (M101): `Copy`, 16 B.
    Vec4i32,
    /// Built-in portable SIMD 4-lane `f64` vector `vec4f64` (M101): `Copy`, 32 B.
    Vec4f64,
    /// First-class function/closure fat pointer `fn(T1, T2) -> R` (M87).
    Fn {
        params: Vec<Ty>,
        ret: Box<Ty>,
    },
    /// First-class tuple `(T0, T1, ...)` (M108, 2..=8 elements).
    Tuple(Vec<Ty>),
    /// Built-in `Result<T, E>`.
    Result { ok: Box<Ty>, err: Box<Ty> },
}

impl Ty {
    pub fn display(&self) -> String {
        match self {
            Ty::I32 => "i32".into(),
            Ty::I64 => "i64".into(),
            Ty::U64 => "u64".into(),
            Ty::U32 => "u32".into(),
            Ty::F64 => "f64".into(),
            Ty::Bool => "bool".into(),
            Ty::Struct(p) => p.join("::"),
            Ty::Enum { path, .. } => path.join("::"),
            Ty::Array { elem, len } => format!("[{}; {len}]", elem.display()),
            Ty::Slice { elem } => format!("[{}]", elem.display()),
            Ty::Ref { inner, mutable } => {
                if *mutable {
                    format!("&mut {}", inner.display())
                } else {
                    format!("&{}", inner.display())
                }
            }
            Ty::Inst { path, args } => {
                let a = args
                    .iter()
                    .map(Ty::display)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{}<{a}>", path.join("::"))
            }
            Ty::Str => "str".into(),
            Ty::Buf => "Buf".into(),
            Ty::Unit => "()".into(),
            Ty::Option(t) => format!("Option<{}>", t.display()),
            Ty::Vec(t) => format!("Vec<{}>", t.display()),
            Ty::Map(k, v) => format!("Map<{}, {}>", k.display(), v.display()),
            Ty::Secret(t) => format!("Secret<{}>", t.display()),
            Ty::Channel(t) => format!("Channel<{}>", t.display()),
            Ty::OwnedStr => "String".into(),
            Ty::Arena => "Arena".into(),
            Ty::HttpPath => "HttpPath".into(),
            Ty::HttpHeader => "HttpHeader".into(),
            Ty::Vec4i32 => "vec4i32".into(),
            Ty::Vec4f64 => "vec4f64".into(),
            Ty::Fn { params, ret } => {
                let ps = params.iter().map(Ty::display).collect::<Vec<_>>().join(", ");
                format!("fn({ps}) -> {}", ret.display())
            }
            Ty::Tuple(elems) => {
                let ps = elems.iter().map(Ty::display).collect::<Vec<_>>().join(", ");
                format!("({ps})")
            }
            Ty::Result { ok, err } => format!("Result<{}, {}>", ok.display(), err.display()),
        }
    }

    pub fn is_copy(&self) -> bool {
        match self {
            Ty::I32 | Ty::I64 | Ty::U64 | Ty::U32 | Ty::F64 | Ty::Bool | Ty::Str | Ty::Buf | Ty::Unit | Ty::Fn { .. } | Ty::Vec4i32 | Ty::Vec4f64 | Ty::HttpPath | Ty::HttpHeader => true,
            Ty::Enum { copy, .. } => *copy,
            Ty::Ref { mutable, .. } => !mutable,
            Ty::Option(t) => t.is_copy(),
            Ty::Result { ok, err } => ok.is_copy() && err.is_copy(),
            Ty::Tuple(elems) => elems.iter().all(Ty::is_copy),
            Ty::Secret(_) => false,
            Ty::Channel(_) => true,
            Ty::Struct(_) | Ty::Array { .. } | Ty::Slice { .. } | Ty::Vec(_) | Ty::Map(_, _) | Ty::OwnedStr | Ty::Arena | Ty::Inst { .. } => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub segments: Vec<String>,
    pub span: Span,
}

impl Path {
    pub fn join(&self) -> String {
        self.segments.join("::")
    }
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let {
        mutable: bool,
        name: String,
        name_span: Span,
        ty: TypeRef,
        value: Expr,
        span: Span,
    },
    /// M108: tuple destructuring `let (a, mut b, _)[: (T0, T1, T2)] = expr;`.
    LetTuple {
        bindings: Vec<(bool, String, Span)>,
        ty: TypeRef,
        value: Expr,
        span: Span,
    },
    Assign {
        target: Expr,
        /// `Some(op)` for compound assignment (`+=`, `-=`, ..., `>>=`) (M59).
        op: Option<BinOp>,
        value: Expr,
        span: Span,
    },
    Return {
        value: Expr,
        span: Span,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
        span: Span,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    /// `for i in START..END { body }` (`START..=END` sets `inclusive`).
    /// `i` is an immutable `i32` loop variable scoped to `body`; the bounds
    /// are `i32` expressions evaluated once before the first iteration.
    For {
        name: String,
        name_span: Span,
        start: Expr,
        end: Expr,
        inclusive: bool,
        body: Vec<Stmt>,
        span: Span,
    },
    /// `for x in iter { body }` — iterate over `[T; N]`, `[T]`, `Vec<T>`, or
    /// `&`/`&mut` references thereto without per-element bounds checks (M73).
    ForEach {
        name: String,
        name_span: Span,
        iter: Expr,
        body: Vec<Stmt>,
        /// Filled by the checker: true when the loop variable is `&T` (non-Copy
        /// element iterated through a borrowed collection).
        by_ref: bool,
        span: Span,
    },
    /// `defer { body }` — run cleanup statements in LIFO order on every exit
    /// from the enclosing lexical block (normal exit, `return`, `?`, `break`,
    /// `continue`) (M66).
    Defer {
        body: Vec<Stmt>,
        span: Span,
    },
    Break(Span),
    Continue(Span),
    Match {
        scrutinee: Expr,
        arms: Vec<MatchArm>,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pat: Pat,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Pat {
    Literal { text: String, boolean: bool, span: Span },
    Variant {
        path: Path,
        form: PatForm,
        binds: Vec<PatBind>,
    },
    Wild { span: Span },
    Int { value: i128, span: Span },
    Or(Vec<Pat>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatForm {
    Unit,
    Tuple,
    Struct,
}

#[derive(Debug, Clone)]
pub struct PatBind {
    pub name: String,
    pub span: Span,
    /// Struct-variant field name. `None` for tuple positions.
    pub field: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    pub ty: Option<Ty>,
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Self {
            kind,
            span,
            ty: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FieldInit {
    pub name: String,
    pub name_span: Span,
    pub value: Expr,
    /// Resolved target field type, filled by the checker. Codegen uses this
    /// to apply array-to-slice coercions for struct/variant field initializers.
    pub field_ty: Option<Ty>,
}

#[derive(Debug, Clone)]
pub struct ClosureParam {
    pub name: String,
    pub name_span: Span,
    pub ty: Option<TypeRef>,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    /// Decimal integer literal. Backing storage is `i128` so i32, i64 and u64
    /// literals are all represented; the checker assigns the expression type
    /// (`i32` by default when the value fits, `i64` for literals above
    /// `i32::MAX` and at most `i64::MAX`, and `u64` only when the expected type
    /// is `u64`). `i64::MIN` is produced by the parser for
    /// `-9223372036854775808`; `18446744073709551615` (`u64::MAX`) stays a
    /// positive magnitude until the checker types it as `u64` (unary `-` on it
    /// is rejected: unsigned values have no negation).
    Int(i128),
    /// IEEE-754 `f64` literal (M61).
    Float(f64),
    Bool(bool),
    /// String literal. Type is `Ty::Str`.
    Str(String),
    Name(String),
    /// `Color::Green`, `E::A(1)`, or `E::B { x: 1 }`. Discriminant filled by checker.
    Variant {
        path: Path,
        discr: Option<i32>,
        args: Vec<Expr>,
        fields: Vec<FieldInit>,
    },
    UnaryNeg(Box<Expr>),
    LogicalNot(Box<Expr>),
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        path: Path,
        args: Vec<Expr>,
        /// Qualified callee path, filled by checker.
        qual: Option<Vec<String>>,
        /// Parameter types of the callee, filled by checker.
        param_tys: Option<Vec<Ty>>,
        /// Callee is `extern "C"`; codegen uses the unprefixed C name.
        extern_c: bool,
        /// Turbofish type arguments, e.g. `id::<i32>`.
        type_args: Vec<TypeRef>,
        /// Resolved instantiation types, filled by the checker.
        inst_tys: Option<Vec<Ty>>,
    },
    MethodCall {
        base: Box<Expr>,
        method: String,
        method_span: Span,
        args: Vec<Expr>,
        /// Mangled callee path, filled by checker.
        callee: Option<Vec<String>>,
        param_tys: Option<Vec<Ty>>,
    },
    /// `comptime(expr)` — folded to a constant `i32` by the checker.
    Comptime {
        inner: Box<Expr>,
    },
    /// Closure expression `|x: i32, y| -> i32 body` or `|| body` (M87).
    Closure {
        params: Vec<ClosureParam>,
        ret: Option<TypeRef>,
        body: Box<Expr>,
        /// Unique lifted closure ID filled by the checker.
        id: Option<usize>,
        /// Captured outer variables `(name, ty)` filled by the checker.
        captures: Vec<(String, Ty)>,
    },
    /// `spawn f()` — start `f` on another thread; value is a join handle (`i32`).
    Spawn {
        path: Path,
        /// Optional `Copy` arguments passed to the spawned worker (`spawn f(a, b)`).
        args: Vec<Expr>,
        /// Resolved parameter types for `args`, filled by checker.
        param_tys: Option<Vec<Ty>>,
        /// Qualified callee path, filled by checker.
        qual: Option<Vec<String>>,
        extern_c: bool,
        /// Unique thunk ID when `!args.is_empty()`, filled by checker.
        id: Option<usize>,
    },
    Field {
        base: Box<Expr>,
        field: String,
        field_span: Span,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    /// M108: tuple literal `(e0, e1, ...)`.
    Tuple(Vec<Expr>),
    /// M108: tuple projection `t.0`, `t.1`.
    TupleIndex {
        base: Box<Expr>,
        index: usize,
        index_span: Span,
    },
    StructLit {
        path: Path,
        fields: Vec<FieldInit>,
        qual: Option<Vec<String>>,
        type_args: Vec<TypeRef>,
        inst_tys: Option<Vec<Ty>>,
    },
    ArrayLit {
        elems: Vec<Expr>,
    },
    /// Array repeat literal `[elem; len]` (M66).
    ArrayRepeat {
        elem: Box<Expr>,
        len: i32,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    /// Borrow `&expr` or `&mut expr`.
    Borrow {
        inner: Box<Expr>,
        mutable: bool,
    },
    /// Dereference `*expr`.
    Deref {
        inner: Box<Expr>,
    },
    /// Unit value `()` (M60).
    Unit,
    /// Explicit primitive cast `expr as T` (M60).
    Cast {
        expr: Box<Expr>,
        ty: TypeRef,
    },
    /// `if cond { then_expr } else { else_expr }` expression (M65).
    If {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
    },
    /// Postfix error propagation `expr?`.
    Try(Box<Expr>),
    /// M71: diverging `return expr` expression inside `match` arms.
    Return(Box<Expr>),
    /// M71: block expression `{ stmt*; tail? }` inside `match` arms.
    Block {
        stmts: Vec<Stmt>,
        tail: Option<Box<Expr>>,
    },
    /// M105: explicit `unsafe { stmt*; tail? }` block expression/statement.
    Unsafe {
        stmts: Vec<Stmt>,
        tail: Option<Box<Expr>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
        }
    }
}

impl Program {
    pub fn first_fn(&self) -> Option<&Function> {
        self.items.iter().find_map(|item| match item {
            Item::Fn(f) => Some(f),
            _ => None,
        })
    }
}
