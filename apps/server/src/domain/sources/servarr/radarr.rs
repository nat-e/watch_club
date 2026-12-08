//! Radarr's own calls: the files of the Movies it downloaded.

use anyhow::Context;
use serde::Deserialize;
use tracing::Level;

use super::{LIBRARY_TIMEOUT, ServarrApp, ServarrConfiguration, SourceId};
use crate::{
    api_client::HttpClient,
    db::Pool,
    domain::{
        contents::{
            matching::{MediaIdentity, MovieIdentity},
            metadata::TmdbId,
        },
        library::media_files::ImportCandidate,
    },
    utils::encryption::EncryptionKey,
};

/// Returns the import candidates of the Radarr Source: the files of its Movies in its root folder
/// and on its quality profile, with their paths relative to it.
///
/// Radarr lists the Movies it knows, downloaded or not, with no paging, so the whole library comes
/// in one call, without the images.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub(in crate::domain::sources) async fn list_import_candidates(
    db: &Pool,
    encryption_key: &EncryptionKey,
    http_client: &HttpClient,
    id: SourceId,
    configuration: &ServarrConfiguration,
) -> anyhow::Result<Vec<ImportCandidate>> {
    let api = super::saved_app_api(
        db,
        encryption_key,
        http_client,
        id,
        ServarrApp::Radarr,
        &configuration.url,
    )
    .await?;

    let movies: Vec<RadarrMovie> = api
        .get_required_within(
            "/movie",
            &[],
            &[("excludeLocalCovers", "true")],
            LIBRARY_TIMEOUT,
        )
        .await
        .context("failed to list the Movies of the Source's Radarr")?;

    let candidates: Vec<_> = movies
        .into_iter()
        .filter(|movie| {
            movie.has_file
                && configuration.holds(movie.root_folder_path.as_deref(), movie.quality_profile_id)
        })
        .filter_map(|movie| movie.into_candidate(configuration))
        .collect();
    tracing::event!(
        name: "sources.radarr.listed",
        Level::INFO,
        import.candidates = candidates.len(),
        "listed the files of the Source's Radarr",
    );

    Ok(candidates)
}

/// A Movie of a Radarr library, from `GET /movie`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrMovie {
    tmdb_id: Option<u32>,
    imdb_id: Option<String>,
    title: Option<String>,
    /// 0 when Radarr doesn't know it
    year: Option<i16>,
    #[serde(default)]
    has_file: bool,
    quality_profile_id: Option<i32>,
    /// The folder Radarr downloads this Movie to, as Radarr sees it
    root_folder_path: Option<String>,
    movie_file: Option<RadarrMovieFile>,
}

/// The file Radarr downloaded for a Movie.
#[derive(Debug, Deserialize)]
struct RadarrMovieFile {
    /// Its path, as Radarr sees it
    path: Option<String>,
}

impl RadarrMovie {
    /// Returns the Movie's file as an import candidate of the Source, or None when Radarr keeps it
    /// outside the root folder, where WatchClub doesn't look.
    fn into_candidate(self, configuration: &ServarrConfiguration) -> Option<ImportCandidate> {
        let path = self.movie_file.as_ref()?.path.as_deref()?;
        let path = configuration.relative_path(path)?;

        Some(ImportCandidate {
            path: path.to_owned(),
            identity: MediaIdentity::Movie(MovieIdentity {
                tmdb_id: self.tmdb_id.map(TmdbId::new),
                imdb_id: self.imdb_id.filter(|imdb_id| !imdb_id.is_empty()),
                title: self.title,
                year: self.year.filter(|&year| year > 0),
            }),
        })
    }
}
