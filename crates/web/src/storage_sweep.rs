use std::collections::HashSet;
use std::time::Duration;

use crate::state::AppState;
use crate::storage::MANAGED_DIRS;

pub const ORPHAN_GRACE: Duration = Duration::from_secs(24 * 60 * 60);

pub async fn sweep_orphans(state: &AppState, grace: Duration) -> Result<usize, db::DbError> {
    let keys: Vec<String> = domain::settings::image_keys().map(str::to_owned).collect();
    let referenced = db::media::referenced_files(&state.pool, &keys).await?;
    let mut removed = 0;
    for folder in MANAGED_DIRS {
        removed += sweep_folder(state, folder, grace, &referenced).await;
    }
    Ok(removed)
}

async fn sweep_folder(
    state: &AppState,
    folder: &str,
    grace: Duration,
    referenced: &HashSet<String>,
) -> usize {
    let candidates = match state.storage.files_older_than(folder, grace).await {
        Ok(candidates) => candidates,
        Err(error) => {
            tracing::warn!(%error, folder, "gagal membaca folder storage");
            return 0;
        }
    };
    let orphans: Vec<String> = candidates
        .into_iter()
        .filter(|path| !referenced.contains(path))
        .collect();
    for path in &orphans {
        state.storage.delete(path).await;
        tracing::info!(path, "file yatim dihapus");
    }
    orphans.len()
}
