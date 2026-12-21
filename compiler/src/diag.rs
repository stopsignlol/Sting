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
