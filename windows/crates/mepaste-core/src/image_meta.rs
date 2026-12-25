/// Lightweight image header inspection (no full pixel decode needed).
///
/// Mirrors `CGImageSourceCopyPropertiesAtIndex` in macOS `ClipboardRecord.swift`:
/// extracts pixel `(width, height)` and MIME type directly from image headers,
/// returning `None` for empty or malformed image bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageDimensions {
    pub width: u32,
    pub height: u32,
    pub mime_type: &'static str,
}

pub fn inspect_image_dimensions(data: &[u8]) -> Option<ImageDimensions> {
    if data.len() < 8 {
        return None;
    }
    if let Some((w, h)) = parse_png(data) {
        return make_dims(w, h, "image/png");
    }
    if let Some((w, h)) = parse_tiff(data) {
        return make_dims(w, h, "image/tiff");
    }
    if let Some((w, h)) = parse_bmp(data) {
        return make_dims(w, h, "image/bmp");
    }
    if let Some((w, h)) = parse_jpeg(data) {
        return make_dims(w, h, "image/jpeg");
    }
    if let Some((w, h)) = parse_gif(data) {
        return make_dims(w, h, "image/gif");
    }
    if let Some((w, h)) = parse_webp(data) {
        return make_dims(w, h, "image/webp");
    }
    None
}

fn make_dims(width: u32, height: u32, mime_type: &'static str) -> Option<ImageDimensions> {
    if width > 0 && height > 0 {
        Some(ImageDimensions {
            width,
            height,
            mime_type,
        })
    } else {
        None
    }
}

fn parse_png(data: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if data.len() < 24 || &data[0..8] != PNG_SIG || &data[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let height = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    Some((width, height))
}

fn parse_tiff(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 8 {
        return None;
    }
    let little_endian = match &data[0..4] {
        [b'I', b'I', 42, 0] => true,
        [b'M', b'M', 0, 42] => false,
        _ => return None,
    };
    let read_u16 = |offset: usize| -> Option<u16> {
        let slice = data.get(offset..offset + 2)?;
        let bytes = [slice[0], slice[1]];
        Some(if little_endian {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let read_u32 = |offset: usize| -> Option<u32> {
        let slice = data.get(offset..offset + 4)?;
        let bytes = [slice[0], slice[1], slice[2], slice[3]];
        Some(if little_endian {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };

    let ifd_offset = read_u32(4)? as usize;
    let entry_count = read_u16(ifd_offset)? as usize;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;

    for i in 0..entry_count {
        let entry_offset = ifd_offset.checked_add(2)?.checked_add(i.checked_mul(12)?)?;
        let tag = read_u16(entry_offset)?;
        let field_type = read_u16(entry_offset + 2)?;
        let count = read_u32(entry_offset + 4)?;
        if count != 1 {
            continue;
        }
        let value = match field_type {
            3 => read_u16(entry_offset + 8)? as u32, // SHORT
            4 => read_u32(entry_offset + 8)?,        // LONG
            _ => continue,
        };
        match tag {
            256 => width = Some(value),  // ImageWidth
            257 => height = Some(value), // ImageLength
            _ => {}
        }
        if let (Some(w), Some(h)) = (width, height) {
            return Some((w, h));
        }
    }
    None
}

fn parse_bmp(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 26 || &data[0..2] != b"BM" {
        return None;
    }
    let header_size = u32::from_le_bytes([data[14], data[15], data[16], data[17]]);
    if header_size >= 40 {
        let w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]);
        let h = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
        if w > 0 && h != 0 {
            return Some((w as u32, h.unsigned_abs()));
        }
    } else if header_size == 12 && data.len() >= 22 {
        let w = u16::from_le_bytes([data[18], data[19]]) as u32;
        let h = u16::from_le_bytes([data[20], data[21]]) as u32;
        return Some((w, h));
    }
    None
}

fn parse_gif(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 10 || (&data[0..6] != b"GIF87a" && &data[0..6] != b"GIF89a") {
        return None;
    }
    let width = u16::from_le_bytes([data[6], data[7]]) as u32;
    let height = u16::from_le_bytes([data[8], data[9]]) as u32;
    Some((width, height))
}

fn parse_jpeg(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut pos = 2;
    while pos + 3 < data.len() {
        while pos < data.len() && data[pos] != 0xFF {
            pos += 1;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if matches!(marker, 0x01 | 0xD0..=0xD7) {
            continue;
        }
        if pos + 2 > data.len() {
            break;
        }
        let segment_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if segment_len < 2 || pos + segment_len > data.len() {
            break;
        }
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof && segment_len >= 7 {
            let height = u16::from_be_bytes([data[pos + 3], data[pos + 4]]) as u32;
            let width = u16::from_be_bytes([data[pos + 5], data[pos + 6]]) as u32;
            return Some((width, height));
        }
        pos += segment_len;
    }
    None
}

fn parse_webp(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 30 || &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return None;
    }
    match &data[12..16] {
        b"VP8 " if data.len() >= 30 && data[23..26] == [0x9D, 0x01, 0x2A] => {
            let w = (u16::from_le_bytes([data[26], data[27]]) & 0x3FFF) as u32;
            let h = (u16::from_le_bytes([data[28], data[29]]) & 0x3FFF) as u32;
            Some((w, h))
        }
        b"VP8L" if data.len() >= 25 && data[20] == 0x2F => {
            let bits = u32::from_le_bytes([data[21], data[22], data[23], data[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            Some((w, h))
        }
        b"VP8X" if data.len() >= 30 => {
            let w = (data[24] as u32 | ((data[25] as u32) << 8) | ((data[26] as u32) << 16)) + 1;
            let h = (data[27] as u32 | ((data[28] as u32) << 8) | ((data[29] as u32) << 16)) + 1;
            Some((w, h))
        }
        _ => None,
    }
}
