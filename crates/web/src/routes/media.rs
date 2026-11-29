use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use domain::role::Role;
use domain::upload::ImageKind;

use crate::error::{AppResult, StatusPage};
use crate::extract::{AnyMember, Member};
use crate::state::AppState;
use crate::storage::{PRIVATE_DIRS, PUBLIC_DIRS};

const PRIVATE_CACHE_CONTROL: &str = "private, max-age=300";
const PUBLIC_CACHE_CONTROL: &str = "public, max-age=86400";

pub async fn public_file(
    State(state): State<AppState>,
    Path((folder, file)): Path<(String, String)>,
) -> Response {
    let Some(kind) = stored_file_kind(&file)
        .filter(|kind| *kind != ImageKind::Pdf && PUBLIC_DIRS.contains(&folder.as_str()))
    else {
        return StatusPage::not_found().into_response();
    };
    match state.storage.read(&format!("{folder}/{file}")).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, kind.mime()),
                (header::CACHE_CONTROL, PUBLIC_CACHE_CONTROL),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusPage::not_found().into_response(),
    }
}

pub async fn private_file(
    State(state): State<AppState>,
    member: Member<AnyMember>,
    Path((folder, file)): Path<(String, String)>,
) -> AppResult<Response> {
    let Some(kind) = stored_file_kind(&file).filter(|_| PRIVATE_DIRS.contains(&folder.as_str()))
    else {
        return Ok(StatusPage::not_found().into_response());
    };
    let relative = format!("{folder}/{file}");
    let is_admin = member.user.roles.contains(&Role::Admin);
    let allowed = is_admin
        || db::media::private_file_owners(&state.pool, &relative)
            .await?
            .iter()
            .any(|access| access.owner_user_id == member.user.id);
    if !allowed {
        return Ok(StatusPage::not_found().into_response());
    }
    match state.storage.read(&relative).await {
        Ok(bytes) => Ok((
            [
                (header::CONTENT_TYPE, kind.mime()),
                (header::CACHE_CONTROL, PRIVATE_CACHE_CONTROL),
                (header::CONTENT_DISPOSITION, "inline"),
            ],
            bytes,
        )
            .into_response()),
        Err(_) => Ok(StatusPage::not_found().into_response()),
    }
}

pub fn stored_file_kind(file: &str) -> Option<ImageKind> {
    let (stem, extension) = file.rsplit_once('.')?;
    let valid_stem = !stem.is_empty() && stem.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    valid_stem
        .then(|| ImageKind::from_extension(extension))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_generated_names() {
        assert_eq!(stored_file_kind("ab12-cd.pdf"), Some(ImageKind::Pdf));
        assert_eq!(stored_file_kind("../x.pdf"), None);
        assert_eq!(stored_file_kind("evil.html"), None);
    }
}
