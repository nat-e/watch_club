//! Sonarr's own calls: the TV Shows WatchClub asks it to download, their downloads, and the files of
//! the TV Show Episodes it downloaded.
//!
//! Sonarr numbers episodes like TVDB, which splits some differently from TMDB, so a requested TV
//! Show's download counts Sonarr's episodes: those it monitors that aired, but the specials.

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, bail};
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use tracing::Level;

use super::{
    CommonServarrConfiguration, DownloadState, LIBRARY_TIMEOUT, RequestedDownloads, ServarrAppKind,
    ServarrImportCandidate, ServarrItemId, deletions,
    download_queue::{self, QueuedDownload},
};
use crate::{
    api_client::ApiClient,
    domain::{
        contents::{
            matching::{EpisodeIdentity, MediaIdentity, TvShowEpisodesIdentity, TvShowIdentity},
            metadata::TmdbId,
        },
        library::media_files::ImportCandidate,
    },
};

/// Returns the import candidates of the Sonarr Source: the files of the TV Show Episodes of its
/// series in its root folder and on its quality profile, with their paths relative to it.
///
/// Sonarr lists its series with no paging, then the episodes of one series at a time, with their
/// files: a file holds one or more episodes. A series whose episodes Sonarr fails to list is
/// skipped and logged: its files aren't listed, so the import leaves those still on disk as they
/// are.
pub(super) async fn list_import_candidates(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
) -> anyhow::Result<Vec<ServarrImportCandidate>> {
    let all_series: Vec<SonarrSeries> = api
        .get_required_within("/series", &[], &[], LIBRARY_TIMEOUT)
        .await
        .context("failed to list the series of the Source's Sonarr")?;

    let mut candidates = Vec::new();
    for series in all_series {
        if !series.is_held(configuration) {
            continue;
        }

        let episodes = match list_episodes(api, series.id).await {
            Ok(episodes) => episodes,
            Err(error) => {
                tracing::event!(
                    name: "sources.sonarr.series_skipped",
                    Level::WARN,
                    servarr.item_id = %series.id,
                    exception.message = %format_args!("{error:#}"),
                    "skipped a series whose episodes Sonarr failed to list",
                );
                continue;
            }
        };
        candidates.extend(series.into_candidates(episodes, configuration));
    }

    Ok(candidates)
}

/// Returns Sonarr's ID of the TV Show, after adding it in the Source's quality profile and root
/// folder, with every season but the specials, and those to come, and searching for its aired
/// episodes, when Sonarr doesn't have it. Fails when Sonarr doesn't know the TV Show.
///
/// A series Sonarr already has keeps its own profile, folder and monitoring, as the Instance
/// Administrator set them.
pub(super) async fn find_or_add_series(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    tmdb_id: TmdbId,
) -> anyhow::Result<ServarrItemId> {
    // Its answer has Sonarr's ID of the series, when Sonarr has it
    let found: Vec<LookedUpSeries> = api
        .get_required(
            "/series/lookup",
            &[],
            &[("term", &format!("tmdb:{tmdb_id}"))],
        )
        .await
        .context("failed to look for the TV Show in Sonarr")?;
    let Some(series) = found.into_iter().next() else {
        bail!("Sonarr doesn't know the TV Show");
    };
    if let Some(series_id) = series.id.filter(|&id| id > 0) {
        return Ok(ServarrItemId::new(series_id));
    }

    let new_series = NewSeries {
        tvdb_id: series.tvdb_id,
        // Sonarr's own title, which names the series' folder
        title: &series.title,
        quality_profile_id: configuration.quality_profile.id,
        root_folder_path: &configuration.root_folder_path,
        monitored: true,
        // As Sonarr adds a series by default
        season_folder: true,
        monitor_new_items: "all",
        add_options: AddOptions {
            monitor: "all",
            search_for_missing_episodes: true,
        },
    };
    let added: SeriesId = api
        .post("/series", &new_series)
        .await
        .context("failed to add the TV Show to Sonarr")?;
    tracing::event!(
        name: "sources.sonarr.series_added",
        Level::INFO,
        servarr.item_id = %added.id,
        "added a requested TV Show to Sonarr, which searches for its episodes",
    );
    Ok(added.id)
}

/// Returns what Sonarr shows of the series with these Sonarr IDs, from the episodes a request waits
/// for, as `download_state` says, with the files of their episodes when the series is the Source's.
/// Those Sonarr no longer has are Deleted.
///
/// It takes two calls per series, for the series and its episodes, and one for the download queue.
pub(super) async fn check_downloads(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    series_ids: &[ServarrItemId],
) -> anyhow::Result<RequestedDownloads> {
    let now = Timestamp::now();
    let mut missing_series_ids = Vec::new();
    let mut all_series = Vec::with_capacity(series_ids.len());
    for series_id in series_ids {
        let series: Option<SonarrSeries> = api
            .get("/series/{id}", &[&series_id.to_string()], &[])
            .await
            .context("failed to read a series in Sonarr")?;
        let Some(series) = series else {
            missing_series_ids.push(*series_id);
            continue;
        };
        let episodes = list_episodes(api, series.id).await?;
        all_series.push((series, episodes));
    }
    let deleted_series_ids = deletions::confirm_deleted_items(
        api,
        ServarrAppKind::Sonarr,
        "/series/{id}",
        &missing_series_ids,
    )
    .await?;

    // Only the episodes without a file can be downloading
    let missing_episode_ids: Vec<i32> = all_series
        .iter()
        .flat_map(|(_, episodes)| episodes)
        .filter(|episode| episode.is_awaited(now) && !episode.has_file)
        .map(|episode| episode.id)
        .collect();
    let downloads =
        download_queue::check_downloads(api, ServarrAppKind::Sonarr, &missing_episode_ids).await?;

    let mut requested = RequestedDownloads::default();
    requested.states.extend(
        deleted_series_ids
            .into_iter()
            .map(|series_id| (series_id, DownloadState::Deleted)),
    );
    for (series, episodes) in all_series {
        if let Some(state) = download_state(&episodes, &downloads, now) {
            requested.states.insert(series.id, state);
        }
        requested
            .candidates
            .extend(series.into_candidates(episodes, configuration));
    }
    Ok(requested)
}

/// Returns the episodes of the series with this Sonarr ID, with their files.
async fn list_episodes(
    api: &ApiClient,
    series_id: ServarrItemId,
) -> anyhow::Result<Vec<SonarrEpisode>> {
    api.get_required_within(
        "/episode",
        &[],
        &[
            ("seriesId", &series_id.to_string()),
            ("includeEpisodeFile", "true"),
        ],
        LIBRARY_TIMEOUT,
    )
    .await
    .context("failed to list the episodes of a series in Sonarr")
}

/// Returns the Download State of a series with these episodes, from those a request waits for, at
/// `now`: Downloaded once each has a file, Needs Attention when a download of one is stuck and none
/// goes on, else Downloading, with the share of them it has, where a missing one counts its furthest
/// download. None before one aired, and while it has none and downloads none.
fn download_state(
    episodes: &[SonarrEpisode],
    downloads: &HashMap<i32, QueuedDownload>,
    now: Timestamp,
) -> Option<DownloadState> {
    let awaited: Vec<&SonarrEpisode> = episodes
        .iter()
        .filter(|episode| episode.is_awaited(now))
        .collect();
    if awaited.is_empty() {
        return None;
    }
    let with_file_count = awaited.iter().filter(|episode| episode.has_file).count();
    if with_file_count == awaited.len() {
        return Some(DownloadState::Downloaded);
    }

    let mut downloading_percents = Vec::new();
    let mut is_stuck = false;
    for episode in awaited.iter().filter(|episode| !episode.has_file) {
        match downloads.get(&episode.id) {
            Some(QueuedDownload::GoingOn { percent }) => downloading_percents.push(*percent),
            Some(QueuedDownload::Stuck) => is_stuck = true,
            None => {}
        }
    }
    if downloading_percents.is_empty() {
        if is_stuck {
            return Some(DownloadState::NeedsAttention);
        }
        if with_file_count == 0 {
            return None;
        }
    }

    let done: usize = with_file_count * 100
        + downloading_percents
            .iter()
            .map(|&percent| usize::from(percent))
            .sum::<usize>();
    let percent = u8::try_from(done / awaited.len())
        .expect("each episode counts at most 100%, so their share is at most 100%");
    Some(DownloadState::Downloading { percent })
}

/// A series of a Sonarr library, from `GET /series` or `GET /series/{id}`. Sonarr gives 0 for the
/// IDs and year it doesn't know.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SonarrSeries {
    /// Sonarr's own ID of the series
    id: ServarrItemId,
    tmdb_id: Option<u32>,
    tvdb_id: Option<u32>,
    imdb_id: Option<String>,
    title: Option<String>,
    year: Option<i16>,
    quality_profile_id: Option<i32>,
    /// The folder Sonarr downloads this series to, as Sonarr sees it
    root_folder_path: Option<String>,
}

/// A TV Show Episode of a Sonarr series, from `GET /episode`, numbered like TVDB.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SonarrEpisode {
    /// Sonarr's own ID of the episode, which its download queue names
    id: i32,
    /// 0 for the specials
    season_number: i32,
    episode_number: i32,
    title: Option<String>,
    /// The day it aired, where it first aired
    air_date: Option<Date>,
    /// When it aired, or None when Sonarr doesn't know
    air_date_utc: Option<Timestamp>,
    #[serde(default)]
    monitored: bool,
    #[serde(default)]
    has_file: bool,
    episode_file: Option<SonarrEpisodeFile>,
}

/// The file Sonarr downloaded for one or more TV Show Episodes.
#[derive(Debug, Deserialize)]
struct SonarrEpisodeFile {
    /// Its path, as Sonarr sees it
    path: Option<String>,
}

impl SonarrSeries {
    /// Returns whether the series is the Source's: Sonarr downloads it to the Source's root folder,
    /// on its quality profile.
    fn is_held(&self, configuration: &CommonServarrConfiguration) -> bool {
        configuration.holds(self.root_folder_path.as_deref(), self.quality_profile_id)
    }

    /// Returns the files of the series' episodes as import candidates of the Source, each once with
    /// the episodes it holds, in watching order, or none when the series isn't the Source's. It
    /// leaves out those Sonarr keeps outside the root folder, where WatchClub doesn't look.
    fn into_candidates(
        self,
        episodes: Vec<SonarrEpisode>,
        configuration: &CommonServarrConfiguration,
    ) -> Vec<ServarrImportCandidate> {
        if !self.is_held(configuration) {
            return Vec::new();
        }

        let mut episodes_by_path: BTreeMap<String, Vec<EpisodeIdentity>> = BTreeMap::new();
        for episode in episodes {
            let Some(path) = episode
                .episode_file
                .as_ref()
                .and_then(|file| file.path.as_deref())
                .and_then(|path| configuration.relative_path(path))
            else {
                continue;
            };
            episodes_by_path
                .entry(path.to_owned())
                .or_default()
                .push(EpisodeIdentity {
                    season_number: episode.season_number,
                    episode_number: episode.episode_number,
                    title: episode.title.filter(|title| !title.is_empty()),
                    air_date: episode.air_date,
                });
        }

        let tv_show = TvShowIdentity {
            tmdb_id: self.tmdb_id.filter(|&id| id > 0).map(TmdbId::new),
            tvdb_id: self.tvdb_id.filter(|&id| id > 0),
            imdb_id: self.imdb_id.filter(|imdb_id| !imdb_id.is_empty()),
            title: self.title,
            year: self.year.filter(|&year| year > 0),
        };
        let series_id = self.id;
        episodes_by_path
            .into_iter()
            .map(|(path, mut episodes)| {
                episodes.sort_by_key(|episode| (episode.season_number, episode.episode_number));
                ServarrImportCandidate {
                    item_id: series_id,
                    candidate: ImportCandidate {
                        path,
                        identity: MediaIdentity::TvShowEpisodes(TvShowEpisodesIdentity {
                            tv_show: tv_show.clone(),
                            episodes,
                        }),
                    },
                }
            })
            .collect()
    }
}

impl SonarrEpisode {
    /// Returns whether a request of its TV Show waits for it: an episode Sonarr monitors, but a
    /// special, that aired before `now`.
    fn is_awaited(&self, now: Timestamp) -> bool {
        self.monitored
            && self.season_number > 0
            && self.air_date_utc.is_some_and(|aired_at| aired_at <= now)
    }
}

/// A series as Sonarr's lookup finds it, from `GET /series/lookup`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LookedUpSeries {
    /// Sonarr's ID of the series, when Sonarr has it
    id: Option<i32>,
    tvdb_id: u32,
    title: String,
}

/// A series for Sonarr to add, as `POST /series` takes it. Sonarr fills in the rest from its TVDB
/// ID.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewSeries<'a> {
    tvdb_id: u32,
    title: &'a str,
    quality_profile_id: i32,
    root_folder_path: &'a str,
    monitored: bool,
    /// Whether Sonarr keeps each season in a folder of its own
    season_folder: bool,
    /// Which seasons Sonarr monitors once they're announced, such as `all`
    monitor_new_items: &'static str,
    add_options: AddOptions,
}

/// What Sonarr does once it adds a series.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AddOptions {
    /// Which episodes it monitors, such as `all`, which leaves out the specials
    monitor: &'static str,
    /// Whether it searches for the monitored episodes that aired
    search_for_missing_episodes: bool,
}

/// A series that Sonarr added, from `POST /series`, of which only its ID matters.
#[derive(Debug, Deserialize)]
struct SeriesId {
    id: ServarrItemId,
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-08T12:00:00Z";

    /// Returns an episode of season 1 with this Sonarr ID, which Sonarr monitors, aired a week
    /// ago, with or without a file.
    fn episode(id: i32, has_file: bool) -> SonarrEpisode {
        SonarrEpisode {
            id,
            season_number: 1,
            episode_number: id,
            title: None,
            air_date: None,
            air_date_utc: Some("2026-12-01T20:00:00Z".parse().unwrap()),
            monitored: true,
            has_file,
            episode_file: None,
        }
    }

    fn state(
        episodes: &[SonarrEpisode],
        downloads: &[(i32, QueuedDownload)],
    ) -> Option<DownloadState> {
        let downloads = downloads.iter().copied().collect();
        download_state(episodes, &downloads, NOW.parse().unwrap())
    }

    #[test]
    fn is_downloaded_once_each_awaited_episode_has_a_file() {
        let episodes = [episode(1, true), episode(2, true)];

        assert_eq!(state(&episodes, &[]), Some(DownloadState::Downloaded));
    }

    #[test]
    fn counts_the_episodes_with_a_file_and_each_missing_ones_furthest_download() {
        // 4 of 10 with a file, and a season pack half done, of which Sonarr shows each episode
        let mut episodes: Vec<SonarrEpisode> = (1..=4).map(|id| episode(id, true)).collect();
        episodes.extend((5..=10).map(|id| episode(id, false)));
        let downloads = [
            (5, QueuedDownload::GoingOn { percent: 50 }),
            (6, QueuedDownload::GoingOn { percent: 50 }),
        ];

        assert_eq!(
            state(&episodes, &downloads),
            Some(DownloadState::Downloading { percent: 50 })
        );
    }

    #[test]
    fn leaves_out_the_specials_and_the_episodes_sonarr_doesnt_monitor_or_that_didnt_air() {
        let special = SonarrEpisode {
            season_number: 0,
            ..episode(2, false)
        };
        let unmonitored = SonarrEpisode {
            monitored: false,
            ..episode(3, false)
        };
        let next_week = SonarrEpisode {
            air_date_utc: Some("2026-12-15T20:00:00Z".parse().unwrap()),
            ..episode(4, false)
        };
        let unknown_air_date = SonarrEpisode {
            air_date_utc: None,
            ..episode(5, false)
        };
        let episodes = [
            episode(1, true),
            special,
            unmonitored,
            next_week,
            unknown_air_date,
        ];

        assert_eq!(state(&episodes, &[]), Some(DownloadState::Downloaded));
    }

    #[test]
    fn needs_attention_when_a_download_is_stuck_and_none_goes_on() {
        let episodes = [episode(1, true), episode(2, false), episode(3, false)];
        let stuck = [(2, QueuedDownload::Stuck)];
        let one_goes_on = [
            (2, QueuedDownload::Stuck),
            (3, QueuedDownload::GoingOn { percent: 30 }),
        ];

        assert_eq!(
            state(&episodes, &stuck),
            Some(DownloadState::NeedsAttention)
        );
        assert_eq!(
            state(&episodes, &one_goes_on),
            Some(DownloadState::Downloading { percent: 43 })
        );
    }

    #[test]
    fn shows_nothing_without_a_file_or_a_download_or_before_an_episode_aired() {
        let missing = [episode(1, false), episode(2, false)];
        let not_aired = [SonarrEpisode {
            air_date_utc: Some("2027-01-01T20:00:00Z".parse().unwrap()),
            ..episode(1, false)
        }];

        assert_eq!(state(&missing, &[]), None);
        assert_eq!(state(&not_aired, &[]), None);
    }
}
