use std::fs;
use std::path::Path;

use crate::ast::{
    BinOp, EnumDef, Expr, ExprKind, Function, ImplDef, Item, MatchArm, ModDef, Pat, PatForm,
    Program, Stmt, StructDef, TraitDef, TypeKind, TypeRef, VariantPayload,
};
use crate::diag::CompileError;

/// Parse `src` and print canonical form. Does not type-check. Comments are not
/// preserved (the AST has no comment nodes).
pub fn format_source(file: &str, src: &str, dir: Option<&Path>) -> Result<String, CompileError> {
    let (tokens, program) = crate::parse_source_in(file, src, dir)?;
    // These declarations are expanded before the AST printer sees them.
    // Preserve their spelling until the printer can reconstruct the source.
    use crate::lex::TokenKind;
    if tokens.iter().any(|t| matches!(&t.kind, TokenKind::Unsupported(k) if k == "type"))
        || tokens.windows(2).any(|ts| matches!(&ts[0].kind, TokenKind::Ident(n) if n == "std") && matches!(ts[1].kind,TokenKind::ColonColon)) {
        return Ok(src.to_owned());
    }
    Ok(print_program(&program))
}

/// Check whether `path` is already in canonical format without modifying it.
/// Returns `Ok(true)` if formatted, `Ok(false)` if formatting would change it.
pub fn check_file(path: &Path) -> Result<bool, CompileError> {
    let src = fs::read_to_string(path).map_err(|e| crate::diag::io_error(path, e))?;
    let file = path.display().to_string();
    let dir = path.parent();
    let formatted = format_source(&file, &src, dir)?;
    Ok(formatted == src)
}

// Skip string literals and escaped quotes before looking for comments.
pub(crate) fn has_comments(src: &str) -> bool {
    let mut bytes = src.bytes().peekable();
    while let Some(b) = bytes.next() {
        if b == b'"' {
            while let Some(c) = bytes.next() {
                if c == b'\\' { bytes.next(); }
                else if c == b'"' { break; }
            }
        } else if b == b'/' && matches!(bytes.peek(), Some(b'/' | b'*')) {
            return true;
        }
    }
    false
}

/// Rewrite `path` in place. Returns whether the bytes changed.
pub fn format_file(path: &Path) -> Result<bool, CompileError> {
    format_file_with_options(path, false)
}

pub fn format_file_with_options(path: &Path, drop_comments: bool) -> Result<bool, CompileError> {
    let src = fs::read_to_string(path).map_err(|e| crate::diag::io_error(path, e))?;
    if !drop_comments && has_comments(&src) {
        return Err(CompileError::message("formatting would remove comments. Pass --drop-comments to allow this"));
    }
    let file = path.display().to_string();
    let dir = path.parent();
    let formatted = format_source(&file, &src, dir)?;
    if formatted == src {
        return Ok(false);
    }
    fs::write(path, formatted.as_bytes()).map_err(|e| crate::diag::io_error(path, e))?;
    Ok(true)
}

fn format_f64(v: f64) -> String {
    let s = format!("{v:?}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

fn print_program(program: &Program) -> String {
    let mut f = Formatter::new();
    for (i, item) in program.items.iter().enumerate() {
        if i > 0 {
            f.newline();
        }
        f.item(item);
        f.newline();
    }
    if f.out.is_empty() {
        f.out.push('\n');
    }
    f.out
}

struct Formatter {
    out: String,
    indent: usize,
}

impl Formatter {
    fn new() -> Self {
        Self {
            out: String::new(),
            indent: 0,
        }
    }

    fn write(&mut self, s: &str) {
        self.out.push_str(s);
    }

    fn newline(&mut self) {
        self.out.push('\n');
    }

    fn pad(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Fn(f) => self.function(f),
            Item::Struct(s) => self.struct_def(s),
            Item::Enum(e) => self.enum_def(e),
            Item::Mod(m) => self.mod_def(m),
            Item::Trait(t) => self.trait_def(t),
            Item::Impl(imp) => self.impl_def(imp),
            Item::Const(c) => {
                self.vis(c.vis_pub);
                self.write("const ");
                self.write(&c.name);
                self.write(": ");
                self.ty(&c.ty);
                self.write(" = ");
                self.expr(&c.value, 0);
                self.write(";");
                self.newline();
            }
            Item::Use(u) => {
                self.write("use ");
                if !u.path.segments.is_empty() {
                    self.write(&u.path.join());
                    self.write("::");
                }
                if u.names.len() == 1 {
                    let (orig, alias, _) = &u.names[0];
                    self.write(orig);
                    if let Some(a) = alias {
                        self.write(" as ");
                        self.write(a);
                    }
                } else {
                    self.write("{");
                    for (i, (orig, alias, _)) in u.names.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.write(orig);
                        if let Some(a) = alias {
                            self.write(" as ");
                            self.write(a);
                        }
                    }
                    self.write("}");
                }
                self.write(";");
                self.newline();
            }
        }
    }

    fn vis(&mut self, vis_pub: bool) {
        if vis_pub {
            self.write("pub ");
        }
    }

    fn function(&mut self, f: &Function) {
        self.vis(f.vis_pub);
        if f.extern_c {
            self.write("extern \"C\" ");
        }
        self.write("fn ");
        self.write(&f.name);
        if !f.type_params.is_empty() {
            self.write("<");
            for (i, p) in f.type_params.iter().enumerate() {
                if i > 0 {
                    self.write(", ");
                }
                self.write(p);
                if let Some(Some(b)) = f.bounds.get(i) {
                    self.write(": ");
                    self.write(b);
                }
            }
            self.write(">");
        }
        self.write("(");
        for (i, p) in f.params.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            if p.name == "self" && matches!(p.ty.kind, TypeKind::SelfType) {
                self.write("self");
            } else if p.name == "self"
                && matches!(
                    &p.ty.kind,
                    TypeKind::Ref { inner, .. } if matches!(inner.as_ref(), TypeKind::SelfType)
                )
            {
                if matches!(&p.ty.kind, TypeKind::Ref { mutable: true, .. }) {
                    self.write("&mut self");
                } else {
                    self.write("&self");
                }
            } else {
                if p.mutable {
                    self.write("mut ");
                }
                self.write(&p.name);
                self.write(": ");
                self.ty(&p.ty);
            }
        }
        self.write(") -> ");
        self.ty(&f.ret);
        if f.extern_c {
            self.write(";");
            return;
        }
        if let Some(needs) = &f.needs {
            self.write(" needs(");
            for (i, c) in needs.iter().enumerate() {
                if i > 0 {
                    self.write(", ");
                }
                self.write(c.as_str());
            }
            self.write(")");
        }
        if let Some(req) = &f.requires {
            self.write(" requires ");
            self.expr(req, 0);
        }
        if let Some(ens) = &f.ensures {
            self.write(" ensures ");
            self.expr(ens, 0);
        }
        self.write(" {");
        self.newline();
        self.indent += 1;
        for s in &f.body {
            self.pad();
            self.stmt(s);
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
    }

    fn trait_def(&mut self, t: &TraitDef) {
        self.vis(t.vis_pub);
        self.write("trait ");
        self.write(&t.name);
        self.write(" {");
        self.newline();
        self.indent += 1;
        for m in &t.methods {
            self.pad();
            self.write("fn ");
            self.write(&m.name);
            self.write("(");
            for (i, p) in m.params.iter().enumerate() {
                if i > 0 {
                    self.write(", ");
                }
                if p.name == "self" {
                    match &p.ty.kind {
                        TypeKind::Ref { mutable: true, .. } => self.write("&mut self"),
                        TypeKind::Ref { mutable: false, .. } => self.write("&self"),
                        _ => self.write("self"),
                    }
                } else {
                    if p.mutable {
                        self.write("mut ");
                    }
                    self.write(&p.name);
                    self.write(": ");
                    self.ty(&p.ty);
                }
            }
            self.write(") -> ");
            self.ty(&m.ret);
            self.write(";");
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
    }

    fn impl_def(&mut self, imp: &ImplDef) {
        self.write("impl ");
        if !imp.trait_name.is_empty() {
            self.write(&imp.trait_name);
            self.write(" for ");
        }
        self.ty(&imp.for_ty);
        self.write(" {");
        self.newline();
        self.indent += 1;
        for m in &imp.methods {
            self.pad();
            self.function(m);
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
    }

    fn struct_def(&mut self, s: &StructDef) {
        if s.repr_c {
            if let Some(n) = s.alignment {
                self.write(&format!("#[repr(C, align({n}))]"));
            } else {
                self.write("#[repr(C)]");
            }
            self.newline();
            self.pad();
        }
        self.vis(s.vis_pub);
        if s.is_copy {
            self.write("copy ");
        }
        self.write("struct ");
        self.write(&s.name);
        if !s.type_params.is_empty() {
            self.write("<");
            self.write(&s.type_params.join(", "));
            self.write(">");
        }
        self.write(" {");
        self.newline();
        self.indent += 1;
        for field in &s.fields {
            self.pad();
            self.write(&field.name);
            self.write(": ");
            self.ty(&field.ty);
            self.write(",");
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
    }

    fn enum_def(&mut self, e: &EnumDef) {
        self.vis(e.vis_pub);
        self.write("enum ");
        self.write(&e.name);
        self.write(" {");
        self.newline();
        self.indent += 1;
        for v in &e.variants {
            self.pad();
            self.write(&v.name);
            match &v.payload {
                VariantPayload::Unit => {}
                VariantPayload::Tuple(types) => {
                    self.write("(");
                    for (i, t) in types.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.ty(t);
                    }
                    self.write(")");
                }
                VariantPayload::Struct(fields) => {
                    self.write(" { ");
                    for (i, f) in fields.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.write(&f.name);
                        self.write(": ");
                        self.ty(&f.ty);
                    }
                    self.write(" }");
                }
            }
            self.write(",");
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
    }

    fn mod_def(&mut self, m: &ModDef) {
        self.vis(m.vis_pub);
        self.write("mod ");
        self.write(&m.name);
        if m.file.is_some() {
            self.write(";");
            return;
        }
        self.write(" {");
        self.newline();
        self.indent += 1;
        for (i, item) in m.items.iter().enumerate() {
            if i > 0 {
                self.newline();
            }
            self.pad();
            self.item(item);
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
    }

    fn ty(&mut self, ty: &TypeRef) {
        self.type_kind(&ty.kind);
    }

    fn type_kind(&mut self, kind: &TypeKind) {
        match kind {
            TypeKind::I32 => self.write("i32"),
            TypeKind::I64 => self.write("i64"),
            TypeKind::U64 => self.write("u64"),
            TypeKind::U32 => self.write("u32"),
            TypeKind::F64 => self.write("f64"),
            TypeKind::Bool => self.write("bool"),
            TypeKind::Str => self.write("str"),
            TypeKind::Buf => self.write("Buf"),
            TypeKind::Named(p) => self.write(&p.join()),
            TypeKind::App { path, args } => {
                self.write(&path.join());
                self.write("<");
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.type_kind(a);
                }
                self.write(">");
            }
            TypeKind::Array { elem, len } => {
                self.write("[");
                self.type_kind(elem);
                self.write("; ");
                self.write(&len.to_string());
                self.write("]");
            }
            TypeKind::Slice { elem } => {
                self.write("[");
                self.type_kind(elem);
                self.write("]");
            }
            TypeKind::Ref { inner, mutable } => {
                self.write("&");
                if *mutable {
                    self.write("mut ");
                }
                self.type_kind(inner);
            }
            TypeKind::SelfType => self.write("Self"),
            TypeKind::Fn { params, ret } => {
                self.write("fn(");
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.type_kind(p);
                }
                self.write(") -> ");
                self.type_kind(ret);
            }
            TypeKind::Tuple(elems) => {
                self.write("(");
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 { self.write(", "); }
                    self.type_kind(e);
                }
                self.write(")");
            }
            TypeKind::Unit => self.write("()"),
            TypeKind::Infer => self.write("_"),
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::LetTuple { bindings, ty, value, .. } => {
                self.write("let (");
                for (i, (m, n, _)) in bindings.iter().enumerate() {
                    if i > 0 { self.write(", "); }
                    if *m { self.write("mut "); }
                    self.write(n);
                }
                self.write(")");
                if !matches!(ty.kind, TypeKind::Infer) {
                    self.write(": ");
                    self.ty(ty);
                }
                self.write(" = ");
                self.expr(value, 0);
                self.write(";");
            }
            Stmt::Let {
                mutable,
                name,
                ty,
                value,
                ..
            } => {
                self.write("let ");
                if *mutable {
                    self.write("mut ");
                }
                self.write(name);
                if !matches!(ty.kind, TypeKind::Infer) {
                    self.write(": ");
                    self.ty(ty);
                }
                self.write(" = ");
                self.expr(value, 0);
                self.write(";");
            }
            Stmt::Assign {
                target,
                op,
                value,
                ..
            } => {
                self.expr(target, 0);
                if let Some(op) = op {
                    self.write(" ");
                    self.write(op.as_str());
                    self.write("= ");
                } else {
                    self.write(" = ");
                }
                self.expr(value, 0);
                self.write(";");
            }
            Stmt::Return { value, .. } => {
                if matches!(value.kind, ExprKind::Unit) {
                    self.write("return;");
                } else {
                    self.write("return ");
                    self.expr(value, 0);
                    self.write(";");
                }
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => self.if_stmt(cond, then_body, else_body.as_deref()),
            Stmt::While { cond, body, .. } => {
                self.write("while ");
                self.expr(cond, 0);
                self.write(" {");
                self.newline();
                self.indent += 1;
                for s in body {
                    self.pad();
                    self.stmt(s);
                    self.newline();
                }
                self.indent -= 1;
                self.pad();
                self.write("}");
            }
            Stmt::For {
                name,
                start,
                end,
                inclusive,
                body,
                ..
            } => {
                self.write("for ");
                self.write(name);
                self.write(" in ");
                self.expr(start, 0);
                self.write(if *inclusive { "..=" } else { ".." });
                self.expr(end, 0);
                self.write(" {");
                self.newline();
                self.indent += 1;
                for s in body {
                    self.pad();
                    self.stmt(s);
                    self.newline();
                }
                self.indent -= 1;
                self.pad();
                self.write("}");
            }
            Stmt::ForEach {
                name, iter, body, ..
            } => {
                self.write("for ");
                self.write(name);
                self.write(" in ");
                self.expr(iter, 0);
                self.write(" {");
                self.newline();
                self.indent += 1;
                for s in body {
                    self.pad();
                    self.stmt(s);
                    self.newline();
                }
                self.indent -= 1;
                self.pad();
                self.write("}");
            }
            Stmt::Defer { body, .. } => {
                self.write("defer {");
                self.newline();
                self.indent += 1;
                for s in body {
                    self.pad();
                    self.stmt(s);
                    self.newline();
                }
                self.indent -= 1;
                self.pad();
                self.write("}");
            }
            Stmt::Break(_) => {
                self.write("break;");
            }
            Stmt::Continue(_) => {
                self.write("continue;");
            }
            Stmt::Match {
                scrutinee, arms, ..
            } => {
                self.match_expr(scrutinee, arms);
                self.write(";");
            }
            Stmt::Expr { expr, .. } => {
                self.expr(expr, 0);
                self.write(";");
            }
        }
    }

    fn if_stmt(&mut self, cond: &Expr, then_body: &[Stmt], else_body: Option<&[Stmt]>) {
        self.write("if ");
        self.expr(cond, 0);
        self.write(" {");
        self.newline();
        self.indent += 1;
        for s in then_body {
            self.pad();
            self.stmt(s);
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
        if let Some(els) = else_body {
            if let [Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            }] = els
            {
                self.write(" else ");
                self.if_stmt(cond, then_body, else_body.as_deref());
            } else {
                self.write(" else {");
                self.newline();
                self.indent += 1;
                for s in els {
                    self.pad();
                    self.stmt(s);
                    self.newline();
                }
                self.indent -= 1;
                self.pad();
                self.write("}");
            }
        }
    }

    fn match_expr(&mut self, scrutinee: &Expr, arms: &[MatchArm]) {
        self.write("match ");
        self.expr(scrutinee, 0);
        self.write(" {");
        self.newline();
        self.indent += 1;
        for arm in arms {
            self.pad();
            self.pat(&arm.pat);
            if let Some(g) = &arm.guard {
                self.write(" if ");
                self.expr(g, 0);
            }
            self.write(" => ");
            self.expr(&arm.body, 0);
            self.write(",");
            self.newline();
        }
        self.indent -= 1;
        self.pad();
        self.write("}");
    }

    fn pat(&mut self, pat: &Pat) {
        match pat {
            Pat::Wild { .. } => self.write("_"),
            Pat::Literal {text, boolean, ..} => {
                if *boolean { self.write(text); }
                else { self.write(&format!("\"{}\"",escape_sting_string(text))); }
            }
            Pat::Int { value, .. } => self.write(&value.to_string()),
            Pat::Or(alts) => {
                for (i, a) in alts.iter().enumerate() {
                    if i > 0 {
                        self.write(" | ");
                    }
                    self.pat(a);
                }
            }
            Pat::Variant { path, form, binds } => {
                self.write(&path.join());
                match form {
                    PatForm::Unit => {}
                    PatForm::Tuple => {
                        self.write("(");
                        for (i, b) in binds.iter().enumerate() {
                            if i > 0 {
                                self.write(", ");
                            }
                            self.write(&b.name);
                        }
                        self.write(")");
                    }
                    PatForm::Struct => {
                        self.write(" { ");
                        for (i, b) in binds.iter().enumerate() {
                            if i > 0 {
                                self.write(", ");
                            }
                            if let Some(field) = &b.field {
                                if field == &b.name {
                                    self.write(field);
                                } else {
                                    self.write(field);
                                    self.write(": ");
                                    self.write(&b.name);
                                }
                            }
                        }
                        self.write(" }");
                    }
                }
            }
        }
    }

    fn expr(&mut self, expr: &Expr, parent: u8) {
        match &expr.kind {
            ExprKind::Int(n) => self.write(&n.to_string()),
            ExprKind::Float(v) => self.write(&format_f64(*v)),
            ExprKind::Bool(b) => self.write(if *b { "true" } else { "false" }),
            ExprKind::Str(s) => {
                self.write("\"");
                self.write(&escape_sting_string(s));
                self.write("\"");
            }
            ExprKind::Name(n) => self.write(n),
            ExprKind::Variant {
                path,
                args,
                fields,
                ..
            } => {
                self.write(&path.join());
                if !args.is_empty() {
                    self.write("(");
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.expr(a, 0);
                    }
                    self.write(")");
                } else if !fields.is_empty() {
                    self.write(" { ");
                    for (i, field) in fields.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.write(&field.name);
                        self.write(": ");
                        self.expr(&field.value, 0);
                    }
                    self.write(" }");
                }
            }
            ExprKind::UnaryNeg(inner) => {
                self.wrap(parent, 8, |this| {
                    this.write("-");
                    this.expr(inner, 8);
                });
            }
            ExprKind::LogicalNot(inner) => {
                self.wrap(parent, 8, |this| {
                    this.write("!");
                    this.expr(inner, 8);
                });
            }
            ExprKind::Borrow { inner, mutable } => {
                self.wrap(parent, 8, |this| {
                    this.write("&");
                    if *mutable {
                        this.write("mut ");
                    }
                    this.expr(inner, 8);
                });
            }
            ExprKind::Deref { inner } => {
                self.wrap(parent, 8, |this| {
                    this.write("*");
                    this.expr(inner, 8);
                });
            }
            ExprKind::Unit => {
                self.write("()");
            }
            ExprKind::Cast { expr: inner, ty } => {
                self.expr(inner, 9);
                self.write(" as ");
                self.ty(ty);
            }
            ExprKind::Closure {
                params, ret, body, ..
            } => {
                if params.is_empty() {
                    self.write("|| ");
                } else {
                    self.write("|");
                    for (i, p) in params.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.write(&p.name);
                        if let Some(ty) = &p.ty {
                            self.write(": ");
                            self.ty(ty);
                        }
                    }
                    self.write("| ");
                }
                if let Some(r) = ret {
                    self.write("-> ");
                    self.ty(r);
                    self.write(" ");
                }
                self.expr(body, 0);
            }
            ExprKind::If { cond, then_expr, else_expr } => {
                self.write("if ");
                self.expr(cond, 0);
                self.write(" { ");
                self.expr(then_expr, 0);
                self.write(" } else { ");
                self.expr(else_expr, 0);
                self.write(" }");
            }
            ExprKind::Try(inner) => {
                self.expr(inner, 9);
                self.write("?");
            }
            ExprKind::Return(inner) => {
                self.write("return ");
                self.expr(inner, 0);
            }
            ExprKind::Block { stmts, tail } => {
                self.write("{");
                self.newline();
                self.indent += 1;
                for s in stmts {
                    self.pad();
                    self.stmt(s);
                    self.newline();
                }
                if let Some(t) = tail {
                    self.pad();
                    self.expr(t, 0);
                    self.newline();
                }
                self.indent -= 1;
                self.pad();
                self.write("}");
            }
            ExprKind::Unsafe { stmts, tail } => {
                self.write("unsafe {");
                self.newline();
                self.indent += 1;
                for s in stmts {
                    self.pad();
                    self.stmt(s);
                    self.newline();
                }
                if let Some(t) = tail {
                    self.pad();
                    self.expr(t, 0);
                    self.newline();
                }
                self.indent -= 1;
                self.pad();
                self.write("}");
            }
            ExprKind::Binary { op, left, right } => {
                let prec = bin_prec(*op);
                self.wrap(parent, prec, |this| {
                    this.expr(left, prec);
                    this.write(" ");
                    this.write(op.as_str());
                    this.write(" ");
                    this.expr(right, prec + 1);
                });
            }
            ExprKind::Call {path,args,..} if path.segments == ["$format"] => {
                self.write("f\"");
                for arg in args {
                    match &arg.kind {
                        ExprKind::Str(s) => self.write(&escape_sting_string(s).replace('{',"{{").replace('}',"}}")),
                        ExprKind::Name(n) => self.write(&format!("{{{n}}}")),
                        _ => unreachable!(),
                    }
                }
                self.write("\"");
            }
            ExprKind::Call {
                path,
                args,
                type_args,
                ..
            } => {
                self.write(&path.join());
                if !type_args.is_empty() {
                    self.write("::<");
                    for (i, t) in type_args.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.ty(t);
                    }
                    self.write(">");
                }
                self.write("(");
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.expr(a, 0);
                }
                self.write(")");
            }
            ExprKind::MethodCall {
                base, method, args, ..
            } => {
                self.expr(base, 9);
                self.write(".");
                self.write(method);
                self.write("(");
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.expr(a, 0);
                }
                self.write(")");
            }
            ExprKind::Comptime { inner } => {
                self.write("comptime(");
                self.expr(inner, 0);
                self.write(")");
            }
            ExprKind::Spawn { path, args, .. } => {
                self.write("spawn ");
                self.write(&path.join());
                self.write("(");
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.expr(a, 0);
                }
                self.write(")");
            }
            ExprKind::Field { base, field, .. } => {
                self.expr(base, 9);
                self.write(".");
                self.write(field);
            }
            ExprKind::Index { base, index } => {
                self.expr(base, 9);
                self.write("[");
                self.expr(index, 0);
                self.write("]");
            }
            ExprKind::StructLit {
                path,
                fields,
                type_args,
                ..
            } => {
                self.write(&path.join());
                if !type_args.is_empty() {
                    self.write("::<");
                    for (i, t) in type_args.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.ty(t);
                    }
                    self.write(">");
                }
                self.write(" { ");
                for (i, field) in fields.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.write(&field.name);
                    self.write(": ");
                    self.expr(&field.value, 0);
                }
                self.write(" }");
            }
            ExprKind::Tuple(elems) => {
                self.write("(");
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 { self.write(", "); }
                    self.expr(e, 0);
                }
                self.write(")");
            }
            ExprKind::TupleIndex { base, index, .. } => {
                self.expr(base, 9);
                self.write(&format!(".{index}"));
            }
            ExprKind::ArrayLit { elems } => {
                self.write("[");
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.expr(e, 0);
                }
                self.write("]");
            }
            ExprKind::ArrayRepeat { elem, len } => {
                self.write("[");
                self.expr(elem, 0);
                self.write(&format!("; {len}]"));
            }
            ExprKind::Match { scrutinee, arms } => {
                self.wrap(parent, 0, |this| {
                    this.match_expr(scrutinee, arms);
                });
            }
        }
    }

    fn wrap(&mut self, parent: u8, prec: u8, body: impl FnOnce(&mut Self)) {
        let paren = prec < parent;
        if paren {
            self.write("(");
        }
        body(self);
        if paren {
            self.write(")");
        }
    }
}

fn escape_sting_string(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            c => o.push(c),
        }
    }
    o
}

fn bin_prec(op: BinOp) -> u8 {
    match op {
        BinOp::Or => 0,
        BinOp::And => 1,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 2,
        BinOp::BitOr => 3,
        BinOp::BitXor => 4,
        BinOp::BitAnd => 5,
        BinOp::Shl | BinOp::Shr => 6,
        BinOp::Add | BinOp::Sub => 7,
        BinOp::Mul | BinOp::Div | BinOp::Rem => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_is_idempotent() {
        let src = "fn   main()->i32{return 2+3*4;}";
        let once = format_source("t.sting", src, None).unwrap();
        let twice = format_source("t.sting", &once, None).unwrap();
        assert_eq!(once, twice);
        assert_eq!(
            once,
            "fn main() -> i32 {\n    return 2 + 3 * 4;\n}\n"
        );
    }

    #[test]
    fn fmt_roundtrips_string_escapes() {
        let src = "fn main() -> i32 {\n    return file_write(\"x\", \"a\\n\\r\\t\\\\\\\"b\");\n}\n";
        let once = format_source("t.sting", src, None).unwrap();
        let twice = format_source("t.sting", &once, None).unwrap();
        assert_eq!(once, twice);
        assert!(once.contains("a\\n\\r\\t"), "{once}");
    }

    #[test]
    fn fmt_rejects_invalid() {
        let err = format_source("t.sting", "fn main() -> i32 { return 1 }", None).unwrap_err();
        assert!(err.message.contains("`;`"), "{}", err.message);
        assert!(err.render().contains("t.sting:"));
    }
}
