//! The dev catalog in `dev/catalog/media`, which the seed saves: the Sources of its folders and of
//! the Radarr, Sonarr, Sportarr and Chaptarr that `pnpm catalog` runs. Its Contents come in through
//! their imports.

use anyhow::Context;
use watch_club::{
    api_client::ApiUrl,
    config,
    domain::{contents::MediaType, sources::servarr::ServarrAppKind},
};

/// A folder of the catalog, which a Filesystem Source brings in, with the Media Type of its files.
pub struct CatalogFolder {
    /// In the primary worktree
    pub path: &'static str,
    pub media_type: MediaType,
}

/// The folders of the catalog that Filesystem Sources bring in. The TV Shows' has files numbered
/// like TVDB, which splits an episode that TMDB keeps whole, and files that hold two episodes. The
/// Sports Events' has two Parts of one event. The Books' has Readarr's, Calibre's and a flat layout,
/// two formats of one Book, and an ebook that stays Unmatched
pub const FOLDERS: [CatalogFolder; 4] = [
    CatalogFolder {
        path: "tmp/catalog/movies",
        media_type: MediaType::Movie,
    },
    CatalogFolder {
        path: "tmp/catalog/tv",
        media_type: MediaType::TvShowEpisode,
    },
    CatalogFolder {
        path: "tmp/catalog/sports",
        media_type: MediaType::SportsEvent,
    },
    CatalogFolder {
        path: "tmp/catalog/books",
        media_type: MediaType::Ebook,
    },
];

/// A Source of one of the catalog's apps, with the Source Configuration of the catalog's snapshot.
pub struct CatalogSource {
    pub app: ServarrAppKind,
    /// The environment variable with the app's URL, when it isn't `default_url`
    url_env: &'static str,
    /// Where `pnpm catalog` runs the app
    default_url: &'static str,
    pub api_key: &'static str,
    pub quality_profile_id: i32,
    /// Chaptarr's, which the other apps don't have
    pub metadata_profile_id: Option<i32>,
    pub root_folder_path: &'static str,
    /// The root folder in the primary worktree, which docker-compose.dev.yml mounts in the app
    pub local_root_folder: &'static str,
}

impl CatalogSource {
    /// Returns the URL the app runs at. Fails when the environment's isn't one.
    pub fn url(&self) -> anyhow::Result<ApiUrl> {
        match config::optional_var(self.url_env) {
            Some(url) => url
                .parse()
                .with_context(|| format!("{} is invalid", self.url_env)),
            None => Ok(self
                .default_url
                .parse()
                .expect("the dev catalog's default URLs are valid")),
        }
    }
}

/// The Sources of the catalog's apps. Chaptarr's has Pride and Prejudice in two formats, and two
/// Books it names by a duplicate's Hardcover ID
pub const SOURCES: [CatalogSource; 4] = [
    CatalogSource {
        app: ServarrAppKind::Radarr,
        url_env: "RADARR_URL",
        default_url: "http://localhost:4103",
        api_key: "bda1c59d732041b6b519f84d38478ca0",
        quality_profile_id: 1,
        metadata_profile_id: None,
        root_folder_path: "/media/radarr",
        local_root_folder: "tmp/catalog/radarr",
    },
    CatalogSource {
        app: ServarrAppKind::Sonarr,
        url_env: "SONARR_URL",
        default_url: "http://localhost:4104",
        api_key: "24388b48b19d420f9df41ba1976e5cc6",
        quality_profile_id: 1,
        metadata_profile_id: None,
        root_folder_path: "/media/sonarr",
        local_root_folder: "tmp/catalog/sonarr",
    },
    CatalogSource {
        app: ServarrAppKind::Sportarr,
        url_env: "SPORTARR_URL",
        default_url: "http://localhost:4105",
        api_key: "cd24fe4dbb484e0fa9079e51edb71038",
        quality_profile_id: 1,
        metadata_profile_id: None,
        root_folder_path: "/media/sportarr",
        local_root_folder: "tmp/catalog/sportarr",
    },
    CatalogSource {
        app: ServarrAppKind::Chaptarr,
        url_env: "CHAPTARR_URL",
        default_url: "http://localhost:4106",
        api_key: "a4ac2f31322f44789be59153243d8014",
        // E-Book
        quality_profile_id: 1,
        // Ebook Default
        metadata_profile_id: Some(2),
        root_folder_path: "/media/chaptarr",
        local_root_folder: "tmp/catalog/chaptarr",
    },
];
