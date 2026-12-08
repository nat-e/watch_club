//! Source Requests: the downloads of requested Content that WatchClub asks the Sources for, and
//! follows. Radarr downloads the Movies, for now.
//!
//! A Source Request keeps the Download State its Source last showed. A Source that shows nothing of
//! a download, such as a Radarr that briefly loses its download client, changes nothing, as it
//! can't tell a lost download apart from a hiccup.

use std::collections::HashMap;

use anyhow::{Context, bail};
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use crate::{
    api_client::HttpClient,
    db::Pool,
    domain::{
        contents::{ContentId, ExternalContentId},
        sources::{
            SourceId,
            servarr::{self, DownloadState, ServarrItemId},
        },
    },
    utils::encryption::EncryptionKey,
};

/// The kind of a Download State, as the database stores it, beside how much is downloaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "download_state", rename_all = "snake_case")]
pub enum DownloadStateKind {
    Downloading,
    Downloaded,
    NeedsAttention,
}

/// Asks each Radarr Source without a Source Request for the Content to download it, and saves a
/// Source Request for each that accepts.
///
/// When a Source fails, such as a Radarr that doesn't answer, the others go on, and it fails, so
/// that its job tries the Sources without a Source Request again later.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub(super) async fn submit(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    content_id: ContentId,
) -> anyhow::Result<()> {
    let content = sqlx::query!(
        r#"
        SELECT c.content_type, c.main_external_id, c.original_title
        FROM content_requests r
        JOIN contents c ON c.id = r.content_id
        WHERE r.content_id = $1
        "#,
        content_id as ContentId,
    )
    .with_operation("SELECT", "content_requests")
    .fetch_optional(db)
    .await
    .context("failed to find the Content Request to submit")?;
    // Nothing to submit: its Content was deleted meanwhile
    let Some(content) = content else {
        return Ok(());
    };
    let Some(ExternalContentId::Movie(tmdb_id)) =
        ExternalContentId::parse(content.content_type, &content.main_external_id)
    else {
        bail!("only Movies can be requested, for now");
    };

    let source_ids = sqlx::query_scalar!(
        r#"
        SELECT s.id
        FROM sources s
        WHERE s.source_type = 'radarr'
            AND NOT EXISTS (
                SELECT FROM source_requests r WHERE r.content_id = $1 AND r.source_id = s.id
            )
        ORDER BY s.inserted_at, s.id
        "#,
        content_id as ContentId,
    )
    .with_operation("SELECT", "sources")
    .fetch_all(db)
    .await
    .context("failed to list the Sources to submit a Content Request to")?;

    let mut failed_count = 0;
    for source_id in source_ids {
        let requested = servarr::request_movie(
            db,
            encryption_key,
            http_client,
            source_id,
            tmdb_id,
            &content.original_title,
        )
        .await;
        match requested {
            Ok(item_id) => insert(db, content_id, source_id, item_id).await?,
            Err(error) => {
                failed_count += 1;
                tracing::event!(
                    name: "requests.submit_failed",
                    Level::WARN,
                    source.id = %source_id,
                    exception.message = %format_args!("{error:#}"),
                    "failed to ask a Source to download a requested Content",
                );
            }
        }
    }
    if failed_count > 0 {
        bail!("{failed_count} Sources failed to take the Content Request");
    }
    Ok(())
}

/// Saves the Download State that each Source shows of the Source Requests to follow: those that
/// aren't Downloaded, of incomplete Content Requests.
///
/// A Source that fails is logged, and the others go on: the next refresh asks it again.
#[tracing::instrument(skip_all)]
pub(super) async fn refresh(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
) -> anyhow::Result<()> {
    let to_follow = sqlx::query!(
        r#"
        SELECT s.content_id, s.source_id, s.item_id, s.download_state, s.downloaded_percent
        FROM source_requests s
        JOIN content_requests r ON r.content_id = s.content_id
        WHERE r.completed_at IS NULL AND s.download_state IS DISTINCT FROM 'downloaded'
        "#
    )
    .with_operation("SELECT", "source_requests")
    .fetch_all(db)
    .await
    .context("failed to list the Source Requests to follow")?;

    for source_request in to_follow {
        let saved = saved_download_state(
            source_request.download_state,
            source_request.downloaded_percent,
        )?;
        let shown = servarr::check_download(
            db,
            encryption_key,
            http_client,
            source_request.source_id,
            source_request.item_id,
        )
        .await;
        match shown {
            Ok(Some(shown)) if Some(shown) != saved => {
                save(
                    db,
                    source_request.content_id,
                    source_request.source_id,
                    shown,
                )
                .await?;
            }
            // Nothing new, or nothing shown
            Ok(_) => {}
            Err(error) => {
                tracing::event!(
                    name: "requests.refresh_failed",
                    Level::WARN,
                    source.id = %source_request.source_id,
                    exception.message = %format_args!("{error:#}"),
                    "failed to read a Source's download of a requested Content",
                );
            }
        }
    }
    Ok(())
}

/// Returns the download that got furthest of each of these Contents' Source Requests, for those
/// whose Source shows one.
pub(super) async fn furthest_downloads(
    db: &Pool,
    content_ids: &[ContentId],
) -> anyhow::Result<HashMap<ContentId, DownloadState>> {
    let rows = sqlx::query!(
        r#"
        SELECT content_id, download_state AS "download_state!", downloaded_percent
        FROM source_requests
        WHERE content_id = ANY($1) AND download_state IS NOT NULL
        "#,
        content_ids as &[ContentId],
    )
    .with_operation("SELECT", "source_requests")
    .fetch_all(db)
    .await
    .context("failed to read the downloads of Content Requests")?;

    let mut furthest = HashMap::with_capacity(rows.len().min(content_ids.len()));
    for row in rows {
        let Some(download) =
            saved_download_state(Some(row.download_state), row.downloaded_percent)?
        else {
            continue;
        };
        furthest
            .entry(row.content_id)
            .and_modify(|current: &mut DownloadState| {
                if how_far(download) > how_far(*current) {
                    *current = download;
                }
            })
            .or_insert(download);
    }
    Ok(furthest)
}

/// Saves a Source Request, unless the Source has one for the Content.
async fn insert(
    db: &Pool,
    content_id: ContentId,
    source_id: SourceId,
    item_id: ServarrItemId,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO source_requests (content_id, source_id, item_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (content_id, source_id) DO NOTHING
        "#,
        content_id as ContentId,
        source_id as SourceId,
        item_id as ServarrItemId,
    )
    .with_operation("INSERT", "source_requests")
    .execute(db)
    .await
    .context("failed to save a Source Request")?;
    Ok(())
}

/// Saves the Download State that the Source shows of its Source Request for the Content.
async fn save(
    db: &Pool,
    content_id: ContentId,
    source_id: SourceId,
    download: DownloadState,
) -> anyhow::Result<()> {
    let (kind, percent) = match download {
        DownloadState::Downloading { percent } => {
            (DownloadStateKind::Downloading, Some(i16::from(percent)))
        }
        DownloadState::Downloaded => (DownloadStateKind::Downloaded, None),
        DownloadState::NeedsAttention => (DownloadStateKind::NeedsAttention, None),
    };
    sqlx::query!(
        r#"
        UPDATE source_requests
        SET download_state = $3, downloaded_percent = $4
        WHERE content_id = $1 AND source_id = $2
        "#,
        content_id as ContentId,
        source_id as SourceId,
        kind as DownloadStateKind,
        percent,
    )
    .with_operation("UPDATE", "source_requests")
    .execute(db)
    .await
    .context("failed to save a Download State")?;
    Ok(())
}

/// Returns the Download State that the database stores as this kind, and how much is downloaded
/// while downloading, or None when the Source showed none yet.
fn saved_download_state(
    kind: Option<DownloadStateKind>,
    downloaded_percent: Option<i16>,
) -> anyhow::Result<Option<DownloadState>> {
    let download = match kind {
        None => return Ok(None),
        Some(DownloadStateKind::Downloaded) => DownloadState::Downloaded,
        Some(DownloadStateKind::NeedsAttention) => DownloadState::NeedsAttention,
        Some(DownloadStateKind::Downloading) => {
            let percent = downloaded_percent
                .and_then(|percent| u8::try_from(percent).ok())
                .context("a Source Request is downloading without a percentage")?;
            DownloadState::Downloading { percent }
        }
    };
    Ok(Some(download))
}

/// Returns how far a download got, to compare two: Needs Attention, then Downloading, by how much
/// is done, then Downloaded.
const fn how_far(download: DownloadState) -> (u8, u8) {
    match download {
        DownloadState::NeedsAttention => (0, 0),
        DownloadState::Downloading { percent } => (1, percent),
        DownloadState::Downloaded => (2, 0),
    }
}
