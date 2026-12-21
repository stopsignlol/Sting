use crate::diag::CompileError;
use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Fn,
    Let,
    Mut,
    Return,
    If,
    Else,
    While,
    Struct,
    Enum,
    Match,
    Mod,
    Pub,
    Extern,
    Trait,
    Impl,
    For,
    SelfValue,
    Comptime,
    Spawn,
    Requires,
    Ensures,
    Ident(String),
    Int(i32),
    /// String literal. ABI `"C"` and builtin path/payload arguments.
    /// Escapes: `\n` `\r` `\t` `\\` `\"`.
    Str(String),
    /// Reserved word that is not in this compiler slice.
    Unsupported(String),
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Arrow,
    FatArrow,
    Colon,
    ColonColon,
    Dot,
    Semi,
    Comma,
    Eq,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Ampersand,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl TokenKind {
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Fn => "`fn`".into(),
            TokenKind::Let => "`let`".into(),
            TokenKind::Mut => "`mut`".into(),
            TokenKind::Return => "`return`".into(),
            TokenKind::If => "`if`".into(),
            TokenKind::Else => "`else`".into(),
            TokenKind::While => "`while`".into(),
            TokenKind::Struct => "`struct`".into(),
            TokenKind::Enum => "`enum`".into(),
            TokenKind::Match => "`match`".into(),
            TokenKind::Mod => "`mod`".into(),
            TokenKind::Pub => "`pub`".into(),
            TokenKind::Extern => "`extern`".into(),
            TokenKind::Trait => "`trait`".into(),
            TokenKind::Impl => "`impl`".into(),
            TokenKind::For => "`for`".into(),
            TokenKind::SelfValue => "`self`".into(),
            TokenKind::Comptime => "`comptime`".into(),
            TokenKind::Spawn => "`spawn`".into(),
            TokenKind::Requires => "`requires`".into(),
            TokenKind::Ensures => "`ensures`".into(),
            TokenKind::Ident(s) => format!("identifier `{s}`"),
            TokenKind::Int(n) => format!("integer `{n}`"),
            TokenKind::Str(s) => format!("string `{s}`"),
            TokenKind::Unsupported(s) => format!("unsupported `{s}`"),
            TokenKind::LParen => "`(`".into(),
            TokenKind::RParen => "`)`".into(),
            TokenKind::LBrace => "`{`".into(),
            TokenKind::RBrace => "`}`".into(),
            TokenKind::LBracket => "`[`".into(),
            TokenKind::RBracket => "`]`".into(),
            TokenKind::Arrow => "`->`".into(),
            TokenKind::FatArrow => "`=>`".into(),
            TokenKind::Colon => "`:`".into(),
            TokenKind::ColonColon => "`::`".into(),
            TokenKind::Dot => "`.`".into(),
            TokenKind::Semi => "`;`".into(),
            TokenKind::Comma => "`,`".into(),
            TokenKind::Eq => "`=`".into(),
            TokenKind::EqEq => "`==`".into(),
            TokenKind::Ne => "`!=`".into(),
            TokenKind::Lt => "`<`".into(),
            TokenKind::Le => "`<=`".into(),
            TokenKind::Gt => "`>`".into(),
            TokenKind::Ge => "`>=`".into(),
            TokenKind::Plus => "`+`".into(),
            TokenKind::Minus => "`-`".into(),
            TokenKind::Star => "`*`".into(),
            TokenKind::Slash => "`/`".into(),
            TokenKind::Ampersand => "`&`".into(),
            TokenKind::Eof => "end of file".into(),
        }
    }
}

const UNSUPPORTED: &[&str] = &[
    "as", "async", "await", "bool", "box", "break", "const", "continue", "crate",
    "dyn", "false", "i64", "in", "loop", "macro", "move", "ref",
    "Self", "static", "super", "true", "try", "type", "typeof", "u32", "u64",
    "union", "unsafe", "use", "usize", "where", "yield",
];

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn error(&self, start: usize, end: usize, message: impl Into<String>) -> CompileError {
        CompileError::at("<input>", self.src, Span::new(start, end), message)
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.src[self.pos..].chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip_ws_and_comments(&mut self) -> Result<(), CompileError> {
        loop {
            while let Some(c) = self.peek() {
                if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
                    self.bump();
                } else {
                    break;
                }
            }
            match (self.peek(), self.peek_at(1)) {
                (Some('/'), Some('/')) => {
                    self.bump();
                    self.bump();
                    while let Some(c) = self.peek() {
                        self.bump();
                        if c == '\n' {
                            break;
                        }
                    }
                }
                (Some('/'), Some('*')) => {
                    let start = self.pos;
                    self.bump();
                    self.bump();
                    let mut depth = 1u32;
                    while depth > 0 {
                        match (self.peek(), self.peek_at(1)) {
                            (None, _) => {
                                return Err(self.error(
                                    start,
                                    self.pos,
                                    "unterminated block comment",
                                ));
                            }
                            (Some('/'), Some('*')) => {
                                self.bump();
                                self.bump();
                                depth += 1;
                            }
                            (Some('*'), Some('/')) => {
                                self.bump();
                                self.bump();
                                depth -= 1;
                            }
                            _ => {
                                self.bump();
                            }
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn next_token(&mut self) -> Result<Token, CompileError> {
        self.skip_ws_and_comments()?;
        let start = self.pos;
        let Some(c) = self.peek() else {
            return Ok(Token {
                kind: TokenKind::Eof,
                span: Span::point(start),
            });
        };

        if c as u32 > 127 {
            self.bump();
            return Err(self.error(start, self.pos, "non-ASCII character; identifiers must be ASCII"));
        }

        if c.is_ascii_alphabetic() || c == '_' {
            return self.ident_or_kw(start);
        }
        if c.is_ascii_digit() {
            return self.number(start);
        }

        self.bump();
        let kind = match c {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ':' => {
                if self.peek() == Some(':') {
                    self.bump();
                    TokenKind::ColonColon
                } else {
                    TokenKind::Colon
                }
            }
            '.' => {
                if self.peek() == Some('.') {
                    return Err(self.error(
                        start,
                        self.pos + 1,
                        "unsupported syntax `..`; ranges and struct-update syntax are not in this compiler slice",
                    ));
                }
                TokenKind::Dot
            }
            ';' => TokenKind::Semi,
            ',' => TokenKind::Comma,
            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '-' => {
                if self.peek() == Some('>') {
                    self.bump();
                    TokenKind::Arrow
                } else {
                    TokenKind::Minus
                }
            }
            '=' => {
                if self.peek() == Some('=') {
                    self.bump();
                    TokenKind::EqEq
                } else if self.peek() == Some('>') {
                    self.bump();
                    TokenKind::FatArrow
                } else {
                    TokenKind::Eq
                }
            }
            '!' => {
                if self.peek() == Some('=') {
                    self.bump();
                    TokenKind::Ne
                } else {
                    return Err(self.error(
                        start,
                        self.pos,
                        "unsupported syntax `!`; logical not is not in this compiler slice",
                    ));
                }
            }
            '<' => {
                if self.peek() == Some('=') {
                    self.bump();
                    TokenKind::Le
                } else {
                    TokenKind::Lt
                }
            }
            '>' => {
                if self.peek() == Some('=') {
                    self.bump();
                    TokenKind::Ge
                } else {
                    TokenKind::Gt
                }
            }
            '"' => {
                let mut s = String::new();
                loop {
                    match self.peek() {
                        None => {
                            return Err(self.error(start, self.pos, "unterminated string literal"));
                        }
                        Some('\n') | Some('\r') => {
                            return Err(self.error(start, self.pos, "unterminated string literal"));
                        }
                        Some('\\') => {
                            let esc = self.pos;
                            self.bump();
                            match self.peek() {
                                Some('n') => {
                                    self.bump();
                                    s.push('\n');
                                }
                                Some('r') => {
                                    self.bump();
                                    s.push('\r');
                                }
                                Some('t') => {
                                    self.bump();
                                    s.push('\t');
                                }
                                Some('\\') => {
                                    self.bump();
                                    s.push('\\');
                                }
                                Some('"') => {
                                    self.bump();
                                    s.push('"');
                                }
                                None | Some('\n') | Some('\r') => {
                                    return Err(self.error(
                                        start,
                                        self.pos,
                                        "unterminated string literal",
                                    ));
                                }
                                Some(c) => {
                                    return Err(self.error(
                                        esc,
                                        self.pos + 1,
                                        format!(
                                            "unsupported syntax: unknown string escape `\\{c}`"
                                        ),
                                    ));
                                }
                            }
                        }
                        Some('"') => {
                            self.bump();
                            break;
                        }
                        Some(c) => {
                            self.bump();
                            s.push(c);
                        }
                    }
                }
                TokenKind::Str(s)
            }
            '\'' => {
                return Err(self.error(
                    start,
                    self.pos,
                    "unsupported syntax: character literals are not in this compiler slice",
                ));
            }
            '&' => TokenKind::Ampersand,
            '#' | '@' | '$' | '\\' | '?' | '~' | '|' | '^' | '%' => {
                return Err(self.error(
                    start,
                    self.pos,
                    format!("unsupported syntax `{c}`"),
                ));
            }
            _ => {
                return Err(self.error(
                    start,
                    self.pos,
                    format!("unexpected character `{c}`"),
                ));
            }
        };

        Ok(Token {
            kind,
            span: Span::new(start, self.pos),
        })
    }

    fn ident_or_kw(&mut self, start: usize) -> Result<Token, CompileError> {
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.bump();
            } else {
                break;
            }
        }
        let text = &self.src[start..self.pos];
        let kind = match text {
            "fn" => TokenKind::Fn,
            "let" => TokenKind::Let,
            "mut" => TokenKind::Mut,
            "return" => TokenKind::Return,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "struct" => TokenKind::Struct,
            "enum" => TokenKind::Enum,
            "match" => TokenKind::Match,
            "mod" => TokenKind::Mod,
            "pub" => TokenKind::Pub,
            "extern" => TokenKind::Extern,
            "trait" => TokenKind::Trait,
            "impl" => TokenKind::Impl,
            "for" => TokenKind::For,
            "self" => TokenKind::SelfValue,
            "comptime" => TokenKind::Comptime,
            "spawn" => TokenKind::Spawn,
            "requires" => TokenKind::Requires,
            "ensures" => TokenKind::Ensures,
            other if UNSUPPORTED.contains(&other) => TokenKind::Unsupported(other.to_string()),
            other => TokenKind::Ident(other.to_string()),
        };
        Ok(Token {
            kind,
            span: Span::new(start, self.pos),
        })
    }

    fn number(&mut self, start: usize) -> Result<Token, CompileError> {
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.bump();
            } else {
                break;
            }
        }
        if let Some(c) = self.peek() {
            if c == 'x' || c == 'X' || c == 'b' || c == 'B' || c == 'o' || c == 'O' {
                return Err(self.error(
                    start,
                    self.pos + 1,
                    "unsupported syntax: only decimal integer literals are in this compiler slice",
                ));
            }
            if c.is_ascii_alphabetic() || c == '_' {
                return Err(self.error(
                    start,
                    self.pos + 1,
                    "invalid integer suffix",
                ));
            }
            if c == '.' {
                return Err(self.error(
                    start,
                    self.pos + 1,
                    "unsupported syntax: floating-point literals are not in this compiler slice",
                ));
            }
        }
        let text = &self.src[start..self.pos];
        match text.parse::<i32>() {
            Ok(n) => Ok(Token {
                kind: TokenKind::Int(n),
                span: Span::new(start, self.pos),
            }),
            Err(_) => Err(self.error(
                start,
                self.pos,
                format!("integer literal `{text}` does not fit in i32"),
            )),
        }
    }
}

pub fn tokenize(src: &str) -> Result<Vec<Token>, CompileError> {
    let mut lexer = Lexer { src, pos: 0 };
    let mut tokens = Vec::new();
    loop {
        let tok = lexer.next_token()?;
        let done = matches!(tok.kind, TokenKind::Eof);
        tokens.push(tok);
        if done {
            break;
        }
    }
    Ok(tokens)
}

/// Attach the real filename to a lexer error that used `<input>`.
pub fn retarget(err: CompileError, file: &str, src: &str) -> CompileError {
    CompileError {
        file: file.to_string(),
        src: Some(src.to_string()),
        ..err
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_line_and_nested_block_comments() {
        let src = "fn /* nested /* inner */ ok */ main // hi\n";
        let tokens = tokenize(src).unwrap();
        assert!(matches!(tokens[0].kind, TokenKind::Fn));
        assert!(matches!(tokens[1].kind, TokenKind::Ident(ref s) if s == "main"));
    }

    #[test]
    fn rejects_unterminated_block_comment() {
        let err = tokenize("/* oops").unwrap_err();
        assert!(err.message.contains("unterminated"));
    }

    #[test]
    fn lexes_arrow_and_integers() {
        let tokens = tokenize("fn f() -> i32 { return 42; }").unwrap();
        assert!(tokens.iter().any(|t| matches!(t.kind, TokenKind::Arrow)));
        assert!(tokens.iter().any(|t| matches!(t.kind, TokenKind::Int(42))));
    }

    #[test]
    fn lexes_string_escapes() {
        let tokens = tokenize(r#""a\n\r\t\\\"b""#).unwrap();
        match &tokens[0].kind {
            TokenKind::Str(s) => assert_eq!(s, "a\n\r\t\\\"b"),
            other => panic!("expected string, got {other:?}"),
        }
    }

    #[test]
    fn rejects_unknown_string_escape() {
        let err = tokenize(r#""\x""#).unwrap_err();
        assert!(
            err.message.contains("unknown string escape"),
            "{}",
            err.message
        );
    }
}
