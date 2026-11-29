use std::io;
use std::path::{Component, Path, PathBuf};

use domain::upload::{WORKER_PHOTO_DIR, detect_image};

use crate::issues::IssueLog;
use crate::workers::{PhotoRequest, WORKERS};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoCopy {
    pub worker_id: i64,
    pub source: PathBuf,
    pub target: String,
}

pub async fn prepare(
    requests: &[PhotoRequest],
    legacy_root: Option<&Path>,
    issues: &mut IssueLog,
) -> Vec<PhotoCopy> {
    let mut copies = Vec::with_capacity(requests.len());
    for request in requests {
        match locate(request, legacy_root).await {
            Ok(copy) => copies.push(copy),
            Err(reason) => issues.adjusted(
                WORKERS,
                request.worker_id,
                format!("foto {} tidak disalin: {reason}", request.legacy_path),
            ),
        }
    }
    copies
}

async fn locate(
    request: &PhotoRequest,
    legacy_root: Option<&Path>,
) -> Result<PhotoCopy, &'static str> {
    let root = legacy_root.ok_or("folder storage lama tidak diberikan")?;
    let relative = Path::new(&request.legacy_path);
    let safe = relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    if !safe {
        return Err("path tidak aman");
    }
    let source = root.join(relative);
    let bytes = tokio::fs::read(&source)
        .await
        .map_err(|_| "file tidak ditemukan")?;
    let kind = detect_image(&bytes).ok_or("format bukan JPG, PNG, atau WebP")?;
    Ok(PhotoCopy {
        worker_id: request.worker_id,
        source,
        target: format!(
            "{WORKER_PHOTO_DIR}/{}.{}",
            uuid::Uuid::new_v4(),
            kind.extension()
        ),
    })
}

pub async fn copy_all(copies: &[PhotoCopy], target_root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut written = Vec::with_capacity(copies.len());
    for copy in copies {
        let target = target_root.join(&copy.target);
        let outcome = copy_one(&copy.source, &target).await;
        if let Err(error) = outcome {
            remove_all(&written).await;
            return Err(error);
        }
        written.push(target);
    }
    Ok(written)
}

async fn copy_one(source: &Path, target: &Path) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::copy(source, target).await.map(|_| ())
}

pub async fn remove_all(paths: &[PathBuf]) {
    for path in paths {
        if tokio::fs::remove_file(path).await.is_err() {
            continue;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG_BYTES: [u8; 6] = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];

    fn scratch_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pembantu-legacy-{name}-{}", uuid::Uuid::new_v4()))
    }

    #[tokio::test]
    async fn copies_valid_photos_and_reports_the_rest() -> io::Result<()> {
        let legacy = scratch_dir("source");
        let target = scratch_dir("target");
        tokio::fs::create_dir_all(legacy.join("workers")).await?;
        tokio::fs::write(legacy.join("workers/ok.jpg"), JPEG_BYTES).await?;
        tokio::fs::write(legacy.join("workers/bad.jpg"), b"<?php").await?;
        let requests = [
            PhotoRequest {
                worker_id: 1,
                legacy_path: "workers/ok.jpg".to_owned(),
            },
            PhotoRequest {
                worker_id: 2,
                legacy_path: "workers/bad.jpg".to_owned(),
            },
            PhotoRequest {
                worker_id: 3,
                legacy_path: "../etc/passwd".to_owned(),
            },
            PhotoRequest {
                worker_id: 4,
                legacy_path: "workers/missing.jpg".to_owned(),
            },
        ];
        let mut issues = IssueLog::default();
        let copies = prepare(&requests, Some(&legacy), &mut issues).await;
        assert_eq!(copies.len(), 1);
        assert_eq!(issues.iter().count(), 3);
        let written = copy_all(&copies, &target).await?;
        assert_eq!(tokio::fs::read(&written[0]).await?, JPEG_BYTES);
        tokio::fs::remove_dir_all(&legacy).await?;
        tokio::fs::remove_dir_all(&target).await?;
        Ok(())
    }
}
