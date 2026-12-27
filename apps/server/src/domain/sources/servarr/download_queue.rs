//! The downloads of an app's download queue, before it has their files, and the Download State they
//! give a Content.
//!
//! Radarr and Chaptarr download a Movie or a Book in one file. Sonarr downloads each episode of a TV
//! Show in its own, or a season in one for all its episodes, and Sportarr a Sports Event whole or by
//! Part: `state_of_awaited_files` gives the Download State of a Content of several files. Radarr,
//! Sonarr and Chaptarr show their queue the same way, which `check_downloads` reads.

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

use anyhow::Context;
use serde::{Deserialize, de::DeserializeOwned, de::IgnoredAny};
use serde_json::json;
use tracing::Level;

use super::{DownloadState, ServarrAppKind};
use crate::api_client::ApiClient;

/// A download of an app's download queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QueuedDownload {
    /// It's stuck, such as when it failed or the download client can't be reached: the Instance
    /// Administrator has to look into it
    Stuck,
    /// It goes on, with how much is done, from 0 to 100
    GoingOn { percent: u8 },
}

impl QueuedDownload {
    /// Returns a download that goes on, with this much done, rounded down to a whole percent.
    pub(super) fn going_on(percent: f64) -> Self {
        // Between 0 and 100, so it fits
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = percent.clamp(0.0, 100.0).floor() as u8;
        Self::GoingOn { percent }
    }

    /// Returns which of two downloads of an item got further, such as a stuck one and its next try:
    /// one that goes on rather than a stuck one, else the one with more done.
    pub(super) fn further_of(self, other: Self) -> Self {
        match (self, other) {
            (Self::GoingOn { percent }, Self::GoingOn { percent: other }) => Self::GoingOn {
                percent: percent.max(other),
            },
            (going_on @ Self::GoingOn { .. }, Self::Stuck)
            | (Self::Stuck, going_on @ Self::GoingOn { .. }) => going_on,
            (Self::Stuck, Self::Stuck) => Self::Stuck,
        }
    }
}

impl From<QueuedDownload> for DownloadState {
    fn from(download: QueuedDownload) -> Self {
        match download {
            QueuedDownload::GoingOn { percent } => Self::Downloading { percent },
            QueuedDownload::Stuck => Self::NeedsAttention,
        }
    }
}

/// A file that a request waits for: a TV Show Episode's, or a Part's of a Sports Event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AwaitedFile {
    /// The app has it
    Present,
    /// The app doesn't have it, with its download that got furthest, when there's one
    Missing(Option<QueuedDownload>),
}

/// Returns the Download State of a Content from the files a request waits for: Downloaded once the
/// app has each, Needs Attention when a download of one is stuck and none goes on, else
/// Downloading, with the share of them it has, where a missing one counts its download. None
/// without a file to wait for, and while the app has none and downloads none.
pub(super) fn state_of_awaited_files(files: &[AwaitedFile]) -> Option<DownloadState> {
    if files.is_empty() {
        return None;
    }
    let present_count = files
        .iter()
        .filter(|file| matches!(file, AwaitedFile::Present))
        .count();
    if present_count == files.len() {
        return Some(DownloadState::Downloaded);
    }

    let mut downloading_percents = Vec::new();
    let mut is_stuck = false;
    for file in files {
        match file {
            AwaitedFile::Missing(Some(QueuedDownload::GoingOn { percent })) => {
                downloading_percents.push(*percent);
            }
            AwaitedFile::Missing(Some(QueuedDownload::Stuck)) => is_stuck = true,
            AwaitedFile::Missing(None) | AwaitedFile::Present => {}
        }
    }
    if downloading_percents.is_empty() {
        if is_stuck {
            return Some(DownloadState::NeedsAttention);
        }
        if present_count == 0 {
            return None;
        }
    }

    let done: usize = present_count * 100
        + downloading_percents
            .iter()
            .map(|&percent| usize::from(percent))
            .sum::<usize>();
    let percent = u8::try_from(done / files.len())
        .expect("each file counts at most 100%, so their share is at most 100%");
    Some(DownloadState::Downloading { percent })
}

/// Returns the download that got furthest of each of these items, by the app's ID of the item:
/// Radarr's Movies, Sonarr's episodes or Chaptarr's Books. Leaves out those it has no download of.
/// Asks the app to refresh its downloads while one goes on, so that the next check is current.
///
/// It reads the whole queue in one call, which only holds what the app downloads.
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
    let asked_item_ids: HashSet<Id> = item_ids.iter().copied().collect();
    let mut downloads: HashMap<Id, QueuedDownload> = HashMap::new();
    for entry in entries {
        let Some(item_id) = entry.item_id.filter(|id| asked_item_ids.contains(id)) else {
            continue;
        };
        let download = entry.download();
        downloads
            .entry(item_id)
            .and_modify(|furthest| *furthest = furthest.further_of(download))
            .or_insert(download);
    }

    let is_going_on = downloads
        .values()
        .any(|download| matches!(download, QueuedDownload::GoingOn { .. }));
    if is_going_on {
        refresh_downloads(api, app).await;
    }
    Ok(downloads)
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
    /// Returns the download the entry shows.
    fn download(&self) -> QueuedDownload {
        if self.is_stuck() {
            return QueuedDownload::Stuck;
        }
        if self.size <= 0.0 {
            return QueuedDownload::GoingOn { percent: 0 };
        }
        QueuedDownload::going_on((self.size - self.size_left) / self.size * 100.0)
    }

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
}
