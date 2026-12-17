//! Bounded decoding for pictures that come from a file someone else made: an exhibit picture in an imported
//! world, a texture pack's PNG, a skin (the 2026-12 security review, B4 and B5).
//!
//! `image::load_from_memory` allows one decode up to 512 MiB, and a flat PNG of tens of KB can claim that
//! much. Every decode here goes through [`decode`], which reads the header first and refuses a picture
//! past [`MAX_SIDE`] a side or [`MAX_ALLOC`] bytes, so a crafted file costs no more than an ordinary large
//! photo. [`dimensions`] reads only the header, for a caller that must refuse before decoding.

use std::io::Cursor;

/// The longest side of a picture read from a file (in pixels).
pub const MAX_SIDE: u32 = 8192;
/// The most bytes one decode may allocate.
pub const MAX_ALLOC: u64 = 128 * 1024 * 1024;

fn reader(bytes: &[u8]) -> Result<image::ImageReader<Cursor<&[u8]>>, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("not a picture ({e})"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    Ok(reader)
}

/// A picture's size from its header alone, refused past [`MAX_SIDE`].
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    let (w, h) = reader(bytes)?.into_dimensions().map_err(|e| e.to_string())?;
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(format!("{w}x{h} is larger than {MAX_SIDE} a side"));
    }
    Ok((w, h))
}

/// Decode a picture within [`MAX_SIDE`] and [`MAX_ALLOC`].
pub fn decode(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    dimensions(bytes)?;
    reader(bytes)?.decode().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::new(w, h);
        let mut out = Vec::new();
        img.write_with_encoder(image::codecs::png::PngEncoder::new(&mut out)).unwrap();
        out
    }

    #[test]
    fn an_ordinary_picture_decodes() {
        let img = decode(&png(64, 32)).expect("decodes");
        assert_eq!((img.width(), img.height()), (64, 32));
    }

    #[test]
    fn a_picture_past_the_side_limit_is_refused_before_it_is_decoded() {
        let tall = png(1, MAX_SIDE + 1);
        assert!(tall.len() < 64 * 1024, "the file itself is small: {}", tall.len());
        assert!(dimensions(&tall).is_err());
        assert!(decode(&tall).is_err());
    }

    #[test]
    fn something_that_is_not_a_picture_is_refused() {
        assert!(decode(b"not a picture").is_err());
    }
}
