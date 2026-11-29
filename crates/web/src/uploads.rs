use std::io::Cursor;

use domain::upload::{ImageKind, UploadError, validate_document, validate_photo};
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

pub const MAX_DIMENSION: u32 = 1600;
const MAX_SOURCE_DIMENSION: u32 = 12_000;
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;
const WEBP_QUALITY: f32 = 80.0;

#[derive(Debug, Clone)]
pub struct Upload {
    pub kind: ImageKind,
    pub bytes: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum UploadRejected {
    #[error(transparent)]
    Invalid(#[from] UploadError),
    #[error("Gambar rusak atau tidak bisa dibaca")]
    Unreadable,
    #[error("Gambar gagal diproses, coba file lain")]
    Encode,
}

pub async fn photo(bytes: &[u8]) -> Result<Upload, UploadRejected> {
    let kind = validate_photo(bytes)?;
    convert(kind, bytes).await
}

pub async fn document(bytes: &[u8]) -> Result<Upload, UploadRejected> {
    let kind = validate_document(bytes)?;
    convert(kind, bytes).await
}

async fn convert(kind: ImageKind, bytes: &[u8]) -> Result<Upload, UploadRejected> {
    if kind == ImageKind::Pdf {
        return Ok(Upload {
            kind,
            bytes: bytes.to_vec(),
        });
    }
    let source = bytes.to_vec();
    let webp = tokio::task::spawn_blocking(move || to_webp(&source))
        .await
        .map_err(|_| UploadRejected::Encode)??;
    Ok(Upload {
        kind: ImageKind::Webp,
        bytes: webp,
    })
}

pub fn to_webp(bytes: &[u8]) -> Result<Vec<u8>, UploadRejected> {
    let image = decode(bytes).map_err(|_| UploadRejected::Unreadable)?;
    encode(&fit(image))
}

fn decode(bytes: &[u8]) -> image::ImageResult<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_DIMENSION);
    limits.max_image_height = Some(MAX_SOURCE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    limits
}

fn fit(image: DynamicImage) -> DynamicImage {
    if image.width() <= MAX_DIMENSION && image.height() <= MAX_DIMENSION {
        return image;
    }
    image.resize(MAX_DIMENSION, MAX_DIMENSION, FilterType::CatmullRom)
}

fn encode(image: &DynamicImage) -> Result<Vec<u8>, UploadRejected> {
    let (width, height) = (image.width(), image.height());
    let encoded = if image.color().has_alpha() {
        let pixels = image.to_rgba8();
        webp::Encoder::from_rgba(&pixels, width, height).encode_simple(false, WEBP_QUALITY)
    } else {
        let pixels = image.to_rgb8();
        webp::Encoder::from_rgb(&pixels, width, height).encode_simple(false, WEBP_QUALITY)
    };
    encoded
        .map(|memory| memory.to_vec())
        .map_err(|_| UploadRejected::Encode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let image = RgbImage::from_pixel(width, height, Rgb([200, 120, 40]));
        let mut out = Cursor::new(Vec::new());
        assert!(image.write_to(&mut out, ImageFormat::Jpeg).is_ok());
        out.into_inner()
    }

    fn decoded(bytes: &[u8]) -> Option<DynamicImage> {
        image::load_from_memory_with_format(bytes, ImageFormat::WebP).ok()
    }

    #[tokio::test]
    async fn converts_and_shrinks_large_photos_to_webp() {
        let Ok(upload) = photo(&jpeg(3200, 1600)).await else {
            panic!("foto valid harus dikonversi");
        };
        assert_eq!(upload.kind, ImageKind::Webp);
        let image = decoded(&upload.bytes);
        assert_eq!(
            image.map(|image| (image.width(), image.height())),
            Some((1600, 800))
        );
    }

    #[tokio::test]
    async fn keeps_small_images_size_and_transparency() {
        let png = RgbaImage::from_pixel(64, 32, Rgba([10, 20, 30, 0]));
        let mut out = Cursor::new(Vec::new());
        assert!(png.write_to(&mut out, ImageFormat::Png).is_ok());
        let Ok(upload) = photo(out.get_ref()).await else {
            panic!("png valid harus dikonversi");
        };
        let image = decoded(&upload.bytes);
        assert_eq!(
            image.as_ref().map(|image| (image.width(), image.height())),
            Some((64, 32))
        );
        assert_eq!(image.map(|image| image.color().has_alpha()), Some(true));
    }

    #[tokio::test]
    async fn rejects_corrupt_images_and_keeps_pdfs() {
        let mut broken = jpeg(10, 10);
        broken.truncate(20);
        assert!(matches!(
            photo(&broken).await,
            Err(UploadRejected::Unreadable)
        ));
        assert!(matches!(
            photo(b"bukan gambar").await,
            Err(UploadRejected::Invalid(_))
        ));
        let pdf = b"%PDF-1.4 bukti".to_vec();
        let kept = document(&pdf)
            .await
            .map(|upload| (upload.kind, upload.bytes));
        assert_eq!(kept.ok(), Some((ImageKind::Pdf, pdf)));
    }
}
