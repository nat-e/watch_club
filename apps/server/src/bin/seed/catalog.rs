//! The dev catalog in `dev/catalog/media`, which the seed saves: the External ID of each Content
//! no Source imports yet, and the Sources of its folders and of the Radarr, Sonarr and Sportarr
//! that `pnpm catalog` runs. Its Movies and TV Shows come in through its Sources' imports, so they
//! aren't listed here.

use watch_club::domain::{
    contents::{ExternalContentId, MediaType, metadata::SportarrId},
    sources::servarr::ServarrApp,
};

/// A folder of the catalog, which a Filesystem Source brings in, with the Media Type of its files.
pub struct CatalogFolder {
    /// In the primary worktree
    pub path: &'static str,
    pub media_type: MediaType,
}

/// The folders of the catalog that Filesystem Sources bring in. The TV Shows' has files numbered
/// like TVDB, which splits an episode that TMDB keeps whole, and files that hold two episodes
pub const FOLDERS: [CatalogFolder; 2] = [
    CatalogFolder {
        path: "tmp/catalog/movies",
        media_type: MediaType::Movie,
    },
    CatalogFolder {
        path: "tmp/catalog/tv",
        media_type: MediaType::TvShowEpisode,
    },
];

/// A Source of one of the catalog's apps, with the Source Configuration of the catalog's snapshot.
pub struct CatalogSource {
    pub app: ServarrApp,
    pub url: &'static str,
    pub api_key: &'static str,
    pub quality_profile_id: i32,
    pub root_folder_path: &'static str,
    /// The root folder in the primary worktree, which docker-compose.dev.yml mounts in the app
    pub local_root_folder: &'static str,
}

/// The Sources of the catalog's apps
pub const SOURCES: [CatalogSource; 3] = [
    CatalogSource {
        app: ServarrApp::Radarr,
        url: "http://localhost:4103",
        api_key: "bda1c59d732041b6b519f84d38478ca0",
        quality_profile_id: 1,
        root_folder_path: "/media/radarr",
        local_root_folder: "tmp/catalog/radarr",
    },
    CatalogSource {
        app: ServarrApp::Sonarr,
        url: "http://localhost:4104",
        api_key: "24388b48b19d420f9df41ba1976e5cc6",
        quality_profile_id: 1,
        root_folder_path: "/media/sonarr",
        local_root_folder: "tmp/catalog/sonarr",
    },
    CatalogSource {
        app: ServarrApp::Sportarr,
        url: "http://localhost:4105",
        api_key: "cd24fe4dbb484e0fa9079e51edb71038",
        quality_profile_id: 1,
        root_folder_path: "/media/sportarr",
        local_root_folder: "tmp/catalog/sportarr",
    },
];

/// The catalog's Sports Events, by sportarr.net ID
const SPORTS_EVENTS: [&str; 5] = [
    "ev-2621992", // DTM 2019, Norisring
    "ev-174596",  // Formula E 2015, Punta del Este ePrix
    "ev-174620",  // Formula E 2017, Mexico City ePrix
    "ev-369578",  // WRC 2022, Croatia Rally
    "ev-369605",  // WRC 2024, Croatia Rally
];

/// Returns the External IDs of the catalog's Contents that no import brings in: its Sports Events.
pub fn external_content_ids() -> Vec<ExternalContentId> {
    SPORTS_EVENTS
        .map(|id| ExternalContentId::SportsEvent(SportarrId::new(id)))
        .into()
}
