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
    /// `requires expr` — i32, nonzero means hold. Optional.
    pub requires: Option<Expr>,
    /// `ensures expr` — i32; `result` is the return value. Optional.
    pub ensures: Option<Expr>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructDef {
    pub vis_pub: bool,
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
    pub method: TraitMethod,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TraitMethod {
    pub name: String,
    pub name_span: Span,
    pub ret: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ImplDef {
    pub trait_name: String,
    pub trait_span: Span,
    pub for_ty: TypeRef,
    pub method: Function,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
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
    Str,
    Named(Path),
    /// `Wrapper<i32>`. Args are required when the type is generic.
    App { path: Path, args: Vec<TypeKind> },
    Array { elem: Box<TypeKind>, len: i32 },
    Slice { elem: Box<TypeKind> },
    /// `&T` or `&mut T`.
    Ref { inner: Box<TypeKind>, mutable: bool },
    /// Receiver type in `fn get(self)`. Resolved in an `impl`.
    SelfType,
}

/// Resolved type, filled by the checker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    I32,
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
}

impl Ty {
    pub fn display(&self) -> String {
        match self {
            Ty::I32 => "i32".into(),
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
        }
    }

    pub fn is_copy(&self) -> bool {
        match self {
            Ty::I32 | Ty::Str => true,
            Ty::Enum { copy, .. } => *copy,
            Ty::Ref { mutable, .. } => !mutable,
            Ty::Struct(_) | Ty::Array { .. } | Ty::Slice { .. } | Ty::Inst { .. } => false,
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
    Assign {
        target: Expr,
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
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Pat {
    Variant {
        path: Path,
        form: PatForm,
        binds: Vec<PatBind>,
    },
    Wild { span: Span },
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
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Int(i32),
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
    /// `spawn f()` — start `f` on another thread; value is a join handle (`i32`).
    Spawn {
        path: Path,
        /// Qualified callee path, filled by checker.
        qual: Option<Vec<String>>,
        extern_c: bool,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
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
