use std::fmt;
use std::io::{self, Write};
use std::path::Path;

use crate::span::{line_col, Span};

#[derive(Debug)]
pub struct CompileError {
    pub message: String,
    pub span: Option<Span>,
    pub file: String,
    pub src: Option<String>,
}

impl CompileError {
    pub fn at(file: impl Into<String>, src: &str, span: Span, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: Some(span),
            file: file.into(),
            src: Some(src.to_string()),
        }
    }

    pub fn message(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: None,
            file: String::new(),
            src: None,
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("error: ");
        out.push_str(&self.message);
        out.push('\n');
        if let (Some(span), Some(src)) = (self.span, self.src.as_deref()) {
            let (line, col) = line_col(src, span.start as usize);
            let file = if self.file.is_empty() {
                "<input>"
            } else {
                &self.file
            };
            out.push_str(&format!(" --> {}:{}:{}\n", file, line, col));
            if let Some(src_line) = src.lines().nth(line.saturating_sub(1) as usize) {
                out.push_str(&format!("  {line} | {src_line}\n"));
                let gutter = 4 + line.to_string().len();
                let mut caret_line = " ".repeat(gutter);
                caret_line.push('|');
                caret_line.push(' ');
                let col_idx = col.saturating_sub(1) as usize;
                caret_line.push_str(&" ".repeat(col_idx));
                caret_line.push('^');
                out.push_str(&caret_line);
                out.push('\n');
            }
        }
        out
    }

    pub fn emit(&self) {
        let _ = writeln!(io::stderr(), "{}", self.render().trim_end());
    }

    /// One JSON object: file, line, column, severity, message.
    pub fn render_json(&self) -> String {
        let (line, column) = match (self.span, self.src.as_deref()) {
            (Some(span), Some(src)) => line_col(src, span.start as usize),
            _ => (0, 0),
        };
        let file = if self.file.is_empty() {
            "<input>"
        } else {
            &self.file
        };
        format!(
            "{{\"file\":{},\"line\":{},\"column\":{},\"severity\":\"error\",\"message\":{}}}",
            json_string(file),
            line,
            column,
            json_string(&self.message)
        )
    }

    pub fn emit_json(&self) {
        let _ = writeln!(io::stderr(), "{}", self.render_json());
    }
}

pub fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render())
    }
}

impl std::error::Error for CompileError {}

pub fn io_error(path: &Path, err: io::Error) -> CompileError {
    CompileError::message(format!("{}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn json_includes_line_column_severity() {
        let src = "fn main() -> i32 { return x; }\n";
        let err = crate::check_source("t.sting", src).unwrap_err();
        let j = err.render_json();
        assert!(j.contains("\"file\":\"t.sting\""), "{j}");
        assert!(j.contains("\"line\":1"), "{j}");
        assert!(j.contains("\"column\":"), "{j}");
        assert!(j.contains("\"severity\":\"error\""), "{j}");
        assert!(j.contains("\"message\":"), "{j}");
        assert!(!j.contains("\n"), "one object per diagnostic, got {j}");
    }
}
