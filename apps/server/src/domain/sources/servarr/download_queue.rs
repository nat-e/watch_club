//! An app's download queue, which Radarr, Sonarr and Chaptarr show the same way: the downloads of
//! what they download, before they have its file. Radarr and Chaptarr download a Movie or a Book in
//! one file, and Sonarr each episode of a TV Show in its own, or a season in one for all its
//! episodes.

use std::{collections::HashMap, hash::Hash};

use anyhow::Context;
use serde::{Deserialize, de::DeserializeOwned, de::IgnoredAny};
use serde_json::json;
use tracing::Level;

use super::{DownloadState, ServarrAppKind};
use crate::api_client::ApiClient;

/// What an app's download queue shows of an item's downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QueuedDownload {
    /// The download that got furthest of those going on, with how much is done, from 0 to 100
    GoingOn { percent: u8 },
    /// Each of its downloads is stuck, such as when it failed or the download client can't be
    /// reached: the Instance Administrator has to look into it
    Stuck,
}

impl From<QueuedDownload> for DownloadState {
    fn from(download: QueuedDownload) -> Self {
        match download {
            QueuedDownload::GoingOn { percent } => Self::Downloading { percent },
            QueuedDownload::Stuck => Self::NeedsAttention,
        }
    }
}

/// Returns what the app's download queue shows of the downloads of each of these items, by the
/// app's ID of the item: Radarr's Movies, Sonarr's episodes or Chaptarr's Books. Leaves out those it
/// has no download of. Asks the app to refresh its downloads while one goes on, so that the next
/// check is current.
///
/// It reads the whole queue in one call, which only holds what the app downloads. An item can have
/// several downloads, such as a stuck one beside its next try.
pub(super) async fn check_downloads<Id>(
    api: &ApiClient,
    app: ServarrAppKind,
    item_ids: &[Id],
) -> anyhow::Result<HashMap<Id, QueuedDownload>>
where
    Id: DeserializeOwned + Copy + Eq + Hash,
{
    if item_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let entries: Vec<QueueEntry<Id>> = api
        .get_required("/queue/details", &[], &[])
        .await
        .with_context(|| format!("failed to read {}'s download queue", app.name()))?;
    let mut entries_by_item: HashMap<Id, Vec<QueueEntry<Id>>> =
        HashMap::with_capacity(entries.len());
    for entry in entries {
        if let Some(item_id) = entry.item_id {
            entries_by_item.entry(item_id).or_default().push(entry);
        }
    }

    let downloads: HashMap<Id, QueuedDownload> = item_ids
        .iter()
        .filter_map(|item_id| {
            let entries = entries_by_item.get(item_id)?;
            Some((*item_id, furthest_download(entries)?))
        })
        .collect();

    let is_going_on = downloads
        .values()
        .any(|download| matches!(download, QueuedDownload::GoingOn { .. }));
    if is_going_on {
        refresh_downloads(api, app).await;
    }
    Ok(downloads)
}

/// Returns the download that got furthest of those going on, else Stuck, or None without one.
fn furthest_download<Id>(entries: &[QueueEntry<Id>]) -> Option<QueuedDownload> {
    let furthest_percent = entries
        .iter()
        .filter(|entry| !entry.is_stuck())
        .map(QueueEntry::downloaded_percent)
        .max();
    match furthest_percent {
        Some(percent) => Some(QueuedDownload::GoingOn { percent }),
        None if entries.is_empty() => None,
        None => Some(QueuedDownload::Stuck),
    }
}

/// Asks the app to read its download client's progress now, which it does every minute or two
/// otherwise. It answers at once, and runs the command later. A failure is only logged: the check
/// goes on with the progress the app has.
async fn refresh_downloads(api: &ApiClient, app: ServarrAppKind) {
    let refreshed = api
        .post::<IgnoredAny>("/command", &json!({ "name": "RefreshMonitoredDownloads" }))
        .await;
    if let Err(error) = refreshed {
        tracing::event!(
            name: "sources.servarr.refresh_failed",
            Level::WARN,
            servarr.app = app.name(),
            exception.message = %format_args!("{:#}", anyhow::Error::from(error)),
            "failed to ask a Source's app to refresh its downloads",
        );
    }
}

/// An entry of an app's download queue, from `GET /queue/details`: a download. Sonarr has one
/// entry per episode of a download, such as each of a season's.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEntry<Id> {
    /// The app's ID of what it downloads, Radarr's `movieId`, Sonarr's `episodeId` or Chaptarr's
    /// `bookId`, or None for a download the app doesn't tie to one
    #[serde(alias = "movieId", alias = "episodeId", alias = "bookId")]
    item_id: Option<Id>,
    /// Such as `downloading`, `warning` or `failed`
    status: String,
    /// What the app makes of the download, `ok`, `warning` or `error`, such as a warning when it
    /// can't import a file it downloaded
    tracked_download_status: Option<String>,
    /// In bytes
    size: f64,
    /// In bytes. Radarr is renaming it from `sizeleft`
    #[serde(alias = "sizeleft")]
    size_left: f64,
}

impl<Id> QueueEntry<Id> {
    /// Returns whether the download needs the Instance Administrator, as when it failed, the
    /// download client can't be reached, or the app can't import its file.
    fn is_stuck(&self) -> bool {
        let is_status_stuck = matches!(
            self.status.as_str(),
            "warning" | "failed" | "downloadClientUnavailable"
        );
        let is_tracking_stuck = matches!(
            self.tracked_download_status.as_deref(),
            Some("warning" | "error")
        );
        is_status_stuck || is_tracking_stuck
    }

    /// Returns how much of the download is done, in percent.
    fn downloaded_percent(&self) -> u8 {
        if self.size <= 0.0 {
            return 0;
        }
        let percent = ((self.size - self.size_left) / self.size * 100.0).clamp(0.0, 100.0);
        // Between 0 and 100, so it fits
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = percent.floor() as u8;
        percent
    }
}
