//! ELF header codec for the System V ABI.
//!
//! Parses and writes the ELF32 and ELF64 file header, both endians.
//! Program and section header *entries* are not decoded. `check_tables`
//! only verifies that the byte ranges named by the header fit in the file.
//!
//! Not handled: `PN_XNUM` (`e_phnum == 0xffff`) and the `e_shnum == 0`
//! escape where the real section count lives in the first section header.

use std::fmt;

const EI_NIDENT: usize = 16;
const ELF32_EHSIZE: u16 = 52;
const ELF64_EHSIZE: u16 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfClass {
    Elf32 = 1,
    Elf64 = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfData {
    Little = 1,
    Big = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElfError {
    Truncated {
        need: usize,
        have: usize,
    },
    BadMagic,
    BadClass(u8),
    BadData(u8),
    BadIdentVersion(u8),
    BadFileVersion(u32),
    EhsizeMismatch {
        expected: u16,
        got: u16,
    },
    ValueTooWide {
        field: &'static str,
        value: u64,
    },
    ZeroEntrySize {
        which: &'static str,
    },
    TableOverflow {
        which: &'static str,
    },
    TableOutOfBounds {
        which: &'static str,
        offset: u64,
        size: u64,
        file_len: usize,
    },
}

impl fmt::Display for ElfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElfError::Truncated { need, have } => {
                write!(f, "truncated ELF header: need {need} bytes, have {have}")
            }
            ElfError::BadMagic => write!(f, "bad ELF magic"),
            ElfError::BadClass(value) => write!(f, "unsupported ELF class {value}"),
            ElfError::BadData(value) => write!(f, "unsupported ELF data encoding {value}"),
            ElfError::BadIdentVersion(value) => write!(f, "bad EI_VERSION {value}"),
            ElfError::BadFileVersion(value) => write!(f, "bad e_version {value}"),
            ElfError::EhsizeMismatch { expected, got } => {
                write!(f, "e_ehsize {got} does not match class size {expected}")
            }
            ElfError::ValueTooWide { field, value } => {
                write!(f, "{field} value {value} does not fit in ELF32")
            }
            ElfError::ZeroEntrySize { which } => {
                write!(f, "{which} entry size is zero")
            }
            ElfError::TableOverflow { which } => write!(f, "{which} range overflows"),
            ElfError::TableOutOfBounds {
                which,
                offset,
                size,
                file_len,
            } => write!(
                f,
                "{which} at {offset}+{size} exceeds file length {file_len}"
            ),
        }
    }
}

impl std::error::Error for ElfError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfIdent {
    pub class: ElfClass,
    pub data: ElfData,
    pub version: u8,
    pub os_abi: u8,
    pub abi_version: u8,
    pub pad: [u8; 7],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfHeader {
    pub ident: ElfIdent,
    pub file_type: u16,
    pub machine: u16,
    pub version: u32,
    pub entry: u64,
    pub phoff: u64,
    pub shoff: u64,
    pub flags: u32,
    pub ehsize: u16,
    pub phentsize: u16,
    pub phnum: u16,
    pub shentsize: u16,
    pub shnum: u16,
    pub shstrndx: u16,
}

pub fn parse_header(input: &[u8]) -> Result<ElfHeader, ElfError> {
    if input.len() < EI_NIDENT {
        return Err(ElfError::Truncated {
            need: EI_NIDENT,
            have: input.len(),
        });
    }
    if input[0..4] != [0x7f, b'E', b'L', b'F'] {
        return Err(ElfError::BadMagic);
    }
    let class = match input[4] {
        1 => ElfClass::Elf32,
        2 => ElfClass::Elf64,
        other => return Err(ElfError::BadClass(other)),
    };
    let data = match input[5] {
        1 => ElfData::Little,
        2 => ElfData::Big,
        other => return Err(ElfError::BadData(other)),
    };
    if input[6] != 1 {
        return Err(ElfError::BadIdentVersion(input[6]));
    }
    let expected = match class {
        ElfClass::Elf32 => ELF32_EHSIZE,
        ElfClass::Elf64 => ELF64_EHSIZE,
    };
    if input.len() < expected as usize {
        return Err(ElfError::Truncated {
            need: expected as usize,
            have: input.len(),
        });
    }
    let mut pad = [0u8; 7];
    pad.copy_from_slice(&input[9..16]);
    let ident = ElfIdent {
        class,
        data,
        version: input[6],
        os_abi: input[7],
        abi_version: input[8],
        pad,
    };
    let header = match class {
        ElfClass::Elf32 => ElfHeader {
            ident,
            file_type: u16_at(input, 16, data)?,
            machine: u16_at(input, 18, data)?,
            version: u32_at(input, 20, data)?,
            entry: u32_at(input, 24, data)? as u64,
            phoff: u32_at(input, 28, data)? as u64,
            shoff: u32_at(input, 32, data)? as u64,
            flags: u32_at(input, 36, data)?,
            ehsize: u16_at(input, 40, data)?,
            phentsize: u16_at(input, 42, data)?,
            phnum: u16_at(input, 44, data)?,
            shentsize: u16_at(input, 46, data)?,
            shnum: u16_at(input, 48, data)?,
            shstrndx: u16_at(input, 50, data)?,
        },
        ElfClass::Elf64 => ElfHeader {
            ident,
            file_type: u16_at(input, 16, data)?,
            machine: u16_at(input, 18, data)?,
            version: u32_at(input, 20, data)?,
            entry: u64_at(input, 24, data)?,
            phoff: u64_at(input, 32, data)?,
            shoff: u64_at(input, 40, data)?,
            flags: u32_at(input, 48, data)?,
            ehsize: u16_at(input, 52, data)?,
            phentsize: u16_at(input, 54, data)?,
            phnum: u16_at(input, 56, data)?,
            shentsize: u16_at(input, 58, data)?,
            shnum: u16_at(input, 60, data)?,
            shstrndx: u16_at(input, 62, data)?,
        },
    };
    if header.version != 1 {
        return Err(ElfError::BadFileVersion(header.version));
    }
    if header.ehsize != expected {
        return Err(ElfError::EhsizeMismatch {
            expected,
            got: header.ehsize,
        });
    }
    Ok(header)
}

pub fn write_header(header: &ElfHeader) -> Result<Vec<u8>, ElfError> {
    if header.ident.version != 1 {
        return Err(ElfError::BadIdentVersion(header.ident.version));
    }
    if header.version != 1 {
        return Err(ElfError::BadFileVersion(header.version));
    }
    let expected = match header.ident.class {
        ElfClass::Elf32 => ELF32_EHSIZE,
        ElfClass::Elf64 => ELF64_EHSIZE,
    };
    if header.ehsize != expected {
        return Err(ElfError::EhsizeMismatch {
            expected,
            got: header.ehsize,
        });
    }
    if header.ident.class == ElfClass::Elf32 {
        fit_u32("e_entry", header.entry)?;
        fit_u32("e_phoff", header.phoff)?;
        fit_u32("e_shoff", header.shoff)?;
    }
    let data = header.ident.data;
    let mut out = Vec::with_capacity(expected as usize);
    out.extend_from_slice(&[0x7f, b'E', b'L', b'F']);
    out.push(header.ident.class as u8);
    out.push(header.ident.data as u8);
    out.push(header.ident.version);
    out.push(header.ident.os_abi);
    out.push(header.ident.abi_version);
    out.extend_from_slice(&header.ident.pad);
    push_u16(&mut out, header.file_type, data);
    push_u16(&mut out, header.machine, data);
    push_u32(&mut out, header.version, data);
    match header.ident.class {
        ElfClass::Elf32 => {
            push_u32(&mut out, header.entry as u32, data);
            push_u32(&mut out, header.phoff as u32, data);
            push_u32(&mut out, header.shoff as u32, data);
        }
        ElfClass::Elf64 => {
            push_u64(&mut out, header.entry, data);
            push_u64(&mut out, header.phoff, data);
            push_u64(&mut out, header.shoff, data);
        }
    }
    push_u32(&mut out, header.flags, data);
    push_u16(&mut out, header.ehsize, data);
    push_u16(&mut out, header.phentsize, data);
    push_u16(&mut out, header.phnum, data);
    push_u16(&mut out, header.shentsize, data);
    push_u16(&mut out, header.shnum, data);
    push_u16(&mut out, header.shstrndx, data);
    Ok(out)
}

/// Check that program-header and section-header ranges fit in `file`.
/// A count of zero skips that table. A nonzero count with a zero entry size is rejected.
pub fn check_tables(file: &[u8], header: &ElfHeader) -> Result<(), ElfError> {
    check_span(
        file,
        "program headers",
        header.phoff,
        header.phnum,
        header.phentsize,
    )?;
    check_span(
        file,
        "section headers",
        header.shoff,
        header.shnum,
        header.shentsize,
    )?;
    Ok(())
}

fn check_span(
    file: &[u8],
    which: &'static str,
    offset: u64,
    count: u16,
    entsize: u16,
) -> Result<(), ElfError> {
    if count == 0 {
        return Ok(());
    }
    if entsize == 0 {
        return Err(ElfError::ZeroEntrySize { which });
    }
    let size = (count as u64)
        .checked_mul(entsize as u64)
        .ok_or(ElfError::TableOverflow { which })?;
    let end = offset
        .checked_add(size)
        .ok_or(ElfError::TableOverflow { which })?;
    if end > file.len() as u64 {
        return Err(ElfError::TableOutOfBounds {
            which,
            offset,
            size,
            file_len: file.len(),
        });
    }
    Ok(())
}

fn fit_u32(field: &'static str, value: u64) -> Result<(), ElfError> {
    if value > u32::MAX as u64 {
        Err(ElfError::ValueTooWide { field, value })
    } else {
        Ok(())
    }
}

fn u16_at(input: &[u8], at: usize, data: ElfData) -> Result<u16, ElfError> {
    let bytes = bytes_at::<2>(input, at)?;
    Ok(match data {
        ElfData::Little => u16::from_le_bytes(bytes),
        ElfData::Big => u16::from_be_bytes(bytes),
    })
}

fn u32_at(input: &[u8], at: usize, data: ElfData) -> Result<u32, ElfError> {
    let bytes = bytes_at::<4>(input, at)?;
    Ok(match data {
        ElfData::Little => u32::from_le_bytes(bytes),
        ElfData::Big => u32::from_be_bytes(bytes),
    })
}

fn u64_at(input: &[u8], at: usize, data: ElfData) -> Result<u64, ElfError> {
    let bytes = bytes_at::<8>(input, at)?;
    Ok(match data {
        ElfData::Little => u64::from_le_bytes(bytes),
        ElfData::Big => u64::from_be_bytes(bytes),
    })
}

fn bytes_at<const N: usize>(input: &[u8], at: usize) -> Result<[u8; N], ElfError> {
    let end = at.checked_add(N).ok_or(ElfError::Truncated {
        need: usize::MAX,
        have: input.len(),
    })?;
    if end > input.len() {
        return Err(ElfError::Truncated {
            need: end,
            have: input.len(),
        });
    }
    let mut bytes = [0u8; N];
    bytes.copy_from_slice(&input[at..end]);
    Ok(bytes)
}

fn push_u16(out: &mut Vec<u8>, value: u16, data: ElfData) {
    let bytes = match data {
        ElfData::Little => value.to_le_bytes(),
        ElfData::Big => value.to_be_bytes(),
    };
    out.extend_from_slice(&bytes);
}

fn push_u32(out: &mut Vec<u8>, value: u32, data: ElfData) {
    let bytes = match data {
        ElfData::Little => value.to_le_bytes(),
        ElfData::Big => value.to_be_bytes(),
    };
    out.extend_from_slice(&bytes);
}

fn push_u64(out: &mut Vec<u8>, value: u64, data: ElfData) {
    let bytes = match data {
        ElfData::Little => value.to_le_bytes(),
        ElfData::Big => value.to_be_bytes(),
    };
    out.extend_from_slice(&bytes);
}
