use std::path::{Path, PathBuf};

use crate::ast::{
    EnumDef, EnumVariant, Expr, ExprKind, FieldInit, Function, ImplDef, Item, MatchArm, ModDef,
    Param, Pat, PatBind, PatForm, Path as AstPath, Program, Stmt, StructDef, StructField, TraitDef,
    TraitMethod, TypeKind, TypeRef, VariantPayload,
};
use crate::diag::CompileError;
use crate::lex::{self, Token, TokenKind};
use crate::span::Span;

pub fn parse(file: &str, src: &str, tokens: &[Token]) -> Result<Program, CompileError> {
    parse_in(file, src, tokens, None)
}

pub fn parse_in(
    file: &str,
    src: &str,
    tokens: &[Token],
    dir: Option<&Path>,
) -> Result<Program, CompileError> {
    let mut p = Parser {
        file,
        src,
        tokens,
        pos: 0,
        dir: dir.map(|d| d.to_path_buf()),
        loading: Vec::new(),
        loaded_mods: Vec::new(),
    };
    p.parse_program()
}

struct Parser<'a> {
    file: &'a str,
    src: &'a str,
    tokens: &'a [Token],
    pos: usize,
    dir: Option<PathBuf>,
    loading: Vec<PathBuf>,
    loaded_mods: Vec<PathBuf>,
}

impl<'a> Parser<'a> {
    fn error(&self, span: Span, message: impl Into<String>) -> CompileError {
        CompileError::at(self.file, self.src, span, message)
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap())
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

    fn expect_ident(&mut self) -> Result<(String, Span), CompileError> {
        self.reject_unsupported()?;
        let tok = self.bump().clone();
        match tok.kind {
            TokenKind::Ident(n) => Ok((n, tok.span)),
            _ => Err(self.error(
                tok.span,
                format!("expected identifier, found {}", tok.kind.describe()),
            )),
        }
    }

    fn lookahead(&self, n: usize) -> &TokenKind {
        self.tokens
            .get(self.pos + n)
            .map(|t| &t.kind)
            .unwrap_or(&TokenKind::Eof)
    }

    fn parse_program(&mut self) -> Result<Program, CompileError> {
        let items = self.parse_items_until_eof()?;
        Ok(Program {
            items,
            loaded_mods: std::mem::take(&mut self.loaded_mods),
            mono_fns: Vec::new(),
            mono_structs: Vec::new(),
            impl_methods: Vec::new(),
        })
    }

    fn parse_items_until_eof(&mut self) -> Result<Vec<Item>, CompileError> {
        let mut items = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::Eof) {
            items.push(self.parse_item()?);
        }
        Ok(items)
    }

    fn parse_items_until_rbrace(&mut self) -> Result<Vec<Item>, CompileError> {
        let mut items = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            items.push(self.parse_item()?);
        }
        Ok(items)
    }

    fn parse_item(&mut self) -> Result<Item, CompileError> {
        self.reject_unsupported()?;
        let vis_pub = if matches!(self.peek_kind(), TokenKind::Pub) {
            self.bump();
            true
        } else {
            false
        };
        self.reject_unsupported()?;
        match self.peek_kind() {
            TokenKind::Fn => Ok(Item::Fn(self.parse_function(vis_pub, false)?)),
            TokenKind::Extern => Ok(Item::Fn(self.parse_extern_fn(vis_pub)?)),
            TokenKind::Struct => Ok(Item::Struct(self.parse_struct(vis_pub)?)),
            TokenKind::Enum => Ok(Item::Enum(self.parse_enum(vis_pub)?)),
            TokenKind::Mod => Ok(Item::Mod(self.parse_mod(vis_pub)?)),
            TokenKind::Trait => Ok(Item::Trait(self.parse_trait(vis_pub)?)),
            TokenKind::Impl => Ok(Item::Impl(self.parse_impl(vis_pub)?)),
            TokenKind::Str(_) => Err(self.error(
                self.peek().span,
                "string literals are not in this compiler slice (except `extern \"C\"`)",
            )),
            TokenKind::Ident(name) => Err(self.error(
                self.peek().span,
                format!(                    "expected item (`fn`, `struct`, `enum`, `mod`, `extern`, `trait`, or `impl`), found identifier `{name}`"),
            )),
            _ => Err(self.error(
                self.peek().span,
                format!(
                    "expected item (`fn`, `struct`, `enum`, `mod`, `extern`, `trait`, or `impl`), found {}",
                    self.peek_kind().describe()
                ),
            )),
        }
    }

    fn parse_function(&mut self, vis_pub: bool, in_impl: bool) -> Result<Function, CompileError> {
        let start = self.expect(TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.expect_ident()?;
        let (type_params, bounds) = self.parse_opt_fn_type_params()?;
        self.expect(TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        if !matches!(self.peek_kind(), TokenKind::RParen) {
            loop {
                params.push(self.parse_param()?);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    if matches!(self.peek_kind(), TokenKind::RParen) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        self.expect(TokenKind::RParen, "`)`")?;
        if !in_impl && params.iter().any(|p| p.name == "self") {
            return Err(self.error(
                params.iter().find(|p| p.name == "self").unwrap().span,
                "`self` is only allowed as a parameter in `impl` methods",
            ));
        }
        if in_impl {
            if params.len() != 1 || params[0].name != "self" {
                return Err(self.error(
                    name_span,
                    "impl method must take `self` as its only parameter",
                ));
            }
            if !type_params.is_empty() {
                return Err(self.error(
                    name_span,
                    "generic impl methods are not in this compiler slice",
                ));
            }
        }
        self.expect(TokenKind::Arrow, "`->`")?;
        let ret = self.parse_type()?;
        let (requires, ensures) = self.parse_contracts()?;
        self.expect(TokenKind::LBrace, "`{`")?;
        let body = self.parse_stmts_until_rbrace()?;
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(Function {
            vis_pub,
            extern_c: false,
            name,
            name_span,
            type_params,
            bounds,
            params,
            ret,
            requires,
            ensures,
            body,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_contracts(&mut self) -> Result<(Option<Expr>, Option<Expr>), CompileError> {
        let mut requires = None;
        let mut ensures = None;
        loop {
            match self.peek_kind() {
                TokenKind::Requires => {
                    if requires.is_some() {
                        return Err(self.error(
                            self.peek().span,
                            "this compiler slice allows one `requires` clause per function",
                        ));
                    }
                    self.bump();
                    requires = Some(self.parse_expr()?);
                }
                TokenKind::Ensures => {
                    if ensures.is_some() {
                        return Err(self.error(
                            self.peek().span,
                            "this compiler slice allows one `ensures` clause per function",
                        ));
                    }
                    self.bump();
                    ensures = Some(self.parse_expr()?);
                }
                _ => break,
            }
        }
        Ok((requires, ensures))
    }

    fn parse_trait(&mut self, vis_pub: bool) -> Result<TraitDef, CompileError> {
        let start = self.expect(TokenKind::Trait, "`trait`")?;
        let (name, name_span) = self.expect_ident()?;
        if matches!(self.peek_kind(), TokenKind::Lt) {
            return Err(self.error(
                self.peek().span,
                "generic traits are not in this compiler slice",
            ));
        }
        self.expect(TokenKind::LBrace, "`{` after trait name")?;
        if matches!(self.peek_kind(), TokenKind::RBrace) {
            return Err(self.error(
                self.peek().span,
                "trait must declare exactly one method",
            ));
        }
        let method = self.parse_trait_method()?;
        if !matches!(self.peek_kind(), TokenKind::RBrace) {
            return Err(self.error(
                self.peek().span,
                "this compiler slice allows one method per trait",
            ));
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(TraitDef {
            vis_pub,
            name,
            name_span,
            method,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_trait_method(&mut self) -> Result<TraitMethod, CompileError> {
        let start = self.expect(TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokenKind::LParen, "`(`")?;
        if !matches!(self.peek_kind(), TokenKind::SelfValue) {
            return Err(self.error(
                self.peek().span,
                "trait method must take `self` as its only parameter",
            ));
        }
        self.bump();
        self.expect(TokenKind::RParen, "`)` after `self`")?;
        self.expect(TokenKind::Arrow, "`->`")?;
        let ret = self.parse_type()?;
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            return Err(self.error(
                self.peek().span,
                "trait method must be a declaration ending with `;`",
            ));
        }
        let end = self.expect_semi("after trait method")?;
        Ok(TraitMethod {
            name,
            name_span,
            ret,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_impl(&mut self, vis_pub: bool) -> Result<ImplDef, CompileError> {
        let _ = vis_pub;
        let start = self.expect(TokenKind::Impl, "`impl`")?;
        let (trait_name, trait_span) = self.expect_ident()?;
        self.expect(TokenKind::For, "`for` after trait name")?;
        let for_ty = self.parse_type()?;
        self.expect(TokenKind::LBrace, "`{` after impl type")?;
        if matches!(self.peek_kind(), TokenKind::RBrace) {
            return Err(self.error(self.peek().span, "impl must define the trait method"));
        }
        let method = self.parse_function(false, true)?;
        if !matches!(self.peek_kind(), TokenKind::RBrace) {
            return Err(self.error(
                self.peek().span,
                "this compiler slice allows one method per impl",
            ));
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(ImplDef {
            trait_name,
            trait_span,
            for_ty,
            method,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_extern_fn(&mut self, vis_pub: bool) -> Result<Function, CompileError> {
        let start = self.bump().span;
        let abi = self.peek().clone();
        match &abi.kind {
            TokenKind::Str(s) if s == "C" => {
                self.bump();
            }
            TokenKind::Str(s) => {
                return Err(self.error(
                    abi.span,
                    format!("unsupported ABI `{s}`; only `extern \"C\"` is supported"),
                ));
            }
            _ => {
                return Err(self.error(
                    abi.span,
                    format!(
                        "expected `\"C\"` after `extern`, found {}",
                        abi.kind.describe()
                    ),
                ));
            }
        }
        self.expect(TokenKind::Fn, "`fn` after `extern \"C\"`")?;
        let (name, name_span) = self.expect_ident()?;
        if matches!(self.peek_kind(), TokenKind::Lt) {
            return Err(self.error(
                self.peek().span,
                "extern \"C\" functions cannot be generic in this compiler slice",
            ));
        }
        self.expect(TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        if !matches!(self.peek_kind(), TokenKind::RParen) {
            loop {
                params.push(self.parse_param()?);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    if matches!(self.peek_kind(), TokenKind::RParen) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        self.expect(TokenKind::RParen, "`)`")?;
        self.expect(TokenKind::Arrow, "`->`")?;
        let ret = self.parse_type()?;
        if params.iter().any(|p| p.name == "self") {
            return Err(self.error(
                params.iter().find(|p| p.name == "self").unwrap().span,
                "`self` is not allowed on `extern \"C\"` functions",
            ));
        }
        if matches!(self.peek_kind(), TokenKind::Requires | TokenKind::Ensures) {
            return Err(self.error(
                self.peek().span,
                "contracts are not allowed on `extern \"C\"` functions",
            ));
        }
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            return Err(self.error(
                self.peek().span,
                "extern \"C\" function must be a declaration ending with `;`; a body is not allowed",
            ));
        }
        let end = self.expect_semi("after extern \"C\" function declaration")?;
        Ok(Function {
            vis_pub,
            extern_c: true,
            name,
            name_span,
            type_params: Vec::new(),
            bounds: Vec::new(),
            params,
            ret,
            requires: None,
            ensures: None,
            body: Vec::new(),
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_param(&mut self) -> Result<Param, CompileError> {
        self.reject_unsupported()?;
        if matches!(self.peek_kind(), TokenKind::SelfValue) {
            let span = self.bump().span;
            return Ok(Param {
                name: "self".into(),
                ty: TypeRef {
                    kind: TypeKind::SelfType,
                    span,
                    resolved: None,
                },
                span,
            });
        }
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokenKind::Colon, "`:` after parameter name")?;
        let ty = self.parse_type()?;
        Ok(Param {
            span: Span::new(name_span.start as usize, ty.span.end as usize),
            name,
            ty,
        })
    }

    fn parse_struct(&mut self, vis_pub: bool) -> Result<StructDef, CompileError> {
        let start = self.expect(TokenKind::Struct, "`struct`")?;
        let (name, name_span) = self.expect_ident()?;
        let type_params = self.parse_opt_type_params()?;
        self.expect(TokenKind::LBrace, "`{`")?;
        let mut fields = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.reject_unsupported()?;
            let (fname, fspan) = self.expect_ident()?;
            self.expect(TokenKind::Colon, "`:` after field name")?;
            let ty = self.parse_type()?;
            fields.push(StructField {
                name: fname,
                name_span: fspan,
                ty,
            });
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(StructDef {
            vis_pub,
            name,
            name_span,
            type_params,
            fields,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_enum(&mut self, vis_pub: bool) -> Result<EnumDef, CompileError> {
        let start = self.expect(TokenKind::Enum, "`enum`")?;
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokenKind::LBrace, "`{`")?;
        let mut variants = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.reject_unsupported()?;
            let (vname, vspan) = self.expect_ident()?;
            let payload = self.parse_variant_payload()?;
            variants.push(EnumVariant {
                name: vname,
                span: vspan,
                payload,
            });
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(EnumDef {
            vis_pub,
            name,
            name_span,
            variants,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_mod(&mut self, vis_pub: bool) -> Result<ModDef, CompileError> {
        let start = self.expect(TokenKind::Mod, "`mod`")?;
        let (name, name_span) = self.expect_ident()?;
        if matches!(self.peek_kind(), TokenKind::Semi) {
            self.bump();
            let (items, path) = self.load_mod_file(&name, name_span)?;
            Ok(ModDef {
                vis_pub,
                name,
                name_span,
                items,
                span: Span::new(start.start as usize, name_span.end as usize),
                file: Some(path),
            })
        } else {
            self.expect(TokenKind::LBrace, "`{` after module name")?;
            let items = self.parse_items_until_rbrace()?;
            let end = self.expect(TokenKind::RBrace, "`}`")?;
            Ok(ModDef {
                vis_pub,
                name,
                name_span,
                items,
                span: Span::new(start.start as usize, end.end as usize),
                file: None,
            })
        }
    }

    fn load_mod_file(
        &mut self,
        name: &str,
        span: Span,
    ) -> Result<(Vec<Item>, PathBuf), CompileError> {
        let Some(dir) = self.dir.clone() else {
            return Err(self.error(
                span,
                format!(
                    "cannot load `mod {name};` without a source directory; use `mod {name} {{ ... }}` or compile from a file path"
                ),
            ));
        };
        let path = dir.join(format!("{name}.sting"));
        if self.loading.iter().any(|p| p == &path) {
            return Err(self.error(
                span,
                format!("module cycle while loading `{}`", path.display()),
            ));
        }
        let src = std::fs::read_to_string(&path).map_err(|e| {
            self.error(
                span,
                format!("cannot read module file `{}`: {e}", path.display()),
            )
        })?;
        let tokens = lex::tokenize(&src).map_err(|e| lex::retarget(e, &path.display().to_string(), &src))?;
        let file = path.display().to_string();
        self.loaded_mods.push(path.clone());
        let mut loading = self.loading.clone();
        loading.push(path.clone());
        let mut child = Parser {
            file: &file,
            src: &src,
            tokens: &tokens,
            pos: 0,
            dir: Some(dir),
            loading,
            loaded_mods: Vec::new(),
        };
        let items = child.parse_items_until_eof()?;
        self.loaded_mods.extend(child.loaded_mods);
        Ok((items, path))
    }

    fn parse_type(&mut self) -> Result<TypeRef, CompileError> {
        self.reject_unsupported()?;
        let start = self.peek().span;
        if matches!(self.peek_kind(), TokenKind::Ampersand) {
            self.bump();
            let mutable = if matches!(self.peek_kind(), TokenKind::Mut) {
                self.bump();
                true
            } else {
                false
            };
            let inner = self.parse_type()?;
            return Ok(TypeRef {
                span: Span::new(start.start as usize, inner.span.end as usize),
                kind: TypeKind::Ref {
                    inner: Box::new(inner.kind),
                    mutable,
                },
                resolved: None,
            });
        }
        if matches!(self.peek_kind(), TokenKind::LBracket) {
            self.bump();
            let elem = self.parse_type()?;
            if matches!(self.peek_kind(), TokenKind::Semi) {
                self.bump();
                let len_tok = self.bump().clone();
                let len = match len_tok.kind {
                    TokenKind::Int(n) if n > 0 => n,
                    TokenKind::Int(_) => {
                        return Err(self.error(len_tok.span, "array length must be a positive i32"));
                    }
                    _ => {
                        return Err(self.error(
                            len_tok.span,
                            format!(
                                "expected array length, found {}",
                                len_tok.kind.describe()
                            ),
                        ));
                    }
                };
                let end = self.expect(TokenKind::RBracket, "`]`")?;
                return Ok(TypeRef {
                    kind: TypeKind::Array {
                        elem: Box::new(elem.kind),
                        len,
                    },
                    span: Span::new(start.start as usize, end.end as usize),
                    resolved: None,
                });
            }
            let end = self.expect(TokenKind::RBracket, "`]` after slice element type")?;
            return Ok(TypeRef {
                kind: TypeKind::Slice {
                    elem: Box::new(elem.kind),
                },
                span: Span::new(start.start as usize, end.end as usize),
                resolved: None,
            });
        }

        if matches!(self.peek_kind(), TokenKind::SelfValue) {
            let span = self.bump().span;
            return Ok(TypeRef {
                kind: TypeKind::SelfType,
                span,
                resolved: None,
            });
        }
        let path = self.parse_path()?;
        if matches!(self.peek_kind(), TokenKind::Lt) {
            let (args, gspan) = self.parse_generic_args()?;
            let span = Span::new(path.span.start as usize, gspan.end as usize);
            return Ok(TypeRef {
                kind: TypeKind::App {
                    path,
                    args: args.into_iter().map(|a| a.kind).collect(),
                },
                span,
                resolved: None,
            });
        }
        let span = path.span;
        let kind = if path.segments.len() == 1 && path.segments[0] == "i32" {
            TypeKind::I32
        } else if path.segments.len() == 1 && path.segments[0] == "str" {
            TypeKind::Str
        } else {
            TypeKind::Named(path)
        };
        Ok(TypeRef {
            kind,
            span,
            resolved: None,
        })
    }

    fn parse_path(&mut self) -> Result<AstPath, CompileError> {
        let (first, start) = self.expect_ident()?;
        let mut segments = vec![first];
        let mut end = start;
        while matches!(self.peek_kind(), TokenKind::ColonColon) {
            if matches!(self.lookahead(1), TokenKind::Lt) {
                break;
            }
            self.bump();
            let (seg, span) = self.expect_ident()?;
            end = span;
            segments.push(seg);
        }
        Ok(AstPath {
            segments,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_opt_type_params(&mut self) -> Result<Vec<String>, CompileError> {
        let (params, bounds) = self.parse_opt_fn_type_params()?;
        if bounds.iter().any(|b| b.is_some()) {
            return Err(self.error(
                self.peek().span,
                "trait bounds are only allowed on function type parameters",
            ));
        }
        Ok(params)
    }

    fn parse_opt_fn_type_params(&mut self) -> Result<(Vec<String>, Vec<Option<String>>), CompileError> {
        if !matches!(self.peek_kind(), TokenKind::Lt) {
            return Ok((Vec::new(), Vec::new()));
        }
        self.bump();
        let mut params = Vec::new();
        let mut bounds = Vec::new();
        if matches!(self.peek_kind(), TokenKind::Gt) {
            return Err(self.error(self.peek().span, "expected type parameter name"));
        }
        loop {
            let (name, span) = self.expect_ident()?;
            if params.iter().any(|p| p == &name) {
                return Err(self.error(span, format!("duplicate type parameter `{name}`")));
            }
            let bound = if matches!(self.peek_kind(), TokenKind::Colon) {
                self.bump();
                let (trait_name, _) = self.expect_ident()?;
                Some(trait_name)
            } else {
                None
            };
            params.push(name);
            bounds.push(bound);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                if matches!(self.peek_kind(), TokenKind::Gt) {
                    break;
                }
                continue;
            }
            break;
        }
        self.expect(TokenKind::Gt, "`>` after type parameters")?;
        Ok((params, bounds))
    }

    fn parse_generic_args(&mut self) -> Result<(Vec<TypeRef>, Span), CompileError> {
        let start = self.expect(TokenKind::Lt, "`<`")?;
        let mut args = Vec::new();
        if matches!(self.peek_kind(), TokenKind::Gt) {
            return Err(self.error(self.peek().span, "expected type argument"));
        }
        loop {
            args.push(self.parse_type()?);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                if matches!(self.peek_kind(), TokenKind::Gt) {
                    break;
                }
                continue;
            }
            break;
        }
        let end = self.expect(TokenKind::Gt, "`>` after type arguments")?;
        Ok((args, Span::new(start.start as usize, end.end as usize)))
    }

    fn parse_opt_turbofish(&mut self) -> Result<Vec<TypeRef>, CompileError> {
        if matches!(self.peek_kind(), TokenKind::ColonColon)
            && matches!(self.lookahead(1), TokenKind::Lt)
        {
            self.bump();
            let (args, _) = self.parse_generic_args()?;
            return Ok(args);
        }
        Ok(Vec::new())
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
                if self.looks_like_place_assign() {
                    self.parse_assign()
                } else {
                    self.parse_expr_stmt()
                }
            }
            TokenKind::Int(_)
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Ampersand
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::Match => self.parse_expr_stmt(),
            _ => Err(self.error(
                self.peek().span,
                format!("expected statement, found {}", self.peek_kind().describe()),
            )),
        }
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
        let (name, name_span) = self.expect_ident()?;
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

    fn looks_like_place_assign(&self) -> bool {
        if !matches!(self.peek_kind(), TokenKind::Ident(_)) {
            return false;
        }
        let mut i = 1;
        loop {
            match self.lookahead(i) {
                TokenKind::Eq => return true,
                TokenKind::Dot => {
                    i += 1;
                    match self.lookahead(i) {
                        TokenKind::Ident(_) => i += 1,
                        _ => return false,
                    }
                }
                _ => return false,
            }
        }
    }

    fn parse_assign(&mut self) -> Result<Stmt, CompileError> {
        let target = self.parse_postfix()?;
        let start = target.span.start as usize;
        self.expect(TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        let end = self.expect_semi("after assignment")?;
        Ok(Stmt::Assign {
            target,
            value,
            span: Span::new(start, end.end as usize),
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
        // A trailing match expression used as a statement still needs `;`.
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
                TokenKind::EqEq => crate::ast::BinOp::Eq,
                TokenKind::Ne => crate::ast::BinOp::Ne,
                TokenKind::Lt => crate::ast::BinOp::Lt,
                TokenKind::Le => crate::ast::BinOp::Le,
                TokenKind::Gt => crate::ast::BinOp::Gt,
                TokenKind::Ge => crate::ast::BinOp::Ge,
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
                TokenKind::Plus => crate::ast::BinOp::Add,
                TokenKind::Minus => crate::ast::BinOp::Sub,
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
                TokenKind::Star => crate::ast::BinOp::Mul,
                TokenKind::Slash => crate::ast::BinOp::Div,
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
            return Ok(Expr::new(ExprKind::UnaryNeg(Box::new(expr)), span));
        }
        if matches!(self.peek_kind(), TokenKind::Ampersand) {
            let start = self.bump().span;
            let mutable = if matches!(self.peek_kind(), TokenKind::Mut) {
                self.bump();
                true
            } else {
                false
            };
            let expr = self.parse_unary()?;
            let span = Span::new(start.start as usize, expr.span.end as usize);
            return Ok(Expr::new(
                ExprKind::Borrow {
                    inner: Box::new(expr),
                    mutable,
                },
                span,
            ));
        }
        if matches!(self.peek_kind(), TokenKind::Star) {
            let start = self.bump().span;
            let expr = self.parse_unary()?;
            let span = Span::new(start.start as usize, expr.span.end as usize);
            return Ok(Expr::new(ExprKind::Deref { inner: Box::new(expr) }, span));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, CompileError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::Dot => {
                    self.bump();
                    let (field, field_span) = self.expect_ident()?;
                    if matches!(self.peek_kind(), TokenKind::LParen) {
                        self.bump();
                        let mut args = Vec::new();
                        if !matches!(self.peek_kind(), TokenKind::RParen) {
                            loop {
                                args.push(self.parse_expr()?);
                                if matches!(self.peek_kind(), TokenKind::Comma) {
                                    self.bump();
                                    if matches!(self.peek_kind(), TokenKind::RParen) {
                                        break;
                                    }
                                    continue;
                                }
                                break;
                            }
                        }
                        let end = self.expect(TokenKind::RParen, "`)` after method arguments")?;
                        if !args.is_empty() {
                            return Err(self.error(
                                args[0].span,
                                "this compiler slice allows only `self` as a method argument",
                            ));
                        }
                        let span = Span::new(expr.span.start as usize, end.end as usize);
                        expr = Expr::new(
                            ExprKind::MethodCall {
                                base: Box::new(expr),
                                method: field,
                                method_span: field_span,
                                args,
                                callee: None,
                                param_tys: None,
                            },
                            span,
                        );
                    } else {
                        let span = Span::new(expr.span.start as usize, field_span.end as usize);
                        expr = Expr::new(
                            ExprKind::Field {
                                base: Box::new(expr),
                                field,
                                field_span,
                            },
                            span,
                        );
                    }
                }
                TokenKind::LBracket => {
                    self.bump();
                    let index = self.parse_expr()?;
                    let end = self.expect(TokenKind::RBracket, "`]`")?;
                    let span = Span::new(expr.span.start as usize, end.end as usize);
                    expr = Expr::new(
                        ExprKind::Index {
                            base: Box::new(expr),
                            index: Box::new(index),
                        },
                        span,
                    );
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn looks_like_struct_lit(&self) -> bool {
        // `{` ident `:`
        matches!(self.peek_kind(), TokenKind::LBrace)
            && matches!(self.lookahead(1), TokenKind::Ident(_))
            && matches!(self.lookahead(2), TokenKind::Colon)
    }

    fn parse_primary(&mut self) -> Result<Expr, CompileError> {
        self.reject_unsupported()?;
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Int(n) => {
                self.bump();
                Ok(Expr::new(ExprKind::Int(*n), tok.span))
            }
            TokenKind::SelfValue => {
                self.bump();
                Ok(Expr::new(ExprKind::Name("self".into()), tok.span))
            }
            TokenKind::Comptime => {
                self.bump();
                self.expect(TokenKind::LParen, "`(` after `comptime`")?;
                let inner = self.parse_expr()?;
                let end = self.expect(TokenKind::RParen, "`)` after comptime expression")?;
                Ok(Expr::new(
                    ExprKind::Comptime {
                        inner: Box::new(inner),
                    },
                    Span::new(tok.span.start as usize, end.end as usize),
                ))
            }
            TokenKind::Spawn => {
                self.bump();
                let path = self.parse_path()?;
                self.expect(TokenKind::LParen, "`(` after function name in `spawn`")?;
                if !matches!(self.peek_kind(), TokenKind::RParen) {
                    return Err(self.error(
                        self.peek().span,
                        "spawn requires a function with no arguments",
                    ));
                }
                let end = self.expect(TokenKind::RParen, "`)` after `spawn`")?;
                Ok(Expr::new(
                    ExprKind::Spawn {
                        path,
                        qual: None,
                        extern_c: false,
                    },
                    Span::new(tok.span.start as usize, end.end as usize),
                ))
            }
            TokenKind::Match => self.parse_match_expr(),
            TokenKind::LBracket => self.parse_array_lit(),
            TokenKind::Ident(_) => {
                let path = self.parse_path()?;
                let type_args = self.parse_opt_turbofish()?;
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    let mut args = Vec::new();
                    if !matches!(self.peek_kind(), TokenKind::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if matches!(self.peek_kind(), TokenKind::Comma) {
                                self.bump();
                                if matches!(self.peek_kind(), TokenKind::RParen) {
                                    break;
                                }
                                continue;
                            }
                            break;
                        }
                    }
                    let end = self.expect(TokenKind::RParen, "`)` after arguments")?;
                    let span = Span::new(path.span.start as usize, end.end as usize);
                    Ok(Expr::new(
                        ExprKind::Call {
                            path,
                            args,
                            qual: None,
                            param_tys: None,
                            extern_c: false,
                            type_args,
                            inst_tys: None,
                        },
                        span,
                    ))
                } else if self.looks_like_struct_lit() {
                    self.parse_struct_lit(path, type_args)
                } else if !type_args.is_empty() {
                    Err(self.error(
                        path.span,
                        "turbofish type arguments are only allowed on calls and struct literals",
                    ))
                } else if path.segments.len() == 1 {
                    let span = path.span;
                    Ok(Expr::new(ExprKind::Name(path.segments[0].clone()), span))
                } else {
                    let span = path.span;
                    Ok(Expr::new(
                        ExprKind::Variant {
                            path,
                            discr: None,
                            args: Vec::new(),
                            fields: Vec::new(),
                        },
                        span,
                    ))
                }
            }
            TokenKind::LParen => {
                self.bump();
                let expr = self.parse_expr()?;
                self.expect(TokenKind::RParen, "`)`")?;
                Ok(expr)
            }
            TokenKind::Str(s) => {
                let s = s.clone();
                self.bump();
                Ok(Expr::new(ExprKind::Str(s), tok.span))
            }
            _ => Err(self.error(
                tok.span,
                format!("expected expression, found {}", tok.kind.describe()),
            )),
        }
    }

    fn parse_struct_lit(
        &mut self,
        path: AstPath,
        type_args: Vec<TypeRef>,
    ) -> Result<Expr, CompileError> {
        self.expect(TokenKind::LBrace, "`{`")?;
        let mut fields = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.reject_unsupported()?;
            let (name, name_span) = self.expect_ident()?;
            self.expect(TokenKind::Colon, "`:` after field name")?;
            let value = self.parse_expr()?;
            fields.push(FieldInit {
                name,
                name_span,
                value,
            });
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        let span = Span::new(path.span.start as usize, end.end as usize);
        Ok(Expr::new(
            ExprKind::StructLit {
                path,
                fields,
                qual: None,
                type_args,
                inst_tys: None,
            },
            span,
        ))
    }

    fn parse_array_lit(&mut self) -> Result<Expr, CompileError> {
        let start = self.bump().span;
        let mut elems = Vec::new();
        if !matches!(self.peek_kind(), TokenKind::RBracket) {
            loop {
                elems.push(self.parse_expr()?);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    if matches!(self.peek_kind(), TokenKind::RBracket) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        let end = self.expect(TokenKind::RBracket, "`]`")?;
        Ok(Expr::new(
            ExprKind::ArrayLit { elems },
            Span::new(start.start as usize, end.end as usize),
        ))
    }

    fn parse_match_expr(&mut self) -> Result<Expr, CompileError> {
        let start = self.bump().span;
        let scrutinee = self.parse_expr()?;
        self.expect(TokenKind::LBrace, "`{` after `match` operand")?;
        let mut arms = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            arms.push(self.parse_match_arm()?);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            }
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(Expr::new(
            ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            Span::new(start.start as usize, end.end as usize),
        ))
    }

    fn parse_match_arm(&mut self) -> Result<MatchArm, CompileError> {
        self.reject_unsupported()?;
        let pat = self.parse_pat()?;
        self.expect(TokenKind::FatArrow, "`=>`")?;
        let body = self.parse_expr()?;
        let span = Span::new(match &pat {
            Pat::Variant { path, .. } => path.span.start as usize,
            Pat::Wild { span } => span.start as usize,
        }, body.span.end as usize);
        Ok(MatchArm { pat, body, span })
    }

    fn parse_pat(&mut self) -> Result<Pat, CompileError> {
        self.reject_unsupported()?;
        if let TokenKind::Ident(s) = self.peek_kind() {
            if s == "_" {
                let span = self.bump().span;
                return Ok(Pat::Wild { span });
            }
        }
        let path = self.parse_path()?;
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            let mut binds = Vec::new();
            if !matches!(self.peek_kind(), TokenKind::RParen) {
                loop {
                    binds.push(self.parse_tuple_bind()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                        if matches!(self.peek_kind(), TokenKind::RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(TokenKind::RParen, "`)` after tuple pattern")?;
            if binds.is_empty() {
                return Err(self.error(
                    path.span,
                    "tuple pattern must bind at least one field",
                ));
            }
            return Ok(Pat::Variant {
                path,
                form: PatForm::Tuple,
                binds,
            });
        }
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            self.bump();
            let mut binds = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                binds.push(self.parse_struct_bind()?);
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::RBrace, "`}` after struct pattern")?;
            if binds.is_empty() {
                return Err(self.error(
                    path.span,
                    "struct pattern must bind at least one field",
                ));
            }
            return Ok(Pat::Variant {
                path,
                form: PatForm::Struct,
                binds,
            });
        }
        Ok(Pat::Variant {
            path,
            form: PatForm::Unit,
            binds: Vec::new(),
        })
    }

    fn parse_variant_payload(&mut self) -> Result<VariantPayload, CompileError> {
        if matches!(self.peek_kind(), TokenKind::LParen) {
            let start = self.bump().span;
            let mut types = Vec::new();
            if !matches!(self.peek_kind(), TokenKind::RParen) {
                loop {
                    types.push(self.parse_type()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                        if matches!(self.peek_kind(), TokenKind::RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(TokenKind::RParen, "`)` after tuple payload")?;
            if types.is_empty() {
                return Err(self.error(
                    start,
                    "tuple variant payload must have at least one field",
                ));
            }
            return Ok(VariantPayload::Tuple(types));
        }
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            let start = self.bump().span;
            let mut fields = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                self.reject_unsupported()?;
                let (fname, fspan) = self.expect_ident()?;
                self.expect(TokenKind::Colon, "`:` after payload field name")?;
                let ty = self.parse_type()?;
                fields.push(StructField {
                    name: fname,
                    name_span: fspan,
                    ty,
                });
                if matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::RBrace, "`}` after struct payload")?;
            if fields.is_empty() {
                return Err(self.error(
                    start,
                    "struct variant payload must have at least one field",
                ));
            }
            return Ok(VariantPayload::Struct(fields));
        }
        Ok(VariantPayload::Unit)
    }

    fn parse_tuple_bind(&mut self) -> Result<PatBind, CompileError> {
        let (name, span) = self.expect_pat_ident()?;
        Ok(PatBind {
            name,
            span,
            field: None,
        })
    }

    fn parse_struct_bind(&mut self) -> Result<PatBind, CompileError> {
        let (field, fspan) = self.expect_ident()?;
        if matches!(self.peek_kind(), TokenKind::Colon) {
            self.bump();
            let (name, span) = self.expect_pat_ident()?;
            Ok(PatBind {
                name,
                span,
                field: Some(field),
            })
        } else {
            Ok(PatBind {
                name: field.clone(),
                span: fspan,
                field: Some(field),
            })
        }
    }

    fn expect_pat_ident(&mut self) -> Result<(String, Span), CompileError> {
        match self.peek_kind() {
            TokenKind::Ident(_) => self.expect_ident(),
            _ => Err(self.error(
                self.peek().span,
                "expected identifier or `_` in pattern",
            )),
        }
    }
}

fn binary(left: Expr, op: crate::ast::BinOp, right: Expr) -> Expr {
    let span = Span::new(left.span.start as usize, right.span.end as usize);
    Expr::new(
        ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    )
}

fn span_of_stmt(stmt: &Stmt) -> Span {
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
        let f = p.first_fn().unwrap();
        assert_eq!(f.name, "main");
    }

    #[test]
    fn mul_binds_tighter_than_add() {
        let p = parse_src("fn main() -> i32 { return 2+3*4; }");
        match &p.first_fn().unwrap().body[0] {
            Stmt::Return { value, .. } => match &value.kind {
                ExprKind::Binary {
                    op: crate::ast::BinOp::Add,
                    right,
                    ..
                } => {
                    assert!(matches!(
                        right.kind,
                        ExprKind::Binary {
                            op: crate::ast::BinOp::Mul,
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

    #[test]
    fn parses_struct_and_field() {
        let p = parse_src(
            "struct Point { x: i32, y: i32 } fn main() -> i32 { let p: Point = Point { x: 7, y: 9 }; return p.x; }",
        );
        assert!(matches!(p.items[0], Item::Struct(_)));
    }

    #[test]
    fn parses_extern_c_declaration() {
        let p = parse_src("extern \"C\" fn putchar(c: i32) -> i32; fn main() -> i32 { return 0; }");
        match &p.items[0] {
            Item::Fn(f) => {
                assert!(f.extern_c);
                assert_eq!(f.name, "putchar");
                assert!(f.body.is_empty());
            }
            other => panic!("expected extern fn, got {other:?}"),
        }
    }

    #[test]
    fn rejects_extern_with_body() {
        let src = "extern \"C\" fn foo() -> i32 { return 1; } fn main() -> i32 { return 0; }";
        let tokens = lex::tokenize(src).unwrap();
        let err = parse("t.sting", src, &tokens).unwrap_err();
        assert!(err.message.contains("body") || err.message.contains("declaration"), "{}", err.message);
        assert!(err.render().contains(":1:"));
    }
}
