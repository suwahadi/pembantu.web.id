pub const MAX_PHOTO_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_DOCUMENT_BYTES: usize = 5 * 1024 * 1024;
pub const WORKER_PHOTO_DIR: &str = "workers";

const JPEG_MAGIC: &[u8] = &[0xFF, 0xD8, 0xFF];
const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const RIFF_MAGIC: &[u8] = b"RIFF";
const WEBP_MAGIC: &[u8] = b"WEBP";
const WEBP_TAG_OFFSET: usize = 8;
const PDF_MAGIC: &[u8] = b"%PDF-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
    Webp,
    Pdf,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UploadError {
    #[error("Foto maksimal 10 MB")]
    TooLarge,
    #[error("Foto harus berformat JPG, PNG, atau WebP")]
    UnsupportedType,
    #[error("File maksimal 5 MB")]
    DocumentTooLarge,
    #[error("File harus berformat JPG, PNG, WebP, atau PDF")]
    UnsupportedDocument,
}

impl ImageKind {
    pub fn extension(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "jpg",
            ImageKind::Png => "png",
            ImageKind::Webp => "webp",
            ImageKind::Pdf => "pdf",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "image/jpeg",
            ImageKind::Png => "image/png",
            ImageKind::Webp => "image/webp",
            ImageKind::Pdf => "application/pdf",
        }
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "jpg" => Some(ImageKind::Jpeg),
            "png" => Some(ImageKind::Png),
            "webp" => Some(ImageKind::Webp),
            "pdf" => Some(ImageKind::Pdf),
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

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(PDF_MAGIC)
}

pub fn validate_document(bytes: &[u8]) -> Result<ImageKind, UploadError> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(UploadError::DocumentTooLarge);
    }
    if is_pdf(bytes) {
        return Ok(ImageKind::Pdf);
    }
    detect_image(bytes).ok_or(UploadError::UnsupportedDocument)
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
    fn documents_accept_pdf_and_images_only() {
        assert_eq!(validate_document(b"%PDF-1.7 content"), Ok(ImageKind::Pdf));
        assert_eq!(validate_document(PNG_MAGIC), Ok(ImageKind::Png));
        assert_eq!(
            validate_document(b"MZ executable"),
            Err(UploadError::UnsupportedDocument)
        );
        assert_eq!(
            validate_photo(b"%PDF-1.7"),
            Err(UploadError::UnsupportedType)
        );
    }

    #[test]
    fn rejects_oversized_photo() {
        let mut bytes = JPEG_MAGIC.to_vec();
        bytes.resize(MAX_PHOTO_BYTES + 1, 0);
        assert_eq!(validate_photo(&bytes), Err(UploadError::TooLarge));
    }
}
