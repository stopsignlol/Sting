use crate::ast::{BinOp, Expr, ExprKind, Function, Param, Program, Stmt, TypeRef};
use crate::diag::CompileError;
use crate::lex::{Token, TokenKind};
use crate::span::Span;

pub fn parse(file: &str, src: &str, tokens: &[Token]) -> Result<Program, CompileError> {
    let mut p = Parser {
        file,
        src,
        tokens,
        pos: 0,
    };
    p.parse_program()
}

struct Parser<'a> {
    file: &'a str,
    src: &'a str,
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn error(&self, span: Span, message: impl Into<String>) -> CompileError {
        CompileError::at(self.file, self.src, span, message)
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn bump(&mut self) -> &Token {
        let tok = &self.tokens[self.pos.min(self.tokens.len() - 1)];
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, expected: TokenKind, what: &str) -> Result<Span, CompileError> {
        if std::mem::discriminant(self.peek_kind()) == std::mem::discriminant(&expected) {
            Ok(self.bump().span)
        } else {
            Err(self.error(
                self.peek().span,
                format!("expected {what}, found {}", self.peek_kind().describe()),
            ))
        }
    }

    fn reject_unsupported(&self) -> Result<(), CompileError> {
        if let TokenKind::Unsupported(name) = self.peek_kind() {
            return Err(self.error(
                self.peek().span,
                format!(
                    "unsupported syntax `{name}`; this compiler slice does not implement it"
                ),
            ));
        }
        Ok(())
    }

    fn parse_program(&mut self) -> Result<Program, CompileError> {
        let mut functions = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::Eof) {
            self.reject_unsupported()?;
            match self.peek_kind() {
                TokenKind::Fn => functions.push(self.parse_function()?),
                TokenKind::Ident(name) => {
                    return Err(self.error(
                        self.peek().span,
                        format!("expected `fn`, found identifier `{name}`"),
                    ));
                }
                _ => {
                    return Err(self.error(
                        self.peek().span,
                        format!("expected `fn`, found {}", self.peek_kind().describe()),
                    ));
                }
            }
        }
        Ok(Program { functions })
    }

    fn parse_function(&mut self) -> Result<Function, CompileError> {
        let start = self.expect(TokenKind::Fn, "`fn`")?;
        let name_tok = self.bump().clone();
        let (name, name_span) = match name_tok.kind {
            TokenKind::Ident(n) => (n, name_tok.span),
            TokenKind::Unsupported(n) => {
                return Err(self.error(
                    name_tok.span,
                    format!("unsupported syntax `{n}` as a function name"),
                ));
            }
            _ => {
                return Err(self.error(
                    name_tok.span,
                    format!("expected function name, found {}", name_tok.kind.describe()),
                ));
            }
        };
        self.expect(TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        if !matches!(self.peek_kind(), TokenKind::RParen) {
            loop {
                params.push(self.parse_param()?);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    continue;
                }
                break;
            }
        }
        self.expect(TokenKind::RParen, "`)`")?;
        self.expect(TokenKind::Arrow, "`->`")?;
        let ret = self.parse_type()?;
        self.expect(TokenKind::LBrace, "`{`")?;
        let body = self.parse_stmts_until_rbrace()?;
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(Function {
            name,
            name_span,
            params,
            ret,
            body,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_param(&mut self) -> Result<Param, CompileError> {
        self.reject_unsupported()?;
        let name_tok = self.bump().clone();
        let (name, name_span) = match name_tok.kind {
            TokenKind::Ident(n) => (n, name_tok.span),
            _ => {
                return Err(self.error(
                    name_tok.span,
                    format!("expected parameter name, found {}", name_tok.kind.describe()),
                ));
            }
        };
        self.expect(TokenKind::Colon, "`:` after parameter name")?;
        let ty = self.parse_type()?;
        Ok(Param {
            span: Span::new(name_span.start as usize, ty.span.end as usize),
            name,
            ty,
        })
    }

    fn parse_type(&mut self) -> Result<TypeRef, CompileError> {
        self.reject_unsupported()?;
        let tok = self.bump().clone();
        match tok.kind {
            TokenKind::Ident(name) => Ok(TypeRef {
                name,
                span: tok.span,
            }),
            _ => Err(self.error(
                tok.span,
                format!("expected type name, found {}", tok.kind.describe()),
            )),
        }
    }

    fn parse_stmts_until_rbrace(&mut self) -> Result<Vec<Stmt>, CompileError> {
        let mut stmts = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, CompileError> {
        self.reject_unsupported()?;
        match self.peek_kind() {
            TokenKind::Let => self.parse_let(),
            TokenKind::Return => self.parse_return(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::Ident(_) => {
                if matches!(self.lookahead(1), TokenKind::Eq) {
                    self.parse_assign()
                } else {
                    self.parse_expr_stmt()
                }
            }
            TokenKind::Int(_) | TokenKind::Minus | TokenKind::LParen => self.parse_expr_stmt(),
            _ => Err(self.error(
                self.peek().span,
                format!("expected statement, found {}", self.peek_kind().describe()),
            )),
        }
    }

    fn lookahead(&self, n: usize) -> &TokenKind {
        self.tokens
            .get(self.pos + n)
            .map(|t| &t.kind)
            .unwrap_or(&TokenKind::Eof)
    }

    fn parse_let(&mut self) -> Result<Stmt, CompileError> {
        let start = self.bump().span;
        let mutable = if matches!(self.peek_kind(), TokenKind::Mut) {
            self.bump();
            true
        } else {
            false
        };
        self.reject_unsupported()?;
        let name_tok = self.bump().clone();
        let (name, name_span) = match name_tok.kind {
            TokenKind::Ident(n) => (n, name_tok.span),
            _ => {
                return Err(self.error(
                    name_tok.span,
                    format!("expected variable name, found {}", name_tok.kind.describe()),
                ));
            }
        };
        self.expect(TokenKind::Colon, "`:` after variable name")?;
        let ty = self.parse_type()?;
        self.expect(TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        let end = self.expect_semi("after `let`")?;
        Ok(Stmt::Let {
            mutable,
            name,
            name_span,
            ty,
            value,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_assign(&mut self) -> Result<Stmt, CompileError> {
        let name_tok = self.bump().clone();
        let (name, name_span) = match name_tok.kind {
            TokenKind::Ident(n) => (n, name_tok.span),
            _ => unreachable!(),
        };
        self.expect(TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        let end = self.expect_semi("after assignment")?;
        Ok(Stmt::Assign {
            name,
            name_span,
            value,
            span: Span::new(name_span.start as usize, end.end as usize),
        })
    }

    fn parse_return(&mut self) -> Result<Stmt, CompileError> {
        let start = self.bump().span;
        let value = self.parse_expr()?;
        let end = self.expect_semi("after `return` expression")?;
        Ok(Stmt::Return {
            value,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn expect_semi(&mut self, where_: &str) -> Result<Span, CompileError> {
        if matches!(self.peek_kind(), TokenKind::Semi) {
            Ok(self.bump().span)
        } else {
            Err(self.error(
                self.peek().span,
                format!(
                    "expected `;` {where_}, found {} (semicolons are required; there is no implicit return)",
                    self.peek_kind().describe()
                ),
            ))
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, CompileError> {
        let start = self.bump().span;
        let cond = self.parse_expr()?;
        self.expect(TokenKind::LBrace, "`{` after `if` condition")?;
        let then_body = self.parse_stmts_until_rbrace()?;
        let mut end = self.expect(TokenKind::RBrace, "`}`")?;
        let else_body = if matches!(self.peek_kind(), TokenKind::Else) {
            self.bump();
            if matches!(self.peek_kind(), TokenKind::If) {
                let nested = self.parse_if()?;
                end = span_of_stmt(&nested);
                Some(vec![nested])
            } else {
                self.expect(TokenKind::LBrace, "`{` after `else`")?;
                let body = self.parse_stmts_until_rbrace()?;
                end = self.expect(TokenKind::RBrace, "`}`")?;
                Some(body)
            }
        } else {
            None
        };
        Ok(Stmt::If {
            cond,
            then_body,
            else_body,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, CompileError> {
        let start = self.bump().span;
        let cond = self.parse_expr()?;
        self.expect(TokenKind::LBrace, "`{` after `while` condition")?;
        let body = self.parse_stmts_until_rbrace()?;
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(Stmt::While {
            cond,
            body,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_expr_stmt(&mut self) -> Result<Stmt, CompileError> {
        let expr = self.parse_expr()?;
        let start = expr.span;
        let end = self.expect_semi("after expression")?;
        Ok(Stmt::Expr {
            expr,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, CompileError> {
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_add()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::Ne => BinOp::Ne,
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Le => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::Ge => BinOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_add()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let right = self.parse_mul()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => break,
            };
            self.bump();
            let right = self.parse_unary()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, CompileError> {
        if matches!(self.peek_kind(), TokenKind::Minus) {
            let start = self.bump().span;
            let expr = self.parse_unary()?;
            let span = Span::new(start.start as usize, expr.span.end as usize);
            return Ok(Expr {
                kind: ExprKind::UnaryNeg(Box::new(expr)),
                span,
            });
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, CompileError> {
        self.reject_unsupported()?;
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Int(n) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Int(n),
                    span: tok.span,
                })
            }
            TokenKind::Ident(name) => {
                self.bump();
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    let mut args = Vec::new();
                    if !matches!(self.peek_kind(), TokenKind::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if matches!(self.peek_kind(), TokenKind::Comma) {
                                self.bump();
                                continue;
                            }
                            break;
                        }
                    }
                    let end = self.expect(TokenKind::RParen, "`)` after arguments")?;
                    Ok(Expr {
                        kind: ExprKind::Call {
                            name,
                            name_span: tok.span,
                            args,
                        },
                        span: Span::new(tok.span.start as usize, end.end as usize),
                    })
                } else {
                    Ok(Expr {
                        kind: ExprKind::Name(name),
                        span: tok.span,
                    })
                }
            }
            TokenKind::LParen => {
                self.bump();
                let expr = self.parse_expr()?;
                self.expect(TokenKind::RParen, "`)`")?;
                Ok(expr)
            }
            _ => Err(self.error(
                tok.span,
                format!("expected expression, found {}", tok.kind.describe()),
            )),
        }
    }
}

fn binary(left: Expr, op: BinOp, right: Expr) -> Expr {
    let span = Span::new(left.span.start as usize, right.span.end as usize);
    Expr {
        kind: ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    }
}

fn span_of_stmt(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::If { span, .. }
        | Stmt::While { span, .. }
        | Stmt::Expr { span, .. } => *span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lex;

    fn parse_src(src: &str) -> Program {
        let tokens = lex::tokenize(src).unwrap();
        parse("t.sting", src, &tokens).unwrap()
    }

    #[test]
    fn parses_main_return() {
        let p = parse_src("fn main() -> i32 { return 42; }");
        assert_eq!(p.functions.len(), 1);
        assert_eq!(p.functions[0].name, "main");
    }

    #[test]
    fn mul_binds_tighter_than_add() {
        let p = parse_src("fn main() -> i32 { return 2+3*4; }");
        match &p.functions[0].body[0] {
            Stmt::Return { value, .. } => match &value.kind {
                ExprKind::Binary { op: BinOp::Add, right, .. } => {
                    assert!(matches!(
                        right.kind,
                        ExprKind::Binary {
                            op: BinOp::Mul,
                            ..
                        }
                    ));
                }
                other => panic!("expected add, got {other:?}"),
            },
            other => panic!("expected return, got {other:?}"),
        }
    }

    #[test]
    fn missing_semicolon_is_an_error() {
        let src = "fn main() -> i32 { return 42 }";
        let tokens = lex::tokenize(src).unwrap();
        let err = parse("t.sting", src, &tokens).unwrap_err();
        assert!(err.message.contains("expected `;`"));
        let rendered = err.render();
        assert!(rendered.contains(":1:"));
    }
}
