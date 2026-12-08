//! Radarr's own calls: the files of the Movies it downloaded.

use std::time::Duration;

use anyhow::Context;
use serde::Deserialize;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use super::{ServarrApp, ServarrConfiguration, SourceId};
use crate::{
    api_client::{ApiClient, ApiCredentials, HttpClient},
    db::Pool,
    domain::{
        contents::{
            matching::{MediaIdentity, MovieIdentity},
            metadata::TmdbId,
        },
        library::media_files::ImportCandidate,
    },
    utils::encryption::{EncryptedSecret, EncryptionKey},
};

/// The time Radarr has to answer with its library, which has no paging: a large one takes over
/// 10 s, the time other calls get
const LIBRARY_TIMEOUT: Duration = Duration::from_secs(60);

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
    let api_key = saved_api_key(db, encryption_key, id).await?;
    let credentials =
        ApiCredentials::api_key(&api_key).context("the Source's API key is invalid")?;
    let api = ApiClient::new(
        http_client,
        configuration.url.join(ServarrApp::Radarr.api_path()),
        credentials,
    );

    let movies: Vec<RadarrMovie> = api
        .get_required_within(
            "/movie",
            &[],
            &[("excludeLocalCovers", "true")],
            LIBRARY_TIMEOUT,
        )
        .await
        .context("failed to list the Movies of the Source's Radarr")?;

    let root_folder = configuration.root_folder_path.trim_end_matches('/');
    let candidates: Vec<_> = movies
        .into_iter()
        .filter(|movie| movie.is_in(root_folder, configuration.quality_profile.id))
        .filter_map(|movie| movie.into_candidate(root_folder))
        .collect();
    tracing::event!(
        name: "sources.radarr.listed",
        Level::INFO,
        import.candidates = candidates.len(),
        "listed the files of the Source's Radarr",
    );

    Ok(candidates)
}

/// Returns the Source's API key, decrypted to call Radarr.
async fn saved_api_key(
    db: &Pool,
    encryption_key: &EncryptionKey,
    id: SourceId,
) -> anyhow::Result<secrecy::SecretString> {
    let encrypted = sqlx::query_scalar!(
        r#"
        SELECT api_key_encrypted AS "api_key!: EncryptedSecret"
        FROM sources
        WHERE id = $1 AND source_type = 'radarr'
        "#,
        id as SourceId,
    )
    .with_operation("SELECT", "sources")
    .fetch_optional(db)
    .await
    .context("failed to find the Radarr Source's API key")?
    .context("the Radarr Source is gone")?;

    encryption_key
        .decrypt(&encrypted)
        .context("failed to decrypt the Radarr Source's API key, which has to be entered again")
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
    /// Returns whether the Movie's file belongs to a Source with this root folder and quality
    /// profile. Radarr's other Movies belong to another Source, or aren't downloaded.
    fn is_in(&self, root_folder: &str, quality_profile_id: i32) -> bool {
        self.has_file
            && self.quality_profile_id == Some(quality_profile_id)
            && self
                .root_folder_path
                .as_deref()
                .is_some_and(|folder| folder.trim_end_matches('/') == root_folder)
    }

    /// Returns the Movie's file as an import candidate, or None when Radarr keeps it outside the
    /// root folder, where WatchClub doesn't look.
    fn into_candidate(self, root_folder: &str) -> Option<ImportCandidate> {
        let path = self.movie_file.as_ref()?.path.as_deref()?;
        let path = path.strip_prefix(&format!("{root_folder}/"))?;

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
