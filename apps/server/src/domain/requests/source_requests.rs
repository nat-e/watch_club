//! Source Requests: the downloads of requested Content that WatchClub asks the Sources for, and
//! follows. Radarr downloads the Movies, Sonarr the TV Shows, Sportarr the Sports Events, and
//! Chaptarr the Books.
//!
//! A Source Request keeps the app's ID of the Content, and the Download State its Source last
//! showed. A Source that shows nothing of a download, such as a Radarr that briefly loses its
//! download client, changes nothing, as it can't tell a lost download apart from a hiccup. A Source
//! that no longer has the Content is never asked about it again. The files a Source has of the
//! Content come in at each check, rather than with the Source's next Media Import: a Movie's or a
//! Book's once Downloaded, and a TV Show's episodes or a Sports Event's Parts until it's Downloaded.

use std::collections::HashMap;

use anyhow::{Context, bail};
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use crate::{
    AppContext,
    db::Pool,
    domain::{
        contents::{ContentId, ExternalContentId},
        sources::{
            SourceId, SourceType, media_imports,
            servarr::{
                ContentToDownload, DownloadState, RequestedDownloads, ServarrApp, ServarrAppKind,
                ServarrItemId,
            },
        },
    },
};

/// The kind of a Download State, as the database stores it, beside how much is downloaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "download_state", rename_all = "snake_case")]
pub enum DownloadStateKind {
    Downloading,
    Downloaded,
    NeedsAttention,
    Deleted,
}

/// Asks each Source of the app that downloads the Content's type, and has no Source Request for it,
/// to download it, and saves a Source Request for each that accepts: Radarr's Sources for a Movie,
/// Sonarr's for a TV Show, Sportarr's for a Sports Event, and Chaptarr's for a Book.
///
/// When a Source fails, such as a Radarr that doesn't answer, a Sonarr that doesn't know the TV
/// Show, or a Chaptarr that prepares the Book's author, the others go on, and it fails, so that its
/// job tries the Sources without a Source Request again later. It also fails when sportarr.net
/// doesn't know the Sports Event.
#[tracing::instrument(skip_all, fields(content.id = %content_id))]
pub(super) async fn submit_to_sources(
    context: &AppContext,
    content_id: ContentId,
) -> anyhow::Result<()> {
    let db = &context.db;
    let requested_content = sqlx::query!(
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
    let Some(requested_content) = requested_content else {
        return Ok(());
    };
    let app = ServarrAppKind::downloader_of(requested_content.content_type);

    let source_ids = sqlx::query_scalar!(
        r#"
        SELECT s.id
        FROM sources s
        WHERE s.source_type = $2
            AND NOT EXISTS (
                SELECT FROM source_requests r WHERE r.content_id = $1 AND r.source_id = s.id
            )
        ORDER BY s.inserted_at, s.id
        "#,
        content_id as ContentId,
        SourceType::from(app) as SourceType,
    )
    .with_operation("SELECT", "sources")
    .fetch_all(db)
    .await
    .context("failed to list the Sources to submit a Content Request to")?;

    if source_ids.is_empty() {
        return Ok(());
    }

    let external_content_id = ExternalContentId::from_saved(
        requested_content.content_type,
        &requested_content.main_external_id,
    )?;
    let content_to_download = describe_content_to_download(
        context,
        external_content_id,
        requested_content.original_title,
    )
    .await?;

    let mut failed_count = 0;
    for source_id in source_ids {
        let submitted_download = async {
            let servarr_app =
                ServarrApp::connect(db, &context.encryption_key, &context.http_client, source_id)
                    .await?;
            servarr_app.request_download(&content_to_download).await
        }
        .await;
        match submitted_download {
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

/// Returns what the Sources' app needs to know of the Content to download it. A Sports Event's
/// league, sport and time come from sportarr.net now, as WatchClub doesn't save them, and dates
/// move.
async fn describe_content_to_download(
    context: &AppContext,
    external_content_id: ExternalContentId,
    original_title: String,
) -> anyhow::Result<ContentToDownload> {
    let content_to_download = match external_content_id {
        ExternalContentId::Movie(tmdb_id) => ContentToDownload::Movie {
            tmdb_id,
            title: original_title,
        },
        ExternalContentId::TvShow(tmdb_id) => ContentToDownload::TvShow { tmdb_id },
        ExternalContentId::SportsEvent(sportarr_id) => {
            let event = context
                .metadata_providers
                .sportarr
                .fetch_event_to_download(&sportarr_id)
                .await?
                .context("sportarr.net doesn't know the Sports Event")?;
            ContentToDownload::SportsEvent(event)
        }
        ExternalContentId::Book(hardcover_id) => ContentToDownload::Book { hardcover_id },
    };
    Ok(content_to_download)
}

/// Saves the Download State that each Source shows of the Source Requests to follow: those that
/// aren't Downloaded or Deleted, of incomplete Content Requests. Then brings in the files it has of
/// their Content, all the Source's at once.
///
/// It asks each Source about all its Source Requests at once, one Source after the other, and asks
/// none when there's nothing to follow. A Source that fails is logged, and the others go on: the
/// next refresh asks it again. Files that fail to come in are logged too, and left to the next
/// refresh, or to the Source's next Media Import once the Source Request is Downloaded, as it isn't
/// followed anymore.
#[tracing::instrument(skip_all)]
pub(super) async fn follow_downloads(context: &AppContext) -> anyhow::Result<()> {
    let db = &context.db;
    let to_follow = sqlx::query!(
        r#"
        SELECT s.content_id, s.source_id, s.item_id, s.download_state, s.downloaded_percent
        FROM source_requests s
        JOIN content_requests r ON r.content_id = s.content_id
        WHERE r.completed_at IS NULL
            AND s.download_state IS DISTINCT FROM 'downloaded'
            AND s.download_state IS DISTINCT FROM 'deleted'
        ORDER BY s.source_id
        "#
    )
    .with_operation("SELECT", "source_requests")
    .fetch_all(db)
    .await
    .context("failed to list the Source Requests to follow")?;

    for source_requests in to_follow.chunk_by(|one, other| one.source_id == other.source_id) {
        let source_id = source_requests[0].source_id;
        let item_ids: Vec<ServarrItemId> = source_requests
            .iter()
            .map(|source_request| source_request.item_id)
            .collect();
        let shown = async {
            let servarr_app =
                ServarrApp::connect(db, &context.encryption_key, &context.http_client, source_id)
                    .await?;
            let shown = servarr_app.check_downloads(&item_ids).await?;
            anyhow::Ok((servarr_app, shown))
        }
        .await;
        let (servarr_app, RequestedDownloads { states, candidates }) = match shown {
            Ok(shown) => shown,
            Err(error) => {
                tracing::event!(
                    name: "requests.refresh_failed",
                    Level::WARN,
                    source.id = %source_id,
                    exception.message = %format_args!("{error:#}"),
                    "failed to read a Source's downloads of requested Content",
                );
                continue;
            }
        };

        // Saved first, so that an import that fails, or that outlasts the refresh's job, isn't
        // tried again once Downloaded: a Downloaded Source Request isn't followed anymore
        let mut moved_on_content_ids = Vec::new();
        for source_request in source_requests {
            let saved = saved_download_state(
                source_request.download_state,
                source_request.downloaded_percent,
            )?;
            // Nothing shown, or nothing new
            let Some(&shown) = states.get(&source_request.item_id) else {
                continue;
            };
            if Some(shown) != saved {
                save(db, source_request.content_id, source_id, shown).await?;
                moved_on_content_ids.push(source_request.content_id);
                if shown == DownloadState::Deleted {
                    tracing::event!(
                        name: "requests.content_deleted_in_app",
                        Level::INFO,
                        source.id = %source_id,
                        content.id = %source_request.content_id,
                        servarr.item_id = %source_request.item_id,
                        "a Source no longer has a requested Content, so WatchClub stops asking about it",
                    );
                }
            }
        }

        // Their Content Request Status, or how much is downloaded, changed
        super::publish_availability_changes(context, &moved_on_content_ids);

        let imported =
            media_imports::import_downloaded_files(context, &servarr_app, candidates).await;
        if let Err(error) = imported {
            tracing::event!(
                name: "requests.import_failed",
                Level::WARN,
                source.id = %source_id,
                exception.message = %format_args!("{error:#}"),
                "failed to bring in the files of requested Content, which the next Media Import tries again",
            );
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
    // Screens where nobody follows a Content Request, such as Browse's posters, ask about none
    if content_ids.is_empty() {
        return Ok(HashMap::new());
    }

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
        DownloadState::Deleted => (DownloadStateKind::Deleted, None),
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
        Some(DownloadStateKind::Deleted) => DownloadState::Deleted,
        Some(DownloadStateKind::Downloading) => {
            let percent = downloaded_percent
                .and_then(|percent| u8::try_from(percent).ok())
                .context("a Source Request is downloading without a percentage")?;
            DownloadState::Downloading { percent }
        }
    };
    Ok(Some(download))
}

/// Returns how far a download got, to compare two: Deleted, then Needs Attention, then Downloading,
/// by how much is done, then Downloaded.
const fn how_far(download: DownloadState) -> (u8, u8) {
    match download {
        DownloadState::Deleted => (0, 0),
        DownloadState::NeedsAttention => (1, 0),
        DownloadState::Downloading { percent } => (2, percent),
        DownloadState::Downloaded => (3, 0),
    }
}
