/// Byte offsets into a source file. `end` is exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self {
            start: start as u32,
            end: end as u32,
        }
    }

    pub fn point(offset: usize) -> Self {
        Self::new(offset, offset)
    }
}

/// 1-indexed line and column. `\r\n` counts as one newline; `\r` does not
/// advance the column.
pub fn line_col(src: &str, offset: usize) -> (u32, u32) {
    let mut line = 1u32;
    let mut col = 1u32;
    let bytes = src.as_bytes();
    let n = offset.min(bytes.len());
    let mut i = 0;
    while i < n {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            col = 1;
        } else if b != b'\r' {
            col += 1;
        }
        i += 1;
    }
    (line, col)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_byte_is_1_1() {
        assert_eq!(line_col("abc", 0), (1, 1));
    }

    #[test]
    fn crlf_does_not_double_count() {
        assert_eq!(line_col("a\r\nb", 3), (2, 1));
    }
}
