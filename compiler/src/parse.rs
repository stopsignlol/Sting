use std::path::{Path, PathBuf};

use crate::ast::{
    BinOp, ConstDef, EnumDef, EnumVariant, Expr, ExprKind, FieldInit, Function, ImplDef, Item,
    MatchArm, ModDef, Param, Pat, PatBind, PatForm, Path as AstPath, Program, Stmt, StructDef,
    StructField, TraitDef, TraitMethod, TypeKind, TypeRef, UseItem, VariantPayload,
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
        allow_struct_lit: true,
        aliases: Vec::new(),
        const_ints: Vec::new(),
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
    allow_struct_lit: bool,
    aliases: Vec<(String, TypeKind)>,
    const_ints: Vec<(String, i128)>,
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

    /// True when the current token and the next one are adjacent in the
    /// source (no whitespace or comment between them). Used to recognise
    /// `<<`/`>>` as two adjacent `<`/`>` tokens for shifts, while keeping
    /// `Option<Option<i32>>` generic closing brackets intact.
    fn adjacent(&self, n: usize) -> bool {
        match (self.tokens.get(self.pos + n - 1), self.tokens.get(self.pos + n)) {
            (Some(a), Some(b)) => a.span.end == b.span.start,
            _ => false,
        }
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
            self.parse_item_into(&mut items)?;
        }
        Ok(items)
    }

    fn parse_items_until_rbrace(&mut self) -> Result<Vec<Item>, CompileError> {
        let mut items = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.parse_item_into(&mut items)?;
        }
        Ok(items)
    }

    fn parse_item_into(&mut self, out: &mut Vec<Item>) -> Result<(), CompileError> {
        if matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "#") {
            let start = self.bump().span;
            self.expect(TokenKind::LBracket, "[")?;
            let (attr, span) = self.expect_ident()?;
            if attr != "repr" { return Err(self.error(span, "expected repr attribute")); }
            self.expect(TokenKind::LParen, "(")?;
            let (abi, span) = self.expect_ident()?;
            if abi != "C" { return Err(self.error(span, "only repr(C) is supported")); }
            let mut alignment = None;
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                let (key, span) = self.expect_ident()?;
                if key != "align" { return Err(self.error(span, "expected align(N)")); }
                self.expect(TokenKind::LParen, "(")?;
                let n = match self.peek_kind() {
                    TokenKind::Int(n @ (1 | 2 | 4 | 8 | 16)) => *n as u32,
                    _ => return Err(self.error(self.peek().span, "alignment must be 1, 2, 4, 8 or 16")),
                };
                self.bump();
                alignment = Some(n);
                self.expect(TokenKind::RParen, ")")?;
            }
            self.expect(TokenKind::RParen, ")")?;
            self.expect(TokenKind::RBracket, "]")?;
            let public = matches!(self.peek_kind(), TokenKind::Pub);
            if public { self.bump(); }
            let copy = matches!(self.peek_kind(), TokenKind::Ident(s) if s == "copy");
            if copy { self.bump(); }
            let mut def = self.parse_struct(public, copy)?;
            if !def.type_params.is_empty() || def.fields.is_empty() {
                return Err(self.error(def.span, "repr(C) requires a nonempty, non-generic struct"));
            }
            def.repr_c = true;
            def.alignment = alignment;
            def.span.start = start.start;
            out.push(Item::Struct(def));
            return Ok(());
        }
        if !matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "const" || s == "use" || s == "type") {
            self.reject_unsupported()?;
        }
        let vis_pub = if matches!(self.peek_kind(), TokenKind::Pub) {
            self.bump();
            true
        } else {
            false
        };
        if !matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "const" || s == "use" || s == "type") {
            self.reject_unsupported()?;
        }
        match self.peek_kind() {
            TokenKind::Unsupported(s) if s == "use" => {
                let import = self.parse_use()?;
                if import.path.segments.first().map(String::as_str) == Some("std") && import.path.segments.len() >= 2 {
                    self.standard_module(out, import.path.segments[1].clone(), import.path.span)?;
                }
                out.push(Item::Use(import));
            }
            TokenKind::Unsupported(s) if s == "type" => {
                let start = self.bump().span;
                if vis_pub { return Err(self.error(start, "public aliases are unsupported")); }
                let (name, span) = self.expect_ident()?;
                if self.aliases.iter().any(|(n,_)| n == &name) || matches!(name.as_str(), "i32"|"bool"|"str"|"String"|"f64"|"Buf") {
                    return Err(self.error(span, "duplicate or reserved alias"));
                }
                self.expect(TokenKind::Eq, "expected = in type alias")?;
                let ty = self.parse_type()?;
                self.expect(TokenKind::Semi, "expected ; after type alias")?;
                self.aliases.push((name,ty.kind));
            }
            TokenKind::Mod if matches!(self.lookahead(1), TokenKind::Ident(n) if n == "std")
                && matches!(self.lookahead(2), TokenKind::ColonColon) => {
                self.bump(); self.bump(); self.bump();
                let (name, span) = self.expect_ident()?;
                self.expect(TokenKind::Semi, "expected ; after std module")?;
                self.standard_module(out, name, span)?;
            }
            TokenKind::Unsupported(s) if s == "const" => {
                out.push(Item::Const(self.parse_const(vis_pub)?));
            }
            TokenKind::Fn => out.push(Item::Fn(self.parse_function(vis_pub, false)?)),
            TokenKind::Extern => out.push(Item::Fn(self.parse_extern_fn(vis_pub)?)),
            TokenKind::Struct => out.push(Item::Struct(self.parse_struct(vis_pub, false)?)),
            TokenKind::Ident(s) if s == "copy" && matches!(self.lookahead(1), TokenKind::Struct) => {
                self.bump();
                out.push(Item::Struct(self.parse_struct(vis_pub, true)?));
            }
            TokenKind::Ident(s) if s == "wire" && matches!(self.lookahead(1), TokenKind::Ident(_)) => {
                let (sdef, idef) = self.parse_wire(vis_pub)?;
                out.push(Item::Struct(sdef));
                out.push(Item::Impl(idef));
            }
            TokenKind::Enum => out.push(Item::Enum(self.parse_enum(vis_pub)?)),
            TokenKind::Mod => out.push(Item::Mod(self.parse_mod(vis_pub)?)),
            TokenKind::Trait => out.push(Item::Trait(self.parse_trait(vis_pub)?)),
            TokenKind::Impl => out.push(Item::Impl(self.parse_impl(vis_pub)?)),
            TokenKind::Str(_) => {
                return Err(self.error(
                    self.peek().span,
                    "string literals are not in this compiler slice (except `extern \"C\"`)",
                ));
            }
            TokenKind::Ident(name) => {
                return Err(self.error(
                    self.peek().span,
                    format!(
                        "expected item (`fn`, `struct`, `wire`, `enum`, `mod`, `extern`, `trait`, or `impl`), found identifier `{name}`"
                    ),
                ));
            }
            _ => {
                return Err(self.error(
                    self.peek().span,
                    format!(
                        "expected item (`fn`, `struct`, `wire`, `enum`, `mod`, `extern`, `trait`, or `impl`), found {}",
                        self.peek_kind().describe()
                    ),
                ));
            }
        }
        Ok(())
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
            if let Some(pos) = params.iter().position(|p| p.name == "self") {
                if pos != 0 {
                    return Err(self.error(
                        params[pos].span,
                        "`self` must be the first parameter of a method",
                    ));
                }
            }
            if !type_params.is_empty() {
                return Err(self.error(
                    name_span,
                    "generic impl methods are not in this compiler slice",
                ));
            }
        }
        let ret = if matches!(self.peek_kind(), TokenKind::Arrow) {
            self.bump();
            self.parse_type()?
        } else {
            TypeRef {
                kind: TypeKind::Unit,
                span: name_span,
                resolved: None,
            }
        };
        let (needs, needs_span, requires, ensures) = self.parse_contracts()?;
        self.expect(TokenKind::LBrace, "`{`")?;
        let (body, _) = self.parse_stmts_maybe_tail(true)?;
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
            needs,
            needs_span,
            requires,
            ensures,
            body,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_contracts(
        &mut self,
    ) -> Result<(Option<Vec<crate::ast::Capability>>, Option<Span>, Option<Expr>, Option<Expr>), CompileError> {
        let mut needs: Option<Vec<crate::ast::Capability>> = None;
        let mut needs_span: Option<Span> = None;
        let mut requires = None;
        let mut ensures = None;
        loop {
            match self.peek_kind() {
                TokenKind::Ident(s) if s == "needs" => {
                    if needs.is_some() {
                        return Err(self.error(
                            self.peek().span,
                            "only one `needs(...)` clause is allowed per function",
                        ));
                    }
                    self.bump();
                    let lp = self.expect(TokenKind::LParen, "`(` after `needs`")?;
                    let mut caps = Vec::new();
                    if !matches!(self.peek_kind(), TokenKind::RParen) {
                        loop {
                            let (cname, cspan) = self.expect_ident()?;
                            let Some(cap) = crate::ast::Capability::parse(&cname) else {
                                return Err(self.error(
                                    cspan,
                                    format!(
                                        "unknown capability `{cname}`; valid capabilities are: `io`, `fs`, `net`, `proc`, `concurrency`"
                                    ),
                                ));
                            };
                            if caps.contains(&cap) {
                                return Err(self.error(
                                    cspan,
                                    format!("duplicate capability `{cname}` in `needs(...)`"),
                                ));
                            }
                            caps.push(cap);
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
                    let rp = self.expect(TokenKind::RParen, "`)` after `needs(...)`")?;
                    needs = Some(caps);
                    needs_span = Some(Span::new(lp.end as usize, rp.start as usize));
                }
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
        Ok((needs, needs_span, requires, ensures))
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
        let mut methods = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            methods.push(self.parse_trait_method()?);
        }
        if methods.is_empty() {
            return Err(self.error(
                self.peek().span,
                "trait must declare at least one method",
            ));
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(TraitDef {
            vis_pub,
            name,
            name_span,
            methods,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_use(&mut self) -> Result<UseItem, CompileError> {
        let start = self.bump().span; // contextual `use`
        let mut segs: Vec<String> = Vec::new();
        let (first, fspan) = self.expect_ident()?;
        segs.push(first);
        let mut end_span = fspan;
        let mut names: Vec<(String, Option<String>, Span)> = Vec::new();
        while matches!(self.peek_kind(), TokenKind::ColonColon) {
            self.bump();
            if matches!(self.peek_kind(), TokenKind::LBrace) {
                self.bump();
                while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                    let (n, nspan) = self.expect_ident()?;
                    let alias = if matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "as") {
                        self.bump();
                        let (a, _aspan) = self.expect_ident()?;
                        Some(a)
                    } else {
                        None
                    };
                    names.push((n, alias, nspan));
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                end_span = self.expect(TokenKind::RBrace, "`}` in `use` group")?;
                if names.is_empty() {
                    return Err(self.error(end_span, "`use` group must import at least one name"));
                }
                break;
            }
            let (seg, sspan) = self.expect_ident()?;
            end_span = sspan;
            segs.push(seg);
        }
        if names.is_empty() {
            if segs.len() < 2 {
                return Err(self.error(
                    end_span,
                    "`use` requires a module-qualified path like `use mod::item;`",
                ));
            }
            let alias = if matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "as") {
                self.bump();
                let (a, aspan) = self.expect_ident()?;
                end_span = aspan;
                Some(a)
            } else {
                None
            };
            let last = segs.pop().unwrap();
            names.push((last, alias, end_span));
        }
        let semi = self.expect(TokenKind::Semi, "`;` after `use` declaration")?;
        Ok(UseItem {
            path: AstPath {
                segments: segs,
                span: Span::new(start.start as usize, end_span.end as usize),
            },
            names,
            span: Span::new(start.start as usize, semi.end as usize),
        })
    }

    fn parse_trait_method(&mut self) -> Result<TraitMethod, CompileError> {
        let start = self.expect(TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.expect_ident()?;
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
        self.expect(TokenKind::RParen, "`)` after trait method parameters")?;
        if params.is_empty() || params[0].name != "self" {
            return Err(self.error(
                name_span,
                "trait method must take `self`, `&self`, or `&mut self` as its first parameter",
            ));
        }
        let ret = if matches!(self.peek_kind(), TokenKind::Arrow) {
            self.bump();
            self.parse_type()?
        } else {
            TypeRef {
                kind: TypeKind::Unit,
                span: name_span,
                resolved: None,
            }
        };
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
            params,
            ret,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_impl(&mut self, vis_pub: bool) -> Result<ImplDef, CompileError> {
        let _ = vis_pub;
        let start = self.expect(TokenKind::Impl, "`impl`")?;
        // Trait impl: `impl Trait for Type { fn m(self) ... }`
        if matches!(self.peek_kind(), TokenKind::Ident(_))
            && matches!(self.lookahead(1), TokenKind::For)
        {
            let (trait_name, trait_span) = self.expect_ident()?;
            self.expect(TokenKind::For, "`for` after trait name")?;
            let for_ty = self.parse_type()?;
            self.expect(TokenKind::LBrace, "`{` after impl type")?;
            let mut methods = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                let m = self.parse_function(false, true)?;
                if m.params.is_empty() || m.params[0].name != "self" {
                    return Err(self.error(
                        m.name_span,
                        "trait impl method must take `self`, `&self`, or `&mut self` as its first parameter",
                    ));
                }
                methods.push(m);
            }
            if methods.is_empty() {
                return Err(self.error(self.peek().span, "impl must define at least one trait method"));
            }
            let end = self.expect(TokenKind::RBrace, "`}`")?;
            return Ok(ImplDef {
                trait_name,
                trait_span,
                for_ty,
                methods,
                span: Span::new(start.start as usize, end.end as usize),
            });
        }
        // M68: inherent impl: `impl Type { fn ...; fn ...; }`
        let for_ty = self.parse_type()?;
        self.expect(TokenKind::LBrace, "`{` after impl type")?;
        let mut methods = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            let m_pub = if matches!(self.peek_kind(), TokenKind::Pub) {
                self.bump();
                true
            } else {
                false
            };
            methods.push(self.parse_function(m_pub, true)?);
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(ImplDef {
            trait_name: String::new(),
            trait_span: for_ty.span,
            for_ty,
            methods,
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
        let ret = if matches!(self.peek_kind(), TokenKind::Arrow) {
            self.bump();
            self.parse_type()?
        } else {
            TypeRef {
                kind: TypeKind::Unit,
                span: name_span,
                resolved: None,
            }
        };
        if params.iter().any(|p| p.name == "self") {
            return Err(self.error(
                params.iter().find(|p| p.name == "self").unwrap().span,
                "`self` is not allowed on `extern \"C\"` functions",
            ));
        }
        if let Some(mp) = params.iter().find(|p| p.mutable) {
            return Err(self.error(
                mp.span,
                "`mut` parameters are not allowed on `extern \"C\"` functions",
            ));
        }
        if matches!(self.peek_kind(), TokenKind::Ident(s) if s == "needs") {
            return Err(self.error(
                self.peek().span,
                "`needs(...)` is not allowed on `extern \"C\"` declarations (they implicitly require `proc`)",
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
            needs: None,
            needs_span: None,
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
                mutable: false,
                ty: TypeRef {
                    kind: TypeKind::SelfType,
                    span,
                    resolved: None,
                },
                span,
            });
        }
        // M68: `&self` and `&mut self` method receivers.
        if matches!(self.peek_kind(), TokenKind::Ampersand) {
            if matches!(self.lookahead(1), TokenKind::SelfValue) {
                let start = self.bump().span;
                let end = self.bump().span;
                let span = Span::new(start.start as usize, end.end as usize);
                return Ok(Param {
                    name: "self".into(),
                    mutable: false,
                    ty: TypeRef {
                        kind: TypeKind::Ref {
                            inner: Box::new(TypeKind::SelfType),
                            mutable: false,
                        },
                        span,
                        resolved: None,
                    },
                    span,
                });
            }
            if matches!(self.lookahead(1), TokenKind::Mut)
                && matches!(self.lookahead(2), TokenKind::SelfValue)
            {
                let start = self.bump().span;
                self.bump();
                let end = self.bump().span;
                let span = Span::new(start.start as usize, end.end as usize);
                return Ok(Param {
                    name: "self".into(),
                    mutable: false,
                    ty: TypeRef {
                        kind: TypeKind::Ref {
                            inner: Box::new(TypeKind::SelfType),
                            mutable: true,
                        },
                        span,
                        resolved: None,
                    },
                    span,
                });
            }
        }
        let (mut_start, mutable) = if matches!(self.peek_kind(), TokenKind::Mut) {
            (Some(self.bump().span), true)
        } else {
            (None, false)
        };
        if mutable && matches!(self.peek_kind(), TokenKind::SelfValue) {
            return Err(self.error(
                self.peek().span,
                "`mut self` is not supported; use `&mut self` or bind `let mut` inside the method",
            ));
        }
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokenKind::Colon, "`:` after parameter name")?;
        let ty = self.parse_type()?;
        let start_pos = mut_start.unwrap_or(name_span).start as usize;
        Ok(Param {
            span: Span::new(start_pos, ty.span.end as usize),
            name,
            mutable,
            ty,
        })
    }

    fn parse_struct(&mut self, vis_pub: bool, is_copy: bool) -> Result<StructDef, CompileError> {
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
            repr_c: false,
            alignment: None,
            vis_pub,
            is_copy,
            name,
            name_span,
            type_params,
            fields,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn lookup_const_int(&self, name: &str) -> Option<i128> {
        self.const_ints
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| *v)
    }

    fn parse_const(&mut self, vis_pub: bool) -> Result<ConstDef, CompileError> {
        let start = self.bump().span; // contextual `const`
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokenKind::Colon, "`:` after constant name")?;
        let ty = self.parse_type()?;
        self.expect(TokenKind::Eq, "`=` after constant type")?;
        let value = self.parse_expr()?;
        let end = self.expect(TokenKind::Semi, "`;` after constant value")?;
        if let Some(v) = try_fold_const_int(&value, &self.const_ints) {
            self.const_ints.push((name.clone(), v));
        }
        Ok(ConstDef {
            vis_pub,
            name,
            name_span,
            ty,
            value,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_wire_lit(&mut self, wty: WireTy) -> Result<(i128, Span), CompileError> {
        let neg = if matches!(self.peek_kind(), TokenKind::Minus) {
            let mspan = self.bump().span;
            if !wty.is_signed() {
                return Err(self.error(
                    mspan,
                    format!("negative literal is not valid for unsigned wire type `{}`", wty.as_str()),
                ));
            }
            true
        } else {
            false
        };
        let tok = self.bump().clone();
        let val = match tok.kind {
            TokenKind::Int(mag) => {
                if neg {
                    if mag > 2_147_483_648 {
                        return Err(self.error(
                            tok.span,
                            format!("literal out of range for wire type `{}`", wty.as_str()),
                        ));
                    }
                    -(mag as i128)
                } else {
                    mag as i128
                }
            }
            TokenKind::Ident(ref cname) if !neg => self.lookup_const_int(cname).ok_or_else(|| {
                self.error(
                    tok.span,
                    format!("unknown integer constant `{cname}` in wire constraint"),
                )
            })?,
            _ => {
                return Err(self.error(
                    tok.span,
                    format!("expected integer literal in wire constraint, found {}", tok.kind.describe()),
                ));
            }
        };
        if !wty.lit_in_range(val) {
            return Err(self.error(
                tok.span,
                format!("literal `{val}` out of range for wire type `{}`", wty.as_str()),
            ));
        }
        Ok((val, tok.span))
    }

    fn parse_wire(&mut self, vis_pub: bool) -> Result<(StructDef, ImplDef), CompileError> {
        let start = self.bump().span; // contextual `wire`
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokenKind::LBrace, "`{`")?;

        struct WireField {
            name: String,
            span: Span,
            wty: WireTy,
            magic: Option<(i128, Span)>,
            where_chk: Option<(BinOp, i128, Span)>,
        }

        let mut fields: Vec<WireField> = Vec::new();
        let mut total_size: usize = 0;

        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.reject_unsupported()?;
            let (fname, fspan) = self.expect_ident()?;
            if fname == "self" {
                return Err(self.error(fspan, "`self` is not a valid wire field name"));
            }
            if fields.iter().any(|f| f.name == fname) {
                return Err(self.error(fspan, format!("duplicate wire field `{fname}`")));
            }
            self.expect(TokenKind::Colon, "`:` after wire field name")?;
            let (wty_name, wty_span) = self.expect_ident()?;
            let wty = WireTy::from_name(&wty_name).ok_or_else(|| {
                self.error(
                    wty_span,
                    format!(
                        "unknown wire type `{wty_name}` (expected `u8`, `u16le`, `u16be`, `u32le`, `u32be`, `i32le`, `i32be`, `u64le`, or `u64be`)"
                    ),
                )
            })?;
            total_size = total_size
                .checked_add(wty.size())
                .filter(|&n| n <= i32::MAX as usize)
                .ok_or_else(|| self.error(fspan, "wire layout size exceeds i32::MAX bytes"))?;

            let magic = if matches!(self.peek_kind(), TokenKind::Eq) {
                self.bump();
                Some(self.parse_wire_lit(wty)?)
            } else {
                None
            };

            let where_chk = if matches!(
                self.peek_kind(),
                TokenKind::Unsupported(s) | TokenKind::Ident(s) if s == "where"
            ) {
                self.bump();
                let op_tok = self.bump().clone();
                let fail_op = match op_tok.kind {
                    TokenKind::Ge => BinOp::Lt,
                    TokenKind::Gt => BinOp::Le,
                    TokenKind::Le => BinOp::Gt,
                    TokenKind::Lt => BinOp::Ge,
                    TokenKind::Ne => BinOp::Eq,
                    _ => {
                        return Err(self.error(
                            op_tok.span,
                            format!(
                                "expected comparison operator (`>=`, `>`, `<=`, `<`, `!=`) in `where` clause, found {}",
                                op_tok.kind.describe()
                            ),
                        ));
                    }
                };
                let (wval, wspan) = self.parse_wire_lit(wty)?;
                Some((fail_op, wval, wspan))
            } else {
                None
            };

            fields.push(WireField {
                name: fname,
                span: fspan,
                wty,
                magic,
                where_chk,
            });
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        if fields.is_empty() {
            return Err(self.error(
                Span::new(start.start as usize, end.end as usize),
                "wire layout must declare at least one field",
            ));
        }

        let item_span = Span::new(start.start as usize, end.end as usize);
        let mk_ty = |kind: TypeKind, sp: Span| TypeRef {
            kind,
            span: sp,
            resolved: None,
        };
        let mk_path = |segs: &[&str], sp: Span| AstPath {
            segments: segs.iter().map(|s| (*s).to_string()).collect(),
            span: sp,
        };
        let mk_call = |segs: &[&str], args: Vec<Expr>, sp: Span| {
            Expr::new(
                ExprKind::Call {
                    path: mk_path(segs, sp),
                    args,
                    qual: None,
                    param_tys: None,
                    extern_c: false,
                    type_args: Vec::new(),
                    inst_tys: None,
                },
                sp,
            )
        };
        let mk_lit = |val: i128, sp: Span| {
            if val == i32::MIN as i128 {
                Expr::new(
                    ExprKind::Binary {
                        op: BinOp::Sub,
                        left: Box::new(Expr::new(
                            ExprKind::UnaryNeg(Box::new(Expr::new(ExprKind::Int(2_147_483_647), sp))),
                            sp,
                        )),
                        right: Box::new(Expr::new(ExprKind::Int(1), sp)),
                    },
                    sp,
                )
            } else if val < 0 {
                Expr::new(
                    ExprKind::UnaryNeg(Box::new(Expr::new(ExprKind::Int(-val), sp))),
                    sp,
                )
            } else {
                Expr::new(ExprKind::Int(val), sp)
            }
        };
        let mk_method = |base: Expr, method: &str, args: Vec<Expr>, sp: Span| {
            Expr::new(
                ExprKind::MethodCall {
                    base: Box::new(base),
                    method: method.into(),
                    method_span: sp,
                    args,
                    callee: None,
                    param_tys: None,
                },
                sp,
            )
        };
        let mk_bin = |op: BinOp, left: Expr, right: Expr, sp: Span| {
            Expr::new(
                ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                sp,
            )
        };
        let mk_cast = |expr: Expr, kind: TypeKind, sp: Span| {
            Expr::new(
                ExprKind::Cast {
                    expr: Box::new(expr),
                    ty: mk_ty(kind, sp),
                },
                sp,
            )
        };
        let mk_err = |code: i128, sp: Span| Stmt::Return {
            value: mk_call(&["Result", "Err"], vec![Expr::new(ExprKind::Int(code), sp)], sp),
            span: sp,
        };
        let mk_name = |n: &str, sp: Span| Expr::new(ExprKind::Name(n.into()), sp);
        let name_ty = || TypeKind::Named(mk_path(&[&name], name_span));

        let struct_fields: Vec<StructField> = fields
            .iter()
            .map(|f| StructField {
                name: f.name.clone(),
                name_span: f.span,
                ty: mk_ty(f.wty.field_type_kind(), f.span),
            })
            .collect();
        let struct_def = StructDef {
            repr_c: false,
            alignment: None,
            vis_pub,
            is_copy: true,
            name: name.clone(),
            name_span,
            type_params: Vec::new(),
            fields: struct_fields,
            span: item_span,
        };

        // 1. `pub fn wire_size() -> i32 { return TOTAL; }`
        let wire_size_fn = Function {
            vis_pub: true,
            extern_c: false,
            name: "wire_size".into(),
            name_span,
            type_params: Vec::new(),
            bounds: Vec::new(),
            params: Vec::new(),
            ret: mk_ty(TypeKind::I32, name_span),
            needs: Some(Vec::new()),
            needs_span: None,
            requires: None,
            ensures: None,
            body: vec![Stmt::Return {
                value: Expr::new(ExprKind::Int(total_size as i128), name_span),
                span: name_span,
            }],
            span: item_span,
        };

        // 2. `pub fn decode(b: Buf, off: i32) -> Result<Name, i32>`
        let mut dec_body: Vec<Stmt> = Vec::new();
        let bounds_cond = mk_bin(
            BinOp::Or,
            mk_bin(
                BinOp::Or,
                mk_bin(
                    BinOp::Lt,
                    mk_name("off", name_span),
                    Expr::new(ExprKind::Int(0), name_span),
                    name_span,
                ),
                mk_bin(
                    BinOp::Lt,
                    mk_method(mk_name("b", name_span), "len", Vec::new(), name_span),
                    mk_name("off", name_span),
                    name_span,
                ),
                name_span,
            ),
            mk_bin(
                BinOp::Lt,
                mk_bin(
                    BinOp::Sub,
                    mk_method(mk_name("b", name_span), "len", Vec::new(), name_span),
                    mk_name("off", name_span),
                    name_span,
                ),
                Expr::new(ExprKind::Int(total_size as i128), name_span),
                name_span,
            ),
            name_span,
        );
        dec_body.push(Stmt::If {
            cond: bounds_cond,
            then_body: vec![mk_err(1, name_span)],
            else_body: None,
            span: name_span,
        });

        let mut cur_off: usize = 0;
        let mut init_fields: Vec<FieldInit> = Vec::with_capacity(fields.len());
        for (idx, f) in fields.iter().enumerate() {
            let local = format!("_wf_{idx}");
            let sp = f.span;
            let unsigned_ty = f.wty.unsigned_type_kind();
            let shifts = f.wty.shifts();
            if shifts.len() == 1 {
                let idx_expr = if cur_off == 0 {
                    mk_name("off", sp)
                } else {
                    mk_bin(
                        BinOp::Add,
                        mk_name("off", sp),
                        Expr::new(ExprKind::Int(cur_off as i128), sp),
                        sp,
                    )
                };
                let bget = mk_method(mk_name("b", sp), "get", vec![idx_expr], sp);
                let val_expr = mk_cast(bget, unsigned_ty, sp);
                dec_body.push(Stmt::Let {
                    mutable: false,
                    name: local.clone(),
                    name_span: sp,
                    ty: mk_ty(f.wty.field_type_kind(), sp),
                    value: val_expr,
                    span: sp,
                });
            } else {
                let acc_name = format!("_wf_acc_{idx}");
                dec_body.push(Stmt::Let {
                    mutable: true,
                    name: acc_name.clone(),
                    name_span: sp,
                    ty: mk_ty(unsigned_ty.clone(), sp),
                    value: Expr::new(ExprKind::Int(0), sp),
                    span: sp,
                });
                for (j, &shift) in shifts.iter().enumerate() {
                    let byte_off = cur_off + j;
                    let idx_expr = if byte_off == 0 {
                        mk_name("off", sp)
                    } else {
                        mk_bin(
                            BinOp::Add,
                            mk_name("off", sp),
                            Expr::new(ExprKind::Int(byte_off as i128), sp),
                            sp,
                        )
                    };
                    let bname = format!("_wb_{idx}_{j}");
                    let bget = mk_method(mk_name("b", sp), "get", vec![idx_expr], sp);
                    dec_body.push(Stmt::Let {
                        mutable: false,
                        name: bname.clone(),
                        name_span: sp,
                        ty: mk_ty(unsigned_ty.clone(), sp),
                        value: mk_cast(bget, unsigned_ty.clone(), sp),
                        span: sp,
                    });
                    let term = if shift == 0 {
                        mk_name(&bname, sp)
                    } else {
                        mk_bin(
                            BinOp::Shl,
                            mk_name(&bname, sp),
                            Expr::new(ExprKind::Int(shift as i128), sp),
                            sp,
                        )
                    };
                    dec_body.push(Stmt::Assign {
                        target: mk_name(&acc_name, sp),
                        op: None,
                        value: mk_bin(BinOp::BitOr, mk_name(&acc_name, sp), term, sp),
                        span: sp,
                    });
                }
                let val_expr = if f.wty.is_signed() {
                    mk_cast(mk_name(&acc_name, sp), TypeKind::I32, sp)
                } else {
                    mk_name(&acc_name, sp)
                };
                dec_body.push(Stmt::Let {
                    mutable: false,
                    name: local.clone(),
                    name_span: sp,
                    ty: mk_ty(f.wty.field_type_kind(), sp),
                    value: val_expr,
                    span: sp,
                });
            }
            if let Some((mval, mspan)) = f.magic {
                dec_body.push(Stmt::If {
                    cond: mk_bin(BinOp::Ne, mk_name(&local, sp), mk_lit(mval, mspan), mspan),
                    then_body: vec![mk_err(2, mspan)],
                    else_body: None,
                    span: mspan,
                });
            }
            if let Some((fail_op, wval, wspan)) = f.where_chk {
                dec_body.push(Stmt::If {
                    cond: mk_bin(fail_op, mk_name(&local, sp), mk_lit(wval, wspan), wspan),
                    then_body: vec![mk_err(3, wspan)],
                    else_body: None,
                    span: wspan,
                });
            }
            init_fields.push(FieldInit {
                name: f.name.clone(),
                name_span: sp,
                value: mk_name(&local, sp),
                field_ty: None,
            });
            cur_off += f.wty.size();
        }
        dec_body.push(Stmt::Return {
            value: mk_call(
                &["Result", "Ok"],
                vec![Expr::new(
                    ExprKind::StructLit {
                        path: mk_path(&[&name], name_span),
                        fields: init_fields,
                        qual: None,
                        type_args: Vec::new(),
                        inst_tys: None,
                    },
                    name_span,
                )],
                name_span,
            ),
            span: name_span,
        });
        let decode_fn = Function {
            vis_pub: true,
            extern_c: false,
            name: "decode".into(),
            name_span,
            type_params: Vec::new(),
            bounds: Vec::new(),
            params: vec![
                Param {
                    name: "b".into(),
                    mutable: false,
                    ty: mk_ty(TypeKind::Buf, name_span),
                    span: name_span,
                },
                Param {
                    name: "off".into(),
                    mutable: false,
                    ty: mk_ty(TypeKind::I32, name_span),
                    span: name_span,
                },
            ],
            ret: mk_ty(
                TypeKind::App {
                    path: mk_path(&["Result"], name_span),
                    args: vec![name_ty(), TypeKind::I32],
                },
                name_span,
            ),
            needs: Some(Vec::new()),
            needs_span: None,
            requires: None,
            ensures: None,
            body: dec_body,
            span: item_span,
        };

        // 3. `pub fn encode(&self, b: Buf) -> Result<(), i32>`
        let mut enc_body: Vec<Stmt> = Vec::new();
        for (idx, f) in fields.iter().enumerate() {
            let sp = f.span;
            let local = format!("_wv_{idx}");
            let unsigned_ty = f.wty.unsigned_type_kind();
            let field_acc = Expr::new(
                ExprKind::Field {
                    base: Box::new(mk_name("self", sp)),
                    field: f.name.clone(),
                    field_span: sp,
                },
                sp,
            );
            let init_val = if f.wty.is_signed() {
                mk_cast(field_acc, TypeKind::U32, sp)
            } else {
                field_acc
            };
            enc_body.push(Stmt::Let {
                mutable: false,
                name: local.clone(),
                name_span: sp,
                ty: mk_ty(unsigned_ty, sp),
                value: init_val,
                span: sp,
            });
            for &shift in f.wty.shifts() {
                let shifted = if shift == 0 {
                    mk_name(&local, sp)
                } else {
                    mk_bin(
                        BinOp::Shr,
                        mk_name(&local, sp),
                        Expr::new(ExprKind::Int(shift as i128), sp),
                        sp,
                    )
                };
                let masked = mk_bin(BinOp::BitAnd, shifted, Expr::new(ExprKind::Int(255), sp), sp);
                let byte_i32 = mk_cast(masked, TypeKind::I32, sp);
                let eb_name = format!("_eb_{idx}_{shift}");
                enc_body.push(Stmt::Let {
                    mutable: false,
                    name: eb_name.clone(),
                    name_span: sp,
                    ty: mk_ty(TypeKind::I32, sp),
                    value: byte_i32,
                    span: sp,
                });
                enc_body.push(Stmt::If {
                    cond: mk_bin(
                        BinOp::Ne,
                        mk_method(mk_name("b", sp), "push", vec![mk_name(&eb_name, sp)], sp),
                        Expr::new(ExprKind::Int(0), sp),
                        sp,
                    ),
                    then_body: vec![mk_err(1, sp)],
                    else_body: None,
                    span: sp,
                });
            }
        }
        enc_body.push(Stmt::Return {
            value: mk_call(
                &["Result", "Ok"],
                vec![Expr::new(ExprKind::Unit, name_span)],
                name_span,
            ),
            span: name_span,
        });
        let encode_fn = Function {
            vis_pub: true,
            extern_c: false,
            name: "encode".into(),
            name_span,
            type_params: Vec::new(),
            bounds: Vec::new(),
            params: vec![
                Param {
                    name: "self".into(),
                    mutable: false,
                    ty: mk_ty(
                        TypeKind::Ref {
                            inner: Box::new(TypeKind::SelfType),
                            mutable: false,
                        },
                        name_span,
                    ),
                    span: name_span,
                },
                Param {
                    name: "b".into(),
                    mutable: false,
                    ty: mk_ty(TypeKind::Buf, name_span),
                    span: name_span,
                },
            ],
            ret: mk_ty(
                TypeKind::App {
                    path: mk_path(&["Result"], name_span),
                    args: vec![TypeKind::Unit, TypeKind::I32],
                },
                name_span,
            ),
            needs: Some(Vec::new()),
            needs_span: None,
            requires: None,
            ensures: None,
            body: enc_body,
            span: item_span,
        };

        let impl_def = ImplDef {
            trait_name: String::new(),
            trait_span: name_span,
            for_ty: mk_ty(name_ty(), name_span),
            methods: vec![wire_size_fn, decode_fn, encode_fn],
            span: item_span,
        };
        Ok((struct_def, impl_def))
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

    fn standard_module(&mut self, out: &mut Vec<Item>, name: String, span: Span) -> Result<(), CompileError> {
        let dir = crate::load::standard_dir(&name).map_err(|e| self.error(span,e))?;
        let std = out.iter_mut().find(|item| matches!(item, Item::Mod(m) if m.name == "std"));
        let module = if let Some(Item::Mod(m)) = std {
            m
        } else {
            out.push(Item::Mod(ModDef { vis_pub: false, name: "std".into(), name_span: span,
                items: Vec::new(), span, file: None }));
            let Some(Item::Mod(m)) = out.last_mut() else { unreachable!() };
            m
        };
        if module.items.iter().any(|item| matches!(item, Item::Mod(m) if m.name == name)) { return Ok(()); }
        let saved = self.dir.replace(dir);
        let result = self.load_mod_file(&name, span);
        self.dir = saved;
        let (items,path) = result?;
        module.items.push(Item::Mod(ModDef { vis_pub:true, name, name_span:span, items, span, file:Some(path) }));
        Ok(())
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
            let mark = self.aliases.len();
            let items = self.parse_items_until_rbrace()?;
            self.aliases.truncate(mark);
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
        let tokens = lex::tokenize_u64(&src).map_err(|e| lex::retarget(e, &path.display().to_string(), &src))?;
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
            allow_struct_lit: true,
            aliases: Vec::new(),
        const_ints: Vec::new(),
        };
        let items = child.parse_items_until_eof()?;
        self.loaded_mods.extend(child.loaded_mods);
        Ok((items, path))
    }

    fn parse_type(&mut self) -> Result<TypeRef, CompileError> {
        // `i64`, `u64` and `u32` stay in the lexer's `Unsupported` word list
        // so the token stream remains in lockstep with the self-hosted M39
        // lexer oracle, but in type position they are first-class primitive
        // types (M55/M57/M58).
        if let TokenKind::Unsupported(s) = self.peek_kind() {
            if s == "i64" || s == "u64" || s == "u32" {
                let kind = match s.as_str() {
                    "u64" => TypeKind::U64,
                    "u32" => TypeKind::U32,
                    _ => TypeKind::I64,
                };
                let span = self.bump().span;
                return Ok(TypeRef {
                    kind,
                    span,
                    resolved: None,
                });
            }
        }
        if matches!(self.peek_kind(), TokenKind::Fn) {
            let start = self.bump().span;
            self.expect(TokenKind::LParen, "`(` after `fn` in function type")?;
            let mut params = Vec::new();
            if !matches!(self.peek_kind(), TokenKind::RParen) {
                loop {
                    params.push(self.parse_type()?.kind);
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
            let rp = self.expect(TokenKind::RParen, "`)` after function type parameters")?;
            let (ret, end) = if matches!(self.peek_kind(), TokenKind::Arrow) {
                self.bump();
                let r = self.parse_type()?;
                let e = r.span.end as usize;
                (Box::new(r.kind), e)
            } else {
                (Box::new(TypeKind::Unit), rp.end as usize)
            };
            return Ok(TypeRef {
                kind: TypeKind::Fn { params, ret },
                span: Span::new(start.start as usize, end),
                resolved: None,
            });
        }
        if matches!(self.peek_kind(), TokenKind::LParen) {
            if matches!(self.lookahead(1), TokenKind::RParen) {
                let start = self.bump().span;
                let end = self.bump().span;
                return Ok(TypeRef {
                    kind: TypeKind::Unit,
                    span: Span::new(start.start as usize, end.end as usize),
                    resolved: None,
                });
            }
            let start = self.bump().span;
            let first = self.parse_type()?;
            if matches!(self.peek_kind(), TokenKind::Comma) {
                let mut elems = vec![first.kind];
                while matches!(self.peek_kind(), TokenKind::Comma) {
                    self.bump();
                    if matches!(self.peek_kind(), TokenKind::RParen) {
                        break;
                    }
                    elems.push(self.parse_type()?.kind);
                }
                let end = self.expect(TokenKind::RParen, "`)` after tuple type")?;
                if elems.len() < 2 || elems.len() > 8 {
                    return Err(self.error(
                        Span::new(start.start as usize, end.end as usize),
                        format!("tuples must have between 2 and 8 elements, found {}", elems.len()),
                    ));
                }
                return Ok(TypeRef {
                    kind: TypeKind::Tuple(elems),
                    span: Span::new(start.start as usize, end.end as usize),
                    resolved: None,
                });
            }
            let end = self.expect(TokenKind::RParen, "`)`")?;
            return Ok(TypeRef {
                kind: first.kind,
                span: Span::new(start.start as usize, end.end as usize),
                resolved: None,
            });
        }
        if !matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "Self") {
            self.reject_unsupported()?;
        }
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
                    TokenKind::Int(n) if n > 0 && n <= i32::MAX as u64 => n as i32,
                    TokenKind::Int(_) => {
                        return Err(self.error(len_tok.span, "array length must be a positive i32"));
                    }
                    TokenKind::Ident(ref cname) => {
                        let v = self.lookup_const_int(cname).ok_or_else(|| {
                            self.error(
                                len_tok.span,
                                format!("unknown integer constant `{cname}` in array length"),
                            )
                        })?;
                        if v > 0 && v <= i32::MAX as i128 {
                            v as i32
                        } else {
                            return Err(self.error(len_tok.span, "array length must be a positive i32"));
                        }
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

        if matches!(self.peek_kind(), TokenKind::Bool) {
            let span = self.bump().span;
            return Ok(TypeRef {
                kind: TypeKind::Bool,
                span,
                resolved: None,
            });
        }
        if matches!(self.peek_kind(), TokenKind::SelfValue)
            || matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "Self")
        {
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
        if path.segments.len() == 1 {
            if let Some((_, kind)) = self.aliases.iter().find(|(n,_)| n == &path.segments[0]) {
                return Ok(TypeRef {kind:kind.clone(), span, resolved:None});
            }
        }
        let kind = if path.segments.len() == 1 && path.segments[0] == "i32" {
            TypeKind::I32
        } else if path.segments.len() == 1 && path.segments[0] == "i64" {
            TypeKind::I64
        } else if path.segments.len() == 1 && path.segments[0] == "f64" {
            TypeKind::F64
        } else if path.segments.len() == 1 && path.segments[0] == "str" {
            TypeKind::Str
        } else if path.segments.len() == 1 && path.segments[0] == "Buf" {
            TypeKind::Buf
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
        let (stmts, _) = self.parse_stmts_maybe_tail(false)?;
        Ok(stmts)
    }

    fn parse_stmts_maybe_tail(
        &mut self,
        allow_tail: bool,
    ) -> Result<(Vec<Stmt>, Option<Span>), CompileError> {
        let mut stmts = Vec::new();
        let mut pending_tail: Option<Span> = None;
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            if let Some(tail_span) = pending_tail {
                return Err(self.error(
                    tail_span,
                    "expected `;` after expression (tail expression must be the last item in a block)",
                ));
            }
            if allow_tail && matches!(self.peek_kind(), TokenKind::If) {
                let (stmt, tail) = self.parse_if_maybe_tail(true)?;
                stmts.push(stmt);
                pending_tail = tail;
            } else if allow_tail && self.starts_expr_stmt_candidate() {
                let (stmt, tail) = self.parse_expr_stmt_maybe_tail(true)?;
                stmts.push(stmt);
                pending_tail = tail;
            } else {
                stmts.push(self.parse_stmt()?);
            }
        }
        Ok((stmts, pending_tail))
    }

    fn starts_expr_stmt_candidate(&self) -> bool {
        match self.peek_kind() {
            TokenKind::Ident(s) if s == "defer" && matches!(self.lookahead(1), TokenKind::LBrace) => false,
            TokenKind::Ident(_) | TokenKind::SelfValue => !self.looks_like_place_assign(),
            TokenKind::Unsupported(s) if s == "Self" || s == "unsafe" => true,
            TokenKind::Star => !self.looks_like_place_assign(),
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Str(_)
            | TokenKind::Minus
            | TokenKind::Ampersand
            | TokenKind::Bang
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::Match
            | TokenKind::Pipe
            | TokenKind::PipePipe => true,
            _ => false,
        }
    }

    fn parse_stmt(&mut self) -> Result<Stmt, CompileError> {
        if matches!(self.peek_kind(), TokenKind::Unsupported(k) if k == "loop") {
            let start = self.bump().span;
            self.expect(TokenKind::LBrace, "expected loop body")?;
            let body = self.parse_stmts_until_rbrace()?;
            let end = self.expect(TokenKind::RBrace, "expected end of loop")?;
            return Ok(Stmt::While {cond:Expr::new(ExprKind::Bool(true),start), body,
                span:Span::new(start.start as usize,end.end as usize)});
        }
        if !matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "Self" || s == "unsafe") {
            self.reject_unsupported()?;
        }
        match self.peek_kind() {
            TokenKind::Let => self.parse_let(),
            TokenKind::Return => self.parse_return(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Ident(s) if s == "defer" && matches!(self.lookahead(1), TokenKind::LBrace) => {
                let start = self.bump().span;
                self.expect(TokenKind::LBrace, "`{` after `defer`")?;
                let body = self.parse_stmts_until_rbrace()?;
                let end = self.expect(TokenKind::RBrace, "`}` after `defer` body")?;
                Ok(Stmt::Defer {
                    body,
                    span: Span::new(start.start as usize, end.end as usize),
                })
            }
            TokenKind::Break => {
                let start = self.bump().span;
                let end = self.expect_semi("after `break`")?;
                Ok(Stmt::Break(Span::new(start.start as usize, end.end as usize)))
            }
            TokenKind::Continue => {
                let start = self.bump().span;
                let end = self.expect_semi("after `continue`")?;
                Ok(Stmt::Continue(Span::new(start.start as usize, end.end as usize)))
            }
            TokenKind::Ident(_) | TokenKind::SelfValue => {
                if self.looks_like_place_assign() {
                    self.parse_assign()
                } else {
                    self.parse_expr_stmt()
                }
            }
            TokenKind::Unsupported(s) if s == "Self" || s == "unsafe" => self.parse_expr_stmt(),
            TokenKind::Star => {
                if self.looks_like_place_assign() {
                    self.parse_assign()
                } else {
                    self.parse_expr_stmt()
                }
            }
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Minus
            | TokenKind::Ampersand
            | TokenKind::Bang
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
        let is_let_else_pat = match self.peek_kind() {
            TokenKind::Int(_) | TokenKind::Minus => true,
            TokenKind::Ident(_) => matches!(
                self.lookahead(1),
                TokenKind::ColonColon | TokenKind::LParen | TokenKind::LBrace
            ),
            _ => false,
        };
        if is_let_else_pat {
            let pat = self.parse_pat()?;
            self.expect(TokenKind::Eq, "`=` after `let ... else` pattern")?;
            let scrutinee = self.parse_expr_no_struct()?;
            self.expect(TokenKind::Else, "`else` after `let` pattern")?;
            return self.finish_let_else(start, mutable, pat, None, scrutinee);
        }
        if !mutable && matches!(self.peek_kind(), TokenKind::LParen) {
            self.bump();
            let mut bindings = Vec::new();
            if !matches!(self.peek_kind(), TokenKind::RParen) {
                loop {
                    let bm = if matches!(self.peek_kind(), TokenKind::Mut) {
                        self.bump();
                        true
                    } else {
                        false
                    };
                    let (bn, bspan) = self.expect_ident()?;
                    if bm && bn == "_" {
                        return Err(self.error(bspan, "`mut _` is not allowed in tuple destructuring"));
                    }
                    bindings.push((bm, bn, bspan));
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
            let rp = self.expect(TokenKind::RParen, "`)` after tuple pattern")?;
            if bindings.len() < 2 || bindings.len() > 8 {
                return Err(self.error(
                    Span::new(start.start as usize, rp.end as usize),
                    format!("tuple destructuring must have between 2 and 8 bindings, found {}", bindings.len()),
                ));
            }
            let ty = if matches!(self.peek_kind(), TokenKind::Colon) {
                self.bump();
                self.parse_type()?
            } else {
                TypeRef {
                    kind: TypeKind::Infer,
                    span: rp,
                    resolved: None,
                }
            };
            self.expect(TokenKind::Eq, "`=`")?;
            let value = self.parse_expr()?;
            let end = self.expect_semi("after `let`")?;
            return Ok(Stmt::LetTuple {
                bindings,
                ty,
                value,
                span: Span::new(start.start as usize, end.end as usize),
            });
        }
        let (name, name_span) = self.expect_ident()?;
        let ty = if matches!(self.peek_kind(), TokenKind::Colon) {
            self.bump();
            self.parse_type()?
        } else {
            TypeRef {
                kind: TypeKind::Infer,
                span: name_span,
                resolved: None,
            }
        };
        self.expect(TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        if !mutable && matches!(self.peek_kind(), TokenKind::Else) {
            self.bump();
            let pat = if name == "_" {
                Pat::Wild { span: name_span }
            } else {
                Pat::Variant {
                    path: crate::ast::Path {
                        segments: vec![name],
                        span: name_span,
                    },
                    form: PatForm::Unit,
                    binds: Vec::new(),
                }
            };
            return self.finish_let_else(start, false, pat, None, value);
        }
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

    fn finish_let_else(
        &mut self,
        start: Span,
        mutable: bool,
        pat: Pat,
        ty_opt: Option<TypeRef>,
        scrutinee: Expr,
    ) -> Result<Stmt, CompileError> {
        let estart = self.expect(TokenKind::LBrace, "`{` after `else` in `let ... else`")?;
        let else_stmts = self.parse_stmts_until_rbrace()?;
        let eend = self.expect(TokenKind::RBrace, "`}` after `let ... else` block")?;
        let else_span = Span::new(estart.start as usize, eend.end as usize);
        if !ast_stmts_always_diverge(&else_stmts) {
            return Err(self.error(
                else_span,
                "`let ... else` block must diverge (use `return`, `break`, or `continue`)",
            ));
        }
        let end = if matches!(self.peek_kind(), TokenKind::Semi) {
            self.bump().span
        } else {
            return Err(self.error(
                self.peek().span,
                "expected `;` after `let ... else` block",
            ));
        };
        let full_span = Span::new(start.start as usize, end.end as usize);
        let else_arm = MatchArm {
            pat: Pat::Wild { span: else_span },
            guard: None,
            body: Expr::new(
                ExprKind::Block {
                    stmts: else_stmts,
                    tail: None,
                },
                else_span,
            ),
            span: else_span,
        };
        let real_binds: Vec<crate::ast::PatBind> = match &pat {
            Pat::Variant { binds, .. } => binds.iter().filter(|b| b.name != "_").cloned().collect(),
            Pat::Wild { .. } | Pat::Literal { .. } | Pat::Int { .. } | Pat::Or(_) => Vec::new(),
        };
        if real_binds.len() > 1 {
            return Err(self.error(
                full_span,
                "`let ... else` currently supports at most one named binding in the pattern",
            ));
        }
        if let Some(bind) = real_binds.into_iter().next() {
            let bspan = bind.span;
            let bname = bind.name;
            let ok_arm = MatchArm {
                pat,
                guard: None,
                body: Expr::new(ExprKind::Name(bname.clone()), bspan),
                span: bspan,
            };
            let match_expr = Expr::new(
                ExprKind::Match {
                    scrutinee: Box::new(scrutinee),
                    arms: vec![ok_arm, else_arm],
                },
                full_span,
            );
            Ok(Stmt::Let {
                mutable,
                name: bname,
                name_span: bspan,
                ty: ty_opt.unwrap_or(TypeRef {
                    kind: TypeKind::Infer,
                    span: bspan,
                    resolved: None,
                }),
                value: match_expr,
                span: full_span,
            })
        } else {
            let ok_arm = MatchArm {
                pat,
                guard: None,
                body: Expr::new(ExprKind::Unit, start),
                span: start,
            };
            Ok(Stmt::Expr {
                expr: Expr::new(
                    ExprKind::Match {
                        scrutinee: Box::new(scrutinee),
                        arms: vec![ok_arm, else_arm],
                    },
                    full_span,
                ),
                span: full_span,
            })
        }
    }

    /// Recognize a compound assignment operator at offset `i` from `self.pos`.
    /// Returns `(bin_op, token_count)`. All multi-token sequences must be
    /// adjacent in source (no whitespace or comment between them).
    fn compound_assign_at(&self, i: usize) -> Option<(crate::ast::BinOp, usize)> {
        use crate::ast::BinOp;
        let is_adj = |a: usize, b: usize| match (self.tokens.get(self.pos + a), self.tokens.get(self.pos + b)) {
            (Some(x), Some(y)) => x.span.end == y.span.start,
            _ => false,
        };
        if !is_adj(i, i + 1) {
            return None;
        }
        let op = match (self.lookahead(i), self.lookahead(i + 1)) {
            (TokenKind::Plus, TokenKind::Eq) => (BinOp::Add, 2),
            (TokenKind::Minus, TokenKind::Eq) => (BinOp::Sub, 2),
            (TokenKind::Star, TokenKind::Eq) => (BinOp::Mul, 2),
            (TokenKind::Slash, TokenKind::Eq) => (BinOp::Div, 2),
            (TokenKind::Percent, TokenKind::Eq) => (BinOp::Rem, 2),
            (TokenKind::Ampersand, TokenKind::Eq) => (BinOp::BitAnd, 2),
            (TokenKind::Pipe, TokenKind::Eq) => (BinOp::BitOr, 2),
            (TokenKind::Caret, TokenKind::Eq) => (BinOp::BitXor, 2),
            (TokenKind::Lt, TokenKind::Le) => (BinOp::Shl, 2),
            (TokenKind::Gt, TokenKind::Ge) => (BinOp::Shr, 2),
            _ => return None,
        };
        Some(op)
    }

    fn looks_like_place_assign(&self) -> bool {
        let mut i = 0;
        while matches!(self.lookahead(i), TokenKind::Star) {
            i += 1;
        }
        if !matches!(self.lookahead(i), TokenKind::Ident(_) | TokenKind::SelfValue) {
            return false;
        }
        i += 1;
        loop {
            match self.lookahead(i) {
                TokenKind::Eq => return true,
                _ if self.compound_assign_at(i).is_some() => return true,
                TokenKind::Dot => {
                    i += 1;
                    match self.lookahead(i) {
                        TokenKind::Ident(_) => i += 1,
                        _ => return false,
                    }
                }
                TokenKind::LBracket => {
                    // Skip a balanced `[index]` suffix; nested brackets are
                    // allowed (for example `a[b[i]] = v;`).
                    let mut depth = 0usize;
                    loop {
                        match self.lookahead(i) {
                            TokenKind::LBracket => {
                                depth += 1;
                                i += 1;
                            }
                            TokenKind::RBracket => {
                                depth -= 1;
                                i += 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            TokenKind::Eof => return false,
                            _ => i += 1,
                        }
                    }
                }
                TokenKind::LParen => {
                    // Skip balanced `(...)` call suffixes for `*f(&mut p) = v;` / `*p.m() = v;`.
                    let mut depth = 0usize;
                    loop {
                        match self.lookahead(i) {
                            TokenKind::LParen => {
                                depth += 1;
                                i += 1;
                            }
                            TokenKind::RParen => {
                                depth -= 1;
                                i += 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            TokenKind::Eof => return false,
                            _ => i += 1,
                        }
                    }
                }
                _ => return false,
            }
        }
    }

    fn parse_assign(&mut self) -> Result<Stmt, CompileError> {
        let target = self.parse_unary()?;
        let start = target.span.start as usize;
        let op = if let Some((bin_op, n)) = self.compound_assign_at(0) {
            for _ in 0..n {
                self.bump();
            }
            Some(bin_op)
        } else {
            self.expect(TokenKind::Eq, "`=`")?;
            None
        };
        let value = self.parse_expr()?;
        let end = self.expect_semi("after assignment")?;
        Ok(Stmt::Assign {
            target,
            op,
            value,
            span: Span::new(start, end.end as usize),
        })
    }

    fn parse_return(&mut self) -> Result<Stmt, CompileError> {
        let start = self.bump().span;
        if matches!(self.peek_kind(), TokenKind::Semi) {
            let end = self.bump().span;
            let span = Span::new(start.start as usize, end.end as usize);
            return Ok(Stmt::Return {
                value: Expr::new(ExprKind::Unit, start),
                span,
            });
        }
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
        let (stmt, _) = self.parse_if_maybe_tail(false)?;
        Ok(stmt)
    }

    fn parse_expr_no_struct(&mut self) -> Result<Expr, CompileError> {
        let prev = self.allow_struct_lit;
        self.allow_struct_lit = false;
        let res = self.parse_expr();
        self.allow_struct_lit = prev;
        res
    }

    fn parse_if_maybe_tail(
        &mut self,
        allow_tail: bool,
    ) -> Result<(Stmt, Option<Span>), CompileError> {
        if matches!(self.lookahead(1), TokenKind::Let) {
            return self.parse_if_let_maybe_tail(allow_tail);
        }
        let start = self.bump().span;
        let cond = self.parse_expr_no_struct()?;
        self.expect(TokenKind::LBrace, "`{` after `if` condition")?;
        let (then_body, then_tail) = self.parse_stmts_maybe_tail(allow_tail)?;
        let mut end = self.expect(TokenKind::RBrace, "`}`")?;
        let mut else_tail = None;
        let else_body = if matches!(self.peek_kind(), TokenKind::Else) {
            self.bump();
            if matches!(self.peek_kind(), TokenKind::If) {
                let (nested, nt) = self.parse_if_maybe_tail(allow_tail)?;
                end = span_of_stmt(&nested);
                else_tail = nt;
                Some(vec![nested])
            } else {
                self.expect(TokenKind::LBrace, "`{` after `else`")?;
                let (body, bt) = self.parse_stmts_maybe_tail(allow_tail)?;
                end = self.expect(TokenKind::RBrace, "`}`")?;
                else_tail = bt;
                Some(body)
            }
        } else {
            None
        };
        let tail = match (then_tail, else_tail) {
            (Some(t), Some(_)) => Some(t),
            (Some(t), None) => {
                if else_body.is_none() {
                    return Err(self.error(
                        t,
                        "tail expression in `if` requires an `else` branch (or add `;`)",
                    ));
                }
                // `then` has a tail expression while `else` ends with explicit
                // `return`/statement; still valid as a tail `if`.
                Some(t)
            }
            (None, Some(t)) => Some(t),
            (None, None) => None,
        };
        Ok((
            Stmt::If {
                cond,
                then_body,
                else_body,
                span: Span::new(start.start as usize, end.end as usize),
            },
            tail,
        ))
    }

    fn parse_if_let_maybe_tail(
        &mut self,
        allow_tail: bool,
    ) -> Result<(Stmt, Option<Span>), CompileError> {
        let (match_expr, tail) = self.parse_if_let_match(allow_tail, false)?;
        let span = match_expr.span;
        if tail.is_some() {
            Ok((Stmt::Return { value: match_expr, span }, tail))
        } else {
            Ok((Stmt::Expr { expr: match_expr, span }, None))
        }
    }

    fn parse_if_let_match(
        &mut self,
        allow_tail: bool,
        require_else: bool,
    ) -> Result<(Expr, Option<Span>), CompileError> {
        let start = self.bump().span; // `if`
        self.expect(TokenKind::Let, "`let` after `if`")?;
        let pat = self.parse_pat()?;
        self.expect(TokenKind::Eq, "`=` after `if let` pattern")?;
        let scrutinee = self.parse_expr_no_struct()?;
        let tstart = self.expect(TokenKind::LBrace, "`{` after `if let` scrutinee")?;
        let (then_stmts, then_tail) = self.parse_stmts_maybe_tail(allow_tail)?;
        let tend = self.expect(TokenKind::RBrace, "`}`")?;
        let then_span = Span::new(tstart.start as usize, tend.end as usize);
        let then_expr = stmts_to_block_expr(then_stmts, then_tail, then_span);
        let (else_expr, else_tail, has_else) = if matches!(self.peek_kind(), TokenKind::Else) {
            let else_kw = self.bump().span;
            if matches!(self.peek_kind(), TokenKind::If) {
                let (nested, nt) = self.parse_if_chain_as_expr(allow_tail, require_else)?;
                (nested, nt, true)
            } else {
                let estart = self.expect(TokenKind::LBrace, "`{` after `else`")?;
                let (estmts, etail) = self.parse_stmts_maybe_tail(allow_tail)?;
                let eend = self.expect(TokenKind::RBrace, "`}`")?;
                let espan = Span::new(estart.start as usize, eend.end as usize);
                let _ = else_kw;
                (stmts_to_block_expr(estmts, etail, espan), etail, true)
            }
        } else {
            if require_else {
                return Err(self.error(
                    self.peek().span,
                    "`if let` expression requires an `else` branch",
                ));
            }
            (Expr::new(ExprKind::Unit, tend), None, false)
        };
        let tail = match (then_tail, else_tail) {
            (Some(t), Some(_)) => Some(t),
            (Some(t), None) => {
                if !has_else {
                    return Err(self.error(
                        t,
                        "tail expression in `if let` requires an `else` branch (or add `;`)",
                    ));
                }
                Some(t)
            }
            (None, Some(t)) => Some(t),
            (None, None) => None,
        };
        let full_span = Span::new(start.start as usize, else_expr.span.end as usize);
        let pat_span = pat_span_of(&pat);
        let match_expr = Expr::new(
            ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms: vec![
                    MatchArm {
                        pat,
                        guard: None,
                        body: then_expr,
                        span: Span::new(pat_span.start as usize, tend.end as usize),
                    },
                    MatchArm {
                        pat: Pat::Wild { span: else_expr.span },
                        guard: None,
                        span: else_expr.span,
                        body: else_expr,
                    },
                ],
            },
            full_span,
        );
        Ok((match_expr, tail))
    }

    fn parse_if_chain_as_expr(
        &mut self,
        allow_tail: bool,
        require_else: bool,
    ) -> Result<(Expr, Option<Span>), CompileError> {
        if matches!(self.lookahead(1), TokenKind::Let) {
            return self.parse_if_let_match(allow_tail, require_else);
        }
        let start = self.bump().span; // `if`
        let cond = self.parse_expr_no_struct()?;
        let tstart = self.expect(TokenKind::LBrace, "`{` after `if` condition")?;
        let (then_stmts, then_tail) = self.parse_stmts_maybe_tail(allow_tail)?;
        let tend = self.expect(TokenKind::RBrace, "`}`")?;
        let then_span = Span::new(tstart.start as usize, tend.end as usize);
        let then_expr = stmts_to_block_expr(then_stmts, then_tail, then_span);
        let (else_expr, else_tail, has_else) = if matches!(self.peek_kind(), TokenKind::Else) {
            self.bump();
            if matches!(self.peek_kind(), TokenKind::If) {
                let (nested, nt) = self.parse_if_chain_as_expr(allow_tail, require_else)?;
                (nested, nt, true)
            } else {
                let estart = self.expect(TokenKind::LBrace, "`{` after `else`")?;
                let (estmts, etail) = self.parse_stmts_maybe_tail(allow_tail)?;
                let eend = self.expect(TokenKind::RBrace, "`}`")?;
                let espan = Span::new(estart.start as usize, eend.end as usize);
                (stmts_to_block_expr(estmts, etail, espan), etail, true)
            }
        } else {
            if require_else {
                return Err(self.error(
                    self.peek().span,
                    "`if let` expression requires an `else` branch",
                ));
            }
            (Expr::new(ExprKind::Unit, tend), None, false)
        };
        let tail = match (then_tail, else_tail) {
            (Some(t), Some(_)) => Some(t),
            (Some(t), None) => {
                if !has_else {
                    return Err(self.error(
                        t,
                        "tail expression in `if` requires an `else` branch (or add `;`)",
                    ));
                }
                Some(t)
            }
            (None, Some(t)) => Some(t),
            (None, None) => None,
        };
        let full_span = Span::new(start.start as usize, else_expr.span.end as usize);
        Ok((
            Expr::new(
                ExprKind::If {
                    cond: Box::new(cond),
                    then_expr: Box::new(then_expr),
                    else_expr: Box::new(else_expr),
                },
                full_span,
            ),
            tail,
        ))
    }

    fn parse_while(&mut self) -> Result<Stmt, CompileError> {
        if matches!(self.lookahead(1), TokenKind::Let) {
            return self.parse_while_let();
        }
        let start = self.bump().span;
        let cond = self.parse_expr_no_struct()?;
        self.expect(TokenKind::LBrace, "`{` after `while` condition")?;
        let body = self.parse_stmts_until_rbrace()?;
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(Stmt::While {
            cond,
            body,
            span: Span::new(start.start as usize, end.end as usize),
        })
    }

    fn parse_while_let(&mut self) -> Result<Stmt, CompileError> {
        let start = self.bump().span; // `while`
        self.expect(TokenKind::Let, "`let` after `while`")?;
        let pat = self.parse_pat()?;
        self.expect(TokenKind::Eq, "`=` after `while let` pattern")?;
        let scrutinee = self.parse_expr_no_struct()?;
        let bstart = self.expect(TokenKind::LBrace, "`{` after `while let` scrutinee")?;
        let body = self.parse_stmts_until_rbrace()?;
        let end = self.expect(TokenKind::RBrace, "`}`")?;
        let bspan = Span::new(bstart.start as usize, end.end as usize);
        let pat_span = pat_span_of(&pat);
        let full_span = Span::new(start.start as usize, end.end as usize);
        let match_expr = Expr::new(
            ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms: vec![
                    MatchArm {
                        pat,
                        guard: None,
                        body: Expr::new(
                            ExprKind::Block {
                                stmts: body,
                                tail: None,
                            },
                            bspan,
                        ),
                        span: Span::new(pat_span.start as usize, end.end as usize),
                    },
                    MatchArm {
                        pat: Pat::Wild { span: end },
                        guard: None,
                        body: Expr::new(
                            ExprKind::Block {
                                stmts: vec![Stmt::Break(end)],
                                tail: None,
                            },
                            end,
                        ),
                        span: end,
                    },
                ],
            },
            full_span,
        );
        Ok(Stmt::While {
            cond: Expr::new(ExprKind::Bool(true), start),
            body: vec![Stmt::Expr {
                expr: match_expr,
                span: full_span,
            }],
            span: full_span,
        })
    }

    /// `for i in START..END { body }` or `for i in START..=END { body }`.
    /// `..=` is `DotDot` immediately followed by an adjacent `=` token.
    fn parse_for(&mut self) -> Result<Stmt, CompileError> {
        let start_tok = self.bump().span;
        if matches!(self.peek_kind(), TokenKind::Mut) {
            return Err(self.error(
                self.peek().span,
                "the `for` loop variable is immutable; remove `mut`",
            ));
        }
        let (name, name_span) = self.expect_ident()?;
        if !matches!(self.peek_kind(), TokenKind::In) {
            return Err(self.error(
                self.peek().span,
                format!(
                    "expected `in` after `for` loop variable, found {}",
                    self.peek_kind().describe()
                ),
            ));
        }
        self.bump();
        let prev = self.allow_struct_lit;
        self.allow_struct_lit = false;
        let start = self.parse_or();
        self.allow_struct_lit = prev;
        let start = start?;
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            self.bump();
            let body = self.parse_stmts_until_rbrace()?;
            let end_brace = self.expect(TokenKind::RBrace, "`}`")?;
            return Ok(Stmt::ForEach {
                name,
                name_span,
                iter: start,
                body,
                by_ref: false,
                span: Span::new(start_tok.start as usize, end_brace.end as usize),
            });
        }
        if !matches!(self.peek_kind(), TokenKind::DotDot) {
            return Err(self.error(
                self.peek().span,
                format!(
                    "expected `..`, `..=`, or `{{` in `for` loop, found {}",
                    self.peek_kind().describe()
                ),
            ));
        }
        self.bump();
        let inclusive = matches!(self.peek_kind(), TokenKind::Eq) && self.adjacent(0);
        if inclusive {
            self.bump();
        }
        let prev = self.allow_struct_lit;
        self.allow_struct_lit = false;
        let end = self.parse_or();
        self.allow_struct_lit = prev;
        let end = end?;
        self.expect(TokenKind::LBrace, "`{` after `for` range")?;
        let body = self.parse_stmts_until_rbrace()?;
        let end_brace = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(Stmt::For {
            name,
            name_span,
            start,
            end,
            inclusive,
            body,
            span: Span::new(start_tok.start as usize, end_brace.end as usize),
        })
    }

    fn parse_expr_stmt(&mut self) -> Result<Stmt, CompileError> {
        let (stmt, _) = self.parse_expr_stmt_maybe_tail(false)?;
        Ok(stmt)
    }

    fn parse_expr_stmt_maybe_tail(
        &mut self,
        allow_tail: bool,
    ) -> Result<(Stmt, Option<Span>), CompileError> {
        let expr = self.parse_expr()?;
        let start = expr.span;
        if allow_tail && matches!(self.peek_kind(), TokenKind::RBrace) {
            return Ok((Stmt::Return { value: expr, span: start }, Some(start)));
        }
        if matches!(expr.kind, ExprKind::Match { .. } | ExprKind::Unsafe { .. }) {
            let end = if matches!(self.peek_kind(), TokenKind::Semi) {
                self.bump().span
            } else {
                expr.span
            };
            return Ok((
                Stmt::Expr {
                    expr,
                    span: Span::new(start.start as usize, end.end as usize),
                },
                None,
            ));
        }
        let end = self.expect_semi("after expression")?;
        Ok((
            Stmt::Expr {
                expr,
                span: Span::new(start.start as usize, end.end as usize),
            },
            None,
        ))
    }

    fn parse_expr(&mut self) -> Result<Expr, CompileError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek_kind(), TokenKind::PipePipe) {
            self.bump();
            let right = self.parse_and()?;
            left = binary(left, crate::ast::BinOp::Or, right);
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_cmp()?;
        while matches!(self.peek_kind(), TokenKind::AmpAmp) {
            self.bump();
            let right = self.parse_cmp()?;
            left = binary(left, crate::ast::BinOp::And, right);
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_bitor()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::EqEq => crate::ast::BinOp::Eq,
                TokenKind::Ne => crate::ast::BinOp::Ne,
                TokenKind::Lt if matches!(self.lookahead(1), TokenKind::Lt) && self.adjacent(1) => {
                    // `<<` shift, not a comparison.
                    break;
                }
                TokenKind::Gt if matches!(self.lookahead(1), TokenKind::Gt) && self.adjacent(1) => {
                    // `>>` shift, not a comparison.
                    break;
                }
                TokenKind::Lt => crate::ast::BinOp::Lt,
                TokenKind::Le => crate::ast::BinOp::Le,
                TokenKind::Gt => crate::ast::BinOp::Gt,
                TokenKind::Ge => crate::ast::BinOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_bitor()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }

    fn parse_bitor(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_bitxor()?;
        while matches!(self.peek_kind(), TokenKind::Pipe) {
            self.bump();
            let right = self.parse_bitxor()?;
            left = binary(left, crate::ast::BinOp::BitOr, right);
        }
        Ok(left)
    }

    fn parse_bitxor(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_bitand()?;
        while matches!(self.peek_kind(), TokenKind::Caret) {
            self.bump();
            let right = self.parse_bitand()?;
            left = binary(left, crate::ast::BinOp::BitXor, right);
        }
        Ok(left)
    }

    fn parse_bitand(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_shift()?;
        while matches!(self.peek_kind(), TokenKind::Ampersand) {
            self.bump();
            let right = self.parse_shift()?;
            left = binary(left, crate::ast::BinOp::BitAnd, right);
        }
        Ok(left)
    }

    fn parse_shift(&mut self) -> Result<Expr, CompileError> {
        let mut left = self.parse_add()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Lt if matches!(self.lookahead(1), TokenKind::Lt) && self.adjacent(1) => {
                    crate::ast::BinOp::Shl
                }
                TokenKind::Gt if matches!(self.lookahead(1), TokenKind::Gt) && self.adjacent(1) => {
                    crate::ast::BinOp::Shr
                }
                _ => break,
            };
            self.bump();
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
        let mut left = self.parse_as()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => crate::ast::BinOp::Mul,
                TokenKind::Slash => crate::ast::BinOp::Div,
                TokenKind::Percent => crate::ast::BinOp::Rem,
                _ => break,
            };
            self.bump();
            let right = self.parse_as()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }

    fn parse_as(&mut self) -> Result<Expr, CompileError> {
        let mut expr = self.parse_unary()?;
        while let TokenKind::Unsupported(s) = self.peek_kind() {
            if s != "as" {
                break;
            }
            self.bump();
            let ty = self.parse_type()?;
            let span = Span::new(expr.span.start as usize, ty.span.end as usize);
            expr = Expr::new(
                ExprKind::Cast {
                    expr: Box::new(expr),
                    ty,
                },
                span,
            );
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, CompileError> {
        if matches!(self.peek_kind(), TokenKind::Minus) {
            let start = self.bump().span;
            // `-9223372036854775808` cannot be represented as a positive
            // `i64` magnitude; fold the sign into the literal directly.
            if let TokenKind::Int(9223372036854775808) = self.peek_kind() {
                let end = self.bump().span;
                let span = Span::new(start.start as usize, end.end as usize);
                // M57: the folded literal keeps its `Int(i64::MIN)` value (M55
                // semantics for `-9223372036854775808` and `-(-9223372036854775807 - 1)`).
                return Ok(Expr::new(ExprKind::Int(i128::from(i64::MIN)), span));
            }
            let expr = self.parse_unary()?;
            let span = Span::new(start.start as usize, expr.span.end as usize);
            return Ok(Expr::new(ExprKind::UnaryNeg(Box::new(expr)), span));
        }
        if matches!(self.peek_kind(), TokenKind::Bang) {
            let start = self.bump().span;
            let expr = self.parse_unary()?;
            let span = Span::new(start.start as usize, expr.span.end as usize);
            return Ok(Expr::new(ExprKind::LogicalNot(Box::new(expr)), span));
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
                    if let TokenKind::Int(idx) = self.peek_kind().clone() {
                        let ispan = self.bump().span;
                        let span = Span::new(expr.span.start as usize, ispan.end as usize);
                        expr = Expr::new(
                            ExprKind::TupleIndex {
                                base: Box::new(expr),
                                index: idx as usize,
                                index_span: ispan,
                            },
                            span,
                        );
                        continue;
                    }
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
                TokenKind::Question => {
                    let end = self.bump().span;
                    let span = Span::new(expr.span.start as usize, end.end as usize);
                    expr = Expr::new(ExprKind::Try(Box::new(expr)), span);
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn looks_like_struct_lit(&self) -> bool {
        if !self.allow_struct_lit {
            return false;
        }
        // `{` ident (`:` | `,` | `}`) — supports field init shorthand `Pt { x, y }`.
        matches!(self.peek_kind(), TokenKind::LBrace)
            && matches!(self.lookahead(1), TokenKind::Ident(_))
            && matches!(
                self.lookahead(2),
                TokenKind::Colon | TokenKind::Comma | TokenKind::RBrace
            )
    }

    fn parse_primary(&mut self) -> Result<Expr, CompileError> {
        if matches!(self.peek_kind(), TokenKind::LParen)
            && matches!(self.lookahead(1), TokenKind::RParen)
        {
            let start = self.bump().span;
            let end = self.bump().span;
            return Ok(Expr::new(
                ExprKind::Unit,
                Span::new(start.start as usize, end.end as usize),
            ));
        }
        if !matches!(self.peek_kind(), TokenKind::Unsupported(s) if s == "Self" || s == "unsafe") {
            self.reject_unsupported()?;
        }
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Int(n) => {
                // All decimal magnitudes up to `u64::MAX` are carried in the
                // AST as `i128`; the checker decides between `i32`, `i64` and
                // context-typed `u64` (`u64::MAX` is only valid as `u64`).
                let n = i128::from(*n);
                self.bump();
                Ok(Expr::new(ExprKind::Int(n), tok.span))
            }
            TokenKind::Float(v) => {
                let v = *v;
                self.bump();
                Ok(Expr::new(ExprKind::Float(v), tok.span))
            }
            TokenKind::True => {
                self.bump();
                Ok(Expr::new(ExprKind::Bool(true), tok.span))
            }
            TokenKind::False => {
                self.bump();
                Ok(Expr::new(ExprKind::Bool(false), tok.span))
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
                let end = self.expect(TokenKind::RParen, "`)` after `spawn`")?;
                Ok(Expr::new(
                    ExprKind::Spawn {
                        path,
                        args,
                        param_tys: None,
                        qual: None,
                        extern_c: false,
                        id: None,
                    },
                    Span::new(tok.span.start as usize, end.end as usize),
                ))
            }
            TokenKind::Pipe | TokenKind::PipePipe => self.parse_closure(),
            TokenKind::Match => self.parse_match_expr(),
            TokenKind::If => {
                if matches!(self.lookahead(1), TokenKind::Let) {
                    let (match_expr, _) = self.parse_if_let_match(true, true)?;
                    return Ok(match_expr);
                }
                let start = self.bump().span;
                let cond = self.parse_expr_no_struct()?;
                self.expect(TokenKind::LBrace, "`{` after `if` condition")?;
                let then_expr = self.parse_expr()?;
                self.expect(TokenKind::RBrace, "`}` after `if` branch expression")?;
                self.expect(TokenKind::Else, "`else` in `if` expression")?;
                let else_expr = if matches!(self.peek_kind(), TokenKind::If) {
                    self.parse_primary()?
                } else {
                    self.expect(TokenKind::LBrace, "`{` after `else`")?;
                    let e = self.parse_expr()?;
                    self.expect(TokenKind::RBrace, "`}` after `else` branch expression")?;
                    e
                };
                let span = Span::new(start.start as usize, else_expr.span.end as usize);
                Ok(Expr::new(
                    ExprKind::If {
                        cond: Box::new(cond),
                        then_expr: Box::new(then_expr),
                        else_expr: Box::new(else_expr),
                    },
                    span,
                ))
            }
            TokenKind::LBracket => self.parse_array_lit(),
            TokenKind::Ident(name) if name == "f" && matches!(self.lookahead(1),TokenKind::Str(_)) => {
                let start = self.bump().span;
                let token = self.bump();
                let TokenKind::Str(text) = &token.kind else { unreachable!() };
                let span = Span::new(start.start as usize, token.span.end as usize);
                let mut args = Vec::new();
                let mut lit = String::new();
                let mut chars = text.chars().peekable();
                while let Some(c) = chars.next() {
                    if (c == '{' || c == '}') && chars.peek() == Some(&c) {
                        chars.next(); lit.push(c);
                    } else if c == '{' {
                        let mut n = String::new();
                        loop {
                            match chars.next() {
                                Some('}') if !n.is_empty() => break,
                                Some(ch) if ch == '_' || ch.is_ascii_alphabetic() || (!n.is_empty() && ch.is_ascii_digit()) => n.push(ch),
                                _ => return Err(self.error(span,"expected {identifier} in interpolation")),
                            }
                        }
                        args.push(Expr::new(ExprKind::Str(std::mem::take(&mut lit)),span));
                        args.push(Expr::new(ExprKind::Name(n),span));
                    } else if c == '}' { return Err(self.error(span,"unmatched closing brace")); }
                    else { lit.push(c); }
                }
                args.push(Expr::new(ExprKind::Str(lit),span));
                Ok(Expr::new(ExprKind::Call {path:AstPath{segments:vec!["$format".into()],span},
                    args,qual:None,param_tys:None,extern_c:false,type_args:Vec::new(),inst_tys:None},span))
            }
            TokenKind::Ident(_) | TokenKind::Unsupported(_) => {
                if let TokenKind::Unsupported(s) = self.peek_kind() {
                    if s == "unsafe" {
                        let start = self.bump().span;
                        self.expect(TokenKind::LBrace, "`{` after `unsafe`")?;
                        let (mut stmts, tail_span) = self.parse_stmts_maybe_tail(true)?;
                        let end = self.expect(TokenKind::RBrace, "`}` after `unsafe` block")?;
                        let tail = if tail_span.is_some() {
                            match stmts.pop() {
                                Some(Stmt::Return { value, .. }) => Some(Box::new(value)),
                                Some(other) => {
                                    stmts.push(other);
                                    None
                                }
                                None => None,
                            }
                        } else {
                            None
                        };
                        return Ok(Expr::new(
                            ExprKind::Unsafe { stmts, tail },
                            Span::new(start.start as usize, end.end as usize),
                        ));
                    }
                }
                let path = if let TokenKind::Unsupported(s) = self.peek_kind() {
                    if s != "Self" {
                        return Err(self.error(
                            tok.span,
                            format!("unsupported syntax `{s}`; this compiler slice does not implement it"),
                        ));
                    }
                    let start = self.bump().span;
                    let mut segments = vec!["Self".to_string()];
                    let mut end = start;
                    while matches!(self.peek_kind(), TokenKind::ColonColon) {
                        self.bump();
                        let (seg, sspan) = self.expect_ident()?;
                        segments.push(seg);
                        end = sspan;
                    }
                    AstPath {
                        segments,
                        span: Span::new(start.start as usize, end.end as usize),
                    }
                } else {
                    self.parse_path()?
                };
                let type_args = self.parse_opt_turbofish()?;
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    self.bump();
                    let prev_sl = self.allow_struct_lit;
                    self.allow_struct_lit = true;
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
                    self.allow_struct_lit = prev_sl;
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
                let start = self.bump().span;
                let prev = self.allow_struct_lit;
                self.allow_struct_lit = true;
                let first = self.parse_expr();
                if let Ok(first_expr) = first {
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        let mut elems = vec![first_expr];
                        while matches!(self.peek_kind(), TokenKind::Comma) {
                            self.bump();
                            if matches!(self.peek_kind(), TokenKind::RParen) {
                                break;
                            }
                            match self.parse_expr() {
                                Ok(e) => elems.push(e),
                                Err(e) => {
                                    self.allow_struct_lit = prev;
                                    return Err(e);
                                }
                            }
                        }
                        self.allow_struct_lit = prev;
                        let end = self.expect(TokenKind::RParen, "`)` after tuple literal")?;
                        let span = Span::new(start.start as usize, end.end as usize);
                        if elems.len() < 2 || elems.len() > 8 {
                            return Err(self.error(
                                span,
                                format!("tuples must have between 2 and 8 elements, found {}", elems.len()),
                            ));
                        }
                        return Ok(Expr::new(ExprKind::Tuple(elems), span));
                    }
                    self.allow_struct_lit = prev;
                    self.expect(TokenKind::RParen, "`)`")?;
                    Ok(first_expr)
                } else {
                    self.allow_struct_lit = prev;
                    first
                }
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
            let value = if matches!(self.peek_kind(), TokenKind::Colon) {
                self.bump();
                self.parse_expr()?
            } else {
                // M66: field init shorthand (`Pt { x, y }` == `Pt { x: x, y: y }`).
                Expr::new(ExprKind::Name(name.clone()), name_span)
            };
            fields.push(FieldInit {
                name,
                name_span,
                value,
                field_ty: None,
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
            let first = self.parse_expr()?;
            if matches!(self.peek_kind(), TokenKind::Semi) {
                self.bump();
                let len_tok = self.bump().clone();
                let len = match len_tok.kind {
                    TokenKind::Int(n) if n > 0 && n <= i32::MAX as u64 => n as i32,
                    TokenKind::Int(_) => {
                        return Err(self.error(len_tok.span, "array repeat length must be a positive i32"));
                    }
                    _ => {
                        return Err(self.error(
                            len_tok.span,
                            format!("expected array repeat length, found {}", len_tok.kind.describe()),
                        ));
                    }
                };
                let end = self.expect(TokenKind::RBracket, "`]` after array repeat")?;
                return Ok(Expr::new(
                    ExprKind::ArrayRepeat {
                        elem: Box::new(first),
                        len,
                    },
                    Span::new(start.start as usize, end.end as usize),
                ));
            }
            elems.push(first);
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.bump();
                while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
                    elems.push(self.parse_expr()?);
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
        }
        let end = self.expect(TokenKind::RBracket, "`]`")?;
        Ok(Expr::new(
            ExprKind::ArrayLit { elems },
            Span::new(start.start as usize, end.end as usize),
        ))
    }

    fn parse_closure(&mut self) -> Result<Expr, CompileError> {
        let start = self.peek().span;
        let mut params = Vec::new();
        if matches!(self.peek_kind(), TokenKind::PipePipe) {
            self.bump();
        } else {
            self.expect(TokenKind::Pipe, "`|` starting closure")?;
            if !matches!(self.peek_kind(), TokenKind::Pipe) {
                loop {
                    let (name, name_span) = self.expect_ident()?;
                    let ty = if matches!(self.peek_kind(), TokenKind::Colon) {
                        self.bump();
                        Some(self.parse_type()?)
                    } else {
                        None
                    };
                    params.push(crate::ast::ClosureParam { name, name_span, ty });
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.bump();
                        if matches!(self.peek_kind(), TokenKind::Pipe) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(TokenKind::Pipe, "`|` closing closure parameters")?;
        }
        let ret = if matches!(self.peek_kind(), TokenKind::Arrow) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        let body = if matches!(self.peek_kind(), TokenKind::LBrace) {
            let bstart = self.bump().span;
            let (stmts, tail_span) = self.parse_stmts_maybe_tail(true)?;
            let bend = self.expect(TokenKind::RBrace, "`}` after closure body")?;
            stmts_to_block_expr(stmts, tail_span, Span::new(bstart.start as usize, bend.end as usize))
        } else {
            self.parse_expr()?
        };
        let span = Span::new(start.start as usize, body.span.end as usize);
        Ok(Expr::new(
            ExprKind::Closure {
                params,
                ret,
                body: Box::new(body),
                id: None,
                captures: Vec::new(),
            },
            span,
        ))
    }

    fn parse_match_expr(&mut self) -> Result<Expr, CompileError> {
        let start = self.bump().span;
        let scrutinee = self.parse_expr_no_struct()?;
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
        let guard = if matches!(self.peek_kind(), TokenKind::If) {
            self.bump();
            Some(self.parse_expr_no_struct()?)
        } else {
            None
        };
        self.expect(TokenKind::FatArrow, "`=>`")?;
        let body = if matches!(self.peek_kind(), TokenKind::Return) {
            let start = self.bump().span;
            let val = if matches!(self.peek_kind(), TokenKind::Semi | TokenKind::Comma | TokenKind::RBrace) {
                Expr::new(ExprKind::Unit, start)
            } else {
                self.parse_expr()?
            };
            let end = val.span.end as usize;
            Expr::new(ExprKind::Return(Box::new(val)), Span::new(start.start as usize, end))
        } else if matches!(self.peek_kind(), TokenKind::LBrace) {
            let start = self.bump().span;
            let (mut stmts, tail_span) = self.parse_stmts_maybe_tail(true)?;
            let end = self.expect(TokenKind::RBrace, "`}` after block expression")?;
            let tail = if tail_span.is_some() {
                match stmts.pop() {
                    Some(Stmt::Return { value, .. }) => Some(Box::new(value)),
                    Some(other) => {
                        stmts.push(other);
                        None
                    }
                    None => None,
                }
            } else {
                None
            };
            Expr::new(
                ExprKind::Block { stmts, tail },
                Span::new(start.start as usize, end.end as usize),
            )
        } else {
            self.parse_expr()?
        };
        let span = Span::new(pat_span_of(&pat).start as usize, body.span.end as usize);
        Ok(MatchArm { pat, guard, body, span })
    }

    fn parse_pat(&mut self) -> Result<Pat, CompileError> {
        let first = self.parse_pat_atom()?;
        if !matches!(self.peek_kind(), TokenKind::Pipe) {
            return Ok(first);
        }
        let mut alts = vec![first];
        while matches!(self.peek_kind(), TokenKind::Pipe) {
            self.bump();
            alts.push(self.parse_pat_atom()?);
        }
        Ok(Pat::Or(alts))
    }

    fn parse_pat_atom(&mut self) -> Result<Pat, CompileError> {
        match self.peek_kind().clone() {
            TokenKind::Str(text) => return Ok(Pat::Literal {text,boolean:false,span:self.bump().span}),
            TokenKind::True | TokenKind::False => {
                let text = matches!(self.peek_kind(),TokenKind::True).to_string();
                return Ok(Pat::Literal {text,boolean:true,span:self.bump().span});
            }
            _ => {}
        }
        self.reject_unsupported()?;
        if let TokenKind::Ident(s) = self.peek_kind() {
            if s == "_" {
                let span = self.bump().span;
                return Ok(Pat::Wild { span });
            }
        }
        if matches!(self.peek_kind(), TokenKind::Minus) {
            if let TokenKind::Int(n) = self.lookahead(1) {
                let n = *n;
                let mspan = self.bump().span;
                let nspan = self.bump().span;
                return Ok(Pat::Int {
                    value: -(n as i128),
                    span: Span::new(mspan.start as usize, nspan.end as usize),
                });
            }
        }
        if let TokenKind::Int(n) = self.peek_kind().clone() {
            let span = self.bump().span;
            return Ok(Pat::Int { value: n as i128, span });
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

fn ast_stmts_always_diverge(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Return { .. } | Stmt::Break(_) | Stmt::Continue(_) => true,
        Stmt::If {
            then_body,
            else_body: Some(eb),
            ..
        } => ast_stmts_always_diverge(then_body) && ast_stmts_always_diverge(eb),
        Stmt::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|a| ast_expr_always_diverges(&a.body))
        }
        Stmt::Expr { expr, .. } => ast_expr_always_diverges(expr),
        _ => false,
    })
}

fn ast_expr_always_diverges(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Return(_) => true,
        ExprKind::Block { stmts, tail: None } => ast_stmts_always_diverge(stmts),
        ExprKind::Block {
            tail: Some(t), ..
        } => ast_expr_always_diverges(t),
        ExprKind::If {
            then_expr,
            else_expr,
            ..
        } => ast_expr_always_diverges(then_expr) && ast_expr_always_diverges(else_expr),
        ExprKind::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|a| ast_expr_always_diverges(&a.body))
        }
        _ => false,
    }
}

fn stmts_to_block_expr(
    mut stmts: Vec<Stmt>,
    tail_span: Option<Span>,
    span: Span,
) -> Expr {
    let tail = if tail_span.is_some() {
        match stmts.pop() {
            Some(Stmt::Return { value, .. }) => Some(Box::new(value)),
            Some(other) => {
                stmts.push(other);
                None
            }
            None => None,
        }
    } else {
        None
    };
    if stmts.is_empty() {
        if let Some(v) = tail {
            *v
        } else {
            Expr::new(ExprKind::Unit, span)
        }
    } else {
        Expr::new(ExprKind::Block { stmts, tail }, span)
    }
}

fn pat_span_of(pat: &Pat) -> Span {
    match pat {
        Pat::Variant { path, .. } => path.span,
        Pat::Wild { span } | Pat::Literal { span, .. } | Pat::Int { span, .. } => *span,
        Pat::Or(alts) => match (alts.first(), alts.last()) {
            (Some(a), Some(b)) => Span::new(pat_span_of(a).start as usize, pat_span_of(b).end as usize),
            _ => Span::point(0),
        },
    }
}

fn span_of_stmt(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. }
        | Stmt::LetTuple { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::If { span, .. }
        | Stmt::While { span, .. }
        | Stmt::For { span, .. }
        | Stmt::ForEach { span, .. }
        | Stmt::Defer { span, .. }
        | Stmt::Break(span)
        | Stmt::Continue(span)
        | Stmt::Match { span, .. }
        | Stmt::Expr { span, .. } => *span,
    }
}

fn try_fold_const_int(expr: &Expr, env: &[(String, i128)]) -> Option<i128> {
    match &expr.kind {
        ExprKind::Int(n) => Some(*n),
        ExprKind::Name(n) => env.iter().rev().find(|(k, _)| k == n).map(|(_, v)| *v),
        ExprKind::UnaryNeg(inner) => try_fold_const_int(inner, env)?.checked_neg(),
        ExprKind::Binary { op, left, right } => {
            let l = try_fold_const_int(left, env)?;
            let r = try_fold_const_int(right, env)?;
            match op {
                BinOp::Add => l.checked_add(r),
                BinOp::Sub => l.checked_sub(r),
                BinOp::Mul => l.checked_mul(r),
                BinOp::Div if r != 0 => l.checked_div(r),
                BinOp::Rem if r != 0 => l.checked_rem(r),
                BinOp::BitAnd => Some(l & r),
                BinOp::BitOr => Some(l | r),
                BinOp::BitXor => Some(l ^ r),
                BinOp::Shl if (0..64).contains(&r) => l.checked_shl(r as u32),
                BinOp::Shr if (0..64).contains(&r) => l.checked_shr(r as u32),
                _ => None,
            }
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WireTy {
    U8,
    U16Le,
    U16Be,
    U32Le,
    U32Be,
    I32Le,
    I32Be,
    U64Le,
    U64Be,
}

impl WireTy {
    fn from_name(s: &str) -> Option<Self> {
        match s {
            "u8" => Some(Self::U8),
            "u16le" => Some(Self::U16Le),
            "u16be" => Some(Self::U16Be),
            "u32le" => Some(Self::U32Le),
            "u32be" => Some(Self::U32Be),
            "i32le" => Some(Self::I32Le),
            "i32be" => Some(Self::I32Be),
            "u64le" => Some(Self::U64Le),
            "u64be" => Some(Self::U64Be),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16Le => "u16le",
            Self::U16Be => "u16be",
            Self::U32Le => "u32le",
            Self::U32Be => "u32be",
            Self::I32Le => "i32le",
            Self::I32Be => "i32be",
            Self::U64Le => "u64le",
            Self::U64Be => "u64be",
        }
    }

    fn size(self) -> usize {
        match self {
            Self::U8 => 1,
            Self::U16Le | Self::U16Be => 2,
            Self::U32Le | Self::U32Be | Self::I32Le | Self::I32Be => 4,
            Self::U64Le | Self::U64Be => 8,
        }
    }

    fn is_signed(self) -> bool {
        matches!(self, Self::I32Le | Self::I32Be)
    }

    fn field_type_kind(self) -> TypeKind {
        match self {
            Self::I32Le | Self::I32Be => TypeKind::I32,
            Self::U64Le | Self::U64Be => TypeKind::U64,
            _ => TypeKind::U32,
        }
    }

    fn unsigned_type_kind(self) -> TypeKind {
        match self {
            Self::U64Le | Self::U64Be => TypeKind::U64,
            _ => TypeKind::U32,
        }
    }

    fn shifts(self) -> &'static [u32] {
        match self {
            Self::U8 => &[0],
            Self::U16Le => &[0, 8],
            Self::U16Be => &[8, 0],
            Self::U32Le | Self::I32Le => &[0, 8, 16, 24],
            Self::U32Be | Self::I32Be => &[24, 16, 8, 0],
            Self::U64Le => &[0, 8, 16, 24, 32, 40, 48, 56],
            Self::U64Be => &[56, 48, 40, 32, 24, 16, 8, 0],
        }
    }

    fn lit_in_range(self, val: i128) -> bool {
        match self {
            Self::U8 => (0..=255).contains(&val),
            Self::U16Le | Self::U16Be => (0..=65_535).contains(&val),
            Self::U32Le | Self::U32Be => (0..=4_294_967_295).contains(&val),
            Self::I32Le | Self::I32Be => (-2_147_483_648..=2_147_483_647).contains(&val),
            Self::U64Le | Self::U64Be => val >= 0 && val <= u64::MAX as i128,
        }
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
    fn and_binds_tighter_than_or_and_not_binds_tightest() {
        let p = parse_src("fn main() -> i32 { return !a || b && c; }");
        let Stmt::Return { value, .. } = &p.first_fn().unwrap().body[0] else {
            panic!("expected return");
        };
        let ExprKind::Binary {
            op: crate::ast::BinOp::Or,
            left,
            right,
        } = &value.kind
        else {
            panic!("expected top-level ||, got {:?}", value.kind);
        };
        assert!(matches!(left.kind, ExprKind::LogicalNot(_)));
        assert!(matches!(
            right.kind,
            ExprKind::Binary {
                op: crate::ast::BinOp::And,
                ..
            }
        ));
    }

    #[test]
    fn bitwise_and_shift_precedence() {
        // `a | b ^ c & d << e + f` groups as
        // `a | (b ^ (c & (d << (e + f))))`.
        let p = parse_src("fn main() -> i32 { return a | b ^ c & d << e + f; }");
        let Stmt::Return { value, .. } = &p.first_fn().unwrap().body[0] else {
            panic!("expected return");
        };
        use crate::ast::BinOp;
        let ExprKind::Binary { op: BinOp::BitOr, right, .. } = &value.kind else {
            panic!("expected top-level |, got {:?}", value.kind);
        };
        let ExprKind::Binary { op: BinOp::BitXor, right, .. } = &right.kind else {
            panic!("expected ^ under |, got {:?}", right.kind);
        };
        let ExprKind::Binary { op: BinOp::BitAnd, right, .. } = &right.kind else {
            panic!("expected & under ^, got {:?}", right.kind);
        };
        let ExprKind::Binary { op: BinOp::Shl, right, .. } = &right.kind else {
            panic!("expected << under &, got {:?}", right.kind);
        };
        assert!(matches!(
            right.kind,
            ExprKind::Binary { op: BinOp::Add, .. }
        ));
        // `x >> 1 < y` is `(x >> 1) < y`.
        let p = parse_src("fn main() -> i32 { return x >> 1 < y; }");
        let Stmt::Return { value, .. } = &p.first_fn().unwrap().body[0] else {
            panic!("expected return");
        };
        let ExprKind::Binary { op: BinOp::Lt, left, .. } = &value.kind else {
            panic!("expected < at top, got {:?}", value.kind);
        };
        assert!(matches!(
            left.kind,
            ExprKind::Binary { op: BinOp::Shr, .. }
        ));
        // `a & &b` parses the right operand as a borrow, not a shift.
        let p = parse_src("fn main() -> i32 { return a & &b; }");
        let Stmt::Return { value, .. } = &p.first_fn().unwrap().body[0] else {
            panic!("expected return");
        };
        let ExprKind::Binary { op: BinOp::BitAnd, right, .. } = &value.kind else {
            panic!("expected & at top, got {:?}", value.kind);
        };
        assert!(matches!(right.kind, ExprKind::Borrow { .. }));
    }

    #[test]
    fn nested_generic_close_brackets_still_parse() {
        // `>>` with generic arguments is two closing `>` consumed by types.
        let p = parse_src(
            "fn f(x: Option<Option<i32>>) -> Option<Option<i32>> { return x; } fn main() -> i32 { return 0; }",
        );
        let Item::Fn(f) = &p.items[0] else {
            panic!("expected fn");
        };
        assert_eq!(f.params.len(), 1);
        // `Vec<Vec<i32>>::new::<i32>()`-style turbofish close.
        let p = parse_src("fn main() -> i32 { let x: Option<Option<i32>> = make::<Option<i32>>(); return match x { Some(v) => 1, None => 0 }; }");
        let Item::Fn(f) = &p.items[0] else {
            panic!("expected fn");
        };
        assert!(!f.body.is_empty());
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
