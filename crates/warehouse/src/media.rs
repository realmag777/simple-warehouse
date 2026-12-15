//! Product photos on disk: `fotos\<product_id>.jpg`, at most 600 px on the
//! long side. Every upload is decoded and re-encoded as JPEG, so only real
//! images are ever stored and the camera orientation is applied.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader};

pub const PHOTO_MAX_SIDE: u32 = 600;
pub const JPEG_QUALITY: u8 = 85;
/// Upload limit for one image.
pub const MAX_UPLOAD_BYTES: usize = 25 * 1024 * 1024;

/// Decode an uploaded image, honouring the EXIF orientation of phone photos.
fn decode(bytes: &[u8]) -> anyhow::Result<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().context("unreadable image")?;
    let mut decoder = reader.into_decoder().context("unsupported image format")?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).context("damaged image")?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image)
}

/// Shrink to `max_side` on the long side (never enlarge) and encode as JPEG.
pub fn to_jpeg(bytes: &[u8], max_side: u32) -> anyhow::Result<Vec<u8>> {
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(anyhow!("image too large"));
    }
    let image = decode(bytes)?;
    let image = if image.width().max(image.height()) > max_side {
        image.resize(max_side, max_side, FilterType::Lanczos3)
    } else {
        image
    };
    let rgb = image.to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&rgb).context("cannot encode JPEG")?;
    Ok(out)
}

/// Write a file through a temporary name so a crash never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(&tmp, path)
}

pub fn photo_path(photos_dir: &Path, product_id: i64) -> PathBuf {
    photos_dir.join(format!("{product_id}.jpg"))
}

pub fn save_photo(photos_dir: &Path, product_id: i64, upload: &[u8]) -> anyhow::Result<()> {
    let jpeg = to_jpeg(upload, PHOTO_MAX_SIDE)?;
    write_atomic(&photo_path(photos_dir, product_id), &jpeg)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, image::Rgb([200, 30, 30])));
        let mut bytes = Vec::new();
        image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
        bytes
    }

    fn dimensions(jpeg: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(jpeg).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn large_image_is_reduced_to_600_on_the_long_side() {
        let jpeg = to_jpeg(&png(1800, 1200), PHOTO_MAX_SIDE).unwrap();
        assert_eq!(&jpeg[..3], &[0xFF, 0xD8, 0xFF]);
        assert_eq!(dimensions(&jpeg), (600, 400));
        let portrait = to_jpeg(&png(900, 1800), PHOTO_MAX_SIDE).unwrap();
        assert_eq!(dimensions(&portrait), (300, 600));
    }

    #[test]
    fn small_image_is_not_enlarged_and_non_images_are_rejected() {
        let jpeg = to_jpeg(&png(320, 240), PHOTO_MAX_SIDE).unwrap();
        assert_eq!(dimensions(&jpeg), (320, 240));
        assert!(to_jpeg(b"<html>not an image</html>", PHOTO_MAX_SIDE).is_err());
        assert!(to_jpeg(&[], PHOTO_MAX_SIDE).is_err());
    }
}
