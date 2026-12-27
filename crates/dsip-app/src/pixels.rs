//! How large a received picture says it is, read from its first bytes and never decoded: a file of a few hundred
//! kilobytes can declare a picture of gigabytes, and the screen that shows it would take them all to find out. A
//! picture whose size cannot be read, or that is over the limit, is offered as a file and not shown.
//!
//! Spec: none (infrastructure). M§8.4 bounds a blob's bytes; what a client shows of it is its own.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The most pixels of a picture shown in a conversation: more than phones' cameras make (200 million), for a JPEG,
/// which decodes at a fraction of its size.
const MAX_JPEG: u64 = 210_000_000;
/// The same for the formats that are decoded whole before they are made smaller: 40 million, 160 MB.
const MAX_OTHER: u64 = 40_000_000;
/// The most pixels on a side of a profile card's picture (§19.4: 4,096 bytes at most, shown small).
pub(crate) const MAX_CARD_SIDE: u32 = 1024;

/// Whether the picture in the file at `path` may be shown.
pub(crate) fn showable(path: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut head = [0u8; 32];
    let n = f.read(&mut head).unwrap_or(0);
    let jpeg = head[..n].starts_with(&[0xff, 0xd8]);
    let Some((w, h)) = (if jpeg { jpeg_size(&mut f) } else { size(&head[..n]) }) else { return false };
    w > 0 && h > 0 && u64::from(w) * u64::from(h) <= if jpeg { MAX_JPEG } else { MAX_OTHER }
}

/// Whether a profile card's picture, `bytes`, may be shown.
pub(crate) fn card_showable(bytes: &[u8]) -> bool {
    let of = if bytes.starts_with(&[0xff, 0xd8]) { jpeg_size(&mut std::io::Cursor::new(bytes)) } else { size(bytes) };
    of.is_some_and(|(w, h)| (1..=MAX_CARD_SIDE).contains(&w) && (1..=MAX_CARD_SIDE).contains(&h))
}

/// Width and height from the first 32 bytes of a PNG, GIF, WebP or BMP.
fn size(b: &[u8]) -> Option<(u32, u32)> {
    let be = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let le = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let le16 = |i: usize| Some(u32::from(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?)));
    let le24 = |i: usize| Some(u32::from(*b.get(i)?) | u32::from(*b.get(i + 1)?) << 8 | u32::from(*b.get(i + 2)?) << 16);
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return (b.get(12..16)? == b"IHDR").then_some((be(16)?, be(20)?));
    }
    if b.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?));
    }
    if b.starts_with(b"BM") {
        return Some((le(18)?, (le(22)? as i32).unsigned_abs()));
    }
    if b.starts_with(b"RIFF") && b.get(8..12)? == b"WEBP" {
        return match b.get(12..16)? {
            b"VP8 " => Some((le16(26)? & 0x3fff, le16(28)? & 0x3fff)),
            b"VP8L" => {
                let bits = le(21)?;
                Some(((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1))
            }
            b"VP8X" => Some((le24(24)? + 1, le24(27)? + 1)),
            _ => None,
        };
    }
    None
}

/// Width and height from a JPEG's frame header, its segments skipped one by one.
fn jpeg_size(f: &mut (impl Read + Seek)) -> Option<(u32, u32)> {
    f.seek(SeekFrom::Start(2)).ok()?;
    // more segments than any camera writes before the frame
    for _ in 0..512 {
        let mut m = [0u8; 2];
        f.read_exact(&mut m).ok()?;
        while m == [0xff, 0xff] {
            f.read_exact(&mut m[1..]).ok()?; // fill bytes
        }
        if m[0] != 0xff {
            return None;
        }
        if matches!(m[1], 0x01 | 0xd0..=0xd8) {
            continue; // no length
        }
        let mut len = [0u8; 2];
        f.read_exact(&mut len).ok()?;
        let len = i64::from(u16::from_be_bytes(len));
        // SOF0-15, but for DHT, JPG and DAC, which share the range
        if matches!(m[1], 0xc0..=0xcf) && !matches!(m[1], 0xc4 | 0xc8 | 0xcc) {
            let mut frame = [0u8; 5];
            f.read_exact(&mut frame).ok()?;
            return Some((u32::from(u16::from_be_bytes([frame[3], frame[4]])), u32::from(u16::from_be_bytes([frame[1], frame[2]]))));
        }
        if m[1] == 0xda || m[1] == 0xd9 || len < 2 {
            return None; // the picture's data, or its end, with no frame before it
        }
        f.seek(SeekFrom::Current(len - 2)).ok()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &w.to_be_bytes(), &h.to_be_bytes(), &[8, 6, 0, 0, 0, 0, 0, 0, 0]].concat()
    }

    /// A JPEG up to its frame header, with an application segment before it as a camera writes.
    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        [&[0xff, 0xd8, 0xff, 0xe1, 0x01, 0x02][..], &[0u8; 256], &[0xff, 0xc4, 0x00, 0x04, 1, 2], &[0xff, 0xc2, 0x00, 0x11, 8], &h.to_be_bytes(), &w.to_be_bytes(), &[3]].concat()
    }

    #[test]
    fn sizes_are_read_from_the_header() {
        assert_eq!(size(&png(640, 480)), Some((640, 480)));
        assert_eq!(size(b"GIF89a\x40\x01\xf0\x00"), Some((320, 240)));
        assert_eq!(jpeg_size(&mut std::io::Cursor::new(jpeg(4000, 3000))), Some((4000, 3000)));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend([0x7f, 0x02, 0x00, 0xdf, 0x01, 0x00]);
        assert_eq!(size(&webp), Some((640, 480)));
        assert_eq!(size(b"<svg xmlns="), None);
        assert_eq!(jpeg_size(&mut std::io::Cursor::new(b"\xff\xd8\xff\xe1\xff\xff")), None);
    }

    #[test]
    fn a_picture_that_says_it_is_huge_is_not_shown() {
        let dir = std::env::temp_dir().join(format!("dsip-app-pixels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (bytes, shown) in [
            (png(4000, 3000), true),
            (png(30_000, 30_000), false),
            (jpeg(16_320, 12_240), true),
            (jpeg(65_000, 65_000), false),
            (png(0, 10), false),
            (b"not a picture".to_vec(), false),
        ] {
            let p = dir.join("p");
            std::fs::write(&p, &bytes).unwrap();
            assert_eq!(showable(&p), shown, "{:?}", size(&bytes));
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(card_showable(&png(256, 256)) && !card_showable(&png(20_000, 20_000)) && card_showable(&jpeg(128, 128)));
    }
}
