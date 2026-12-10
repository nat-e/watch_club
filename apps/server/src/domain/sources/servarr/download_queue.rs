//! An app's download queue, which Radarr and Chaptarr show the same way: the Download States of the
//! Content they download, before they have its file.

use std::collections::HashMap;

use anyhow::Context;
use serde::{Deserialize, de::IgnoredAny};
use serde_json::json;
use tracing::Level;

use super::{DownloadState, ServarrAppKind, ServarrItemId};
use crate::api_client::ApiClient;

/// Returns the Download State that the app's download queue shows of each of these Contents,
/// Downloading or Needs Attention, leaving out those it has no entry for. Asks the app to refresh
/// its downloads while one downloads, so that the next check is current.
///
/// It reads the whole queue in one call, which only holds what the app downloads.
pub(super) async fn read_queue_download_states(
    api: &ApiClient,
    app: ServarrAppKind,
    item_ids: &[ServarrItemId],
) -> anyhow::Result<HashMap<ServarrItemId, DownloadState>> {
    if item_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let entries: Vec<QueueEntry> = api
        .get_required("/queue/details", &[], &[])
        .await
        .with_context(|| format!("failed to read {}'s download queue", app.name()))?;
    let mut entries_by_item: HashMap<ServarrItemId, Vec<QueueEntry>> =
        HashMap::with_capacity(entries.len());
    for entry in entries {
        if let Some(item_id) = entry.item_id {
            entries_by_item.entry(item_id).or_default().push(entry);
        }
    }

    let mut states = HashMap::with_capacity(item_ids.len());
    let mut is_downloading = false;
    for item_id in item_ids {
        let Some(entries) = entries_by_item.get(item_id) else {
            continue;
        };
        let Some(first_entry) = entries.first() else {
            continue;
        };
        let state = if entries.iter().any(QueueEntry::is_stuck) {
            DownloadState::NeedsAttention
        } else {
            is_downloading = true;
            DownloadState::Downloading {
                percent: first_entry.downloaded_percent(),
            }
        };
        states.insert(*item_id, state);
    }

    if is_downloading {
        refresh_downloads(api, app).await;
    }
    Ok(states)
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

/// An entry of an app's download queue, from `GET /queue/details`: a download.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEntry {
    /// The app's ID of the Content it downloads, Radarr's `movieId` or Chaptarr's `bookId`, or None
    /// for a download the app doesn't tie to one
    #[serde(alias = "movieId", alias = "bookId")]
    item_id: Option<ServarrItemId>,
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

impl QueueEntry {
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
