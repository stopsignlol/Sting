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
    /// Decimal integer literal magnitude. The legacy M39 oracle `tokenize`
    /// accepts `0..=i32::MAX`; the compiler frontend `tokenize_i64` accepts
    /// `0..=9223372036854775808` (`|i64::MIN|`, folded by the parser) and
    /// `tokenize_u64` accepts the full `u64` range `0..=18446744073709551615`
    /// (larger magnitudes are `u64::MAX`, which the checker only accepts in a
    /// `u64` context; the parser rejects magnitudes above `i64::MAX + 1` in
    /// any negative position).
    Int(u64),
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
    AmpAmp,
    PipePipe,
    Bang,
    Break,
    Continue,
    Percent,
    Bool,
    True,
    False,
    Question,
    Eof,
    /// Single `|` (bitwise or). `||` remains `PipePipe`.
    Pipe,
    /// `^` (bitwise xor).
    Caret,
    /// `..` (half-open range in `for i in START..END`; `..=` lexes as
    /// `DotDot` followed by `Eq`).
    DotDot,
    /// `in` keyword (only used in `for i in START..END`).
    In,
    /// Floating-point literal (M61, frontend `tokenize_u64` only).
    Float(f64),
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
            TokenKind::AmpAmp => "`&&`".into(),
            TokenKind::PipePipe => "`||`".into(),
            TokenKind::Bang => "`!`".into(),
            TokenKind::Break => "`break`".into(),
            TokenKind::Continue => "`continue`".into(),
            TokenKind::Percent => "`%`".into(),
            TokenKind::Bool => "`bool`".into(),
            TokenKind::True => "`true`".into(),
            TokenKind::False => "`false`".into(),
            TokenKind::Question => "`?`".into(),
            TokenKind::Eof => "end of file".into(),
            TokenKind::Pipe => "`|`".into(),
            TokenKind::Caret => "`^`".into(),
            TokenKind::DotDot => "`..`".into(),
            TokenKind::In => "`in`".into(),
            TokenKind::Float(v) => format!("float `{v}`"),
        }
    }
}

const UNSUPPORTED: &[&str] = &[
    "as", "async", "await", "box", "const", "crate",
    "dyn", "i64", "loop", "macro", "move", "ref",
    "Self", "static", "super", "try", "type", "typeof", "u32", "u64",
    "union", "unsafe", "use", "usize", "where", "yield",
];

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    /// Highest decimal literal magnitude accepted; `i32::MAX` for the legacy
    /// M39 self-hosted-lexer oracle (`tokenize`), `|i64::MIN|` for the
    /// compiler frontend (`tokenize_i64`), `u64::MAX` for `tokenize_u64`.
    /// `None` means the full `u64` literal range (only a magnitude beyond
    /// `u64::MAX` overflows).
    max_int: Option<u64>,
    overflow_ty: &'static str,
    allow_radix_and_sep: bool,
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
                    self.bump();
                    TokenKind::DotDot
                } else {
                    TokenKind::Dot
                }
            }
            ';' => TokenKind::Semi,
            ',' => TokenKind::Comma,
            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,
            '?' => TokenKind::Question,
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
                    TokenKind::Bang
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
            '&' => {
                if self.peek() == Some('&') {
                    self.bump();
                    TokenKind::AmpAmp
                } else {
                    TokenKind::Ampersand
                }
            }
            '|' => {
                if self.peek() == Some('|') {
                    self.bump();
                    TokenKind::PipePipe
                } else {
                    TokenKind::Pipe
                }
            }
            '^' => TokenKind::Caret,
            // Reuse the contextual tag, leaving the M39 oracle unchanged.
            '#' if self.max_int.is_none() && self.peek() == Some('[') => TokenKind::Unsupported("#".into()),
            '#' | '@' | '$' | '\\' | '~' => {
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
            "in" => TokenKind::In,
            "self" => TokenKind::SelfValue,
            "comptime" => TokenKind::Comptime,
            "spawn" => TokenKind::Spawn,
            "requires" => TokenKind::Requires,
            "ensures" => TokenKind::Ensures,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "bool" => TokenKind::Bool,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            other if UNSUPPORTED.contains(&other) => TokenKind::Unsupported(other.to_string()),
            other => TokenKind::Ident(other.to_string()),
        };
        Ok(Token {
            kind,
            span: Span::new(start, self.pos),
        })
    }

    fn number(&mut self, start: usize) -> Result<Token, CompileError> {
        let is_zero = self.src.as_bytes()[start] == b'0';
        if self.allow_radix_and_sep && is_zero {
            if let Some(prefix) = self.peek_at(1) {
                if matches!(prefix, 'x' | 'X' | 'b' | 'B' | 'o' | 'O') {
                    let radix = match prefix {
                        'x' | 'X' => 16,
                        'b' | 'B' => 2,
                        _ => 8,
                    };
                    let base_name = match radix {
                        16 => "hexadecimal",
                        2 => "binary",
                        _ => "octal",
                    };
                    self.bump(); // consume '0'
                    self.bump(); // consume x/X/b/B/o/O
                    let mut digits = String::new();
                    while let Some(c) = self.peek() {
                        if c == '_' {
                            self.bump();
                            continue;
                        }
                        if c.is_digit(radix) {
                            digits.push(c);
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    if let Some(c) = self.peek() {
                        if c.is_ascii_alphanumeric() {
                            return Err(self.error(
                                start,
                                self.pos + 1,
                                format!("invalid {base_name} integer literal"),
                            ));
                        }
                        if c == '.' && self.peek_at(1) != Some('.') {
                            return Err(self.error(
                                start,
                                self.pos + 1,
                                "unsupported syntax: floating-point literals are not in this compiler slice",
                            ));
                        }
                    }
                    if digits.is_empty() {
                        return Err(self.error(
                            start,
                            self.pos,
                            format!("expected digits in {base_name} integer literal"),
                        ));
                    }
                    let span = Span::new(start, self.pos);
                    return match u64::from_str_radix(&digits, radix) {
                        Ok(n) if self.max_int.is_none_or(|m| n <= m) => Ok(Token {
                            kind: TokenKind::Int(n),
                            span,
                        }),
                        _ => Err(self.error(
                            start,
                            self.pos,
                            format!(
                                "integer literal `{}` does not fit in {}",
                                &self.src[start..self.pos],
                                self.overflow_ty
                            ),
                        )),
                    };
                }
            }
        }
        let mut digits = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                digits.push(c);
                self.bump();
            } else if self.allow_radix_and_sep && c == '_' {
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
            if self.allow_radix_and_sep && matches!(c, 'e' | 'E') {
                digits.push('e');
                self.bump();
                if let Some(sign) = self.peek() {
                    if sign == '+' || sign == '-' {
                        digits.push(sign);
                        self.bump();
                    }
                }
                let mut edigits = 0usize;
                while let Some(ec) = self.peek() {
                    if ec.is_ascii_digit() {
                        digits.push(ec);
                        edigits += 1;
                        self.bump();
                    } else if ec == '_' {
                        self.bump();
                    } else {
                        break;
                    }
                }
                if edigits == 0 {
                    return Err(self.error(start, self.pos, "expected digits in float exponent"));
                }
                let span = Span::new(start, self.pos);
                return match digits.parse::<f64>() {
                    Ok(v) if v.is_finite() => Ok(Token {
                        kind: TokenKind::Float(v),
                        span,
                    }),
                    _ => Err(self.error(
                        start,
                        self.pos,
                        format!(
                            "floating-point literal `{}` is out of range for `f64`",
                            &self.src[start..self.pos]
                        ),
                    )),
                };
            }
            if c.is_ascii_alphabetic() || c == '_' {
                return Err(self.error(
                    start,
                    self.pos + 1,
                    "invalid integer suffix",
                ));
            }
            if c == '.' && self.peek_at(1) != Some('.') {
                // A single `.` after digits is a float literal; `..` starts
                // the range operator (`0..n` = Int(0) DotDot Ident(n)).
                if !self.allow_radix_and_sep {
                    return Err(self.error(
                        start,
                        self.pos + 1,
                        "unsupported syntax: floating-point literals are not in this compiler slice",
                    ));
                }
                digits.push('.');
                self.bump(); // consume '.'
                let mut frac = 0usize;
                while let Some(fc) = self.peek() {
                    if fc.is_ascii_digit() {
                        digits.push(fc);
                        frac += 1;
                        self.bump();
                    } else if fc == '_' {
                        self.bump();
                    } else {
                        break;
                    }
                }
                if frac == 0 {
                    return Err(self.error(
                        start,
                        self.pos,
                        "expected digits after decimal point in float literal",
                    ));
                }
                if matches!(self.peek(), Some('e' | 'E')) {
                    digits.push('e');
                    self.bump();
                    if let Some(sign) = self.peek() {
                        if sign == '+' || sign == '-' {
                            digits.push(sign);
                            self.bump();
                        }
                    }
                    let mut edigits = 0usize;
                    while let Some(ec) = self.peek() {
                        if ec.is_ascii_digit() {
                            digits.push(ec);
                            edigits += 1;
                            self.bump();
                        } else if ec == '_' {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    if edigits == 0 {
                        return Err(self.error(
                            start,
                            self.pos,
                            "expected digits in float exponent",
                        ));
                    }
                }
                if let Some(tc) = self.peek() {
                    if tc.is_ascii_alphanumeric() || tc == '_' {
                        return Err(self.error(
                            start,
                            self.pos + 1,
                            "invalid floating-point suffix",
                        ));
                    }
                }
                let span = Span::new(start, self.pos);
                return match digits.parse::<f64>() {
                    Ok(v) if v.is_finite() => Ok(Token {
                        kind: TokenKind::Float(v),
                        span,
                    }),
                    _ => Err(self.error(
                        start,
                        self.pos,
                        format!(
                            "floating-point literal `{}` is out of range for `f64`",
                            &self.src[start..self.pos]
                        ),
                    )),
                };
            }
        }
        let text = &self.src[start..self.pos];
        let span = Span::new(start, self.pos);
        // Literal magnitudes are lexed as unsigned 64-bit values so that
        // `-9223372036854775808` can be recognized by the parser.
        match digits.parse::<u64>() {
            Ok(n) if self.max_int.is_none_or(|m| n <= m) => Ok(Token {
                kind: TokenKind::Int(n),
                span,
            }),
            _ => Err(self.error(
                start,
                self.pos,
                format!("integer literal `{text}` does not fit in {}", self.overflow_ty),
            )),
        }
    }
}

fn tokenize_with_max(
    src: &str,
    max_int: Option<u64>,
    overflow_ty: &'static str,
    allow_radix_and_sep: bool,
) -> Result<Vec<Token>, CompileError> {
    let mut lexer = Lexer {
        src,
        pos: 0,
        max_int,
        overflow_ty,
        allow_radix_and_sep,
    };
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

/// Legacy lexer entry point kept in lockstep with the self-hosted lexer
/// (`selfhost/lexer`): rejects decimal literals above `i32::MAX` and
/// rejects hex/binary/octal literals and `_` separators.
pub fn tokenize(src: &str) -> Result<Vec<Token>, CompileError> {
    tokenize_with_max(src, Some(i32::MAX as u64), "i32", false)
}

/// Lexer kept for M55 callers/tests: accepts decimal literal magnitudes up
/// to 9223372036854775808 (`|i64::MIN|`). The compiler frontend uses
/// `tokenize_u64`, which also accepts the `i64::MAX + 1 ..= u64::MAX` range
/// for `u64` literals (M57).
pub fn tokenize_i64(src: &str) -> Result<Vec<Token>, CompileError> {
    tokenize_with_max(src, Some(9_223_372_036_854_775_808), "i64", false)
}

/// Lexer used by the compiler frontend (M57/M59). Accepts decimal, hex
/// (`0x`), binary (`0b`), and octal (`0o`) integer literals with optional `_`
/// separators up to `u64::MAX` (18446744073709551615). The legacy M39 oracle
/// `tokenize` remains untouched so the self-hosted lexer stays in lockstep.
pub fn tokenize_u64(src: &str) -> Result<Vec<Token>, CompileError> {
    tokenize_with_max(src, None, "u64", true)
}

/// Lexer kept for M58 callers/tests: accepts decimal literal magnitudes up to
/// `u32::MAX` (4294967295). The compiler frontend uses `tokenize_u64`, which
/// covers the full `u32` range as well as `u64`/`i64` literals; `u32` itself
/// stays in the `Unsupported` word list (parser-recognized in type position)
/// so the legacy token stream remains in lockstep with the selfhost lexer.
pub fn tokenize_u32(src: &str) -> Result<Vec<Token>, CompileError> {
    tokenize_with_max(src, Some(u32::MAX as u64), "u32", false)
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

    #[test]
    fn lexes_logical_tokens_and_distinguishes_borrow() {
        let tokens = tokenize("a && b || !c & d != e").unwrap();
        let kinds: Vec<_> = tokens.iter().map(|t| t.kind.clone()).collect();
        assert!(matches!(kinds[1], TokenKind::AmpAmp));
        assert!(matches!(kinds[3], TokenKind::PipePipe));
        assert!(matches!(kinds[4], TokenKind::Bang));
        assert!(matches!(kinds[6], TokenKind::Ampersand));
        assert!(matches!(kinds[8], TokenKind::Ne));
    }

    #[test]
    fn lexes_single_pipe_and_caret() {
        let tokens = tokenize("a | b ^ c || d").unwrap();
        let kinds: Vec<_> = tokens.iter().map(|t| t.kind.clone()).collect();
        assert!(matches!(kinds[1], TokenKind::Pipe));
        assert!(matches!(kinds[3], TokenKind::Caret));
        assert!(matches!(kinds[5], TokenKind::PipePipe));
    }

    #[test]
    fn shift_operators_lex_as_adjacent_angle_tokens() {
        let tokens = tokenize("a << b >> c").unwrap();
        let kinds: Vec<_> = tokens.iter().map(|t| t.kind.clone()).collect();
        assert!(matches!(kinds[1], TokenKind::Lt) && matches!(kinds[2], TokenKind::Lt));
        assert!(matches!(kinds[4], TokenKind::Gt) && matches!(kinds[5], TokenKind::Gt));
        assert_eq!(tokens[1].span.end, tokens[2].span.start);
        assert_eq!(tokens[4].span.end, tokens[5].span.start);
    }

    #[test]
    fn tilde_stays_unsupported() {
        let err = tokenize("~x").unwrap_err();
        assert!(err.message.contains("`~`"), "{}", err.message);
    }
}
