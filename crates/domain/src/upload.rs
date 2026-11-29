pub const MAX_PHOTO_BYTES: usize = 2 * 1024 * 1024;

const JPEG_MAGIC: &[u8] = &[0xFF, 0xD8, 0xFF];
const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const RIFF_MAGIC: &[u8] = b"RIFF";
const WEBP_MAGIC: &[u8] = b"WEBP";
const WEBP_TAG_OFFSET: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
    Webp,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UploadError {
    #[error("Foto maksimal 2 MB")]
    TooLarge,
    #[error("Foto harus berformat JPG, PNG, atau WebP")]
    UnsupportedType,
}

impl ImageKind {
    pub fn extension(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "jpg",
            ImageKind::Png => "png",
            ImageKind::Webp => "webp",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "image/jpeg",
            ImageKind::Png => "image/png",
            ImageKind::Webp => "image/webp",
        }
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "jpg" => Some(ImageKind::Jpeg),
            "png" => Some(ImageKind::Png),
            "webp" => Some(ImageKind::Webp),
            _ => None,
        }
    }
}

pub fn detect_image(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.starts_with(JPEG_MAGIC) {
        return Some(ImageKind::Jpeg);
    }
    if bytes.starts_with(PNG_MAGIC) {
        return Some(ImageKind::Png);
    }
    let is_webp = bytes.starts_with(RIFF_MAGIC)
        && bytes
            .get(WEBP_TAG_OFFSET..WEBP_TAG_OFFSET + WEBP_MAGIC.len())
            .is_some_and(|tag| tag == WEBP_MAGIC);
    is_webp.then_some(ImageKind::Webp)
}

pub fn validate_photo(bytes: &[u8]) -> Result<ImageKind, UploadError> {
    if bytes.len() > MAX_PHOTO_BYTES {
        return Err(UploadError::TooLarge);
    }
    detect_image(bytes).ok_or(UploadError::UnsupportedType)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_formats() {
        assert_eq!(
            detect_image(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(ImageKind::Jpeg)
        );
        assert_eq!(detect_image(PNG_MAGIC), Some(ImageKind::Png));
        assert_eq!(detect_image(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageKind::Webp));
        assert_eq!(detect_image(b"GIF89a"), None);
        assert_eq!(detect_image(b"<?php echo 1;"), None);
    }

    #[test]
    fn rejects_oversized_photo() {
        let mut bytes = JPEG_MAGIC.to_vec();
        bytes.resize(MAX_PHOTO_BYTES + 1, 0);
        assert_eq!(validate_photo(&bytes), Err(UploadError::TooLarge));
    }
}
