//! Zero-dependency stdio JSON-RPC 2.0 Language Server for Sting (`sting lsp`).
//!
//! Supports `initialize`, `initialized`, `shutdown`, `exit`,
//! `textDocument/{didOpen,didChange,didSave,didClose}` -> `publishDiagnostics`,
//! `textDocument/formatting`, `textDocument/documentSymbol`,
//! `textDocument/hover`, and `textDocument/definition`.

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use crate::ast::{Item, TypeKind};
use crate::diag::json_string;
use crate::span::Span;

const MAX_CONTENT_LEN: usize = 16 * 1024 * 1024;
const MAX_HEADER_LINE: usize = 8192;
const MAX_JSON_DEPTH: usize = 64;

/// Run the LSP server over process stdin/stdout.
pub fn run_stdio() -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    run_io(stdin.lock(), stdout.lock())
}

/// Run the LSP server over arbitrary buffered reader/writer streams.
pub fn run_io<R: BufRead, W: Write>(mut reader: R, mut writer: W) -> i32 {
    let mut state = LspState {
        docs: HashMap::new(),
        shutdown_requested: false,
        exited: false,
        exit_code: 0,
    };

    loop {
        let payload = match read_frame(&mut reader) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return if state.shutdown_requested { 0 } else { state.exit_code },
            Err(msg) => {
                let _ = write_frame(
                    &mut writer,
                    &format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32700,\"message\":{}}}}}",
                        json_string(&msg)
                    ),
                );
                return 1;
            }
        };

        let text = match std::str::from_utf8(&payload) {
            Ok(s) => s,
            Err(_) => {
                let _ = write_frame(
                    &mut writer,
                    "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"invalid UTF-8\"}}",
                );
                continue;
            }
        };

        let msg = match parse_json(text) {
            Ok(v) => v,
            Err(err) => {
                let _ = write_frame(
                    &mut writer,
                    &format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32700,\"message\":{}}}}}",
                        json_string(&err)
                    ),
                );
                continue;
            }
        };

        handle_message(&msg, &mut state, &mut writer);
        if state.exited {
            return state.exit_code;
        }
    }
}

struct LspState {
    docs: HashMap<String, String>,
    shutdown_requested: bool,
    exited: bool,
    exit_code: i32,
}

fn read_frame<R: BufRead>(reader: &mut R) -> Result<Option<Vec<u8>>, String> {
    let mut content_len: Option<usize> = None;
    let mut header_bytes = 0;
    let mut saw_header = false;
    let mut line = String::new();

    loop {
        line.clear();
        let n = read_bounded_line(reader, &mut line, MAX_HEADER_LINE)?;
        header_bytes += n;
        if header_bytes > 64 * 1024 {
            return Err("LSP headers exceed 64 KiB".into());
        }
        if n == 0 {
            if !saw_header {
                return Ok(None);
            }
            return Err("unexpected EOF in LSP headers".into());
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            if !saw_header {
                continue;
            }
            break;
        }
        saw_header = true;
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                if content_len.is_some() || !val.trim().bytes().all(|b| b.is_ascii_digit()) {
                    return Err("invalid or duplicate Content-Length".into());
                }
                let len = val
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| "invalid Content-Length".to_string())?;
                if len > MAX_CONTENT_LEN {
                    return Err("Content-Length exceeds 16 MiB limit".into());
                }
                content_len = Some(len);
            }
        }
    }

    let len = content_len.ok_or_else(|| "missing Content-Length header".to_string())?;
    let mut buf = vec![0u8; len];
    std::io::Read::read_exact(reader, &mut buf)
        .map_err(|e| format!("body read error: {e}"))?;
    Ok(Some(buf))
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    limit: usize,
) -> Result<usize, String> {
    let mut total = 0usize;
    loop {
        let avail = reader
            .fill_buf()
            .map_err(|e| format!("header read error: {e}"))?;
        if avail.is_empty() {
            return Ok(total);
        }
        let (take, done) = match avail.iter().position(|&b| b == b'\n') {
            Some(pos) => (pos + 1, true),
            None => (avail.len(), false),
        };
        if total + take > limit {
            return Err("header line exceeds 8192 byte limit".into());
        }
        let chunk = std::str::from_utf8(&avail[..take])
            .map_err(|_| "invalid UTF-8 in LSP header".to_string())?;
        out.push_str(chunk);
        reader.consume(take);
        total += take;
        if done {
            return Ok(total);
        }
    }
}

fn write_frame<W: Write>(writer: &mut W, json: &str) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n{}", json.len(), json)?;
    writer.flush()
}

fn send_result<W: Write>(writer: &mut W, id_raw: &str, result_json: &str) {
    let _ = write_frame(
        writer,
        &format!("{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"result\":{result_json}}}"),
    );
}

fn send_error<W: Write>(writer: &mut W, id_raw: &str, code: i32, msg: &str) {
    let _ = write_frame(
        writer,
        &format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"error\":{{\"code\":{code},\"message\":{}}}}}",
            json_string(msg)
        ),
    );
}

fn handle_message<W: Write>(msg: &Json, state: &mut LspState, writer: &mut W) {
    let Some(method) = msg.get("method").and_then(Json::as_str) else {
        return;
    };
    let id_raw = msg.get("id").map(Json::to_compact_id);
    let params = msg.get("params");

    match method {
        "initialize" => {
            if let Some(id) = id_raw {
                let res = format!(
                    "{{\"capabilities\":{{\"textDocumentSync\":1,\"documentFormattingProvider\":true,\"documentSymbolProvider\":true,\"hoverProvider\":true,\"definitionProvider\":true,\"codeActionProvider\":true}},\"serverInfo\":{{\"name\":\"sting\",\"version\":{}}}}}",
                    json_string(env!("CARGO_PKG_VERSION"))
                );
                send_result(writer, &id, &res);
            }
        }
        "initialized" => {}
        "shutdown" => {
            state.shutdown_requested = true;
            if let Some(id) = id_raw {
                send_result(writer, &id, "null");
            }
        }
        "exit" => {
            state.exited = true;
            state.exit_code = if state.shutdown_requested { 0 } else { 1 };
        }
        "textDocument/didOpen" => {
            if let Some(td) = params.and_then(|p| p.get("textDocument")) {
                if let (Some(uri), Some(text)) = (
                    td.get("uri").and_then(Json::as_str),
                    td.get("text").and_then(Json::as_str),
                ) {
                    state.docs.insert(uri.to_string(), text.to_string());
                    publish_diagnostics(writer, uri, text);
                }
            }
        }
        "textDocument/didChange" => {
            let uri = params
                .and_then(|p| p.get("textDocument"))
                .and_then(|td| td.get("uri"))
                .and_then(Json::as_str);
            let new_text = params
                .and_then(|p| p.get("contentChanges"))
                .and_then(Json::as_arr)
                .and_then(|arr| arr.last())
                .and_then(|c| c.get("text"))
                .and_then(Json::as_str);
            if let (Some(uri), Some(text)) = (uri, new_text) {
                state.docs.insert(uri.to_string(), text.to_string());
                publish_diagnostics(writer, uri, text);
            }
        }
        "textDocument/didSave" => {
            let uri = params
                .and_then(|p| p.get("textDocument"))
                .and_then(|td| td.get("uri"))
                .and_then(Json::as_str);
            if let Some(uri) = uri {
                if let Some(text) = params
                    .and_then(|p| p.get("text"))
                    .and_then(Json::as_str)
                    .map(str::to_string)
                {
                    state.docs.insert(uri.to_string(), text);
                }
                if let Some(text) = state.docs.get(uri) {
                    publish_diagnostics(writer, uri, text);
                }
            }
        }
        "textDocument/didClose" => {
            if let Some(uri) = params
                .and_then(|p| p.get("textDocument"))
                .and_then(|td| td.get("uri"))
                .and_then(Json::as_str)
            {
                state.docs.remove(uri);
                let _ = write_frame(
                    writer,
                    &format!(
                        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[]}}}}",
                        json_string(uri)
                    ),
                );
            }
        }
        "textDocument/formatting" => {
            let Some(id) = id_raw else { return };
            let uri = params
                .and_then(|p| p.get("textDocument"))
                .and_then(|td| td.get("uri"))
                .and_then(Json::as_str);
            let Some(uri) = uri else {
                send_result(writer, &id, "null");
                return;
            };
            let Some(text) = state.docs.get(uri) else {
                send_result(writer, &id, "null");
                return;
            };
            let (file, dir) = uri_to_file_and_dir(uri);
            if crate::fmt::has_comments(text) {
                send_result(writer, &id, "[]");
                return;
            }
            match crate::fmt::format_source(&file, text, dir.as_deref()) {
                Ok(formatted) if formatted == *text => send_result(writer, &id, "[]"),
                Ok(formatted) => {
                    let (end_line, end_char) = pos_0(text, text.len());
                    let edit = format!(
                        "[{{\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":{end_line},\"character\":{end_char}}}}},\"newText\":{}}}]",
                        json_string(&formatted)
                    );
                    send_result(writer, &id, &edit);
                }
                Err(_) => send_result(writer, &id, "null"),
            }
        }
        "textDocument/documentSymbol" => {
            let Some(id) = id_raw else { return };
            let uri = params
                .and_then(|p| p.get("textDocument"))
                .and_then(|td| td.get("uri"))
                .and_then(Json::as_str);
            let Some(uri) = uri else {
                send_result(writer, &id, "[]");
                return;
            };
            let Some(text) = state.docs.get(uri) else {
                send_result(writer, &id, "[]");
                return;
            };
            let (file, dir) = uri_to_file_and_dir(uri);
            match crate::parse_source_in(&file, text, dir.as_deref()) {
                Ok((_, prog)) => {
                    let mut syms = Vec::new();
                    collect_symbols(&prog.items, text, &mut syms);
                    send_result(writer, &id, &format!("[{}]", syms.join(",")));
                }
                Err(_) => send_result(writer, &id, "[]"),
            }
        }
        "textDocument/hover" => {
            let Some(id) = id_raw else { return };
            let Some((uri, text, line, ch)) = extract_text_pos(params, &state.docs) else {
                send_result(writer, &id, "null");
                return;
            };
            let off = pos_to_byte(text, line, ch);
            let Some(ident) = ident_at(text, off) else {
                send_result(writer, &id, "null");
                return;
            };
            let (file, dir) = uri_to_file_and_dir(uri);
            match crate::parse_source_in(&file, text, dir.as_deref()) {
                Ok((_, prog)) => match find_item_def(&prog.items, ident) {
                    Some(def) => {
                        let md = format!("```sting\n{}\n```", def.signature);
                        let res = format!(
                            "{{\"contents\":{{\"kind\":\"markdown\",\"value\":{}}}}}",
                            json_string(&md)
                        );
                        send_result(writer, &id, &res);
                    }
                    None => send_result(writer, &id, "null"),
                },
                Err(_) => send_result(writer, &id, "null"),
            }
        }
        "textDocument/codeAction" => {
            let Some(id) = id_raw else { return };
            let uri = params
                .and_then(|p| p.get("textDocument"))
                .and_then(|td| td.get("uri"))
                .and_then(Json::as_str);
            let Some(uri) = uri else {
                send_result(writer, &id, "[]");
                return;
            };
            let Some(text) = state.docs.get(uri) else {
                send_result(writer, &id, "[]");
                return;
            };
            let (file, dir) = uri_to_file_and_dir(uri);
            match crate::check_source_in(&file, text, dir.as_deref()) {
                Err(err) => {
                    if let Some(fix) = &err.fix {
                        let s = fix.start as usize;
                        let e = fix.end as usize;
                        if err.file == file
                            && s <= e
                            && e <= text.len()
                            && text.is_char_boundary(s)
                            && text.is_char_boundary(e)
                        {
                            let range = span_to_range(text, Span::new(s, e));
                            let res = format!(
                                "[{{\"title\":{},\"kind\":\"quickfix\",\"edit\":{{\"changes\":{{{}:[{{\"range\":{range},\"newText\":{}}}]}}}}}}]",
                                json_string(&fix.label),
                                json_string(uri),
                                json_string(&fix.replacement)
                            );
                            send_result(writer, &id, &res);
                            return;
                        }
                    }
                    send_result(writer, &id, "[]");
                }
                Ok(_) => send_result(writer, &id, "[]"),
            }
        }
        "textDocument/definition" => {
            let Some(id) = id_raw else { return };
            let Some((uri, text, line, ch)) = extract_text_pos(params, &state.docs) else {
                send_result(writer, &id, "null");
                return;
            };
            let off = pos_to_byte(text, line, ch);
            let Some(ident) = ident_at(text, off) else {
                send_result(writer, &id, "null");
                return;
            };
            let (file, dir) = uri_to_file_and_dir(uri);
            match crate::parse_source_in(&file, text, dir.as_deref()) {
                Ok((_, prog)) => match find_item_def(&prog.items, ident) {
                    Some(def) => {
                        let res = format!(
                            "{{\"uri\":{},\"range\":{}}}",
                            json_string(uri),
                            span_to_range(text, def.name_span)
                        );
                        send_result(writer, &id, &res);
                    }
                    None => send_result(writer, &id, "null"),
                },
                Err(_) => send_result(writer, &id, "null"),
            }
        }
        _ => {
            if let Some(id) = id_raw {
                send_error(writer, &id, -32601, &format!("method not found: {method}"));
            }
        }
    }
}

fn publish_diagnostics<W: Write>(writer: &mut W, uri: &str, text: &str) {
    let (file, dir) = uri_to_file_and_dir(uri);
    let diags = match crate::check_source_in(&file, text, dir.as_deref()) {
        Ok(_) => "[]".to_string(),
        Err(err) => {
            let src = err.src.as_deref().unwrap_or(text);
            let range = match err.span {
                Some(sp) => span_to_range(src, sp),
                None => "{\"start\":{\"line\":0,\"character\":0},\"end\":{\"line\":0,\"character\":1}}".to_string(),
            };
            let msg = match &err.hint {
                Some(h) => format!("{}\nhelp: {h}", err.message),
                None => err.message.clone(),
            };
            format!(
                "[{{\"range\":{range},\"severity\":1,\"source\":\"sting\",\"message\":{}}}]",
                json_string(&msg)
            )
        }
    };
    let _ = write_frame(
        writer,
        &format!(
            "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":{diags}}}}}",
            json_string(uri)
        ),
    );
}

fn pos_0(src: &str, byte_offset: usize) -> (u32, u32) {
    // Lexer diagnostics may end inside a UTF-8 sequence. Clamp to a
    // character boundary before slicing and use LSP's UTF-16 positions.
    let mut end = byte_offset.min(src.len());
    while !src.is_char_boundary(end) { end += 1; }
    let prefix = &src[..end];
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let tail = prefix.rsplit('\n').next().unwrap_or("").trim_end_matches('\r');
    (line as u32, tail.encode_utf16().count() as u32)
}

fn span_to_range(src: &str, span: Span) -> String {
    let (sl, sc) = pos_0(src, span.start as usize);
    let end_off = (span.end as usize).max(span.start as usize + 1).min(src.len().max(span.start as usize + 1));
    let (el, ec) = if end_off <= src.len() {
        pos_0(src, end_off)
    } else {
        (sl, sc + 1)
    };
    format!(
        "{{\"start\":{{\"line\":{sl},\"character\":{sc}}},\"end\":{{\"line\":{el},\"character\":{ec}}}}}"
    )
}

fn fmt_symbol(name: &str, kind: u32, src: &str, span: Span, sel_span: Span) -> String {
    format!(
        "{{\"name\":{},\"kind\":{kind},\"range\":{},\"selectionRange\":{}}}",
        json_string(name),
        span_to_range(src, span),
        span_to_range(src, sel_span)
    )
}

fn type_kind_label(tk: &TypeKind) -> String {
    match tk {
        TypeKind::Named(p) => p.join(),
        TypeKind::App { path, .. } => path.join(),
        TypeKind::Ref { inner, .. } => type_kind_label(inner),
        TypeKind::I32 => "i32".into(),
        TypeKind::I64 => "i64".into(),
        TypeKind::U32 => "u32".into(),
        TypeKind::U64 => "u64".into(),
        TypeKind::F64 => "f64".into(),
        TypeKind::Bool => "bool".into(),
        TypeKind::Str => "str".into(),
        TypeKind::Buf => "Buf".into(),
        TypeKind::Tuple(elems) => {
            let ps = elems.iter().map(type_kind_label).collect::<Vec<_>>().join(", ");
            format!("({ps})")
        }
        TypeKind::Unit => "()".into(),
        _ => "Self".into(),
    }
}

fn collect_symbols(items: &[Item], src: &str, out: &mut Vec<String>) {
    for item in items {
        match item {
            Item::Fn(f) => out.push(fmt_symbol(&f.name, 12, src, f.span, f.name_span)),
            Item::Struct(s) => out.push(fmt_symbol(&s.name, 23, src, s.span, s.name_span)),
            Item::Enum(e) => out.push(fmt_symbol(&e.name, 10, src, e.span, e.name_span)),
            Item::Trait(t) => out.push(fmt_symbol(&t.name, 11, src, t.span, t.name_span)),
            Item::Impl(im) => {
                let target = type_kind_label(&im.for_ty.kind);
                for m in &im.methods {
                    let label = format!("{target}::{}", m.name);
                    out.push(fmt_symbol(&label, 6, src, m.span, m.name_span));
                }
            }
            Item::Mod(m) => {
                out.push(fmt_symbol(&m.name, 2, src, m.span, m.name_span));
                if m.file.is_none() {
                    collect_symbols(&m.items, src, out);
                }
            }
            Item::Const(c) => out.push(fmt_symbol(&c.name, 14, src, c.span, c.name_span)),
            Item::Use(_) => {}
        }
    }
}

struct ItemDefInfo {
    name_span: Span,
    signature: String,
}

fn extract_text_pos<'a>(
    params: Option<&'a Json>,
    docs: &'a HashMap<String, String>,
) -> Option<(&'a str, &'a str, u32, u32)> {
    let p = params?;
    let uri = p.get("textDocument")?.get("uri")?.as_str()?;
    let text = docs.get(uri)?.as_str();
    let pos = p.get("position")?;
    let line = match pos.get("line")? {
        Json::Num(s) => s.parse::<u32>().ok()?,
        _ => return None,
    };
    let ch = match pos.get("character")? {
        Json::Num(s) => s.parse::<u32>().ok()?,
        _ => return None,
    };
    Some((uri, text, line, ch))
}

fn pos_to_byte(src: &str, line0: u32, char0: u32) -> usize {
    let mut line = 0u32;
    let mut col = 0u32;
    for (idx, c) in src.char_indices() {
        if line == line0 && col >= char0 {
            return idx;
        }
        if c == '\n' {
            if line == line0 {
                return idx;
            }
            line += 1;
            col = 0;
        } else {
            col += c.len_utf16() as u32;
        }
    }
    src.len()
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn ident_at(src: &str, off: usize) -> Option<&str> {
    let bytes = src.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut idx = off.min(bytes.len());
    if idx == bytes.len() || !is_ident_byte(bytes[idx]) {
        if idx > 0 && is_ident_byte(bytes[idx - 1]) {
            idx -= 1;
        } else {
            return None;
        }
    }
    let mut start = idx;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < bytes.len() && is_ident_byte(bytes[end]) {
        end += 1;
    }
    Some(&src[start..end])
}

fn fmt_tk(tk: &TypeKind) -> String {
    match tk {
        TypeKind::I32 => "i32".into(),
        TypeKind::I64 => "i64".into(),
        TypeKind::U32 => "u32".into(),
        TypeKind::U64 => "u64".into(),
        TypeKind::F64 => "f64".into(),
        TypeKind::Bool => "bool".into(),
        TypeKind::Str => "str".into(),
        TypeKind::Buf => "Buf".into(),
        TypeKind::Tuple(elems) => {
            let ps = elems.iter().map(fmt_tk).collect::<Vec<_>>().join(", ");
            format!("({ps})")
        }
        TypeKind::Unit => "()".into(),
        TypeKind::SelfType => "Self".into(),
        TypeKind::Infer => "_".into(),
        TypeKind::Named(p) => p.join(),
        TypeKind::App { path, args } => {
            let a = args.iter().map(fmt_tk).collect::<Vec<_>>().join(", ");
            format!("{}<{a}>", path.join())
        }
        TypeKind::Array { elem, len } => format!("[{}; {len}]", fmt_tk(elem)),
        TypeKind::Slice { elem } => format!("[{}]", fmt_tk(elem)),
        TypeKind::Ref { inner, mutable } => {
            if *mutable {
                format!("&mut {}", fmt_tk(inner))
            } else {
                format!("&{}", fmt_tk(inner))
            }
        }
        TypeKind::Fn { params, ret } => {
            let ps = params.iter().map(fmt_tk).collect::<Vec<_>>().join(", ");
            format!("fn({ps}) -> {}", fmt_tk(ret))
        }
    }
}

fn fmt_fn_sig(f: &crate::ast::Function, prefix: &str) -> String {
    let vis = if f.vis_pub { "pub " } else { "" };
    let ext = if f.extern_c { "extern \"C\" " } else { "" };
    let ps = f
        .params
        .iter()
        .map(|p| {
            if p.name == "self" {
                match &p.ty.kind {
                    TypeKind::Ref { mutable: true, .. } => "&mut self".to_string(),
                    TypeKind::Ref { mutable: false, .. } => "&self".to_string(),
                    _ => "self".to_string(),
                }
            } else {
                let m = if p.mutable { "mut " } else { "" };
                format!("{m}{}: {}", p.name, fmt_tk(&p.ty.kind))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let mut s = format!("{vis}{ext}fn {prefix}{}({ps}) -> {}", f.name, fmt_tk(&f.ret.kind));
    if let Some(caps) = &f.needs {
        let cs = caps.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(", ");
        s.push_str(&format!(" needs({cs})"));
    }
    if f.requires.is_some() {
        s.push_str(" requires ...");
    }
    if f.ensures.is_some() {
        s.push_str(" ensures ...");
    }
    s
}

fn find_item_def(items: &[Item], name: &str) -> Option<ItemDefInfo> {
    for item in items {
        match item {
            Item::Fn(f) if f.name == name => {
                return Some(ItemDefInfo {
                    name_span: f.name_span,
                    signature: fmt_fn_sig(f, ""),
                });
            }
            Item::Struct(s) if s.name == name => {
                let vis = if s.vis_pub { "pub " } else { "" };
                let cp = if s.is_copy { "copy " } else { "" };
                let fs = s
                    .fields
                    .iter()
                    .map(|f| format!("{}: {}", f.name, fmt_tk(&f.ty.kind)))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Some(ItemDefInfo {
                    name_span: s.name_span,
                    signature: format!("{vis}{cp}struct {} {{ {fs} }}", s.name),
                });
            }
            Item::Enum(e) if e.name == name => {
                let vis = if e.vis_pub { "pub " } else { "" };
                let vs = e
                    .variants
                    .iter()
                    .map(|v| v.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                return Some(ItemDefInfo {
                    name_span: e.name_span,
                    signature: format!("{vis}enum {} {{ {vs} }}", e.name),
                });
            }
            Item::Trait(t) if t.name == name => {
                let vis = if t.vis_pub { "pub " } else { "" };
                let ms = t
                    .methods
                    .iter()
                    .map(|m| {
                        let ps = m
                            .params
                            .iter()
                            .map(|p| {
                                if p.name == "self" {
                                    match &p.ty.kind {
                                        TypeKind::Ref { mutable: true, .. } => "&mut self".into(),
                                        TypeKind::Ref { mutable: false, .. } => "&self".into(),
                                        _ => "self".into(),
                                    }
                                } else {
                                    format!("{}: {}", p.name, fmt_tk(&p.ty.kind))
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!("fn {}({ps}) -> {};", m.name, fmt_tk(&m.ret.kind))
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                return Some(ItemDefInfo {
                    name_span: t.name_span,
                    signature: format!("{vis}trait {} {{ {ms} }}", t.name),
                });
            }
            Item::Impl(im) => {
                let target = type_kind_label(&im.for_ty.kind);
                for m in &im.methods {
                    if m.name == name {
                        return Some(ItemDefInfo {
                            name_span: m.name_span,
                            signature: fmt_fn_sig(m, &format!("{target}::")),
                        });
                    }
                }
            }
            Item::Const(c) if c.name == name => {
                let vis = if c.vis_pub { "pub " } else { "" };
                return Some(ItemDefInfo {
                    name_span: c.name_span,
                    signature: format!("{vis}const {}: {}", c.name, fmt_tk(&c.ty.kind)),
                });
            }
            Item::Mod(m) => {
                if m.name == name {
                    return Some(ItemDefInfo {
                        name_span: m.name_span,
                        signature: format!("mod {}", m.name),
                    });
                }
                if m.file.is_none() {
                    if let Some(found) = find_item_def(&m.items, name) {
                        return Some(found);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn uri_to_file_and_dir(uri: &str) -> (String, Option<PathBuf>) {
    let raw = if let Some(rest) = uri.strip_prefix("file://") {
        let decoded = percent_decode(rest);
        // Handle Windows URIs like file:///C:/foo -> C:/foo.
        let bytes = decoded.as_bytes();
        if bytes.len() >= 4
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
            && bytes[3] == b'/'
        {
            decoded[1..].to_string()
        } else {
            decoded
        }
    } else {
        uri.to_string()
    };
    let dir = PathBuf::from(&raw).parent().map(|p| p.to_path_buf());
    (raw, dir)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// --- Minimal recursive-descent JSON parser (zero external crates) ---

#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool,
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    fn to_compact_id(&self) -> String {
        match self {
            Json::Num(raw) => raw.clone(),
            Json::Str(s) => json_string(s),
            _ => "null".to_string(),
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
    values: usize,
}

fn parse_json(input: &str) -> Result<Json, String> {
    let mut p = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
        depth: 0,
        values: 0,
    };
    let val = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err("trailing characters after JSON value".into());
    }
    Ok(val)
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        // The byte cap alone would admit millions of tiny array entries.
        self.values += 1;
        if self.values > 262_144 {
            return Err("JSON value count exceeds limit".into());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => Ok(Json::Str(self.parse_str()?)),
            Some(b't') => self.expect_lit(b"true", Json::Bool),
            Some(b'f') => self.expect_lit(b"false", Json::Bool),
            Some(b'n') => self.expect_lit(b"null", Json::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_num(),
            _ => Err("unexpected token in JSON".into()),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err("invalid JSON literal".into())
        }
    }

    fn parse_num(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start || (self.pos > digits_start + 1 && self.bytes[digits_start] == b'0') {
            return Err("invalid JSON number".into());
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let fs = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == fs {
                return Err("invalid JSON fraction".into());
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let es = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == es {
                return Err("invalid JSON exponent".into());
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid number UTF-8".to_string())?;
        Ok(Json::Num(raw.to_string()))
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err("expected '\"'".into());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self.peek().ok_or_else(|| "unterminated escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.bytes[self.pos..].starts_with(b"\\u") {
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err("invalid JSON surrogate pair".into());
                                }
                                let cp = 0x10000
                                    + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                if let Some(ch) = char::from_u32(cp) {
                                    out.push(ch);
                                }
                            } else {
                                return Err("unpaired JSON surrogate".into());
                            }
                        } else if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        } else {
                            return Err("unpaired JSON surrogate".into());
                        }
                    }
                    _ => return Err("invalid JSON escape".into()),
                }
            } else if b < 0x20 {
                return Err("unescaped control character in JSON string".into());
            } else if b < 0x80 {
                out.push(b as char);
                self.pos += 1;
            } else {
                let start = self.pos;
                while matches!(self.peek(), Some(0x80..=0xff)) {
                    self.pos += 1;
                }
                out.push_str(std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| "invalid UTF-8 in JSON string".to_string())?);
            }
        }
        Err("unterminated JSON string".into())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("truncated \\u escape".into());
        }
        let mut v = 0u16;
        for i in 0..4 {
            let d = hex_val(self.bytes[self.pos + i])
                .ok_or_else(|| "invalid hex digit in \\u escape".to_string())?;
            v = (v << 4) | (d as u16);
        }
        self.pos += 4;
        Ok(v)
    }

    fn parse_arr(&mut self) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err("JSON nesting depth exceeds limit".into());
        }
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err("expected ',' or ']' in JSON array".into()),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err("JSON nesting depth exceeds limit".into());
        }
        self.pos += 1;
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Json::Obj(entries));
        }
        loop {
            self.skip_ws();
            let k = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("expected ':' in JSON object".into());
            }
            self.pos += 1;
            let v = self.parse_value()?;
            entries.push((k, v));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Json::Obj(entries));
                }
                _ => return Err("expected ',' or '}' in JSON object".into()),
            }
        }
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn utf16_positions_and_partial_utf8_spans() {
        let src = "x\r\n\u{1f642}foo";
        assert_eq!(pos_to_byte(src, 1, 2), 7);
        assert_eq!(pos_0(src, 7), (1, 2));
        assert_eq!(pos_0(src, 4), (1, 2));
        assert_eq!(ident_at(src, pos_to_byte(src, 1, 3)), Some("foo"));
    }

    #[test]
    fn json_depth_and_entry_bounds() {
        for (depth, ok) in [(64, true), (65, false)] {
            let text = "[".repeat(depth) + "0" + &"]".repeat(depth);
            assert_eq!(parse_json(&text).is_ok(), ok);
        }
        assert!(parse_json(&("[".to_owned() + &"0,".repeat(262_144) + "0]")).is_err());
    }
}
