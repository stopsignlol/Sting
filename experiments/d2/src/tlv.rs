//! TLS extension-block codec.
//!
//! Encoding from RFC 8446 section 4.2: a `uint16` length, then a sequence of
//! `Extension` values. Each extension is a `uint16` type, a `uint16` data
//! length, and that many data bytes. Duplicate types are rejected, as
//! section 4.2 requires.
//!
//! The per-message minima (ClientHello `extensions<8..2^16-1>`, and so on)
//! are not enforced here. This codec is the shared block encoding.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TlvError {
    Truncated { need: usize, have: usize },
    LengthExceedsBuffer { declared: usize, available: usize },
    DuplicateType(u16),
    DataTooLong { type_code: u16, len: usize },
    BlockTooLong { len: usize },
}

impl fmt::Display for TlvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TlvError::Truncated { need, have } => {
                write!(
                    f,
                    "truncated extension block: need {need} bytes, have {have}"
                )
            }
            TlvError::LengthExceedsBuffer {
                declared,
                available,
            } => write!(
                f,
                "declared length {declared} exceeds remaining buffer {available}"
            ),
            TlvError::DuplicateType(type_code) => {
                write!(f, "duplicate extension type {type_code}")
            }
            TlvError::DataTooLong { type_code, len } => {
                write!(f, "extension {type_code} data length {len} exceeds 65535")
            }
            TlvError::BlockTooLong { len } => {
                write!(f, "extension block length {len} exceeds 65535")
            }
        }
    }
}

impl std::error::Error for TlvError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension {
    pub type_code: u16,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionBlock {
    pub extensions: Vec<Extension>,
}

/// Parse one extension block. Returns the block and the number of bytes consumed.
pub fn parse_extension_block(input: &[u8]) -> Result<(ExtensionBlock, usize), TlvError> {
    if input.len() < 2 {
        return Err(TlvError::Truncated {
            need: 2,
            have: input.len(),
        });
    }
    let declared = u16::from_be_bytes([input[0], input[1]]) as usize;
    let available = input.len() - 2;
    if declared > available {
        return Err(TlvError::LengthExceedsBuffer {
            declared,
            available,
        });
    }
    let body = &input[2..2 + declared];
    let mut offset = 0usize;
    let mut extensions = Vec::new();
    while offset < body.len() {
        if body.len() - offset < 4 {
            return Err(TlvError::Truncated {
                need: offset + 4,
                have: body.len(),
            });
        }
        let type_code = u16::from_be_bytes([body[offset], body[offset + 1]]);
        let data_len = u16::from_be_bytes([body[offset + 2], body[offset + 3]]) as usize;
        offset += 4;
        let remaining = body.len() - offset;
        if data_len > remaining {
            return Err(TlvError::LengthExceedsBuffer {
                declared: data_len,
                available: remaining,
            });
        }
        if extensions
            .iter()
            .any(|ext: &Extension| ext.type_code == type_code)
        {
            return Err(TlvError::DuplicateType(type_code));
        }
        extensions.push(Extension {
            type_code,
            data: body[offset..offset + data_len].to_vec(),
        });
        offset += data_len;
    }
    Ok((ExtensionBlock { extensions }, 2 + declared))
}

pub fn write_extension_block(block: &ExtensionBlock) -> Result<Vec<u8>, TlvError> {
    let mut body = Vec::new();
    for (index, ext) in block.extensions.iter().enumerate() {
        if block.extensions[..index]
            .iter()
            .any(|prev| prev.type_code == ext.type_code)
        {
            return Err(TlvError::DuplicateType(ext.type_code));
        }
        if ext.data.len() > u16::MAX as usize {
            return Err(TlvError::DataTooLong {
                type_code: ext.type_code,
                len: ext.data.len(),
            });
        }
        body.extend_from_slice(&ext.type_code.to_be_bytes());
        body.extend_from_slice(&(ext.data.len() as u16).to_be_bytes());
        body.extend_from_slice(&ext.data);
    }
    if body.len() > u16::MAX as usize {
        return Err(TlvError::BlockTooLong { len: body.len() });
    }
    let mut out = Vec::with_capacity(2 + body.len());
    out.extend_from_slice(&(body.len() as u16).to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}
