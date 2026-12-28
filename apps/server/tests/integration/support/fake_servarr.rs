//! A fake Radarr, Sonarr, Sportarr or Chaptarr app, which answers the calls that setting up a Source
//! makes, the libraries that imports list, and the calls that Content Requests make when told.

use secrecy::SecretString;
use serde_json::{Value, json};
use watch_club::{
    domain::sources::servarr::{
        CommonServarrConfiguration, MetadataProfile, QualityProfile, ServarrAppKind,
        ServarrConfiguration,
    },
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

/// Cinder Cove's TVDB ID, which Sonarr's lookup gives
pub const CINDER_COVE_TVDB_ID: u32 = 9_300_002;

/// The versions of the fake apps: those the dev catalog runs
const RADARR_VERSION: &str = "6.2.1.10461";
const SONARR_VERSION: &str = "4.0.19.2979";
const SPORTARR_VERSION: &str = "4.1.12.1122";
const CHAPTARR_VERSION: &str = "0.9.1000.0";

/// An app with two quality profiles, `Any` (1) and `HD-1080p` (4), and one root folder,
/// `ROOT_FOLDER`. Chaptarr also has two metadata profiles, `Ebook Default` (2) and `None` (3).
pub struct FakeServarr {
    pub server: MockServer,
    /// The app it fakes, which tells the type of its Sources
    app: ServarrAppKind,
    version: String,
    /// The only API key it takes
    api_key: &'static str,
}

impl FakeServarr {
    pub async fn radarr() -> Self {
        Self::radarr_with_api_key(API_KEY).await
    }

    /// Starts a Radarr that takes only this API key.
    pub async fn radarr_with_api_key(api_key: &'static str) -> Self {
        Self::start(ServarrAppKind::Radarr, RADARR_VERSION, api_key).await
    }

    pub async fn sonarr() -> Self {
        Self::start(ServarrAppKind::Sonarr, SONARR_VERSION, API_KEY).await
    }

    /// Starts a Sportarr, with its own API. It doesn't copy Sonarr's, as the real one also does.
    pub async fn sportarr() -> Self {
        Self::start(ServarrAppKind::Sportarr, SPORTARR_VERSION, API_KEY).await
    }

    /// Starts a Chaptarr, which answers only under its ebook API, `/ebook/api/v1`.
    pub async fn chaptarr() -> Self {
        Self::start(ServarrAppKind::Chaptarr, CHAPTARR_VERSION, API_KEY).await
    }

    /// Starts the app at this version, such as `5.2.6.8376`.
    pub async fn at_version(app: ServarrAppKind, version: &str) -> Self {
        Self::start(app, version, API_KEY).await
    }

    /// Starts the app at this version, which takes only this API key.
    async fn start(app: ServarrAppKind, version: &str, api_key: &'static str) -> Self {
        let fake = Self {
            server: MockServer::start().await,
            app,
            version: version.to_owned(),
            api_key,
        };
        fake.answer_setup().await;
        fake
    }

    /// Resets the app to how it starts: it forgets the answers it was given and the calls it
    /// received, and only answers those that set up a Source.
    pub async fn reset(&self) {
        self.server.reset().await;
        self.answer_setup().await;
    }

    /// Answers the calls that setting up a Source makes, and 401 to another API key.
    async fn answer_setup(&self) {
        let Self {
            server,
            app,
            version,
            api_key,
        } = self;
        let (app, api_key) = (*app, *api_key);
        let api_path = api_path(app);
        let mut answers = vec![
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
        if app == ServarrAppKind::Chaptarr {
            answers.push((
                "metadataprofile",
                json!([
                    { "id": 2, "name": "Ebook Default", "profileType": 2 },
                    { "id": 3, "name": "None", "profileType": 0 },
                ]),
            ));
        }
        for (route, body) in answers {
            Mock::given(method("GET"))
                .and(path(format!("{api_path}/{route}")))
                .and(header("x-api-key", api_key))
                .respond_with(ResponseTemplate::new(200).set_body_json(body))
                .mount(server)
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
            .mount(server)
            .await;
    }

    pub fn url(&self) -> String {
        self.server.uri()
    }

    /// Returns the path of its API, such as `/api/v3`.
    pub fn api_path(&self) -> &'static str {
        api_path(self.app)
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

    /// Answers `GET /movie/{id}` with a 404 once, for the Movie of this Radarr ID.
    pub async fn miss_movie_once(&self, movie_id: i32) {
        Mock::given(method("GET"))
            .and(path(format!("/api/v3/movie/{movie_id}")))
            .respond_with(ResponseTemplate::new(404))
            .up_to_n_times(1)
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

    /// Answers `GET /queue/details` with these entries of the app's whole download queue, such as
    /// `queue_entry`'s.
    pub async fn answer_queue(&self, entries: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path(format!("{}/queue/details", self.api_path())))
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

    /// Answers `POST /command` as the app does when it queues a command, such as a refresh of its
    /// downloads.
    pub async fn accept_commands(&self) {
        Mock::given(method("POST"))
            .and(path(format!("{}/command", self.api_path())))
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

    /// Answers `GET /series/{id}` with this series, such as `series`'s, by its `id`.
    pub async fn answer_one_series(&self, series: Value) {
        Mock::given(method("GET"))
            .and(path(format!("/api/v3/series/{}", series["id"])))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(series))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /series/lookup?term=tmdb:…` for this TMDB ID with Cinder Cove, which Sonarr has
    /// with this Sonarr ID, or doesn't have without one.
    pub async fn answer_series_lookup(&self, tmdb_id: u32, series_id: Option<i32>) {
        let mut series = json!({
            "title": "Cinder Cove",
            "tvdbId": CINDER_COVE_TVDB_ID,
            "tmdbId": tmdb_id,
            "seasons": [{ "seasonNumber": 0, "monitored": false }, { "seasonNumber": 1, "monitored": true }],
            "monitored": true,
            "qualityProfileId": 0,
        });
        if let Some(series_id) = series_id {
            series["id"] = json!(series_id);
        }
        self.answer_series_lookup_with(tmdb_id, vec![series]).await;
    }

    /// Answers `GET /series/lookup?term=tmdb:…` for this TMDB ID with these series, such as none
    /// when Sonarr doesn't know it.
    pub async fn answer_series_lookup_with(&self, tmdb_id: u32, series: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path("/api/v3/series/lookup"))
            .and(query_param("term", format!("tmdb:{tmdb_id}")))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(series))
            .mount(&self.server)
            .await;
    }

    /// Answers `POST /series` with the new series, which gets this Sonarr ID.
    pub async fn accept_new_series(&self, series_id: i32) {
        Mock::given(method("POST"))
            .and(path("/api/v3/series"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": series_id })))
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

    /// Answers `GET /api/leagues` with these leagues, such as `league`'s.
    pub async fn answer_leagues(&self, leagues: Vec<Value>) {
        self.answer_sportarr("GET", "/api/leagues", 200, json!(leagues))
            .await;
    }

    /// Answers `POST /api/leagues` with the new league, which gets this Sportarr ID.
    pub async fn accept_new_leagues(&self, league_id: i32) {
        let league = league(league_id, "lg-900002", "Combat");
        self.answer_sportarr("POST", "/api/leagues", 201, league)
            .await;
    }

    /// Answers `POST /api/leagues` as Sportarr does for a team sport, whose league it keeps
    /// unmonitored, with this Sportarr ID.
    pub async fn accept_new_team_leagues(&self, league_id: i32) {
        let answer = json!({
            "message": "League added successfully (not monitored - no teams selected)",
            "leagueId": league_id,
            "monitored": false,
        });
        self.answer_sportarr("POST", "/api/leagues", 200, answer)
            .await;
    }

    /// Answers `POST /api/leagues` as Sportarr does for a league it has.
    pub async fn refuse_new_leagues(&self) {
        let error = json!({ "error": "League already exists in library" });
        self.answer_sportarr("POST", "/api/leagues", 400, error)
            .await;
    }

    /// Answers `POST /api/events` with the new event, which gets this Sportarr ID, under the names
    /// that only this answer gives its fields.
    pub async fn accept_new_events(&self, event_id: i32) {
        let event = json!({ "id": event_id, "idEvent": "ev-9000002", "strEvent": "ICF 109" });
        self.answer_sportarr("POST", "/api/events", 201, event)
            .await;
    }

    /// Answers `POST /api/events` as Sportarr does for an event it lists, with this Sportarr ID.
    pub async fn find_new_events_listed(&self, event_id: i32) {
        let answer = json!({
            "event": { "id": event_id, "idEvent": "ev-9000002", "strEvent": "ICF 109" },
            "alreadyAdded": true,
        });
        self.answer_sportarr("POST", "/api/events", 200, answer)
            .await;
    }

    /// Answers `GET /api/events/{id}` with this event, such as `sports_event`'s, by its `id`.
    pub async fn answer_event(&self, event: Value) {
        let path = format!("/api/events/{}", event["id"]);
        self.answer_sportarr("GET", &path, 200, event).await;
    }

    /// Answers the next `GET /api/events/{id}` with the first event, then with the second, as
    /// `PUT /api/events/{id}` does: the event as Sportarr changed it, by its `id`.
    pub async fn accept_event_update(&self, before: Value, after: Value) {
        let event_path = format!("/api/events/{}", after["id"]);
        Mock::given(method("GET"))
            .and(path(&event_path))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(before))
            .up_to_n_times(1)
            .mount(&self.server)
            .await;
        self.answer_sportarr("PUT", &event_path, 200, after.clone())
            .await;
        self.answer_event(after).await;
    }

    /// Answers `POST /api/search/queue` as Sportarr does when it queues a search, and
    /// `GET /api/config` with whether it splits events into Parts.
    pub async fn accept_searches(&self, splits_events: bool) {
        let settings = json!({ "enableMultiPartEpisodes": splits_events });
        self.answer_sportarr("GET", "/api/config", 200, settings)
            .await;
        self.answer_sportarr("POST", "/api/search/queue", 200, json!({ "id": "a1b2" }))
            .await;
    }

    /// Answers `GET /api/queue` with these entries of Sportarr's download queue, such as
    /// `event_queue_entry`'s.
    pub async fn answer_event_queue(&self, entries: Vec<Value>) {
        self.answer_sportarr("GET", "/api/queue", 200, json!(entries))
            .await;
    }

    /// Answers the calls of Sportarr's API with this method at this path.
    async fn answer_sportarr(&self, verb: &str, url_path: &str, status: u16, body: Value) {
        Mock::given(method(verb))
            .and(path(url_path))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /author`, `GET /book` and `GET /bookfile` as Chaptarr does with these authors,
    /// Books and files, such as `author`'s, `book`'s and `book_file`'s: the Books and files by the
    /// IDs asked for, and the files of the author asked for. A call that names a Book it doesn't
    /// have fails as a whole, with a 500 for Books and a 404 for files. Also answers
    /// `GET /book/{id}`.
    pub async fn answer_ebooks(&self, authors: Vec<Value>, books: Vec<Value>, files: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path("/ebook/api/v1/author"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(authors))
            .mount(&self.server)
            .await;
        let book_ids: Vec<String> = books.iter().map(|book| book["id"].to_string()).collect();
        for book in &books {
            Mock::given(method("GET"))
                .and(path(format!("/ebook/api/v1/book/{}", book["id"])))
                .and(header("x-api-key", self.api_key))
                .respond_with(ResponseTemplate::new(200).set_body_json(book))
                .mount(&self.server)
                .await;
        }
        Mock::given(method("GET"))
            .and(path("/ebook/api/v1/book"))
            .and(header("x-api-key", self.api_key))
            .respond_with(move |request: &Request| {
                let asked = query_values(request, "bookIds");
                let found: Vec<&Value> = books
                    .iter()
                    .filter(|book| asked.contains(&book["id"].to_string()))
                    .collect();
                if found.len() < asked.len() {
                    return ResponseTemplate::new(500);
                }
                ResponseTemplate::new(200).set_body_json(found)
            })
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/ebook/api/v1/bookfile"))
            .and(header("x-api-key", self.api_key))
            .respond_with(move |request: &Request| {
                let authors = query_values(request, "authorId");
                let books = query_values(request, "bookId");
                if books.iter().any(|book_id| !book_ids.contains(book_id)) {
                    return ResponseTemplate::new(404);
                }
                let found: Vec<&Value> = files
                    .iter()
                    .filter(|file| {
                        authors.contains(&file["authorId"].to_string())
                            || books.contains(&file["bookId"].to_string())
                    })
                    .collect();
                ResponseTemplate::new(200).set_body_json(found)
            })
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /bookfile` with a 404 once, whichever Books it asks for.
    pub async fn miss_book_files_once(&self) {
        Mock::given(method("GET"))
            .and(path("/ebook/api/v1/bookfile"))
            .respond_with(ResponseTemplate::new(404))
            .up_to_n_times(1)
            .mount(&self.server)
            .await;
    }

    /// Answers `GET /book/lookup?term=work:…` for this Hardcover ID with this Book, such as
    /// `looked_up_book`'s, or with none when Chaptarr doesn't know it.
    pub async fn answer_book_lookup(&self, hardcover_id: i32, book: Option<Value>) {
        let books: Vec<Value> = book.into_iter().collect();
        Mock::given(method("GET"))
            .and(path("/ebook/api/v1/book/lookup"))
            .and(query_param("term", format!("work:{hardcover_id}")))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(200).set_body_json(books))
            .mount(&self.server)
            .await;
    }

    /// Answers `POST /book` with the new Book, which gets this Chaptarr ID.
    pub async fn accept_new_books(&self, book_id: i32) {
        Mock::given(method("POST"))
            .and(path("/ebook/api/v1/book"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": book_id })))
            .mount(&self.server)
            .await;
    }

    /// Returns the Books it was asked to add, as Chaptarr saves them, now or once it has prepared
    /// their author: `ebookMonitored` decides, else `monitored`, and it only searches for a
    /// monitored Book.
    pub async fn added_books(&self) -> Vec<AddedBook> {
        self.received_bodies("POST", "/ebook/api/v1/book")
            .await
            .into_iter()
            .map(|book| {
                let is_monitored = book["ebookMonitored"]
                    .as_bool()
                    .unwrap_or(book["monitored"] == true);
                AddedBook {
                    is_monitored,
                    is_searched_for: is_monitored && book["addOptions"]["searchForNewBook"] == true,
                }
            })
            .collect()
    }

    /// Answers `PUT /book/{id}` as Chaptarr does when it saves a Book, such as one it monitors now.
    pub async fn accept_book_updates(&self) {
        Mock::given(method("PUT"))
            .and(wiremock::matchers::path_regex(r"^/ebook/api/v1/book/\d+$"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(202).set_body_json(json!({ "monitored": true })))
            .mount(&self.server)
            .await;
    }

    /// Answers `POST /book` as Chaptarr does while its metadata server prepares the Book's author:
    /// 202, without the Book.
    pub async fn prepare_new_authors(&self) {
        Mock::given(method("POST"))
            .and(path("/ebook/api/v1/book"))
            .and(header("x-api-key", self.api_key))
            .respond_with(ResponseTemplate::new(202).set_body_json(json!({
                "pendingId": 12,
                "message": "Chaptarr is preparing this author. It will be added automatically.",
            })))
            .mount(&self.server)
            .await;
    }

    /// Returns the Source Configuration of a Source of this app, with its API key, its `HD-1080p`
    /// profile, and Chaptarr's `Ebook Default` metadata profile.
    pub fn configuration(&self) -> Value {
        let mut configuration = json!({
            "type": self.app,
            "url": self.url(),
            "api_key": self.api_key,
            "quality_profile": { "id": 4, "name": "HD-1080p" },
            "root_folder_path": ROOT_FOLDER,
            "local_root_folder_path": null,
        });
        if self.app == ServarrAppKind::Chaptarr {
            configuration["metadata_profile"] = json!({ "id": 2, "name": "Ebook Default" });
        }
        configuration
    }

    /// Returns the same Source Configuration as `configuration`, as `domain::sources` takes it,
    /// without its API key.
    pub fn source_configuration(&self) -> ServarrConfiguration {
        self.source_configuration_with(CommonServarrConfiguration {
            url: self.url().parse().unwrap(),
            quality_profile: QualityProfile {
                id: 4,
                name: "HD-1080p".to_owned(),
            },
            root_folder_path: ROOT_FOLDER.to_owned(),
            local_root_folder_path: None,
        })
    }

    /// Returns the same Source Configuration, with the app's root folder at this path on the
    /// server, as a Radarr in Docker has.
    pub async fn source_configuration_in(&self, local_root_folder: &str) -> ServarrConfiguration {
        self.source_configuration_with(CommonServarrConfiguration {
            local_root_folder_path: Some(AbsoluteFolder::parse(local_root_folder).await.unwrap()),
            ..self.source_configuration().common().clone()
        })
    }

    /// Returns the Source Configuration of a Source of this app with what every app's has.
    pub fn source_configuration_with(
        &self,
        common: CommonServarrConfiguration,
    ) -> ServarrConfiguration {
        configuration_of(self.app, common)
    }
}

/// A Book that a fake Chaptarr was asked to add, as Chaptarr saves it.
#[derive(Debug, PartialEq, Eq)]
pub struct AddedBook {
    pub is_monitored: bool,
    pub is_searched_for: bool,
}

/// Returns the Source Configuration of a Source of the app with what every app's has, and
/// Chaptarr's `Ebook Default` metadata profile.
pub fn configuration_of(
    app: ServarrAppKind,
    common: CommonServarrConfiguration,
) -> ServarrConfiguration {
    match app {
        ServarrAppKind::Radarr => ServarrConfiguration::Radarr(common),
        ServarrAppKind::Sonarr => ServarrConfiguration::Sonarr(common),
        ServarrAppKind::Sportarr => ServarrConfiguration::Sportarr(common),
        ServarrAppKind::Chaptarr => ServarrConfiguration::Chaptarr {
            common,
            metadata_profile: MetadataProfile {
                id: 2,
                name: "Ebook Default".to_owned(),
            },
        },
    }
}

/// Returns the path of the app's API, such as `/api/v3`.
fn api_path(app: ServarrAppKind) -> &'static str {
    match app {
        ServarrAppKind::Radarr | ServarrAppKind::Sonarr => "/api/v3",
        ServarrAppKind::Sportarr => "/api",
        ServarrAppKind::Chaptarr => "/ebook/api/v1",
    }
}

/// Returns the values of a query parameter that a request has, such as each `bookId`.
fn query_values(request: &Request, name: &str) -> Vec<String> {
    request
        .url
        .query_pairs()
        .filter(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .collect()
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

/// Returns a Movie of a Radarr library with this Radarr ID, which has no file.
pub fn movie_without_file(id: i32) -> Value {
    json!({ "id": id, "hasFile": false })
}

/// Returns an entry of Radarr's download queue, which downloads the Movie of this Radarr ID, in
/// this status, such as `downloading` or `warning`, with this many bytes left of 1000.
pub fn queue_entry(movie_id: i32, status: &str, size_left: u32) -> Value {
    json!({ "movieId": movie_id, "status": status, "size": 1000, "sizeleft": size_left })
}

/// Returns an entry of Sonarr's download queue, which downloads the episode of this Sonarr ID, in
/// this status, such as `downloading` or `warning`, with this many bytes left of 1000.
pub fn episode_queue_entry(episode_id: i32, status: &str, size_left: u32) -> Value {
    json!({
        "seriesId": 1,
        "episodeId": episode_id,
        "seasonNumber": 1,
        "status": status,
        "trackedDownloadStatus": "ok",
        "size": 1000,
        "sizeleft": size_left,
    })
}

/// Returns an entry of Chaptarr's download queue, which downloads the Book of this Chaptarr ID, in
/// this status, such as `downloading` or `warning`, with this many bytes left of 1000.
pub fn book_queue_entry(book_id: i32, status: &str, size_left: u32) -> Value {
    json!({
        "authorId": 1,
        "bookId": book_id,
        "status": status,
        "trackedDownloadStatus": "ok",
        "size": 1000,
        "sizeleft": size_left,
    })
}

/// Returns an author of a Chaptarr library with this Chaptarr ID, whose ebooks Chaptarr downloads
/// under `ROOT_FOLDER`, on the `HD-1080p` profile that the Sources of a fake app use, with this many
/// ebook files.
pub fn author(id: i32, name: &str, file_count: u32) -> Value {
    json!({
        "id": id,
        "authorName": name,
        "foreignAuthorId": "109321",
        "qualityProfileId": 4,
        "ebookQualityProfileId": 4,
        "metadataProfileId": 2,
        "rootFolderPath": ROOT_FOLDER,
        "ebookRootFolderPath": ROOT_FOLDER,
        "path": format!("{ROOT_FOLDER}/{name}"),
        "monitored": true,
        "statistics": { "bookFileCount": file_count, "bookCount": 2537 },
    })
}

/// Returns a Book of a Chaptarr library with this Chaptarr ID, by the author with this Chaptarr ID,
/// which Chaptarr names by this Hardcover ID, or by none.
pub fn book(id: i32, author_id: i32, title: &str, hardcover_id: Option<i32>) -> Value {
    json!({
        "id": id,
        "authorId": author_id,
        "title": title,
        "foreignBookId": hardcover_id.map_or_else(String::new, |id| id.to_string()),
        "monitored": true,
        "mediaType": "ebook",
    })
}

/// Returns a file of the Book with this Chaptarr ID, by the author with this Chaptarr ID, at `file`
/// under `ROOT_FOLDER`.
pub fn book_file(book_id: i32, author_id: i32, file: &str) -> Value {
    json!({
        "id": book_id * 10,
        "authorId": author_id,
        "bookId": book_id,
        "path": format!("{ROOT_FOLDER}/{file}"),
        "size": 685_745,
        "mediaType": "ebook",
    })
}

/// Returns a Book as Chaptarr's lookup finds it, by its author, with the copy of the Book that
/// Chaptarr has, with this ID, when given one, and whether that copy has files.
pub fn looked_up_book(
    title: &str,
    hardcover_id: i32,
    book_id: Option<i32>,
    has_files: bool,
) -> Value {
    let mut book = json!({
        "title": title,
        "foreignBookId": hardcover_id.to_string(),
        "authorId": 0,
        "monitored": false,
        "ebookMonitored": false,
        "audiobookMonitored": false,
        "mediaType": "ebook",
        "editions": [],
        "author": {
            "authorName": "Mary Wollstonecraft Shelley",
            "foreignAuthorId": "159937",
            "monitored": false,
        },
        "addOptions": { "addType": "automatic", "searchForNewBook": false },
        "hasFiles": has_files,
    });
    if let Some(book_id) = book_id {
        book["id"] = json!(book_id);
    }
    book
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

/// Returns an episode of a Sonarr series, which Sonarr monitors, aired in 2017, downloaded to
/// `file` under `ROOT_FOLDER`, or not downloaded without one. Its Sonarr ID is `episode_id`'s.
pub fn episode(season: i32, number: i32, title: &str, file: Option<&str>) -> Value {
    let episode_file = file.map(|file| json!({"path": format!("{ROOT_FOLDER}/{file}")}));
    json!({
        "id": episode_id(season, number),
        "seasonNumber": season,
        "episodeNumber": number,
        "title": title,
        "airDate": "2017-03-07",
        "airDateUtc": "2017-03-08T01:00:00Z",
        "monitored": true,
        "hasFile": file.is_some(),
        "episodeFile": episode_file,
    })
}

/// Returns the Sonarr ID of the episode with this number in this season, which `episode` gives it.
pub const fn episode_id(season: i32, number: i32) -> i32 {
    season * 100 + number
}

/// Returns a league of a Sportarr library with this Sportarr ID and sportarr.net ID, of this sport,
/// in another root folder and on another profile than the Sources of a fake app use.
pub fn league(id: i32, sportarr_id: &str, sport: &str) -> Value {
    json!({
        "id": id,
        "externalId": sportarr_id,
        "name": "ICF",
        "sport": sport,
        "monitored": true,
        "rootFolderId": 9,
        "qualityProfileId": 1,
    })
}

/// Returns a Sports Event of a Sportarr library with this sportarr.net ID, which Sportarr monitors,
/// without Parts, on the `HD-1080p` profile that the Sources of a fake app use, with these files,
/// such as `event_file`'s.
pub fn sports_event(sportarr_id: &str, title: &str, files: &[Value]) -> Value {
    json!({
        "id": 1,
        "externalId": sportarr_id,
        "title": title,
        "eventDate": "2024-11-09T00:00:00Z",
        "qualityProfileId": 4,
        "monitored": true,
        "hasFile": !files.is_empty(),
        "files": files,
        "partStatuses": null,
    })
}

/// Returns a fighting event of a Sportarr library, as `sports_event` does, with the four Parts of a
/// numbered event, which Sportarr monitors when it monitors the event. Sportarr has it once it has
/// the first three.
pub fn fighting_event(sportarr_id: &str, title: &str, monitored: bool, files: &[Value]) -> Value {
    let has_part_file = |number: i32| {
        files
            .iter()
            .any(|file| file["partNumber"] == number && file["isParked"] == false)
    };
    let part_statuses: Vec<Value> = ["Early Prelims", "Prelims", "Main Card", "Post Show"]
        .into_iter()
        .zip(1..)
        .map(|(name, number)| {
            json!({
                "partName": name,
                "partNumber": number,
                "monitored": monitored,
                "downloaded": files.iter().any(|file| file["partNumber"] == number),
            })
        })
        .collect();

    let mut event = sports_event(sportarr_id, title, files);
    event["monitored"] = json!(monitored);
    event["hasFile"] = json!((1..=3).all(has_part_file));
    event["partStatuses"] = json!(part_statuses);
    event
}

/// Returns an entry of Sportarr's download queue, which downloads this Part of the event of this
/// Sportarr ID, or the whole event without one, in the status with this number, such as 1 while it
/// downloads, with this much done, from 0 to 100.
pub fn event_queue_entry(event_id: i32, status: i32, progress: f64, part: Option<&str>) -> Value {
    json!({ "eventId": event_id, "status": status, "progress": progress, "part": part })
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
