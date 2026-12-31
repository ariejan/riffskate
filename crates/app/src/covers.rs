//! Bounded decoding for optional package art. A missing or invalid cover is harmless.
use eframe::egui::ColorImage;
use image::{ImageFormat, ImageReader, Limits, Rgba, RgbaImage, imageops};
use std::io::Cursor;

const SIDE: u32 = 128;
const MAX_ENCODED_BYTES: usize = 8 * 1024 * 1024;
const MAX_DIMENSION: u32 = 4096;
const MAX_PIXELS: u64 = 4 * 1024 * 1024;
const MAX_DECODE_BYTES: u64 = 32 * 1024 * 1024;

/// Decode the package's optional JPEG or PNG cover into a square thumbnail.
pub fn thumbnail(package: &mut feedpak::Package) -> Option<ColorImage> {
    decode(&package.cover().ok()??)
}

fn acceptable_dimensions(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= MAX_DIMENSION
        && height <= MAX_DIMENSION
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

fn reader(bytes: &[u8]) -> Option<ImageReader<Cursor<&[u8]>>> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    Some(reader)
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    square(bytes, SIDE)
}

pub fn artwork(path: &std::path::Path) -> Option<ColorImage> {
    square(&feedpak::Package::open(path).ok()?.cover().ok()??, 640)
}

fn square(bytes: &[u8], side: u32) -> Option<ColorImage> {
    if bytes.is_empty() || bytes.len() > MAX_ENCODED_BYTES {
        return None;
    }
    let (width, height) = reader(bytes)?.into_dimensions().ok()?;
    if !acceptable_dimensions(width, height) {
        return None;
    }
    let decoded = reader(bytes)?.decode().ok()?;
    if !acceptable_dimensions(decoded.width(), decoded.height()) {
        return None;
    }
    let scaled = decoded.thumbnail(side, side).to_rgba8();
    let mut square = RgbaImage::from_pixel(side, side, Rgba([0, 0, 0, 0]));
    imageops::overlay(
        &mut square,
        &scaled,
        i64::from((side - scaled.width()) / 2),
        i64::from((side - scaled.height()) / 2),
    );
    Some(ColorImage::from_rgba_unmultiplied(
        [side as usize, side as usize],
        square.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, ImageFormat, Rgb};

    fn encoded(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let pixels = ImageBuffer::from_pixel(width, height, Rgb([120, 70, 30]));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(pixels)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn png_and_jpeg_make_centered_square_thumbnails() {
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let thumbnail = decode(&encoded(8, 4, format)).unwrap();
            assert_eq!(thumbnail.resolution(), [128, 128]);
            assert_eq!(thumbnail.pixels()[0].a(), 0);
            assert_eq!(thumbnail.pixels()[31 * 128 + 64].a(), 0);
            assert_eq!(thumbnail.pixels()[32 * 128 + 64].a(), 255);
            assert_eq!(thumbnail.pixels()[64 * 128 + 64].a(), 255);
        }
    }

    #[test]
    fn picker_loads_larger_art_from_the_selected_package() {
        let path = std::path::Path::new("../../docs/reference/examples/extended.feedpak");
        assert_eq!(artwork(path).unwrap().resolution(), [640, 640]);
    }

    #[test]
    fn invalid_and_oversize_art_is_ignored() {
        assert!(decode(b"not an image").is_none());
        assert!(decode(&encoded(8, 4, ImageFormat::Png)[..20]).is_none());
        assert!(decode(&vec![0; MAX_ENCODED_BYTES + 1]).is_none());
        assert!(!acceptable_dimensions(4096, 4096));
        assert!(!acceptable_dimensions(0, 100));
        assert!(acceptable_dimensions(2048, 2048));
    }
}
