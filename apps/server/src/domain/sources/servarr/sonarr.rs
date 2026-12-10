//! Sonarr's own calls: the files of the TV Show Episodes it downloaded.

use std::collections::BTreeMap;

use anyhow::Context;
use jiff::civil::Date;
use serde::Deserialize;
use tracing::Level;

use super::{CommonServarrConfiguration, LIBRARY_TIMEOUT, ServarrImportCandidate, ServarrItemId};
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
        if !configuration.holds(
            series.root_folder_path.as_deref(),
            series.quality_profile_id,
        ) {
            continue;
        }

        let series_id = series.id.to_string();
        let listed = api
            .get_required_within(
                "/episode",
                &[],
                &[("seriesId", &series_id), ("includeEpisodeFile", "true")],
                LIBRARY_TIMEOUT,
            )
            .await;
        let episodes: Vec<SonarrEpisode> = match listed {
            Ok(episodes) => episodes,
            Err(error) => {
                tracing::event!(
                    name: "sources.sonarr.series_skipped",
                    Level::WARN,
                    sonarr.series_id = series.id,
                    exception.message = %format_args!("{:#}", anyhow::Error::from(error)),
                    "skipped a series whose episodes Sonarr failed to list",
                );
                continue;
            }
        };
        candidates.extend(series.into_candidates(episodes, configuration));
    }
    tracing::event!(
        name: "sources.sonarr.listed",
        Level::INFO,
        import.candidates = candidates.len(),
        "listed the files of the Source's Sonarr",
    );

    Ok(candidates)
}

/// A series of a Sonarr library, from `GET /series`. Sonarr gives 0 for the IDs and year it
/// doesn't know.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SonarrSeries {
    /// Sonarr's own ID of the series
    id: i32,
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
    season_number: i32,
    episode_number: i32,
    title: Option<String>,
    /// The day it aired, where it first aired
    air_date: Option<Date>,
    episode_file: Option<SonarrEpisodeFile>,
}

/// The file Sonarr downloaded for one or more TV Show Episodes.
#[derive(Debug, Deserialize)]
struct SonarrEpisodeFile {
    /// Its path, as Sonarr sees it
    path: Option<String>,
}

impl SonarrSeries {
    /// Returns the files of the series' episodes as import candidates of the Source, each once with
    /// the episodes it holds, in watching order. It leaves out those Sonarr keeps outside the root
    /// folder, where WatchClub doesn't look, and those that aren't a video WatchClub imports, such
    /// as an MPEG-TS recording.
    fn into_candidates(
        self,
        episodes: Vec<SonarrEpisode>,
        configuration: &CommonServarrConfiguration,
    ) -> Vec<ServarrImportCandidate> {
        let mut episodes_by_path: BTreeMap<String, Vec<EpisodeIdentity>> = BTreeMap::new();
        for episode in episodes {
            let Some(path) = episode
                .episode_file
                .as_ref()
                .and_then(|file| file.path.as_deref())
                .and_then(|path| configuration.relative_path(path))
                .filter(|path| super::is_imported_video(path))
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
        let series_id = ServarrItemId::new(self.id);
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
