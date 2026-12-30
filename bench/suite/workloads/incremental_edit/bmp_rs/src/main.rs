//! Minimal 24-bit uncompressed BMP metadata decoder (idiomatic Rust).
//! Exact behavioral match to `examples/bmp.sting` + `examples/binary.sting` reader subset.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BmpInfo {
    pub status: i32,
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub pixel_bytes: i32,
    pub pixel_offset: i32,
}

impl BmpInfo {
    fn fail(status: i32) -> Self {
        Self { status, width: 0, height: 0, stride: 0, pixel_bytes: 0, pixel_offset: 0 }
    }
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u16_le(&mut self) -> Option<u16> {
        let slice = self.buf.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_le_bytes([slice[0], slice[1]]))
    }

    fn read_u32_le(&mut self) -> Option<u32> {
        let slice = self.buf.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }
}

pub fn decode(buf: &[u8]) -> BmpInfo {
    if buf.len() > i32::MAX as usize {
        return BmpInfo::fail(6);
    }
    let file_len = buf.len() as i32;
    if file_len < 54 {
        return BmpInfo::fail(2);
    }
    let mut c = Cursor { buf, pos: 0 };
    let (Some(b0), Some(b1)) = (c.read_u8(), c.read_u8()) else {
        return BmpInfo::fail(6);
    };
    if b0 != b'B' || b1 != b'M' {
        return BmpInfo::fail(1);
    }
    let Some(declared_u) = c.read_u32_le() else {
        return BmpInfo::fail(6);
    };
    let Ok(declared) = i32::try_from(declared_u) else {
        return BmpInfo::fail(3);
    };
    if c.read_u32_le().is_none() {
        return BmpInfo::fail(6);
    }
    let Some(off_u) = c.read_u32_le() else {
        return BmpInfo::fail(6);
    };
    let Ok(pixel_offset) = i32::try_from(off_u) else {
        return BmpInfo::fail(7);
    };
    let Some(dib) = c.read_u32_le() else {
        return BmpInfo::fail(4);
    };
    if dib != 40 {
        return BmpInfo::fail(4);
    }
    let Some(width_u) = c.read_u32_le() else {
        return BmpInfo::fail(6);
    };
    let Ok(width) = i32::try_from(width_u) else {
        return BmpInfo::fail(4);
    };
    if width <= 0 {
        return BmpInfo::fail(4);
    }
    let Some(height_u) = c.read_u32_le() else {
        return BmpInfo::fail(6);
    };
    let Ok(height) = i32::try_from(height_u) else {
        return BmpInfo::fail(4);
    };
    if height <= 0 {
        return BmpInfo::fail(4);
    }
    if c.read_u16_le() != Some(1) || c.read_u16_le() != Some(24) || c.read_u32_le() != Some(0) {
        return BmpInfo::fail(4);
    }
    if pixel_offset < 54 || pixel_offset > file_len {
        return BmpInfo::fail(7);
    }
    if width > 100_000_000 || height > 100_000_000 {
        return BmpInfo::fail(5);
    }
    let Some(unpadded) = width.checked_mul(3) else {
        return BmpInfo::fail(5);
    };
    let stride = if unpadded % 4 == 0 {
        unpadded
    } else {
        (unpadded / 4 + 1) * 4
    };
    let Some(pixel_bytes) = stride.checked_mul(height) else {
        return BmpInfo::fail(5);
    };
    if pixel_bytes > file_len - pixel_offset {
        return BmpInfo::fail(2);
    }
    if declared < 54 {
        return BmpInfo::fail(3);
    }
    if declared > file_len {
        return BmpInfo::fail(2);
    }
    if declared < pixel_bytes || pixel_offset > declared - pixel_bytes {
        return BmpInfo::fail(8);
    }
    BmpInfo { status: 0, width, height, stride, pixel_bytes, pixel_offset }
}

fn main() {
    let mut img = vec![0u8; 78];
    img[0] = b'B';
    img[1] = b'M';
    img[2..6].copy_from_slice(&78u32.to_le_bytes());
    img[10..14].copy_from_slice(&54u32.to_le_bytes());
    img[14..18].copy_from_slice(&40u32.to_le_bytes());
    img[18..22].copy_from_slice(&3u32.to_le_bytes());
    img[22..26].copy_from_slice(&2u32.to_le_bytes());
    img[26..28].copy_from_slice(&1u16.to_le_bytes());
    img[28..30].copy_from_slice(&24u16.to_le_bytes());
    assert_eq!(
        decode(&img),
        BmpInfo { status: 0, width: 3, height: 2, stride: 12, pixel_bytes: 24, pixel_offset: 54 }
    );
    let mut bad_sig = img.clone();
    bad_sig[0] = b'X';
    assert_eq!(decode(&bad_sig).status, 1);
    assert_eq!(decode(&img[..77]).status, 2);
    assert_eq!(decode(&img[..10]).status, 2);
    let mut bad_off = img.clone();
    bad_off[10..14].copy_from_slice(&10u32.to_le_bytes());
    assert_eq!(decode(&bad_off).status, 7);
}
