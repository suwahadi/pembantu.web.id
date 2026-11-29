use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::uploads::Upload;

pub const WORKER_PHOTO_DIR: &str = domain::upload::WORKER_PHOTO_DIR;
pub const EVIDENCE_DIR: &str = "evidence";
pub const PROOF_DIR: &str = "proofs";
pub const PRIVATE_DIRS: [&str; 2] = [EVIDENCE_DIR, PROOF_DIR];
pub const BRANDING_DIR: &str = "branding";
pub const TESTIMONIAL_DIR: &str = "testimonials";
pub const PUBLIC_DIRS: [&str; 2] = [BRANDING_DIR, TESTIMONIAL_DIR];
pub const MANAGED_DIRS: [&str; 5] = [
    WORKER_PHOTO_DIR,
    EVIDENCE_DIR,
    PROOF_DIR,
    BRANDING_DIR,
    TESTIMONIAL_DIR,
];

#[derive(Debug, Clone)]
pub struct Storage {
    root: PathBuf,
}

impl Storage {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub async fn save_upload(&self, folder: &str, upload: &Upload) -> io::Result<String> {
        let relative = format!(
            "{folder}/{}.{}",
            uuid::Uuid::new_v4(),
            upload.kind.extension()
        );
        let target = self.root.join(&relative);
        if let Some(parent) = target.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(&target, &upload.bytes).await?;
        Ok(relative)
    }

    pub async fn delete(&self, relative: &str) {
        let Some(path) = self.resolve(relative) else {
            return;
        };
        if let Err(error) = tokio::fs::remove_file(&path).await {
            tracing::warn!(%error, path = %path.display(), "gagal menghapus file lama");
        }
    }

    pub async fn files_older_than(&self, folder: &str, age: Duration) -> io::Result<Vec<String>> {
        let directory = self.root.join(folder);
        let mut entries = match tokio::fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let cutoff = SystemTime::now()
            .checked_sub(age)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let mut stale = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let metadata = entry.metadata().await?;
            if metadata.is_file() && metadata.modified()? < cutoff {
                stale.push(format!("{folder}/{}", entry.file_name().to_string_lossy()));
            }
        }
        Ok(stale)
    }

    pub async fn read(&self, relative: &str) -> io::Result<Vec<u8>> {
        let path = self
            .resolve(relative)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path tidak valid"))?;
        tokio::fs::read(path).await
    }

    fn resolve(&self, relative: &str) -> Option<PathBuf> {
        let path = Path::new(relative);
        let safe = path
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
        safe.then(|| self.root.join(path))
    }
}
