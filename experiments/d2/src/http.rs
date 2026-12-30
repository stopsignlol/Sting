//! Small HTTP/1.1 request codec.
//!
//! Grammar is the strict form in RFC 9112: a request-line, field lines, and
//! an empty line. Line endings are CRLF only. Request-line separators are a
//! single SP. Field-value OWS is trimmed. obs-fold is rejected. A message
//! body is not read; `parse_request` returns the byte offset of the body.
//!
//! Experiment bounds, not RFC limits: one line is at most 8192 bytes
//! including CRLF, and a request may carry at most 128 header fields.
//! The request-target check accepts one or more visible ASCII bytes and
//! does not distinguish origin-form, absolute-form, authority-form, and
//! asterisk-form. Field values are ASCII (SP, HTAB, VCHAR). obs-text is
//! rejected. Any `HTTP/DIGIT.DIGIT` version is accepted; HTTP/2 framing
//! is not implemented.

use std::fmt;

const MAX_LINE: usize = 8192;
const MAX_HEADERS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    Truncated,
    BareLf,
    BareCr,
    LineTooLong,
    BadRequestLine,
    BadMethod,
    BadTarget,
    BadVersion,
    MissingColon,
    BadHeaderName,
    BadHeaderValue,
    ObsFold,
    TooManyHeaders,
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            HttpError::Truncated => "truncated HTTP request",
            HttpError::BareLf => "bare LF in HTTP request",
            HttpError::BareCr => "bare CR in HTTP request",
            HttpError::LineTooLong => "HTTP line exceeds 8192 bytes",
            HttpError::BadRequestLine => "bad HTTP request line",
            HttpError::BadMethod => "bad HTTP method",
            HttpError::BadTarget => "bad HTTP request target",
            HttpError::BadVersion => "bad HTTP version",
            HttpError::MissingColon => "HTTP header field has no colon",
            HttpError::BadHeaderName => "bad HTTP header name",
            HttpError::BadHeaderValue => "bad HTTP header value",
            HttpError::ObsFold => "obsolete HTTP line folding",
            HttpError::TooManyHeaders => "HTTP request has more than 128 headers",
        };
        write!(f, "{text}")
    }
}

impl std::error::Error for HttpError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpVersion {
    pub major: u8,
    pub minor: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub target: String,
    pub version: HttpVersion,
    pub headers: Vec<Header>,
}

/// Parse one request header block. Returns the request and the offset of the body.
pub fn parse_request(input: &[u8]) -> Result<(Request, usize), HttpError> {
    let (line, mut at) = read_line(input, 0)?;
    let (method, target, version) = parse_request_line(line)?;
    let mut headers = Vec::new();
    loop {
        if at < input.len() && (input[at] == b' ' || input[at] == b'\t') {
            return Err(HttpError::ObsFold);
        }
        let (line, next) = read_line(input, at)?;
        at = next;
        if line.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(HttpError::TooManyHeaders);
        }
        headers.push(parse_field(line)?);
    }
    Ok((
        Request {
            method,
            target,
            version,
            headers,
        },
        at,
    ))
}

pub fn write_request(request: &Request) -> Result<Vec<u8>, HttpError> {
    check_method(request.method.as_bytes())?;
    check_target(request.target.as_bytes())?;
    if request.version.major > 9 || request.version.minor > 9 {
        return Err(HttpError::BadVersion);
    }
    if request.headers.len() > MAX_HEADERS {
        return Err(HttpError::TooManyHeaders);
    }
    let mut request_line = Vec::new();
    request_line.extend_from_slice(request.method.as_bytes());
    request_line.push(b' ');
    request_line.extend_from_slice(request.target.as_bytes());
    request_line.push(b' ');
    request_line.extend_from_slice(b"HTTP/");
    request_line.push(b'0' + request.version.major);
    request_line.push(b'.');
    request_line.push(b'0' + request.version.minor);
    let mut out = Vec::new();
    push_line(&mut out, &request_line)?;
    for header in &request.headers {
        check_header_name(header.name.as_bytes())?;
        check_header_value(header.value.as_bytes())?;
        if header.value.as_bytes().first() == Some(&b' ')
            || header.value.as_bytes().first() == Some(&b'\t')
            || header.value.as_bytes().last() == Some(&b' ')
            || header.value.as_bytes().last() == Some(&b'\t')
        {
            return Err(HttpError::BadHeaderValue);
        }
        let mut field = Vec::new();
        field.extend_from_slice(header.name.as_bytes());
        field.extend_from_slice(b": ");
        field.extend_from_slice(header.value.as_bytes());
        push_line(&mut out, &field)?;
    }
    push_line(&mut out, b"")?;
    Ok(out)
}

fn parse_request_line(line: &[u8]) -> Result<(String, String, HttpVersion), HttpError> {
    let mut parts = [&[][..]; 3];
    let mut start = 0usize;
    let mut seen = 0usize;
    for (index, byte) in line.iter().enumerate() {
        if *byte == b' ' {
            if seen == 2 {
                return Err(HttpError::BadRequestLine);
            }
            parts[seen] = &line[start..index];
            seen += 1;
            start = index + 1;
        }
    }
    if seen != 2 {
        return Err(HttpError::BadRequestLine);
    }
    parts[2] = &line[start..];
    if parts.iter().any(|part| part.is_empty()) {
        return Err(HttpError::BadRequestLine);
    }
    check_method(parts[0])?;
    check_target(parts[1])?;
    let version = parse_version(parts[2])?;
    Ok((
        ascii_string(parts[0], HttpError::BadMethod)?,
        ascii_string(parts[1], HttpError::BadTarget)?,
        version,
    ))
}

fn parse_field(line: &[u8]) -> Result<Header, HttpError> {
    let colon = line
        .iter()
        .position(|byte| *byte == b':')
        .ok_or(HttpError::MissingColon)?;
    let name = &line[..colon];
    let value = trim_ows(&line[colon + 1..]);
    check_header_name(name)?;
    check_header_value(value)?;
    Ok(Header {
        name: ascii_string(name, HttpError::BadHeaderName)?,
        value: ascii_string(value, HttpError::BadHeaderValue)?,
    })
}

fn parse_version(version: &[u8]) -> Result<HttpVersion, HttpError> {
    if version.len() != 8 || &version[0..5] != b"HTTP/" || version[6] != b'.' {
        return Err(HttpError::BadVersion);
    }
    if !version[5].is_ascii_digit() || !version[7].is_ascii_digit() {
        return Err(HttpError::BadVersion);
    }
    Ok(HttpVersion {
        major: version[5] - b'0',
        minor: version[7] - b'0',
    })
}

fn read_line(input: &[u8], start: usize) -> Result<(&[u8], usize), HttpError> {
    let mut at = start;
    while at < input.len() {
        if at - start >= MAX_LINE {
            return Err(HttpError::LineTooLong);
        }
        match input[at] {
            b'\n' => return Err(HttpError::BareLf),
            b'\r' => {
                if at + 1 >= input.len() {
                    return Err(HttpError::Truncated);
                }
                if input[at + 1] != b'\n' {
                    return Err(HttpError::BareCr);
                }
                if at + 2 - start > MAX_LINE {
                    return Err(HttpError::LineTooLong);
                }
                return Ok((&input[start..at], at + 2));
            }
            _ => at += 1,
        }
    }
    Err(HttpError::Truncated)
}

fn push_line(out: &mut Vec<u8>, content: &[u8]) -> Result<(), HttpError> {
    if content.len() + 2 > MAX_LINE {
        return Err(HttpError::LineTooLong);
    }
    out.extend_from_slice(content);
    out.extend_from_slice(b"\r\n");
    Ok(())
}

fn ascii_string(bytes: &[u8], error: HttpError) -> Result<String, HttpError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| error)
}

fn trim_ows(value: &[u8]) -> &[u8] {
    let mut start = 0usize;
    let mut end = value.len();
    while start < end && (value[start] == b' ' || value[start] == b'\t') {
        start += 1;
    }
    while end > start && (value[end - 1] == b' ' || value[end - 1] == b'\t') {
        end -= 1;
    }
    &value[start..end]
}

fn check_method(method: &[u8]) -> Result<(), HttpError> {
    if method.is_empty() || !method.iter().all(|byte| is_tchar(*byte)) {
        Err(HttpError::BadMethod)
    } else {
        Ok(())
    }
}

fn check_target(target: &[u8]) -> Result<(), HttpError> {
    if target.is_empty() || !target.iter().all(|byte| (0x21..=0x7e).contains(byte)) {
        Err(HttpError::BadTarget)
    } else {
        Ok(())
    }
}

fn check_header_name(name: &[u8]) -> Result<(), HttpError> {
    if name.is_empty() || !name.iter().all(|byte| is_tchar(*byte)) {
        Err(HttpError::BadHeaderName)
    } else {
        Ok(())
    }
}

fn check_header_value(value: &[u8]) -> Result<(), HttpError> {
    if value.iter().all(|byte| is_field_byte(*byte)) {
        Ok(())
    } else {
        Err(HttpError::BadHeaderValue)
    }
}

fn is_tchar(byte: u8) -> bool {
    matches!(
        byte,
        b'!' | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'^'
            | b'_'
            | b'`'
            | b'|'
            | b'~'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b'a'..=b'z'
    )
}

fn is_field_byte(byte: u8) -> bool {
    byte == b' ' || byte == b'\t' || (0x21..=0x7e).contains(&byte)
}
