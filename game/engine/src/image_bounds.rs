//! Bounded decoding for pictures that come from a file someone else made: an exhibit picture in an imported
//! world, a texture pack's PNG, a skin (the 2026-12 security review, B4 and B5).
//!
//! `image::load_from_memory` allows one decode up to 512 MiB, and a flat PNG of tens of KB can claim that
//! much. Every decode here goes through [`decode`], which reads the header first and refuses a picture
//! past [`MAX_SIDE`] a side or [`MAX_ALLOC`] bytes, so a crafted file costs no more than an ordinary large
//! photo. [`dimensions`] reads only the header, for a caller that must refuse before decoding.

use std::io::Cursor;

/// The longest side of a picture read from a file (in pixels). A texture pack's animated strip may be
/// taller: [`decode_strip`].
pub const MAX_SIDE: u32 = 8192;
/// The most bytes one decode may allocate: a full [`MAX_SIDE`] square in RGBA with room for the decoder's
/// own buffers, so any 8-bit picture within the side limit decodes (a 48 or 50 megapixel phone photo
/// among them; 128 MiB refused those, the 2026-12 security review, second round).
pub const MAX_ALLOC: u64 = (MAX_SIDE as u64) * (MAX_SIDE as u64) * 4 + 64 * 1024 * 1024;

/// The formats a picture from a file may be in: what the game, its exhibit studio and skin editors
/// write. Anything else (AVIF, EXR, TIFF, DDS and the rest the `image` crate can read) is refused before a
/// decoder sees it (the 2026-12 security review, B4).
fn allowed(format: image::ImageFormat) -> bool {
    matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP | image::ImageFormat::Gif)
}

fn reader(bytes: &[u8], max_height: u32) -> Result<image::ImageReader<Cursor<&[u8]>>, String> {
    let format = image::guess_format(bytes).map_err(|e| format!("not a picture ({e})"))?;
    if !allowed(format) {
        return Err(format!("{format:?} pictures are not read"));
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(max_height);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    Ok(reader)
}

fn bounded_dimensions(bytes: &[u8], max_height: u32) -> Result<(u32, u32), String> {
    let (w, h) = reader(bytes, max_height)?.into_dimensions().map_err(|e| e.to_string())?;
    if w > MAX_SIDE || h > max_height {
        return Err(format!("{w}x{h} is larger than {MAX_SIDE} wide or {max_height} tall"));
    }
    Ok((w, h))
}

/// A picture's size from its header alone, refused past [`MAX_SIDE`].
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    bounded_dimensions(bytes, MAX_SIDE)
}

/// Decode a picture within [`MAX_SIDE`] and [`MAX_ALLOC`].
pub fn decode(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    dimensions(bytes)?;
    reader(bytes, MAX_SIDE)?.decode().map_err(|e| e.to_string())
}

/// The tallest a texture pack's animated strip may be: [`MAX_SIDE`] a frame, at most this many frames
/// (`texture_registry::MAX_ANIM_FRAMES`). Its width is still within [`MAX_SIDE`], and [`MAX_ALLOC`] still
/// bounds the whole decode.
pub const MAX_STRIP_FRAMES: u32 = 64;

/// [`dimensions`] for a texture pack's file, which may be an animated strip taller than [`MAX_SIDE`].
pub fn strip_dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    bounded_dimensions(bytes, MAX_SIDE * MAX_STRIP_FRAMES)
}

/// [`decode`] for a texture pack's file (see [`strip_dimensions`]).
pub fn decode_strip(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    strip_dimensions(bytes)?;
    reader(bytes, MAX_SIDE * MAX_STRIP_FRAMES)?.decode().map_err(|e| e.to_string())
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

    /// The 2026-12 security review, second round: a format the game never writes is refused before a decoder
    /// sees it; the ones it does write still decode.
    #[test]
    fn only_the_formats_the_game_writes_are_read() {
        let img = image::RgbaImage::new(4, 4);
        for format in [image::ImageFormat::Tiff, image::ImageFormat::Bmp, image::ImageFormat::Tga] {
            let mut out = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(img.clone()).write_to(&mut out, format).unwrap();
            assert!(decode(out.get_ref()).is_err(), "{format:?} was read");
        }
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg, image::ImageFormat::Gif, image::ImageFormat::WebP] {
            let mut out = std::io::Cursor::new(Vec::new());
            let pic = if format == image::ImageFormat::Jpeg {
                image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(img.clone()).to_rgb8())
            } else {
                image::DynamicImage::ImageRgba8(img.clone())
            };
            pic.write_to(&mut out, format).unwrap();
            assert!(decode(out.get_ref()).is_ok(), "{format:?} wasn't read");
        }
    }

    /// The 2026-12 security review, second round: a large phone photo within the side limit decodes, and an
    /// HD pack's animated strip taller than the side limit decodes as a strip.
    // A 48 megapixel RGBA photo fits the allocation limit.
    const _: () = assert!(MAX_ALLOC >= 8000 * 6000 * 4);

    #[test]
    fn a_large_photo_and_a_tall_strip_decode() {
        let strip = png(512, 512 * 32);
        assert!(dimensions(&strip).is_err(), "a picture past the side limit was read as a picture");
        let img = decode_strip(&strip).expect("an HD strip didn't decode");
        assert_eq!((img.width(), img.height()), (512, 512 * 32));
        assert!(strip_dimensions(&png(MAX_SIDE + 1, 16)).is_err(), "a strip past the side limit wide was read");
    }

    #[test]
    fn something_that_is_not_a_picture_is_refused() {
        assert!(decode(b"not a picture").is_err());
    }
}
