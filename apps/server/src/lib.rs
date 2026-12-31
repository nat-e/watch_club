//! The app assembled into one router, as a library that `main.rs`, the tests and `bin/` share.

use std::sync::Arc;

use axum::{Router, extract::FromRef};
use tokio_util::sync::CancellationToken;

// Lets the paths in `sqlx.toml` start with `::watch_club` here too, as in the binaries and tests
extern crate self as watch_club;

pub mod api_client;
mod auth;
pub mod changes;
pub mod config;
pub mod db;
pub mod domain;
mod error;
pub mod jobs;
pub mod observability;
pub mod openapi;
pub mod routes;
pub mod utils;
mod web;

/// What the API's handlers and the jobs share: the database, the services WatchClub calls, and
/// the settings its host set. `main.rs` builds one, which `router` and `jobs::run` take.
///
/// A domain function that writes takes it, so that a new dependency doesn't change its signature,
/// and one that only reads takes `&db::Pool`.
#[derive(Clone, Debug, FromRef)]
pub struct AppContext {
    pub db: db::Pool,
    pub apps_sentry: AppsSentry,
    pub metadata_providers: domain::contents::metadata::MetadataProviders,
    pub encryption_key: utils::encryption::EncryptionKey,
    /// The Contents that the host lets Users request
    pub requestable_contents: domain::requests::RequestableContents,
    /// The files of the Users' Profile Pictures, in the data folder
    pub profile_picture_files: domain::accounts::profile_pictures::ProfilePictureFiles,
    /// The streams of the Media Files being played, which the Player's requests read. The server
    /// opens them in its cache folder with its shutdown token, so their runs end when it stops
    pub streams: domain::playback::Streams,
    /// The Thumbnails of the Library's videos, which a job makes in the data folder and the seek
    /// bars show
    pub thumbnails: domain::playback::Thumbnails,
    /// The search for the Markers of the Library's videos, which a job runs and which keeps its
    /// fingerprints in the data folder
    pub marker_search: domain::playback::MarkerSearch,
    /// The whole reads of the videos without an index, which the imports share
    pub whole_reads: domain::library::media_files::WholeReads,
    /// The connections that the calls to Sources' apps share
    pub http_client: api_client::HttpClient,
    /// The changes the domains publish, which the apps' streams read
    pub changes: changes::Changes,
    /// The Screens that play the Users' Playback Sessions, which their Remotes control and Home shows
    /// to the others
    pub screens: domain::playback_sessions::Screens,
    /// Cancelled when the server stops, which ends the downloads in progress
    pub shutdown: CancellationToken,
}

impl AppContext {
    /// Builds the context from the host's settings, with the database and the connections to other
    /// services it shares, and the streams its caller opened.
    ///
    /// The changes streams it hands out, the runs that make Thumbnails and find Markers, the whole
    /// reads of videos and the downloads end when `shutdown` is cancelled, so that the server stops
    /// rather than wait for them.
    pub fn new(
        config: config::Config,
        db: db::Pool,
        http_client: api_client::HttpClient,
        streams: domain::playback::Streams,
        shutdown: CancellationToken,
    ) -> anyhow::Result<Self> {
        let metadata_providers = domain::contents::metadata::MetadataProviders::new(
            &http_client,
            &config.tmdb_api_token,
            &config.hardcover_api_token,
        )?;
        let changes = changes::Changes::new(shutdown.clone());
        Ok(Self {
            db,
            apps_sentry: AppsSentry {
                web_dsn: config.observability.web_sentry_dsn.map(Arc::from),
                mobile_dsn: config.observability.mobile_sentry_dsn.map(Arc::from),
                environment: config.observability.sentry_environment.into(),
            },
            metadata_providers,
            encryption_key: config.encryption_key,
            requestable_contents: config.requestable_contents,
            profile_picture_files:
                domain::accounts::profile_pictures::ProfilePictureFiles::in_data_folder(
                    &config.data_dir,
                ),
            streams,
            thumbnails: domain::playback::Thumbnails::in_data_folder(
                &config.data_dir,
                shutdown.clone(),
            ),
            marker_search: domain::playback::MarkerSearch::in_data_folder(
                &config.data_dir,
                shutdown.clone(),
            ),
            whole_reads: domain::library::media_files::WholeReads::new(shutdown.clone()),
            http_client,
            screens: domain::playback_sessions::Screens::new(changes.clone()),
            changes,
            shutdown,
        })
    }
}

/// The Sentry settings the apps report their errors with, which `GET /api/instance` gives them.
#[derive(Clone, Debug)]
pub struct AppsSentry {
    /// The DSN of the web app's Sentry project, if the host set one
    pub web_dsn: Option<Arc<str>>,
    /// The DSN of the mobile apps' Sentry project, if the host set one
    pub mobile_dsn: Option<Arc<str>>,
    /// The environment their reports name, as the server's do
    pub environment: Arc<str>,
}

/// Builds the app's router, with the routes in `routes`.
pub fn router(context: AppContext) -> Router {
    let (router, _) = routes::routes().split_for_parts();
    router.with_state(context)
}
