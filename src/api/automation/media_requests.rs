// SPDX-License-Identifier: AGPL-3.0-or-later

//! Asking for a release from the sources: a book, music, or anything else Add media offers. What's
//! asked for is what's downloaded once someone approves it.

use std::sync::Arc;

use async_graphql::{Enum, InputObject, SimpleObject};

use super::{decide_approval, requested};
use crate::api::books::{self, BookView};
use crate::auth::User;
use crate::automation::media::AddMediaKind;
use crate::automation::sources::Release;
use crate::automation::{self, Grab};
use crate::books::catalog;
use crate::config::{Library, LibraryKind};
use crate::db::now;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// What such requests have for a metadata provider.
pub(super) const PROVIDER: &str = "release";

#[derive(InputObject)]
pub struct NewMediaRequest {
    /// The `id` of what Add media offered.
    pub id: String,
    pub library: String,
    pub note: Option<String>,
}

/// The release that was asked for.
#[derive(SimpleObject)]
pub struct RequestedRelease {
    title: String,
    source: String,
    size: Option<i64>,
    page: Option<String>,
}

impl RequestedRelease {
    pub(super) fn for_user(r: Release, user: &User) -> Self {
        let page = (user.permissions.manage_shows || user.permissions.downloads).then_some(r.page).flatten();
        Self { title: r.title, source: r.source, size: r.size, page }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestProgress {
    Downloading,
    /// It's in the library.
    Ready,
    Failed,
}

#[derive(SimpleObject)]
pub struct RequestedDownload {
    state: RequestProgress,
    /// From 0 to 1.
    progress: f64,
}

/// The library `name`, if `kind` can go in it.
pub(super) fn library_for(state: &AppState, name: &str, kind: AddMediaKind) -> ApiResult<Library> {
    let config = state.config.current();
    let library = config.library(name).ok_or_else(|| ApiError::not_found("library"))?;
    let fits = match kind {
        AddMediaKind::Book => library.kind == LibraryKind::Books,
        AddMediaKind::Music => library.kind == LibraryKind::Music,
        AddMediaKind::Show | AddMediaKind::Movie => library.kind == LibraryKind::Video,
    };

    if !fits {
        return Err(ApiError::bad_request(format!("{} doesn't match this media type", library.name)));
    }

    Ok(library.clone())
}

fn managed(library: &Library) -> ApiResult<()> {
    if library.managed {
        return Ok(());
    }

    Err(ApiError::bad_request(format!(
        "{} isn't a managed library, so nothing can be downloaded into it; turn on “Managed” in its settings first",
        library.name
    )))
}

/// Asks for something Add media offered as `user`, with their permissions and limits. Returns the
/// request's ID.
pub(super) async fn create(state: &Arc<AppState>, user: &User, input: NewMediaRequest) -> ApiResult<i64> {
    if !user.permissions.request {
        return Err(ApiError::forbidden());
    }

    user.can_access(state, &input.library).await?;

    // The link comes from the sources, never from whoever's asking: it's fetched once approved.
    let offer = state
        .automation
        .offers
        .get(&input.id)
        .ok_or_else(|| ApiError::bad_request("that isn't on offer anymore; look it up again"))?;
    managed(&library_for(state, &input.library, offer.kind)?)?;

    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    super::within_limit(&mut tx, user).await?;

    let existing: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM requests WHERE provider = ? AND provider_id = ? AND state = 'pending')",
    )
    .bind(PROVIDER)
    .bind(&input.id)
    .fetch_one(&mut *tx)
    .await?;

    if existing {
        return Err(ApiError::conflict("someone already asked for this one"));
    }

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO requests (user_id, provider, provider_id, title, kind, year, poster, overview, library, note,
             created_at, approval_token, release)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, randomblob(16), ?) RETURNING id",
    )
    .bind(user.id)
    .bind(PROVIDER)
    .bind(&input.id)
    .bind(&offer.title)
    .bind(offer.kind.as_str())
    .bind(offer.year)
    .bind(&offer.poster)
    .bind(&offer.overview)
    .bind(&input.library)
    .bind(&input.note)
    .bind(now())
    .bind(serde_json::to_string(&offer.release).map_err(anyhow::Error::from)?)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    requested(state, user, id, &offer.title, input.note.as_deref(), &input.library, offer.poster.clone()).await
}

/// What was asked for, to approve it.
pub(super) struct Asked {
    pub id: i64,
    pub user: i64,
    pub library: String,
    pub original_library: Option<String>,
    pub kind: AddMediaKind,
    pub title: String,
    pub poster: Option<String>,
    pub release: Release,
}

/// Approves a request for a release and starts its download. It's approved first, so that it can't
/// be decided twice, and waits to be decided again if the download can't start.
pub(super) async fn approve(state: &Arc<AppState>, asked: Asked, admin: Option<i64>) -> ApiResult<()> {
    let Asked { id, user, library, original_library, kind, title, poster, release } = asked;
    managed(&library_for(state, &library, kind)?)?;
    decide_approval(&mut *state.db.acquire().await?, id, admin, None, Some(&library)).await?;

    let grab = Grab {
        release,
        series_id: None,
        movie_id: None,
        episodes: Vec::new(),
        requested_by: Some(user),
        target_library: Some(library),
        media_kind: Some(kind),
        media_title: Some(title),
        media_poster: poster,
    };

    match automation::grab(state, grab).await {
        Ok(download) => {
            sqlx::query("UPDATE requests SET download_id = ? WHERE id = ?")
                .bind(download)
                .bind(id)
                .execute(&state.db)
                .await?;
            Ok(())
        },
        Err(e) => {
            sqlx::query(
                "UPDATE requests SET state = 'pending', library = ?, decided_at = NULL, decided_by = NULL
                 WHERE id = ? AND state = 'approved'",
            )
            .bind(&original_library)
            .bind(id)
            .execute(&state.db)
            .await?;
            Err(super::bad(e))
        },
    }
}

/// How the download of what was asked for is going, and the book or title it became.
pub(super) async fn outcome(
    state: &AppState,
    user: &User,
    download: i64,
) -> ApiResult<(Option<RequestedDownload>, Option<BookView>, Option<i64>)> {
    type Row = (String, String, String, Option<String>, Option<String>, Option<String>);
    let row: Option<Row> = sqlx::query_as(
        "SELECT hash, state, import_state, target_library, media_kind, media_title FROM downloads WHERE id = ?",
    )
    .bind(download)
    .fetch_optional(&state.db)
    .await?;
    let Some((hash, current, imported, library, kind, title)) = row else { return Ok((None, None, None)) };

    let progress = match (imported.as_str(), current.as_str()) {
        ("done" | "partial", _) => RequestProgress::Ready,
        ("failed", _) | (_, "failed" | "removed") => RequestProgress::Failed,
        _ => RequestProgress::Downloading,
    };
    let share = match progress {
        RequestProgress::Ready => 1.0,
        _ => state.automation.engine.status(&hash).map_or(0.0, |s| f64::from(s.progress)),
    };

    let (book, item) = match (progress, library.zip(title), kind.as_deref()) {
        (RequestProgress::Ready, Some((library, title)), Some("book")) => {
            (imported_book(state, user, &library, &title).await?, None)
        },
        (RequestProgress::Ready, Some((library, title)), Some("show" | "movie")) => {
            (None, imported_item(state, &library, &title).await?)
        },
        _ => (None, None),
    };
    Ok((Some(RequestedDownload { state: progress, progress: share }), book, item))
}

async fn imported_item(state: &AppState, library: &str, title: &str) -> ApiResult<Option<i64>> {
    let config = state.config.current();
    let Some(root) = config.library(library).and_then(|l| l.resolved_path(state.config.config_dir()).ok()) else {
        return Ok(None);
    };
    let Ok(folder) = automation::import::target_folder(&root, title) else { return Ok(None) };

    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM items WHERE library = ?1 AND path = ?2 LIMIT 1")
        .bind(library)
        .bind(folder.to_string_lossy().as_ref())
        .fetch_optional(&state.db)
        .await?;
    Ok(id)
}

/// The first of the books that came in last under `title`, as the importer files them.
async fn imported_book(state: &AppState, user: &User, library: &str, title: &str) -> ApiResult<Option<BookView>> {
    let config = state.config.current();
    let Some(root) = config.library(library).and_then(|l| l.resolved_path(state.config.config_dir()).ok()) else {
        return Ok(None);
    };
    let Ok(folder) = automation::import::target_folder(&root, title) else { return Ok(None) };
    let within = format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR);

    let id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM books WHERE library = ?1 AND substr(path, 1, length(?2)) = ?2
         ORDER BY added_at DESC, series_index, sort_title LIMIT 1",
    )
    .bind(library)
    .bind(&within)
    .fetch_optional(&state.db)
    .await?;
    let Some(id) = id else { return Ok(None) };

    match catalog::book(&state.db, id).await? {
        Some(book) if user.can_access(state, &book.library).await.is_ok() => {
            Ok(Some(books::view(state, user, book).await?))
        },
        _ => Ok(None),
    }
}
