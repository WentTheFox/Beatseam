//! Cover art is only shown as thumbnails, and libraries are full of multi-megapixel scans: shrink them before they
//! are stored.

use std::io::Cursor;

use beatseam_core::metadata::CoverArtResizer;
use image::{ImageFormat, ImageReader};

pub struct ImageCoverResizer;

impl CoverArtResizer for ImageCoverResizer {
    async fn resize(&self, bytes: &[u8], _mime_type: &str, max_dimension_px: u32) -> Option<(String, Vec<u8>)> {
        shrink(bytes, max_dimension_px)
    }
}

/// `(mime type, bytes)` of a JPEG no larger than `max` on either side, or `None` if the image already fits or
/// cannot be read.
pub fn shrink(bytes: &[u8], max: u32) -> Option<(String, Vec<u8>)> {
    let image = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.decode().ok()?;
    if image.width() <= max && image.height() <= max {
        return None;
    }
    let mut out = Cursor::new(Vec::new());
    image.thumbnail(max, max).to_rgb8().write_to(&mut out, ImageFormat::Jpeg).ok()?;
    Some(("image/jpeg".to_owned(), out.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(width, height).write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn large_art_is_shrunk_to_a_jpeg_keeping_its_shape() {
        let (mime, bytes) = shrink(&png(1200, 600), 300).unwrap();
        assert_eq!(mime, "image/jpeg");
        let out = image::load_from_memory(&bytes).unwrap();
        assert_eq!((out.width(), out.height()), (300, 150));
    }

    #[test]
    fn small_or_unreadable_art_is_left_to_the_caller() {
        assert!(shrink(&png(200, 200), 300).is_none());
        assert!(shrink(b"not an image", 300).is_none());
    }
}
