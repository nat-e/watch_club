//! A fake Radarr, Sonarr or Sportarr app, which answers the calls that setting up a Source makes,
//! the libraries that imports list, and the calls that Content Requests make to Radarr when told.

use secrecy::SecretString;
use serde_json::{Value, json};
use watch_club::{
    domain::sources::servarr::{QualityProfile, ServarrApp, ServarrConfiguration},
    utils::filesystem::AbsoluteFolder,
};
use wiremock::{
    Mock, MockServer, Request, ResponseTemplate,
    matchers::{header, method, path, query_param},
};

/// The API key a fake app takes, unless it starts with another. It answers 401 to the others, and
/// 404 to the paths it doesn't have
pub const API_KEY: &str = "servarr-api-key";

/// The root folder a fake app downloads to
pub const ROOT_FOLDER: &str = "/movies";

/// The versions of the fake apps: those the dev catalog runs
const RADARR_VERSION: &str = "6.2.1.10461";
const SONARR_VERSION: &str = "4.0.19.2979";
const SPORTARR_VERSION: &str = "4.1.12.1122";

/// An app with two quality profiles, `Any` (1) and `HD-1080p` (4), and one root folder,
/// `ROOT_FOLDER`.
pub struct FakeServarr {
    pub server: MockServer,
    /// The app it fakes, which tells the type of its Sources
    app: ServarrApp,
    /// The only API key it takes
    api_key: &'static str,
}

impl FakeServarr {
    pub async fn radarr() -> Self {
        Self::radarr_with_api_key(API_KEY).await
    }

    /// Starts a Radarr that takes only this API key.
    pub async fn radarr_with_api_key(api_key: &'static str) -> Self {
        Self::start(ServarrApp::Radarr, RADARR_VERSION, api_key).await
    }

    pub async fn sonarr() -> Self {
        Self::start(ServarrApp::Sonarr, SONARR_VERSION, API_KEY).await
    }

    /// Starts a Sportarr, with its own API. It doesn't copy Sonarr's, as the real one also does.
    pub async fn sportarr() -> Self {
        Self::start(ServarrApp::Sportarr, SPORTARR_VERSION, API_KEY).await
    }

    /// Starts the app at this version, such as `5.2.6.8376`.
    pub async fn at_version(app: ServarrApp, version: &str) -> Self {
        Self::start(app, version, API_KEY).await
    }

    /// Starts the app at this version, which takes only this API key.
    async fn start(app: ServarrApp, version: &str, api_key: &'static str) -> Self {
        let api_path = match app {
            ServarrApp::Radarr | ServarrApp::Sonarr => "/api/v3",
            ServarrApp::Sportarr => "/api",
        };
        let server = MockServer::start().await;
        let answers = [
            (
                "system/status",
                json!({ "appName": app.name(), "version": version }),
            ),
            (
                "qualityprofile",
                json!([{ "id": 1, "name": "Any" }, { "id": 4, "name": "HD-1080p" }]),
            ),
            (
                "rootfolder",
                json!([{ "id": 1, "path": ROOT_FOLDER, "accessible": true }]),
            ),
        ];
        for (route, body) in answers {
            Mock::given(method("GET"))
                .and(path(format!("{api_path}/{route}")))
                .and(header("x-api-key", api_key))
                .respond_with(ResponseTemplate::new(200).set_body_json(body))
                .mount(&server)
                .await;
        }
        let has_another_key = move |request: &Request| {
            request
                .headers
                .get("x-api-key")
                .is_none_or(|key| key != api_key)
        };
        Mock::given(has_another_key)
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Self {
            server,
            app,
            api_key,
        }
    }

    pub fn url(&self) -> String {
        self.server.uri()
    }

    /// Returns the app it fakes.
    pub const fn app(&self) -> ServarrApp {
        self.app
    }

    /// Returns the only API key it takes.
    pub fn api_key(&self) -> SecretString {
        self.api_key.into()
    }

    /// Answers `GET /movie` with these Movies, as Radarr lists its whole library at once.
    pub async fn answer_movies(&self, movies: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path("/api/v3/movie"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(movies))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /movie` with an error, as a Radarr whose database is broken does.
    pub async fn fail_to_list_movies(&self) {
        Mock::given(method("GET"))
            .and(path("/api/v3/movie"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /movie?tmdbId=…` for this TMDB ID with the Movie of this Radarr ID, or with
    /// none when Radarr doesn't have it.
    pub async fn answer_movie_lookup(&self, tmdb_id: u32, movie_id: Option<i32>) {
        let movies: Vec<Value> = movie_id
            .map(|id| json!({ "id": id, "tmdbId": tmdb_id }))
            .into_iter()
            .collect();
        Mock::given(method("GET"))
            .and(path("/api/v3/movie"))
            .and(query_param("tmdbId", tmdb_id.to_string()))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(movies))
            .mount(&self.server)
            .await;
    }

    /// Answers `POST /movie` with the new Movie, which gets this Radarr ID.
    pub async fn accept_new_movies(&self, movie_id: i32) {
        Mock::given(method("POST"))
            .and(path("/api/v3/movie"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": movie_id })))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /movie/{id}` with this Movie, such as `movie`'s, by its `id`.
    pub async fn answer_movie(&self, movie: Value) {
        Mock::given(method("GET"))
            .and(path(format!("/api/v3/movie/{}", movie["id"])))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(movie))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /moviefile` with a file for each of the Movies of these Radarr IDs, whichever
    /// Movies it asks for.
    pub async fn answer_movie_files(&self, movie_ids: &[i32]) {
        let files: Vec<Value> = movie_ids
            .iter()
            .map(|movie_id| json!({ "id": movie_id * 10, "movieId": movie_id }))
            .collect();
        Mock::given(method("GET"))
            .and(path("/api/v3/moviefile"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(files))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /queue/details` with these entries of Radarr's whole download queue, such as
    /// `queue_entry`'s.
    pub async fn answer_queue(&self, entries: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path("/api/v3/queue/details"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(entries))
            .mount(&self.server)
            .await;
    }

    /// Returns the query strings of the requests it received with this method at this path, such as
    /// `/api/v3/moviefile`, in order.
    pub async fn received_queries(&self, method: &str, path: &str) -> Vec<String> {
        self.server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|request| request.method.as_str() == method && request.url.path() == path)
            .map(|request| request.url.query().unwrap_or_default().to_owned())
            .collect()
    }

    /// Answers `POST /command` as Radarr does when it queues a command, such as a refresh of its
    /// downloads.
    pub async fn accept_commands(&self) {
        Mock::given(method("POST"))
            .and(path("/api/v3/command"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": 1 })))
            .mount(&self.server)
            .await;
    }

    /// Returns the JSON bodies of the requests it received with this method at this path, such as
    /// `/api/v3/movie`, in order.
    pub async fn received_bodies(&self, method: &str, path: &str) -> Vec<Value> {
        self.server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|request| request.method.as_str() == method && request.url.path() == path)
            .map(|request| request.body_json().unwrap())
            .collect()
    }

    /// Answers `GET /series` with these series, as Sonarr lists its whole library at once.
    pub async fn answer_series(&self, series: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path("/api/v3/series"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(series))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /episode` for the series with this Sonarr ID with these episodes, with their
    /// files.
    pub async fn answer_episodes(&self, series_id: i32, episodes: Vec<Value>) {
        self.answer_episodes_with(
            series_id,
            ResponseTemplate::new(200).set_body_json(episodes),
        )
        .await;
    }

    /// Answers `GET /episode` for the series with this Sonarr ID with an error, as a Sonarr that
    /// fails to list them does.
    pub async fn fail_to_list_episodes(&self, series_id: i32) {
        self.answer_episodes_with(series_id, ResponseTemplate::new(500))
            .await;
    }

    /// Answers `GET /episode` for the series with this Sonarr ID, with its files, with `response`.
    async fn answer_episodes_with(&self, series_id: i32, response: ResponseTemplate) {
        Mock::given(method("GET"))
            .and(path("/api/v3/episode"))
            .and(query_param("seriesId", series_id.to_string()))
            .and(query_param("includeEpisodeFile", "true"))
            .and(header("x-api-key", self.api_key))
            .respond_with(response)
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /api/events` with these Sports Events, as Sportarr lists every event it knows at
    /// once.
    pub async fn answer_events(&self, events: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path("/api/events"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(events))
            .mount(&self.server)
            .await;
    }

    /// Returns the Source Configuration of a Source of this app, with its API key and its `HD-1080p` profile.
    pub fn configuration(&self) -> Value {
        json!({
            "type": self.app,
            "url": self.url(),
            "api_key": self.api_key,
            "quality_profile": { "id": 4, "name": "HD-1080p" },
            "root_folder_path": ROOT_FOLDER,
            "local_root_folder_path": null,
        })
    }

    /// Returns the same Source Configuration as `configuration`, as `domain::sources` takes it,
    /// without its app and API key.
    pub fn source_configuration(&self) -> ServarrConfiguration {
        ServarrConfiguration {
            url: self.url().parse().unwrap(),
            quality_profile: QualityProfile {
                id: 4,
                name: "HD-1080p".to_owned(),
            },
            root_folder_path: ROOT_FOLDER.to_owned(),
            local_root_folder_path: None,
        }
    }

    /// Returns the same Source Configuration, with the app's root folder at this path on the
    /// server, as a Radarr in Docker has.
    pub async fn source_configuration_in(&self, local_root_folder: &str) -> ServarrConfiguration {
        ServarrConfiguration {
            local_root_folder_path: Some(AbsoluteFolder::parse(local_root_folder).await.unwrap()),
            ..self.source_configuration()
        }
    }
}

/// Returns a Movie of a Radarr library with this Radarr ID and TMDB ID, downloaded to `file` under
/// `ROOT_FOLDER`, on the `HD-1080p` profile that the Sources of a fake app use.
pub fn movie(id: i32, tmdb_id: u32, title: &str, year: i16, file: &str) -> Value {
    json!({
        "id": id,
        "tmdbId": tmdb_id,
        "imdbId": "",
        "title": title,
        "year": year,
        "hasFile": true,
        "qualityProfileId": 4,
        "rootFolderPath": ROOT_FOLDER,
        "movieFile": {"path": format!("{ROOT_FOLDER}/{file}")},
    })
}

/// Returns an entry of Radarr's download queue, which downloads the Movie of this Radarr ID, in
/// this status, such as `downloading` or `warning`, with this many bytes left of 1000.
pub fn queue_entry(movie_id: i32, status: &str, size_left: u32) -> Value {
    json!({ "movieId": movie_id, "status": status, "size": 1000, "sizeleft": size_left })
}

/// Returns a series of a Sonarr library with this Sonarr ID and TMDB ID, downloaded under
/// `ROOT_FOLDER`, on the `HD-1080p` profile that the Sources of a fake app use.
pub fn series(id: i32, tmdb_id: u32, title: &str) -> Value {
    json!({
        "id": id,
        "tmdbId": tmdb_id,
        "tvdbId": 0,
        "imdbId": "",
        "title": title,
        "year": 2019,
        "qualityProfileId": 4,
        "rootFolderPath": ROOT_FOLDER,
    })
}

/// Returns an episode of a Sonarr series, downloaded to `file` under `ROOT_FOLDER`, or not
/// downloaded without one.
pub fn episode(season: i32, number: i32, title: &str, file: Option<&str>) -> Value {
    let episode_file = file.map(|file| json!({"path": format!("{ROOT_FOLDER}/{file}")}));
    json!({
        "seasonNumber": season,
        "episodeNumber": number,
        "title": title,
        "airDate": "2019-05-06",
        "hasFile": file.is_some(),
        "episodeFile": episode_file,
    })
}

/// Returns a Sports Event of a Sportarr library with this sportarr.net ID, on the `HD-1080p`
/// profile that the Sources of a fake app use, with these files, such as `event_file`'s.
pub fn sports_event(sportarr_id: &str, title: &str, files: &[Value]) -> Value {
    json!({
        "id": 1,
        "externalId": sportarr_id,
        "title": title,
        "eventDate": "2024-09-15T00:00:00Z",
        "qualityProfileId": 4,
        "hasFile": !files.is_empty(),
        "files": files,
    })
}

/// Returns a file of a Sportarr event, downloaded to `file` under `ROOT_FOLDER`, which holds the
/// Part with this number and name, or the whole event without one.
pub fn event_file(file: &str, part: Option<(i32, &str)>) -> Value {
    json!({
        "filePath": format!("{ROOT_FOLDER}/{file}"),
        "partNumber": part.map(|(number, _)| number),
        "partName": part.map(|(_, name)| name),
        "exists": true,
        "isParked": false,
    })
}
