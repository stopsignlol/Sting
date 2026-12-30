//! M39 (Stage "Component", PLAN.md section 9): the self-hosted Sting lexer
//! under `selfhost/lexer/` is compiled with the `sting` binary (default C
//! backend) and its record stream is compared with the Rust oracle
//! `sting::lex::tokenize` on valid, malformed and Unicode inputs.
//!
//! The self-hosted driver has no argv access (Sting's slice has none), so one
//! driver is compiled per fixture: input and output paths are literal strings
//! in the generated driver. Sting's incremental cache (`<exe>.sting-inc`)
//! reuses the executable for identical sources, so the shared modules are
//! compiled once per path pair.
//!
//! Oracle mapping (documented in docs/SELFHOST_LEXER.md):
//!   T <tag> <hexstart> <hexend> <line> <col> <extra> <scan>
//!   E <code>  <hexstart> <hexend> <line> <col> <scan> <detail>
//! - `tag` is the TokenKind declaration index in compiler/src/lex.rs.
//! - hexstart/hexend are Span byte offsets (end exclusive), lowercase hex.
//! - line/col come from `sting::span::line_col(src, span.start)`.
//! - `<scan>` is hexend-hexstart; the test checks it equals the hex slice.
//! - extra: empty for keywords/punctuation/Eof, `_` for Unsupported,
//!   the name for Ident, the decimal value for Int, the decoded bytes as
//!   lowercase hex for Str.
//! - Error records use the oracle CompileError's span start/end and the
//!   oracle message (detail), with one documented deviation: where the
//!   oracle message embeds a non-ASCII character, the self-hosted lexer
//!   prints `u+<hex>` of its byte(s) instead.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sting::lex::{tokenize, Token, TokenKind};
use sting::span::line_col;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn sting_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sting"))
}

fn work_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "sting-m39-{}-{n}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sting_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// TokenKind declaration order in compiler/src/lex.rs. Must stay in lockstep
/// with that enum: the test fails loudly if a token is added or reordered.
fn kind_index(kind: &TokenKind) -> usize {
    match kind {
        TokenKind::Fn => 0,
        TokenKind::Let => 1,
        TokenKind::Mut => 2,
        TokenKind::Return => 3,
        TokenKind::If => 4,
        TokenKind::Else => 5,
        TokenKind::While => 6,
        TokenKind::Struct => 7,
        TokenKind::Enum => 8,
        TokenKind::Match => 9,
        TokenKind::Mod => 10,
        TokenKind::Pub => 11,
        TokenKind::Extern => 12,
        TokenKind::Trait => 13,
        TokenKind::Impl => 14,
        TokenKind::For => 15,
        TokenKind::SelfValue => 16,
        TokenKind::Comptime => 17,
        TokenKind::Spawn => 18,
        TokenKind::Requires => 19,
        TokenKind::Ensures => 20,
        TokenKind::Ident(_) => 21,
        TokenKind::Int(_) => 22,
        TokenKind::Str(_) => 23,
        TokenKind::Unsupported(_) => 24,
        TokenKind::LParen => 25,
        TokenKind::RParen => 26,
        TokenKind::LBrace => 27,
        TokenKind::RBrace => 28,
        TokenKind::LBracket => 29,
        TokenKind::RBracket => 30,
        TokenKind::Arrow => 31,
        TokenKind::FatArrow => 32,
        TokenKind::Colon => 33,
        TokenKind::ColonColon => 34,
        TokenKind::Dot => 35,
        TokenKind::Semi => 36,
        TokenKind::Comma => 37,
        TokenKind::Eq => 38,
        TokenKind::EqEq => 39,
        TokenKind::Ne => 40,
        TokenKind::Lt => 41,
        TokenKind::Le => 42,
        TokenKind::Gt => 43,
        TokenKind::Ge => 44,
        TokenKind::Plus => 45,
        TokenKind::Minus => 46,
        TokenKind::Star => 47,
        TokenKind::Slash => 48,
        TokenKind::Ampersand => 49,
        TokenKind::AmpAmp => 50,
        TokenKind::PipePipe => 51,
        TokenKind::Bang => 52,
        TokenKind::Break => 53,
        TokenKind::Continue => 54,
        TokenKind::Percent => 55,
        TokenKind::Bool => 56,
        TokenKind::True => 57,
        TokenKind::False => 58,
        TokenKind::Question => 59,
        TokenKind::Eof => 60,
        TokenKind::Pipe => 61,
        TokenKind::Caret => 62,
        TokenKind::DotDot => 63,
        TokenKind::In => 64,
        TokenKind::Float(_) => 65,
    }
}

const TAG_COUNT: usize = 65;

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_dec(s: &str) -> usize {
    usize::from_str_radix(s, 16).unwrap_or_else(|_| panic!("bad hex offset `{s}`"))
}

/// Render one token record from the oracle.
fn oracle_token_line(src: &str, tok: &Token) -> String {
    let start = tok.span.start as usize;
    let end = tok.span.end as usize;
    let (line, col) = line_col(src, start);
    let extra = match &tok.kind {
        TokenKind::Ident(s) => s.clone(),
        TokenKind::Int(n) => n.to_string(),
        TokenKind::Str(s) => hex(s.as_bytes()),
        TokenKind::Unsupported(_) => "_".to_string(),
        _ => String::new(),
    };
    format!(
        "T {} {:x} {:x} {} {} {} {:x}",
        kind_index(&tok.kind),
        start,
        end,
        line,
        col,
        extra,
        end - start
    )
}

/// Oracle error line in the self-hosted format: `E 0 <start> <end> <line>
/// <col> <scan> <detail>`. `detail` is the oracle message, with non-ASCII
/// characters rendered as `u+XX` per UTF-8 byte (documented deviation: the
/// self-hosted lexer has no UTF-8 decoder in this slice).
fn oracle_error_line(src: &str, err: &sting::diag::CompileError) -> String {
    let span = err.span.expect("lexer error has a span");
    let start = span.start as usize;
    let end = span.end as usize;
    let (line, col) = line_col(src, start);
    let detail = oracle_detail(&err.message);
    format!(
        "E 0 {:x} {:x} {} {} {:x} {}",
        start, end, line, col, end - start, detail
    )
}

/// Oracle message mapped to the self-hosted detail charset: printable ASCII
/// (0x20..0x7f) is kept; anything else (control characters the oracle embeds
/// in `unexpected character`/`unsupported syntax` messages, and non-ASCII
/// characters) becomes `u+XX` per UTF-8 byte. The self-hosted lexer does the
/// same in `push_ascii_char`.
fn oracle_detail(message: &str) -> String {
    let mut out = String::new();
    for c in message.chars() {
        if c.is_ascii() && (c as u32) >= 0x20 {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).as_bytes() {
                out.push_str(&format!("u+{:02x}", b));
            }
        }
    }
    out
}

/// Oracle output: token lines for a valid input, or the single error line
/// for an invalid one (the oracle's `tokenize` returns no partial tokens).
/// For an error input the self-hosted lexer additionally emits the tokens
/// before the error; those are checked by `check_prefix_is_oracle_tokens`.
fn oracle_records(src: &str) -> (Vec<String>, bool) {
    match tokenize(src) {
        Ok(tokens) => (tokens.iter().map(|t| oracle_token_line(src, t)).collect(), false),
        Err(err) => (vec![oracle_error_line(src, &err)], true),
    }
}

/// The oracle's token records for the longest prefix of `src` that ends
/// strictly before `err_start` and lexes completely. Because the oracle
/// reports the first lexical error, every prefix ending before err_start
/// lexes; the longest such prefix (walking back from err_start to a char
/// boundary not inside the error token) yields exactly the tokens before the
/// error. Trailing whitespace/comments contribute no tokens.
fn oracle_prefix_tokens(src: &str, err_start: usize) -> Vec<String> {
    let mut i = err_start.min(src.len());
    loop {
        if src.is_char_boundary(i) {
            if let Ok(tokens) = tokenize(&src[..i]) {
                // Drop the Eof: the self-hosted lexer stops at the error and
                // does not emit Eof.
                let toks: Vec<String> = tokens
                    .iter()
                    .filter(|t| !matches!(t.kind, TokenKind::Eof))
                    .map(|t| oracle_token_line(&src[..i], t))
                    .collect();
                return toks;
            }
        }
        if i == 0 {
            return Vec::new();
        }
        i -= 1;
    }
}

/// Check an error input: exit 1, the E line matches the oracle's error line
/// exactly, and the records before it are the oracle's tokens before the
/// error. Returns the self-hosted run.
fn check_error(tag: &str, src: &str) -> Run {
    let (expected, is_err) = oracle_records(src);
    assert!(is_err, "{tag}: oracle unexpectedly accepted input");
    let run = run_selfhost(tag, src.as_bytes());
    assert_eq!(run.code, Some(1), "{tag}: expected exit 1\n{}", run.raw);
    let got_err = run.lines.last().expect("E record");
    assert_eq!(
        got_err, &expected[0],
        "{tag}: error record differs from oracle\nself-hosted: {got_err}\noracle:      {}",
        expected[0]
    );
    let err_start = hex_dec(expected[0].split(' ').nth(2).unwrap());
    let prefix = oracle_prefix_tokens(src, err_start);
    assert_eq!(
        run.lines[..run.lines.len() - 1],
        prefix[..],
        "{tag}: tokens before the error differ\n{}",
        run.raw
    );
    check_record_invariants(src.as_bytes(), &run.lines[..run.lines.len() - 1], false);
    run
}

struct Run {
    code: Option<i32>,
    lines: Vec<String>,
    raw: String,
}

fn run_selfhost(tag: &str, src: &[u8]) -> Run {
    let dir = work_dir(tag);
    let inp = dir.join("in.sting");
    let outp = dir.join("out.txt");
    let exe = dir.join("lexer.exe");
    std::fs::write(&inp, src).unwrap();
    let tmpl = std::fs::read_to_string(repo_root().join("selfhost/lexer/driver.tmpl.sting")).unwrap();
    let driver_src = tmpl
        .replace("__IN__", &sting_path(&inp))
        .replace("__OUT__", &sting_path(&outp));
    std::fs::write(dir.join("driver.sting"), &driver_src).unwrap();
    for m in ["lexer.sting", "ops.sting"] {
        std::fs::copy(repo_root().join("selfhost/lexer").join(m), dir.join(m)).unwrap();
    }
    let compiled = Command::new(sting_bin())
        .arg(dir.join("driver.sting"))
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run sting");
    assert!(
        compiled.status.success(),
        "self-hosted lexer failed to build:\n{}{}",
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&exe).output().expect("run self-hosted lexer");
    let raw = String::from_utf8(std::fs::read(&outp).unwrap_or_default())
        .expect("self-hosted lexer output is ASCII");
    let lines = if raw.is_empty() {
        Vec::new()
    } else {
        raw.trim_end_matches('\n').split('\n').map(|s| s.to_string()).collect()
    };
    Run { code: run.status.code(), lines, raw }
}

/// Compare the self-hosted lexer output to the oracle on a valid input.
fn check_valid(tag: &str, src: &str) -> Vec<String> {
    let (expected, is_err) = oracle_records(src);
    assert!(!is_err, "{tag}: oracle unexpectedly failed on valid input");
    let run = run_selfhost(tag, src.as_bytes());
    assert_eq!(run.code, Some(0), "{tag}: exit code; raw:\n{}", run.raw);
    assert_eq!(
        run.lines, expected,
        "{tag}: records differ from oracle\nself-hosted:\n{}\nexpected:\n{}",
        run.raw,
        expected.join("\n")
    );
    // Independent structural checks that do not depend on the oracle:
    check_record_invariants(src.as_bytes(), &run.lines, false);
    run.lines
}

/// Check that hexstart/hexend are consistent with the line/col recomputed
/// from the input bytes, and that `scan` equals end-start. This is an
/// independent formula (not the Rust line_col function).
fn check_record_invariants(src: &[u8], lines: &[String], is_err: bool) {
    for line in lines {
        let parts: Vec<&str> = line.splitn(8, ' ').collect();
        let prefix = parts[0];
        assert_eq!(prefix, if is_err { "E" } else { "T" }, "record prefix: {line}");
        let (tag_s, start_s, end_s, line_s, col_s, scan_s) = (
            parts[1], parts[2], parts[3], parts[4], parts[5],
            if is_err { parts[6] } else { parts[7] },
        );
        let start = hex_dec(start_s);
        let end = hex_dec(end_s);
        assert!(start <= end && end <= src.len(), "span out of range: {line}");
        assert_eq!(hex_dec(scan_s), end - start, "scan mismatch: {line}");
        if !is_err {
            let tag: usize = tag_s.parse().unwrap();
            assert!(tag < TAG_COUNT, "tag out of range: {line}");
        }
        // independent line/col: 1-indexed; \r does not advance col; \n resets
        let mut ln = 1usize;
        let mut cl = 1usize;
        for &b in &src[..start] {
            if b == b'\n' {
                ln += 1;
                cl = 1;
            } else if b != b'\r' {
                cl += 1;
            }
        }
        assert_eq!(line_s.parse::<usize>().unwrap(), ln, "line mismatch: {line}");
        assert_eq!(col_s.parse::<usize>().unwrap(), cl, "col mismatch: {line}");
    }
}

#[test]
fn empty_input_is_just_eof() {
    let lines = check_valid("empty", "");
    assert_eq!(lines, vec!["T 60 0 0 1 1  0".to_string()]);
}

#[test]
fn every_keyword_and_operator_matches_oracle() {
    let src = "fn let mut return if else while struct enum match mod pub extern trait impl \
for self comptime spawn requires ensures break continue bool true false in \
foo _x x1 _ \
( ) { } [ ] -> => : :: . ; , = == != < <= > >= + - * / % & && || ! ? | ^ ..";
    let lines = check_valid("kinds", src);
    // 27 keywords + Ident(foo) + Ident(_x) + Ident(x1) + Ident(_) = 31 tokens
    // before the operators; 33 punctuation tokens; then Eof.
    assert_eq!(lines.len(), 31 + 33 + 1);
    assert!(lines.last().unwrap().starts_with("T 60 "));
    // `in` is tag 64 and `..` is tag 63 (appended after Caret = 62).
    assert!(lines[26].starts_with("T 64 "), "{}", lines[26]);
    assert!(lines[lines.len() - 2].starts_with("T 63 "), "{}", lines[lines.len() - 2]);
}

#[test]
fn bitwise_and_shift_tokens_match_oracle() {
    // Single `|` is tag 61, `^` is tag 62; `||` stays 51. `<<`/`>>` are
    // adjacent `<`/`>` tokens (41 41 / 43 43), not new tokens.
    let src = "a | b ^ c || d & e << f >> g";
    let lines = check_valid("bitwise", src);
    assert!(lines[1].starts_with("T 61 "), "{}", lines[1]);
    assert!(lines[3].starts_with("T 62 "), "{}", lines[3]);
    assert!(lines[5].starts_with("T 51 "), "{}", lines[5]);
    assert!(lines[7].starts_with("T 49 "), "{}", lines[7]);
    assert!(lines[9].starts_with("T 41 "), "{}", lines[9]);
    assert!(lines[10].starts_with("T 41 "), "{}", lines[10]);
    assert!(lines[12].starts_with("T 43 "), "{}", lines[12]);
    assert!(lines[13].starts_with("T 43 "), "{}", lines[13]);
}

#[test]
fn unsupported_words_are_unsupported_tokens() {
    let src = "as async await box const crate dyn i64 loop \
macro move ref Self static super try type typeof u32 u64 union unsafe use usize where yield \
fn attempt truly";
    let lines = check_valid("unsupported", src);
    let unsupported: Vec<&String> = lines.iter().filter(|l| l.starts_with("T 24 ")).collect();
    assert_eq!(unsupported.len(), 26, "oracle UNSUPPORTED list has 26 words");
    // `attempt`, `truly`, `fn` are not reserved words
    assert!(lines.iter().any(|l| l.starts_with("T 21 ") && l.contains(" attempt ")));
    assert!(lines.iter().any(|l| l.starts_with("T 21 ") && l.contains(" truly ")));
    assert!(lines.iter().any(|l| l.starts_with("T 0 ") && l.ends_with("  2")));
}

#[test]
fn dotdot_and_in_match_oracle_and_float_still_errors() {
    // `0..n` lexes as Int DotDot Ident, not a float literal; `0..=n` is
    // Int DotDot Eq Ident (tags 63 then 38); `in` is tag 64.
    let lines = check_valid("range_excl", "for i in 0..n { }");
    assert!(lines[0].starts_with("T 15 "), "{}", lines[0]);
    assert!(lines[1].starts_with("T 21 ") && lines[1].contains(" i "), "{}", lines[1]);
    assert!(lines[2].starts_with("T 64 6 8 1 7 "), "{}", lines[2]);
    assert!(lines[3].starts_with("T 22 ") && lines[3].contains(" 0 "), "{}", lines[3]);
    assert!(lines[4].starts_with("T 63 "), "{}", lines[4]);
    assert!(lines[5].starts_with("T 21 ") && lines[5].contains(" n "), "{}", lines[5]);

    let incl = check_valid("range_incl", "0..=3");
    assert!(incl[1].starts_with("T 63 "), "{}", incl[1]);
    assert!(incl[2].starts_with("T 38 "), "{}", incl[2]);

    let spaced = check_valid("range_spaced", "0 .. n 0 . . n");
    assert!(spaced[1].starts_with("T 63 "), "{}", spaced[1]);
    assert!(spaced[4].starts_with("T 35 "), "{}", spaced[4]);
    assert!(spaced[5].starts_with("T 35 "), "{}", spaced[5]);

    check_error("float_still_err", "3.14");
    check_error("float_after_range", "0..1.5");
}

#[test]
fn identifiers_are_ascii_letters_digits_underscore() {
    let src = "_ __ a1 _0 Z z9 snake_case NaCl";
    let lines = check_valid("idents", src);
    assert_eq!(lines.len(), 9);
}

#[test]
fn integers_decimal_values_and_span() {
    let src = "0 1 7 10 42 2147483647 000123";
    let lines = check_valid("ints", src);
    assert_eq!(lines.len(), 8);
    assert!(lines[5].starts_with("T 22 ") && lines[5].contains(" 2147483647 "));
    assert!(lines[6].starts_with("T 22 ") && lines[6].contains(" 123 "));
}

#[test]
fn integer_overflow_reports_error_with_span() {
    let src = "x = 2147483648;";
    let run = check_error("intovf", src);
    // tokens before the error are kept, then the E record
    assert_eq!(run.lines.len(), 3, "raw:\n{}", run.raw);
    assert!(run.lines[0].starts_with("T 21 "));
    assert!(run.lines[1].starts_with("T 38 "));
    assert_eq!(
        run.lines[2].split(' ').take(6).collect::<Vec<_>>(),
        vec!["E", "0", "4", "e", "1", "5"]
    );
    assert!(run.lines[2].ends_with("integer literal `2147483648` does not fit in i32"), "{}", run.lines[2]);
    check_valid("int_max_ok", "2147483647 0 00");
    check_error("intovf2", "99999999999999999999");
}

#[test]
fn string_escapes_decode_to_hex() {
    let src = r#""a\n\r\t\\\"b" "plain" """#;
    let lines = check_valid("strings", src);
    assert!(lines[0].contains(" 610a0d095c2262 "), "{}", lines[0]);
    assert!(lines[1].ends_with(" 706c61696e 7"), "{}", lines[1]);
    assert!(lines[2].ends_with("  2"), "{}", lines[2]);
}

#[test]
fn string_escape_errors_match_oracle() {
    // unknown escape: span covers `\q`, message embeds `q`
    let run = check_error("esc", "let s: str = \"\\q\";");
    assert!(run.lines.last().unwrap().contains("unknown string escape `\\q`"));
    // unterminated at end of line
    check_error("unterm_line", "f(\"abc\n)");
    // unterminated at EOF
    check_error("unterm_eof", "\"abc");
    // backslash-newline
    check_error("unterm_bs", "\"a\\\nb\"");
    // backslash CR
    check_error("unterm_bs_cr", "\"a\\\rb\"");
    // backslash at EOF
    check_error("unterm_bs_eof", "\"a\\");
    // adjacent strings and escapes next to each other
    check_valid("esc_adjacent", "\"\\n\" \"\\t\" \"\\\\\" \"\\\"\"");
}

#[test]
fn line_comments_and_nested_block_comments() {
    let src = "fn // line comment\n/* block /* nested */ still */ main /*x*/ () // trailing";
    let lines = check_valid("comments", src);
    assert_eq!(lines.len(), 5); // fn main ( ) Eof
    check_valid("nest3", "/* /* /* deep */ */ */ x");
    check_valid("comment_eof_line", "// no newline");
    check_valid("comment_star", "/***/ x /*/ not a close */ y");
    check_valid("comment_tokens", "a/*b*/c");
    check_valid("comment_slash_star_close", "/**/");
    check_valid("comment_lone_slash", "/ /");
    check_valid("comment_slash_not_comment", "a / b / c");
    check_valid("comment_star_slash_in_line", "// /* not opened\nx");
    check_valid("comment_slash_slash_in_block", "/* // */ x");
    check_valid("comment_trailing_slash_block", "/*/ */ x");
}

#[test]
fn unterminated_block_comment_is_error() {
    for (tag, src) in [
        ("blk1", "/* oops"),
        ("blk2", "x /* oops /* nested */"),
        ("blk3", "/*/"),
        ("blk4", "/* /* */ "),
    ] {
        let run = check_error(tag, src);
        let last = run.lines.last().unwrap();
        assert!(last.contains("unterminated block comment"), "{tag}: {last}");
    }
}

#[test]
fn crlf_and_cr_line_endings_follow_line_col_rules() {
    // \r\n advances one line; \r alone does not move the column but also
    // does not start a new line (span::line_col).
    let src = "a\r\nb\rc\nd";
    check_valid("crlf", src);
    let lines = check_valid("crlf2", src);
    // `b` is at line 2 col 1, `c` at line 2 col 2 (\r does not move col), `d` at line 3 col 1
    assert!(lines[1].starts_with("T 21 3 4 2 1 "), "{}", lines[1]);
    assert!(lines[2].starts_with("T 21 5 6 2 2 "), "{}", lines[2]);
    assert!(lines[3].starts_with("T 21 7 8 3 1 "), "{}", lines[3]);
    // a line comment ends at \n only; \r is consumed as part of the comment
    check_valid("comment_crlf", "// c\r\nx\r\n// d\ry\nz");
}

#[test]
fn mixed_whitespace_tabs_and_formfeed() {
    // space, tab, \n, \r are whitespace; form feed (0x0c) is NOT (error)
    let lines = check_valid("ws", "\t \r\n  a\tb\r c");
    assert_eq!(lines.len(), 4);
    // form feed is an "unexpected character" error: the oracle message for
    // U+000C is ASCII (the backtick-quoted char is one ASCII byte 0x0c), so
    // the E line is compared exactly.
    check_error("ff", "a\x0cb");
}

#[test]
fn unexpected_and_unsupported_ascii_bytes() {
    // Every printable ASCII byte that is not part of any token must be
    // rejected exactly like the oracle, with the same span and message.
    // Printable bytes are the ones the oracle's message embeds; both sides
    // see the same character.
    for b in 0x20u8..0x7f {
        let src = format!("a {} b", b as char);
        let (_, is_err) = oracle_records(&src);
        let run = run_selfhost(&format!("ascii_{b:02x}"), src.as_bytes());
        if is_err {
            assert_eq!(run.code, Some(1), "byte 0x{b:02x} should be an error\n{}", run.raw);
            let (expected, _) = oracle_records(&src);
            assert_eq!(run.lines.last().unwrap(), &expected[0], "byte 0x{b:02x}");
        } else {
            assert_eq!(run.code, Some(0), "byte 0x{b:02x} should lex\n{}", run.raw);
            let expected = tokenize(&src).unwrap();
            assert_eq!(run.lines.len(), expected.len(), "byte 0x{b:02x}");
        }
    }
    // Control bytes below 0x20 other than \t \n \r are errors too. The
    // oracle message embeds the raw control character, so the self-hosted
    // detail writes `u+XX` instead (documented deviation): compare the
    // position fields and the message prefix only.
    for b in 0x00u8..0x20 {
        if b == b'\t' || b == b'\n' || b == b'\r' {
            continue;
        }
        // skip bytes that cannot be an error: none below 0x20 except ws
        let src = [b'a', b, b'b'];
        let src_str = String::from_utf8_lossy(&src).into_owned();
        let (expected, is_err) = oracle_records(&src_str);
        assert!(is_err, "control byte 0x{b:02x}");
        let run = run_selfhost(&format!("ctrl_{b:02x}"), &src);
        assert_eq!(run.code, Some(1), "control byte 0x{b:02x} should be an error\n{}", run.raw);
        let got = run.lines.last().unwrap();
        assert_eq!(got, &expected[0], "control byte 0x{b:02x}");
        assert!(got.contains("unexpected character `"), "control byte 0x{b:02x}: {got}");
    }
}

#[test]
fn error_spans_and_messages_match_oracle_for_ascii_errors() {
    let cases: &[(&str, &str)] = &[
        ("char_lit", "'a'"),
        ("hex", "0x10"),
        ("hex_u", "0Xff"),
        ("bin", "0b1"),
        ("oct", "0o7"),
        ("suffix", "123abc"),
        ("suffix_us", "1_000"),
        ("float", "3.14"),
        ("hash", "#"),
        ("at", "@"),
        ("dollar", "$"),
        ("backslash", "\\"),
        ("tilde", "~"),
        ("backtick", "`"),
        ("semicolon_ok_then_err", "let x: i32 = 1; ~"),
    ];
    for (tag, src) in cases {
        check_error(tag, src);
    }
}

#[test]
fn unicode_inputs_error_at_first_non_ascii_byte_with_byte_spans() {
    // Each non-ASCII byte is rejected where it appears; the oracle rejects
    // the first byte of a multi-byte character. The self-hosted lexer never
    // decodes UTF-8, so spans are byte offsets. The E line's position
    // fields (start, end, line, col, scan) match the oracle exactly. The
    // detail differs for non-ASCII bytes: the oracle embeds the decoded
    // character in backticks, the self-hosted lexer writes the oracle
    // message without that character (the oracle's message for a non-ASCII
    // byte is `non-ASCII character; identifiers must be ASCII`, which
    // contains no character). See docs/SELFHOST_LEXER.md.
    let cases: &[(&str, &[u8])] = &[
        ("ident_ascii_prefix", "caf\u{e9}".as_bytes()),
        ("ident_before_nonascii", "a\u{4e2d}b".as_bytes()),
        ("bom", "\u{feff}fn".as_bytes()),
        ("nonascii_after_tokens", "fn main() { \u{3bb} }".as_bytes()),
    ];
    // Both oracle and self-hosted lexer allow valid UTF-8 bytes inside strings
    // and comments (token-start check rejects non-ASCII identifiers/symbols).
    for (tag, src) in [
        ("nonascii_in_string", "\"h\u{e9}llo\""),
        ("nonascii_in_comment", "// caf\u{e9}\nfn"),
        ("nonascii_in_block_comment", "/* \u{1f600} */ fn"),
    ] {
        check_valid(tag, src);
    }
    for (tag, src) in cases {
        let src_str = String::from_utf8_lossy(src);
        let (expected, is_err) = oracle_records(&src_str);
        assert!(is_err, "{tag}: oracle should reject");
        let run = run_selfhost(tag, src);
        assert_eq!(run.code, Some(1), "{tag}: {}\n{}", run.raw, expected.join("\n"));
        let exp_err = expected.last().unwrap();
        let got_err = run.lines.last().unwrap();
        assert_eq!(
            got_err.split(' ').take(6).collect::<Vec<_>>(),
            exp_err.split(' ').take(6).collect::<Vec<_>>(),
            "{tag}: error position differs"
        );
        // the oracle's message for a non-ASCII byte contains no character:
        // the full E line must match the oracle exactly
        assert_eq!(got_err, exp_err, "{tag}: error detail differs");
        check_record_invariants(src, &run.lines[..run.lines.len() - 1], false);
        check_record_invariants(src, &run.lines[run.lines.len() - 1..], true);
    }
}

#[test]
fn unicode_before_tokens_is_not_skipped() {
    // A non-ASCII byte after a valid token is an error at that byte; tokens
    // before it are kept and match the oracle.
    let run = run_selfhost("uni_after", "fn \u{e9}".as_bytes());
    assert_eq!(run.code, Some(1));
    assert_eq!(run.lines.len(), 2);
    assert!(run.lines[0].starts_with("T 0 "));
    assert_eq!(run.lines[1].split(' ').take(3).collect::<Vec<_>>(), vec!["E", "0", "3"]);
    // `flag` (a valid identifier) comes before the error in `flag é`
    let run2 = run_selfhost("uni_ident_then_error", "flag \u{e9}".as_bytes());
    assert_eq!(run2.code, Some(1));
    assert_eq!(run2.lines.len(), 2);
    assert!(run2.lines[0].starts_with("T 21 0 4 1 1 flag "));
    assert_eq!(run2.lines[1].split(' ').take(6).collect::<Vec<_>>(), vec!["E", "0", "5", "7", "1", "6"]);
}

#[test]
fn all_tokens_of_a_real_sample_file_match_oracle() {
    let samples = [
        "mod util;\n\nstruct Point { x: i32, y: i32 }\n\nfn add(a: i32, b: i32) -> i32 requires a >= 0 ensures result >= 0 {\n    return a + b;\n}\n\nfn main() -> i32 {\n    let mut p: Point = Point { x: 1, y: 2 };\n    let s: str = \"hi\\n\";\n    if p.x != 0 && !(p.y == 0) || false {\n        while p.y < 10 { p.y = p.y + 1; }\n    }\n    match p.x { 0 => { return 0; } _ => { } }\n    return util::f::<i32>(p.x);\n}\n",
        "enum E { A, B(i32), C { x: i32 } }\nimpl Tr for P { fn go(self) -> i32 { return 1; } }\nextern \"C\" fn putchar(c: i32) -> i32;\nlet a: [i32; 3] = [1, 2, 3];\nlet b: [i32] = &a;\ncomptime(1 + 2) spawn job() self.comptime\n",
        "/* nested /* comment */ ok */ // line\nfn f() -> i32 { return 1; }\r\n",
        "x = a - > b - 1;\ny = a -> b;\nz = x => y;\nw = a::b;\nv = a:b;\nu = & & x;\nr = a < = b;\ns = a > = b;\nq = a = = b;\np = a ! = b;\no = ! = a;\nn = a || b;\nm = a && b;\nb1 = a | b;\nb2 = a ^ b;\nb3 = (a << 2) | (b >> 1);\nb4 = a < < b; b5 = a > > b;\n",
    ];
    for (i, src) in samples.iter().enumerate() {
        check_valid(&format!("sample{i}"), src);
    }
}

#[test]
fn selfhost_lexer_source_files_lex_identically_to_oracle() {
    // Meta check: the self-hosted lexer's own sources are valid Sting and
    // lex identically under the oracle and the self-hosted lexer.
    for name in ["lexer.sting", "ops.sting", "driver.tmpl.sting"] {
        let path = repo_root().join("selfhost/lexer").join(name);
        let src = std::fs::read_to_string(&path).unwrap();
        check_valid(&format!("self_{}", name.replace('.', "_")), &src);
    }
}
