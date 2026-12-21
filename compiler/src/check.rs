use std::collections::HashMap;

use crate::ast::{Expr, ExprKind, Function, Program, Stmt, TypeRef};
use crate::diag::CompileError;
use crate::span::Span;

#[derive(Clone)]
struct FnSig {
    params: usize,
    span: Span,
}

struct Var {
    mutable: bool,
}

pub fn check(file: &str, src: &str, program: &Program) -> Result<(), CompileError> {
    let mut fns: HashMap<String, FnSig> = HashMap::new();
    for f in &program.functions {
        expect_i32(file, src, &f.ret)?;
        let mut seen_params = HashMap::new();
        for p in &f.params {
            expect_i32(file, src, &p.ty)?;
            if seen_params.insert(&p.name, ()).is_some() {
                return Err(CompileError::at(
                    file,
                    src,
                    p.span,
                    format!("duplicate parameter `{}`", p.name),
                ));
            }
        }
        if fns
            .insert(
                f.name.clone(),
                FnSig {
                    params: f.params.len(),
                    span: f.name_span,
                },
            )
            .is_some()
        {
            return Err(CompileError::at(
                file,
                src,
                f.name_span,
                format!("duplicate function `{}`", f.name),
            ));
        }
    }

    match fns.get("main") {
        None => {
            return Err(CompileError::at(
                file,
                src,
                Span::point(0),
                "missing `main`; a program must define `fn main() -> i32`",
            ));
        }
        Some(sig) if sig.params != 0 => {
            return Err(CompileError::at(
                file,
                src,
                sig.span,
                "`main` must take no parameters",
            ));
        }
        Some(_) => {}
    }

    for f in &program.functions {
        check_fn(file, src, f, &fns)?;
    }
    Ok(())
}

fn expect_i32(file: &str, src: &str, ty: &TypeRef) -> Result<(), CompileError> {
    if ty.name == "i32" {
        Ok(())
    } else {
        Err(CompileError::at(
            file,
            src,
            ty.span,
            format!("unknown type `{}`; this compiler slice only has `i32`", ty.name),
        ))
    }
}

fn check_fn(
    file: &str,
    src: &str,
    f: &Function,
    fns: &HashMap<String, FnSig>,
) -> Result<(), CompileError> {
    let mut scopes: Vec<HashMap<String, Var>> = vec![HashMap::new()];
    for p in &f.params {
        scopes[0].insert(
            p.name.clone(),
            Var { mutable: false },
        );
    }
    check_stmts(file, src, &f.body, fns, &mut scopes)?;
    Ok(())
}

fn check_stmts(
    file: &str,
    src: &str,
    stmts: &[Stmt],
    fns: &HashMap<String, FnSig>,
    scopes: &mut Vec<HashMap<String, Var>>,
) -> Result<(), CompileError> {
    for stmt in stmts {
        check_stmt(file, src, stmt, fns, scopes)?;
    }
    Ok(())
}

fn check_stmt(
    file: &str,
    src: &str,
    stmt: &Stmt,
    fns: &HashMap<String, FnSig>,
    scopes: &mut Vec<HashMap<String, Var>>,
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
            expect_i32(file, src, ty)?;
            check_expr(file, src, value, fns, scopes)?;
            let scope = scopes.last_mut().unwrap();
            if scope.contains_key(name) {
                return Err(CompileError::at(
                    file,
                    src,
                    *name_span,
                    format!("duplicate variable `{name}` in this scope"),
                ));
            }
            scope.insert(name.clone(), Var { mutable: *mutable });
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
            check_expr(file, src, value, fns, scopes)
        }
        Stmt::Return { value, .. } => check_expr(file, src, value, fns, scopes),
        Stmt::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            check_expr(file, src, cond, fns, scopes)?;
            scopes.push(HashMap::new());
            check_stmts(file, src, then_body, fns, scopes)?;
            scopes.pop();
            if let Some(else_body) = else_body {
                scopes.push(HashMap::new());
                check_stmts(file, src, else_body, fns, scopes)?;
                scopes.pop();
            }
            Ok(())
        }
        Stmt::While { cond, body, .. } => {
            check_expr(file, src, cond, fns, scopes)?;
            scopes.push(HashMap::new());
            check_stmts(file, src, body, fns, scopes)?;
            scopes.pop();
            Ok(())
        }
        Stmt::Expr { expr, .. } => check_expr(file, src, expr, fns, scopes),
    }
}

fn check_expr(
    file: &str,
    src: &str,
    expr: &Expr,
    fns: &HashMap<String, FnSig>,
    scopes: &[HashMap<String, Var>],
) -> Result<(), CompileError> {
    match &expr.kind {
        ExprKind::Int(_) => Ok(()),
        ExprKind::Name(name) => {
            if lookup(scopes, name).is_none() {
                return Err(CompileError::at(
                    file,
                    src,
                    expr.span,
                    format!("undefined variable `{name}`"),
                ));
            }
            Ok(())
        }
        ExprKind::UnaryNeg(inner) => check_expr(file, src, inner, fns, scopes),
        ExprKind::Binary { left, right, .. } => {
            check_expr(file, src, left, fns, scopes)?;
            check_expr(file, src, right, fns, scopes)
        }
        ExprKind::Call {
            name,
            name_span,
            args,
        } => {
            let sig = fns.get(name).ok_or_else(|| {
                CompileError::at(
                    file,
                    src,
                    *name_span,
                    format!("undefined function `{name}`"),
                )
            })?;
            if sig.params != args.len() {
                return Err(CompileError::at(
                    file,
                    src,
                    expr.span,
                    format!(
                        "function `{name}` takes {} argument(s), but {} were given",
                        sig.params,
                        args.len()
                    ),
                ));
            }
            for arg in args {
                check_expr(file, src, arg, fns, scopes)?;
            }
            Ok(())
        }
    }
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
        let program = parse::parse("t.sting", src, &tokens)?;
        check("t.sting", src, &program)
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
}
