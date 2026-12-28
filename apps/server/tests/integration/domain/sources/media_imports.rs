//! Media Imports, through `domain::sources::media_imports`: what an import brings in from a
//! folder, from Radarr, from Sonarr, from Sportarr and from Chaptarr, with the tracks of its videos
//! and the Parts its files hold, what it skips, what it removes, and when another import can be
//! queued.

use std::{
    fs::{self, File},
    os::unix::fs::PermissionsExt as _,
    path::Path,
    time::{Duration, SystemTime},
};

use futures_util::StreamExt as _;
use serde_json::{Value, json};
use sqlx::PgPool;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use watch_club::{
    AppContext,
    changes::Change,
    db::Pool,
    domain::{
        contents::{ContentId, ContentType, MediaId, MediaType, metadata::MetadataProviders},
        library::{
            media_files::{self, ImportScope, MediaFileId, TextTrackCorrection, WholeReads},
            tracks::TrackId,
        },
        sources::{
            self, SourceId,
            media_imports::{self, QueueImportError},
            servarr::{ServarrApp, ServarrItemId},
        },
    },
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;
use wiremock::{
    Mock, Request, ResponseTemplate,
    matchers::{body_string_contains, method, path},
};

use crate::support::{
    self, FakeHardcover, FakeServarr, FakeSportarr, FakeTmdb, fake_hardcover, fake_servarr,
    fake_sportarr, fake_tmdb, videos,
};

/// A folder on the server, which a Source brings in.
struct SourceFolder(TempDir);

impl SourceFolder {
    fn new() -> Self {
        Self(TempDir::new().unwrap())
    }

    /// Returns the folder's path on the server.
    fn path(&self) -> &str {
        self.0.path().to_str().unwrap()
    }

    /// Writes a file with this text in it, which gives it its size, and the folders above it.
    fn write(&self, path: &str, text: &str) {
        let file = self.0.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// Writes an SRT subtitle file with this number of lines, and the folders above it.
    fn write_subtitles(&self, path: &str, lines: u32) {
        self.write(path, &videos::subtitles(lines));
    }

    /// Copies a video there, made with ffmpeg, and makes the folders above it.
    fn write_video(&self, path: &str, video: &Path) {
        let file = self.0.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::copy(video, file).unwrap();
    }

    /// Copies a video there that last changed an hour ago, as one that isn't being copied any more.
    fn write_old_video(&self, path: &str, video: &Path) {
        let an_hour_ago = SystemTime::now() - Duration::from_hours(1);
        self.write_video_dated(path, video, an_hour_ago);
    }

    /// Copies a video there that says it last changed then.
    fn write_video_dated(&self, path: &str, video: &Path, modified_at: SystemTime) {
        self.write_video(path, video);
        let file = File::options()
            .write(true)
            .open(self.0.path().join(path))
            .unwrap();
        file.set_modified(modified_at).unwrap();
    }

    /// Deletes a file, as someone who moved a Movie away does.
    fn delete(&self, path: &str) {
        fs::remove_file(self.0.path().join(path)).unwrap();
    }

    /// Deletes the folder itself, as an unmounted disk leaves it.
    fn unmount(&self) {
        fs::remove_dir_all(self.0.path()).unwrap();
    }
}

/// Returns the name of a video of the Movie of `fixtures/tmdb`, Adélie, whose name gives its TMDB
/// ID, such as `Adélie (2003) {tmdb-9000001}.mkv`.
fn adelie(file_name: &str) -> String {
    format!("{file_name} {{tmdb-{}}}.mkv", fake_tmdb::MOVIE_ID)
}

/// Creates a Filesystem Source of the Movies in the folder, and returns its ID.
async fn create_folder_source(db: &Pool, folder: &SourceFolder) -> SourceId {
    create_folder_source_of(db, folder, MediaType::Movie).await
}

/// Creates a Filesystem Source of the folder, whose files have the Media Type, and returns its ID.
async fn create_folder_source_of(
    db: &Pool,
    folder: &SourceFolder,
    media_type: MediaType,
) -> SourceId {
    let path = AbsoluteFolder::parse(folder.path()).await.unwrap();
    sources::filesystem::create(&support::app_context(db).await, media_type, path)
        .await
        .unwrap()
        .id()
}

/// Creates a Source of the app, which downloads to the folder, and returns its ID.
async fn create_servarr_source(db: &Pool, app: &FakeServarr, folder: &SourceFolder) -> SourceId {
    let configuration = app.source_configuration_in(folder.path()).await;
    sources::servarr::create(
        &support::app_context(db).await,
        configuration,
        &app.api_key(),
    )
    .await
    .unwrap()
    .id()
}

/// Runs an import of the Source's files in the scope, which finds Content at these Metadata
/// Providers, such as a fake TMDB's.
async fn import(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    source_id: SourceId,
    scope: ImportScope,
) -> anyhow::Result<()> {
    media_imports::run(
        &support::app_context_with(db, metadata_providers.clone()).await,
        source_id,
        scope,
    )
    .await
}

/// Brings in the files that the Source's app has for the Content of these app IDs, as the refresh
/// of Content Requests does.
async fn import_downloaded_files(
    db: &Pool,
    metadata_providers: &MetadataProviders,
    source_id: SourceId,
    item_ids: &[i32],
) -> anyhow::Result<()> {
    let servarr_app = ServarrApp::connect(
        db,
        &support::encryption_key(),
        &support::http_client(),
        source_id,
    )
    .await?;
    let item_ids: Vec<ServarrItemId> = item_ids.iter().copied().map(ServarrItemId::new).collect();
    let downloads = servarr_app.check_downloads(&item_ids).await?;
    media_imports::import_downloaded_files(
        &support::app_context_with(db, metadata_providers.clone()).await,
        &servarr_app,
        downloads.candidates,
    )
    .await
}

/// Saves a Content Request for the Content, with a Source Request to the Source, whose app names
/// the Content by this ID.
async fn request_from(db: &Pool, content_id: ContentId, source_id: SourceId, item_id: i32) {
    sqlx::query!(
        r#"
        WITH request AS (
            INSERT INTO content_requests (content_id) VALUES ($1)
            ON CONFLICT (content_id) DO NOTHING
        )
        INSERT INTO source_requests (content_id, source_id, item_id) VALUES ($1, $2, $3)
        "#,
        content_id as ContentId,
        source_id as SourceId,
        item_id,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Returns the Source's Media Files by path, with whether each holds a Part, in path order.
async fn media_files(db: &Pool, source_id: SourceId) -> Vec<(String, bool)> {
    sqlx::query!(
        r#"
        SELECT f.path,
            EXISTS (SELECT FROM media_file_parts p WHERE p.media_file_id = f.id) AS "matched!"
        FROM media_files f
        WHERE f.source_id = $1
        ORDER BY f.path
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.path, row.matched))
    .collect()
}

/// Returns the TV Show Episodes whose Parts the Source's Media Files hold: the file's path, and the
/// season, number and Part, in path and watching order.
async fn episode_parts(db: &Pool, source_id: SourceId) -> Vec<(String, i32, i32, i32)> {
    sqlx::query!(
        r#"
        SELECT f.path, m.group_number AS "season!", m.number_in_group AS "episode!",
            p.number AS part
        FROM media_files f
        JOIN media_file_parts fp ON fp.media_file_id = f.id
        JOIN media_parts p ON p.id = fp.media_part_id
        JOIN media m ON m.id = p.media_id
        WHERE f.source_id = $1
        ORDER BY f.path, m.group_number, m.number_in_group, p.number
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.path, row.season, row.episode, row.part))
    .collect()
}

/// Returns the Parts of Sports Events that the Source's Media Files hold: the file's path, the
/// sportarr.net ID of the Sports Event, and the Part's number and name, in path order.
async fn sports_event_parts(
    db: &Pool,
    source_id: SourceId,
) -> Vec<(String, String, i32, Option<String>)> {
    sqlx::query!(
        r#"
        SELECT f.path, c.main_external_id AS sportarr_id, p.number, p.name
        FROM media_files f
        JOIN media_file_parts fp ON fp.media_file_id = f.id
        JOIN media_parts p ON p.id = fp.media_part_id
        JOIN media m ON m.id = p.media_id
        JOIN contents c ON c.id = m.content_id
        WHERE f.source_id = $1
        ORDER BY f.path
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.path, row.sportarr_id, row.number, row.name))
    .collect()
}

/// Starts a sportarr.net that knows the Sports Events with these IDs, each as its fixture, Toro
/// Ávila vs Edgar Lindholm, with its own ID.
async fn sportarr_net_with_events(sportarr_ids: &[&str]) -> FakeSportarr {
    let sportarr_net = FakeSportarr::start().await;
    for sportarr_id in sportarr_ids {
        let mut event: Value = fake_sportarr::fixture("event");
        event["data"][0]["idEvent"] = json!(sportarr_id);
        sportarr_net
            .answer(&format!("/lookup/event/{sportarr_id}"), event)
            .await;
    }
    sportarr_net
}

/// Starts a Hardcover whose search finds Nora Whitlock's Sandglass, ID 1, and Sandglass Rising, ID
/// 2, whatever it looks for, and whose Books are all its fixture, Balthazar the Baker.
async fn hardcover_with_sandglass() -> FakeHardcover {
    let book = |id: &str, title: &str| {
        json!({"document": {
            "id": id,
            "title": title,
            "contributions": [{"contribution": "Author", "author": {"id": 1, "name": "Nora Whitlock"}}],
        }})
    };
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer(
            "SearchBooks",
            json!({"data": {"search": {"results": {
                "found": 2,
                "hits": [book("1", "Sandglass"), book("2", "Sandglass Rising")],
            }}}}),
        )
        .await;
    hardcover
        .answer("Book", fake_hardcover::fixture("book"))
        .await;
    hardcover
}

/// Returns the Ebooks whose Parts the Source's Media Files hold: the file's path, the Hardcover ID
/// of the Book, the Media Type and the Part's number, in path order.
async fn ebook_parts(db: &Pool, source_id: SourceId) -> Vec<(String, String, MediaType, i32)> {
    sqlx::query!(
        r#"
        SELECT f.path, c.main_external_id AS hardcover_id, m.media_type, p.number
        FROM media_files f
        JOIN media_file_parts fp ON fp.media_file_id = f.id
        JOIN media_parts p ON p.id = fp.media_part_id
        JOIN media m ON m.id = p.media_id
        JOIN contents c ON c.id = m.content_id
        WHERE f.source_id = $1
        ORDER BY f.path
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.path, row.hardcover_id, row.media_type, row.number))
    .collect()
}

/// Returns the format, duration in seconds and bit rate the Source's Media File at this path was
/// saved with.
async fn saved_file_contents(
    db: &Pool,
    source_id: SourceId,
    path: &str,
) -> (String, Option<f64>, Option<i64>) {
    let row = sqlx::query!(
        r#"
        SELECT format, extract(epoch FROM duration)::float8 AS seconds, bit_rate
        FROM media_files
        WHERE source_id = $1 AND path = $2
        "#,
        source_id as SourceId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap();
    (row.format, row.seconds, row.bit_rate)
}

/// Returns the paths of the Source's Subtitle Files, in path order.
async fn subtitle_files(db: &Pool, source_id: SourceId) -> Vec<String> {
    sqlx::query_scalar!(
        r#"
        SELECT s.path
        FROM subtitle_files s
        JOIN media_files f ON f.id = s.media_file_id
        WHERE f.source_id = $1
        ORDER BY s.path
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
}

/// Returns the size the Source's Media File at this path was saved with.
async fn saved_size(db: &Pool, source_id: SourceId, path: &str) -> i64 {
    sqlx::query_scalar!(
        "SELECT size FROM media_files WHERE source_id = $1 AND path = $2",
        source_id as SourceId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// What the last import read of a video.
struct SavedVideo {
    format: String,
    seconds: f64,
    bit_rate: i64,
}

/// Returns what the import read of the Source's Media File at this path.
async fn saved_video(db: &Pool, source_id: SourceId, path: &str) -> SavedVideo {
    let row = sqlx::query!(
        r#"
        SELECT format, extract(epoch FROM duration)::float8 AS "seconds!", bit_rate AS "bit_rate!"
        FROM media_files
        WHERE source_id = $1 AND path = $2
        "#,
        source_id as SourceId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap();

    SavedVideo {
        format: row.format,
        seconds: row.seconds,
        bit_rate: row.bit_rate,
    }
}

/// Returns when each Keyframe of the Source's Media File at this path shows, in seconds, and the
/// bytes it holds.
async fn keyframes(db: &Pool, source_id: SourceId, path: &str) -> Vec<(f64, i64)> {
    let row = sqlx::query!(
        r#"
        SELECT keyframe_times AS "times!", keyframe_bytes AS "bytes!"
        FROM media_files
        WHERE source_id = $1 AND path = $2
        "#,
        source_id as SourceId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap();

    row.times.into_iter().zip(row.bytes).collect()
}

/// Returns the codec, width and height of the Video Tracks of the Source's Media Files.
async fn video_tracks(db: &Pool, source_id: SourceId) -> Vec<(String, i32, i32)> {
    sqlx::query!(
        r#"
        SELECT t.codec, t.width, t.height
        FROM video_tracks t
        JOIN media_files f ON f.id = t.media_file_id
        WHERE f.source_id = $1
        ORDER BY f.path, t.stream_index
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.codec, row.width, row.height))
    .collect()
}

/// Returns the language and title of the Audio Tracks of the Source's Media Files.
async fn audio_tracks(db: &Pool, source_id: SourceId) -> Vec<(Option<String>, Option<String>)> {
    sqlx::query!(
        r#"
        SELECT t.language, t.title
        FROM audio_tracks t
        JOIN media_files f ON f.id = t.media_file_id
        WHERE f.source_id = $1
        ORDER BY f.path, t.stream_index
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.language, row.title))
    .collect()
}

/// A Text Track as an import saved it: the path of the Subtitle File it's in, or none in the
/// video, its language, and whether it's forced and SDH.
type SavedTextTrack = (Option<String>, Option<String>, bool, bool);

/// Returns the Text Tracks of the Source's Media Files, those in the videos first.
async fn text_tracks(db: &Pool, source_id: SourceId) -> Vec<SavedTextTrack> {
    sqlx::query!(
        r#"
        SELECT s.path AS "subtitle_file?", t.language, t.is_forced, t.is_sdh
        FROM text_tracks t
        JOIN media_files f ON f.id = t.media_file_id
        LEFT JOIN subtitle_files s ON s.id = t.subtitle_file_id
        WHERE f.source_id = $1
        ORDER BY f.path, s.path NULLS FIRST, t.stream_index
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.subtitle_file, row.language, row.is_forced, row.is_sdh))
    .collect()
}

/// Returns a Text Track as an import saves it, in the Subtitle File at the path, or in the video.
fn text_track(
    subtitle_file: Option<&str>,
    language: &str,
    is_forced: bool,
    is_sdh: bool,
) -> SavedTextTrack {
    (
        subtitle_file.map(str::to_owned),
        Some(language.to_owned()),
        is_forced,
        is_sdh,
    )
}

/// Deletes the Video and Text Tracks of the Source's Media Files, so that the next import shows
/// which videos and Subtitle Files it read again.
async fn delete_tracks(db: &Pool, source_id: SourceId) {
    sqlx::query!(
        r#"
        DELETE FROM video_tracks t
        USING media_files f
        WHERE f.id = t.media_file_id AND f.source_id = $1
        "#,
        source_id as SourceId,
    )
    .execute(db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        DELETE FROM text_tracks t
        USING media_files f
        WHERE f.id = t.media_file_id AND f.source_id = $1
        "#,
        source_id as SourceId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Takes their Part away from the Source's Media Files, so that the next import shows which files
/// it matched again.
async fn unlink_parts(db: &Pool, source_id: SourceId) {
    sqlx::query!(
        r#"
        DELETE FROM media_file_parts p
        USING media_files f
        WHERE f.id = p.media_file_id AND f.source_id = $1
        "#,
        source_id as SourceId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Answers TMDB's search for a Movie by title with no result, as it does for a file whose name
/// names no Movie it knows.
async fn answer_empty_search(tmdb: &FakeTmdb) {
    tmdb.answer(
        "/search/movie",
        json!({"page": 1, "results": [], "total_pages": 1, "total_results": 0}),
    )
    .await;
}

#[database_test]
async fn imports_the_videos_of_a_folder_with_their_subtitle_files(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&format!("Adélie (2003)/{video}"), videos::short());
    folder.write_subtitles("Adélie (2003)/Adélie (2003) {tmdb-9000001}.en.srt", 1);
    // Not a Movie of its own
    folder.write("Adélie (2003)/Adélie (2003)-trailer.mkv", "a trailer");
    folder.write("Adélie (2003)/Extras/Making of.mkv", "an extra");
    folder.write(".hidden/Adélie (2003).mkv", "a hidden copy");
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [(format!("Adélie (2003)/{video}"), true)]
    );
    assert_eq!(
        subtitle_files(&db, source_id).await,
        ["Adélie (2003)/Adélie (2003) {tmdb-9000001}.en.srt"]
    );
}

#[database_test]
async fn imports_a_file_whose_movie_it_doesnt_find_as_unmatched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    answer_empty_search(&tmdb).await;
    let folder = SourceFolder::new();
    folder.write_video("Home video (2024).mkv", videos::short());
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Home video (2024).mkv".to_owned(), false)]
    );
}

#[database_test]
async fn leaves_out_a_file_whose_matching_failed_and_imports_the_others(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    // TMDB answers with an error for the Movie the first file names, and knows no other
    Mock::given(method("GET"))
        .and(path(format!("/movie/{}", fake_tmdb::MOVIE_ID)))
        .respond_with(ResponseTemplate::new(500))
        .mount(&tmdb.server)
        .await;
    answer_empty_search(&tmdb).await;
    let folder = SourceFolder::new();
    folder.write_video(&adelie("Adélie (2003)"), videos::short());
    folder.write_video("Home video (2024).mkv", videos::short());
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Home video (2024).mkv".to_owned(), false)]
    );
}

#[database_test]
async fn leaves_the_files_that_didnt_change_alone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // A file the import leaves alone keeps the Part this takes away
    unlink_parts(&db, source_id).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video, false)]);
}

#[database_test]
async fn saves_the_tracks_of_the_videos_it_reads(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    let saved = saved_video(&db, source_id, &video).await;
    assert_eq!(saved.format, "matroska,webm");
    assert!((saved.seconds - 1.0).abs() < 0.1, "{}", saved.seconds);
    assert!(saved.bit_rate > 0);
    assert_eq!(
        video_tracks(&db, source_id).await,
        [("mpeg4".to_owned(), 64, 48)]
    );
    assert_eq!(
        audio_tracks(&db, source_id).await,
        [(Some("fr-CA".to_owned()), Some("Français VFQ".to_owned()))]
    );
}

#[database_test]
async fn saves_the_keyframes_of_the_videos_it_reads(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    // The same video twice, in the two formats that index their Keyframes differently: a Matroska
    // file in its Cues, and an MP4 in its sample tables
    let matroska = adelie("Adélie (2003)");
    let mp4 = format!("Adélie (2003) {{tmdb-{}}}.mp4", fake_tmdb::MOVIE_ID);
    folder.write_video(&matroska, videos::long_mkv());
    folder.write_video(&mp4, videos::long_mp4());
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    let from_the_cues = keyframes(&db, source_id, &matroska).await;
    let from_the_sample_tables = keyframes(&db, source_id, &mp4).await;
    // A video of 30 seconds holds a Keyframe every 1.2 seconds
    assert!(from_the_cues.len() > 20, "{}", from_the_cues.len());
    assert_eq!(from_the_cues.len(), from_the_sample_tables.len());
    let times: Vec<f64> = from_the_cues.iter().map(|(time, _)| *time).collect();
    assert!(
        times.windows(2).all(|pair| pair[1] > pair[0]),
        "the Keyframes come in order: {times:?}"
    );
    for ((cue_time, _), (sample_time, _)) in from_the_cues.iter().zip(&from_the_sample_tables) {
        let difference = (cue_time - sample_time).abs();
        assert!(difference < 0.001, "{cue_time} against {sample_time}");
    }
    // Each Keyframe holds the bytes of the video it starts, which are a part of the file
    let bytes: i64 = from_the_cues.iter().map(|(_, bytes)| bytes).sum();
    let file_size = i64::try_from(fs::metadata(videos::long_mkv()).unwrap().len()).unwrap();
    assert!(bytes > 0 && bytes <= file_size, "{bytes} of {file_size}");
}

#[database_test]
async fn reads_the_videos_without_an_index_whole(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    answer_empty_search(&tmdb).await;
    let folder = SourceFolder::new();
    for video in videos::without_index() {
        let name = video.file_name().unwrap().to_str().unwrap();
        folder.write_old_video(name, video);
    }
    folder.write_old_video("zeroed-end.mkv", videos::zeroed_end_mkv());
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    let paths: Vec<String> = media_files(&db, source_id)
        .await
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        paths,
        [
            "fragmented.mp4",
            "recorded.mkv",
            "unfinished.mkv",
            "without-idx1.avi",
            "zeroed-end.mkv"
        ]
    );
    for path in &paths[..4] {
        let seconds = saved_video(&db, source_id, path).await.seconds;
        assert!((seconds - 30.0).abs() < 0.2, "{path}: {seconds}");
        // One every 1.2 seconds
        let keyframes = keyframes(&db, source_id, path).await;
        assert_eq!(keyframes.len(), 25, "{path}");
    }
    // It states 510 seconds, of which it lost about a tenth
    let zeroed_end = saved_video(&db, source_id, "zeroed-end.mkv").await;
    assert!(
        (440.0..480.0).contains(&zeroed_end.seconds),
        "{}",
        zeroed_end.seconds
    );
}

#[database_test]
async fn saves_every_other_file_before_it_reads_one_whole(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    answer_empty_search(&tmdb).await;
    let folder = SourceFolder::new();
    // The first by path
    let unindexed = "a.mp4";
    folder.write_old_video(unindexed, videos::fragmented_mp4());
    // More than a batch
    for number in 0..21 {
        folder.write_video(&format!("b{number}.mkv"), videos::short());
    }
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await.len(), 22);
    let mut ids = Vec::new();
    for (path, _) in media_files(&db, source_id).await {
        ids.push((media_file_id(&db, source_id, &path).await, path));
    }
    // An ID's order is when its file was imported
    let (_, last_path) = ids.iter().max().unwrap();
    assert_eq!(last_path, unindexed);
}

#[database_test]
async fn waits_for_a_file_to_settle_before_it_reads_it_whole(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    answer_empty_search(&tmdb).await;
    let folder = SourceFolder::new();
    let video = videos::fragmented_mp4();
    let hour = Duration::from_hours(1);
    folder.write_video_dated("copying.mp4", video, SystemTime::now());
    folder.write_video_dated("future.mp4", video, SystemTime::now() + hour);
    let source_id = create_folder_source(&db, &folder).await;
    let metadata_providers = tmdb.metadata_providers();
    let import = || {
        import(
            &db,
            &metadata_providers,
            source_id,
            ImportScope::NewAndChanged,
        )
    };

    import().await.unwrap();
    let while_copying = media_files(&db, source_id).await;
    folder.write_video_dated("copying.mp4", video, SystemTime::now() - hour);
    import().await.unwrap();

    assert_eq!(while_copying.len(), 1);
    assert_eq!(while_copying[0].0, "future.mp4");
    assert_eq!(media_files(&db, source_id).await.len(), 2);
}

#[database_test]
async fn leaves_a_file_that_changes_before_it_is_read_whole_to_the_next_import(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    let folder = SourceFolder::new();
    folder.write_old_video("a.mp4", videos::fragmented_mp4());
    folder.write_video("b.mkv", videos::short());
    // The import looks for b's Movie once it has checked a, and before it reads any file whole
    let changed_file = folder.0.path().join("a.mp4");
    Mock::given(path("/search/movie"))
        .respond_with(move |_: &Request| {
            let two_hours_ago = SystemTime::now() - Duration::from_hours(2);
            let file = File::options().write(true).open(&changed_file).unwrap();
            file.set_modified(two_hours_ago).unwrap();
            ResponseTemplate::new(200).set_body_json(
                json!({"page": 1, "results": [], "total_pages": 1, "total_results": 0}),
            )
        })
        .up_to_n_times(1)
        .mount(&tmdb.server)
        .await;
    answer_empty_search(&tmdb).await;
    let source_id = create_folder_source(&db, &folder).await;
    let metadata_providers = tmdb.metadata_providers();
    let import = || {
        import(
            &db,
            &metadata_providers,
            source_id,
            ImportScope::NewAndChanged,
        )
    };

    import().await.unwrap();
    let after_the_change = media_files(&db, source_id).await;
    import().await.unwrap();

    assert_eq!(after_the_change.len(), 1);
    assert_eq!(after_the_change[0].0, "b.mkv");
    assert_eq!(media_files(&db, source_id).await.len(), 2);
}

#[database_test]
async fn finishes_without_whole_reads_when_the_server_stops(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    answer_empty_search(&tmdb).await;
    let folder = SourceFolder::new();
    folder.write_old_video("a.mp4", videos::fragmented_mp4());
    let source_id = create_folder_source(&db, &folder).await;
    let shutdown = CancellationToken::new();
    let context = AppContext {
        whole_reads: WholeReads::new(shutdown.clone()),
        ..support::app_context_with(&db, tmdb.metadata_providers()).await
    };
    media_imports::queue(&context, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    shutdown.cancel();

    media_imports::run(&context, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, []);
    assert!(!is_importing(&db, source_id).await);
}

#[database_test]
async fn saves_the_text_tracks_of_the_videos_it_reads(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    folder.write_video(&adelie("Adélie (2003)"), videos::with_subtitles());
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        text_tracks(&db, source_id).await,
        [
            // Titled "English SDH"
            text_track(None, "en", false, true),
            // Flagged forced without a line count: forced in the audio's language, French, and
            // full in another
            text_track(None, "fr", true, false),
            text_track(None, "en", false, false),
            // Flagged forced, with 1 line in 30 seconds
            text_track(None, "en", true, false),
        ]
    );
}

#[database_test]
async fn saves_the_text_tracks_of_the_subtitle_files_corrected_with_their_names(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    folder.write_video(&adelie("Adélie (2003)"), videos::short());
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.pt-BR.srt", 1);
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.sdh.srt", 1);
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        text_tracks(&db, source_id).await,
        [
            text_track(
                Some("Adélie (2003) {tmdb-9000001}.en.sdh.srt"),
                "en",
                false,
                true
            ),
            text_track(
                Some("Adélie (2003) {tmdb-9000001}.pt-BR.srt"),
                "pt-BR",
                false,
                false
            ),
        ]
    );
}

#[database_test]
async fn checks_a_subtitle_file_named_forced_against_its_lines_per_minute(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    // A video of 30 seconds, where 1 line is 2 a minute, and 10 lines 20
    folder.write_video(&adelie("Adélie (2003)"), videos::with_subtitles());
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.forced.srt", 1);
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.es.forced.srt", 10);
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // Read on its own, a Subtitle File takes its video's duration from its Media File
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.fr.forced.srt", 1);

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    let subtitle_file_tracks: Vec<SavedTextTrack> = text_tracks(&db, source_id)
        .await
        .into_iter()
        .filter(|(subtitle_file, ..)| subtitle_file.is_some())
        .collect();
    assert_eq!(
        subtitle_file_tracks,
        [
            text_track(
                Some("Adélie (2003) {tmdb-9000001}.en.forced.srt"),
                "en",
                true,
                false
            ),
            text_track(
                Some("Adélie (2003) {tmdb-9000001}.es.forced.srt"),
                "es",
                false,
                false
            ),
            text_track(
                Some("Adélie (2003) {tmdb-9000001}.fr.forced.srt"),
                "fr",
                true,
                false
            ),
        ]
    );
}

#[database_test]
async fn reads_only_the_subtitle_files_that_changed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    folder.write_video(&adelie("Adélie (2003)"), videos::with_subtitles());
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.srt", 1);
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.fr.srt", 1);
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // A video or Subtitle File read again would get back the tracks this takes away
    delete_tracks(&db, source_id).await;
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.fr.srt", 2);

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        text_tracks(&db, source_id).await,
        [text_track(
            Some("Adélie (2003) {tmdb-9000001}.fr.srt"),
            "fr",
            false,
            false
        )]
    );
}

#[database_test]
async fn leaves_out_the_subtitle_files_it_cant_read_until_it_can(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    folder.write("Adélie (2003) {tmdb-9000001}.en.srt", "not subtitles");
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.fr.srt", 1);
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    assert_eq!(media_files(&db, source_id).await, [(video, true)]);
    assert_eq!(
        subtitle_files(&db, source_id).await,
        ["Adélie (2003) {tmdb-9000001}.fr.srt"]
    );
    // The first file is mended, and the second breaks
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.srt", 1);
    folder.write(
        "Adélie (2003) {tmdb-9000001}.fr.srt",
        "a copy that broke halfway",
    );

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        text_tracks(&db, source_id).await,
        [text_track(
            Some("Adélie (2003) {tmdb-9000001}.en.srt"),
            "en",
            false,
            false
        )]
    );
}

#[database_test]
async fn skips_a_new_video_it_cant_read_and_imports_the_others(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    folder.write(&adelie("Adélie (2003) - broken copy"), "not a video");
    let source_id = create_folder_source(&db, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video, true)]);
}

#[database_test]
async fn reads_every_video_again_with_the_scope_all_but_matches_none(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.srt", 1);
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // A file matched again would get back the Part this takes away, and a file read again its
    // tracks
    unlink_parts(&db, source_id).await;
    delete_tracks(&db, source_id).await;

    import(&db, &tmdb.metadata_providers(), source_id, ImportScope::All)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video, false)]);
    assert_eq!(video_tracks(&db, source_id).await.len(), 1);
    assert_eq!(
        text_tracks(&db, source_id).await,
        [text_track(
            Some("Adélie (2003) {tmdb-9000001}.en.srt"),
            "en",
            false,
            false
        )]
    );
}

#[database_test]
async fn reads_a_changed_video_again_and_keeps_its_movie(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // A file matched again would get back the Part this takes away
    unlink_parts(&db, source_id).await;
    // Another release of the Movie, at the same path
    folder.write_video(&video, videos::long());

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video.clone(), false)]);
    assert_eq!(
        saved_size(&db, source_id, &video).await,
        i64::try_from(fs::metadata(videos::long()).unwrap().len()).unwrap()
    );
    let saved = saved_video(&db, source_id, &video).await;
    assert!((saved.seconds - 2.0).abs() < 0.1, "{}", saved.seconds);
}

#[database_test]
async fn keeps_the_parts_of_a_video_matched_by_hand_through_later_imports(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    let metadata_providers = tmdb.metadata_providers();
    import(
        &db,
        &metadata_providers,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    let brambles =
        support::create_content(&db, ContentType::Movie, "9000006", "Brambles", None).await;
    let brambles_media = support::media_ids(&db, brambles).await;
    match_by_hand(&db, source_id, &video, &brambles_media).await;

    // Another release at the same path, then every file again
    folder.write_video(&video, videos::long());
    import(
        &db,
        &metadata_providers,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    import(&db, &metadata_providers, source_id, ImportScope::All)
        .await
        .unwrap();

    assert_eq!(
        held_media(&db, source_id).await,
        [(video, brambles_media[0])]
    );
}

#[database_test]
async fn brings_back_a_removed_video_as_a_new_media_file_matched_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    let metadata_providers = tmdb.metadata_providers();
    import(
        &db,
        &metadata_providers,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    let removed_id = media_file_id(&db, source_id, &video).await;
    media_files::delete_media_file(&support::app_context(&db).await, removed_id)
        .await
        .unwrap();

    import(
        &db,
        &metadata_providers,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video.clone(), true)]);
    assert_ne!(media_file_id(&db, source_id, &video).await, removed_id);
}

/// The Track Corrections of the only Media File: the language of its Audio Track, then the language,
/// Forced and SDH of each Text Track, the video's first.
type SavedCorrections = (
    Option<String>,
    Vec<(Option<String>, Option<bool>, Option<bool>)>,
);

/// Returns the Track Corrections of the only Media File.
async fn corrections(db: &Pool) -> SavedCorrections {
    let audio = sqlx::query_scalar!("SELECT corrected_language FROM audio_tracks")
        .fetch_one(db)
        .await
        .unwrap();
    let text = sqlx::query!(
        r#"
        SELECT corrected_language, corrected_is_forced, corrected_is_sdh
        FROM text_tracks
        ORDER BY subtitle_file_id NULLS FIRST, stream_index
        "#
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| {
        (
            row.corrected_language,
            row.corrected_is_forced,
            row.corrected_is_sdh,
        )
    })
    .collect();
    (audio, text)
}

/// A Movie's video with an Audio Track and four Text Tracks, and a Subtitle File next to it, which
/// were imported, and whose tracks were then corrected by hand.
struct CorrectedVideo {
    folder: SourceFolder,
    source_id: SourceId,
    metadata_providers: MetadataProviders,
    video: String,
    subtitle_file: String,
}

impl CorrectedVideo {
    /// The corrections of the video's tracks: its Audio Track's, and its first Text Track's, which
    /// was detected as English and SDH
    fn of_video() -> SavedCorrections {
        let none = (None, None, None);
        let first = (Some("da".to_owned()), Some(true), Some(false));
        (
            Some("ko".to_owned()),
            vec![first, none.clone(), none.clone(), none],
        )
    }

    /// The correction of the Subtitle File's Text Track, which was detected as English
    fn of_subtitle_file() -> (Option<String>, Option<bool>, Option<bool>) {
        (None, None, Some(true))
    }

    /// Returns the corrections of every track.
    fn of_both() -> SavedCorrections {
        let (audio, mut text) = Self::of_video();
        text.push(Self::of_subtitle_file());
        (audio, text)
    }

    async fn create(db: &Pool) -> Self {
        let tmdb = FakeTmdb::start().await;
        tmdb.answer_fixtures().await;
        let folder = SourceFolder::new();
        let video = adelie("Adélie (2003)");
        folder.write_video(&video, videos::with_subtitles());
        let subtitle_file = "Adélie (2003) {tmdb-9000001}.en.srt".to_owned();
        folder.write_subtitles(&subtitle_file, 1);
        let source_id = create_folder_source(db, &folder).await;
        let corrected = Self {
            folder,
            source_id,
            metadata_providers: tmdb.metadata_providers(),
            video,
            subtitle_file,
        };
        corrected.import(db, ImportScope::NewAndChanged).await;

        let media_file_id = media_file_id(db, source_id, &corrected.video).await;
        let saved = media_files::get_video(db, media_file_id)
            .await
            .unwrap()
            .unwrap();
        media_files::correct_audio_track(db, media_file_id, saved.audio_tracks[0].id, Some("ko"))
            .await
            .unwrap();
        for (track, language, is_forced, is_sdh) in [
            (&saved.text_tracks[0], "da", true, false),
            (&saved.text_tracks[4], "en", false, true),
        ] {
            let correction = TextTrackCorrection {
                language: Some(language.to_owned()),
                is_forced,
                is_sdh,
            };
            media_files::correct_text_track(db, media_file_id, track.id, &correction)
                .await
                .unwrap();
        }
        assert_eq!(corrections(db).await, Self::of_both());
        corrected
    }

    async fn import(&self, db: &Pool, scope: ImportScope) {
        import(db, &self.metadata_providers, self.source_id, scope)
            .await
            .unwrap();
    }

    /// Returns the ID of the video's Audio Track, which another reading changes.
    async fn audio_track_id(&self, db: &Pool) -> TrackId {
        let media_file_id = media_file_id(db, self.source_id, &self.video).await;
        let saved = media_files::get_video(db, media_file_id).await.unwrap();
        saved.unwrap().audio_tracks[0].id
    }
}

#[database_test]
async fn keeps_the_corrections_of_the_same_files_when_it_reads_them_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let corrected = CorrectedVideo::create(&db).await;
    let first_id = corrected.audio_track_id(&db).await;

    // Other permissions only move the change time, for which the import reads the files again
    for path in [&corrected.video, &corrected.subtitle_file] {
        let file = corrected.folder.0.path().join(path);
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    corrected.import(&db, ImportScope::NewAndChanged).await;
    let second_id = corrected.audio_track_id(&db).await;

    assert_ne!(second_id, first_id);
    assert_eq!(corrections(&db).await, CorrectedVideo::of_both());

    corrected.import(&db, ImportScope::All).await;

    assert_ne!(corrected.audio_track_id(&db).await, second_id);
    assert_eq!(corrections(&db).await, CorrectedVideo::of_both());
}

#[database_test]
async fn drops_the_corrections_of_a_replaced_video_but_not_its_subtitle_files(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let corrected = CorrectedVideo::create(&db).await;

    // Another release at the same path, without subtitles
    corrected
        .folder
        .write_video(&corrected.video, videos::long());
    // All of them, so that it reads the Subtitle File again too
    corrected.import(&db, ImportScope::All).await;

    assert_eq!(
        corrections(&db).await,
        (None, vec![CorrectedVideo::of_subtitle_file()])
    );
}

#[database_test]
async fn drops_the_corrections_of_a_video_written_again_at_the_same_size(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let corrected = CorrectedVideo::create(&db).await;

    let file = File::options()
        .write(true)
        .open(corrected.folder.0.path().join(&corrected.video))
        .unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH).unwrap();
    corrected.import(&db, ImportScope::NewAndChanged).await;

    let none = (None, None, None);
    assert_eq!(
        corrections(&db).await,
        (
            None,
            vec![
                none.clone(),
                none.clone(),
                none.clone(),
                none,
                CorrectedVideo::of_subtitle_file()
            ]
        )
    );
}

#[database_test]
async fn drops_the_corrections_of_a_replaced_subtitle_file_but_not_its_video(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let corrected = CorrectedVideo::create(&db).await;

    corrected
        .folder
        .write_subtitles(&corrected.subtitle_file, 2);
    corrected.import(&db, ImportScope::All).await;

    let (audio, mut text) = CorrectedVideo::of_video();
    text.push((None, None, None));
    assert_eq!(corrections(&db).await, (audio, text));
}

#[database_test]
async fn drops_what_it_now_detects_from_the_corrections(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let corrected = CorrectedVideo::create(&db).await;
    // As if an older version of WatchClub had detected other details than the import does now, and
    // the corrections said what it now detects
    sqlx::query!(
        "UPDATE audio_tracks SET language = 'en', corrected_language = 'fr-CA' WHERE stream_index = 1"
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        UPDATE text_tracks
        SET language = NULL, is_sdh = false, corrected_language = 'en', corrected_is_sdh = true
        WHERE corrected_language IS NOT NULL
        "#
    )
    .execute(&db)
    .await
    .unwrap();
    // The same for the Subtitle File, which is in English and not SDH
    sqlx::query!(
        r#"
        UPDATE text_tracks
        SET language = NULL, is_sdh = true, corrected_language = 'en', corrected_is_forced = true,
            corrected_is_sdh = false
        WHERE subtitle_file_id IS NOT NULL
        "#
    )
    .execute(&db)
    .await
    .unwrap();

    corrected.import(&db, ImportScope::All).await;

    let none = (None, None, None);
    assert_eq!(
        corrections(&db).await,
        (
            None,
            vec![
                // Forced still isn't what the file says
                (None, Some(true), None),
                none.clone(),
                none.clone(),
                none,
                (None, Some(true), None),
            ]
        )
    );
}

#[database_test]
async fn keeps_a_correction_saved_while_it_reads_the_file_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let corrected = CorrectedVideo::create(&db).await;
    let mut correction = db.begin().await.unwrap();
    sqlx::query!("UPDATE audio_tracks SET corrected_language = 'da'")
        .execute(&mut correction)
        .await
        .unwrap();

    // The import waits for the correction before it replaces the track
    tokio::join!(corrected.import(&db, ImportScope::All), async {
        support::wait_for_a_blocked_query(&db).await;
        correction.commit().await.unwrap();
    });

    let (audio, _) = corrections(&db).await;
    assert_eq!(audio.as_deref(), Some("da"));
}

/// Returns the ID of the Source's Media File at the path.
async fn media_file_id(db: &Pool, source_id: SourceId, path: &str) -> MediaFileId {
    sqlx::query_scalar!(
        r#"SELECT id AS "id: MediaFileId" FROM media_files WHERE source_id = $1 AND path = $2"#,
        source_id as SourceId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Matches the Source's Media File at the path by hand to the Media, as the Media Browser does.
async fn match_by_hand(db: &Pool, source_id: SourceId, path: &str, media_ids: &[MediaId]) {
    let media_file_id = media_file_id(db, source_id, path).await;
    media_files::match_by_hand(
        &support::app_context(db).await,
        media_file_id,
        &media_ids.iter().copied().collect(),
    )
    .await
    .unwrap();
}

/// Returns the Media whose Parts the Source's Media Files hold, by path, in path order.
async fn held_media(db: &Pool, source_id: SourceId) -> Vec<(String, MediaId)> {
    sqlx::query!(
        r#"
        SELECT f.path, p.media_id
        FROM media_files f
        JOIN media_file_parts fp ON fp.media_file_id = f.id
        JOIN media_parts p ON p.id = fp.media_part_id
        WHERE f.source_id = $1
        ORDER BY f.path
        "#,
        source_id as SourceId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.path, row.media_id))
    .collect()
}

#[database_test]
async fn keeps_a_changed_video_it_cant_read_as_it_was(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    folder.write(&video, "a copy that broke halfway");

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video.clone(), true)]);
    assert_eq!(
        saved_size(&db, source_id, &video).await,
        i64::try_from(fs::metadata(videos::short()).unwrap().len()).unwrap()
    );
    assert_eq!(video_tracks(&db, source_id).await.len(), 1);
}

#[database_test]
async fn saves_the_subtitle_files_that_changed_without_matching_their_video_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.srt", 1);
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    unlink_parts(&db, source_id).await;
    // Bazarr downloaded another language and replaced the first one
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.fr.srt", 1);
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.srt", 2);

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        subtitle_files(&db, source_id).await,
        [
            "Adélie (2003) {tmdb-9000001}.en.srt",
            "Adélie (2003) {tmdb-9000001}.fr.srt",
        ]
    );
    // Its video wasn't matched again: it didn't change
    assert_eq!(media_files(&db, source_id).await, [(video, false)]);
}

#[database_test]
async fn removes_the_subtitle_files_that_are_gone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    folder.write_video(&adelie("Adélie (2003)"), videos::short());
    folder.write_subtitles("Adélie (2003) {tmdb-9000001}.en.srt", 1);
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    folder.delete("Adélie (2003) {tmdb-9000001}.en.srt");

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(subtitle_files(&db, source_id).await, Vec::<String>::new());
}

#[database_test]
async fn removes_the_media_files_that_are_gone_from_disk(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let kept = adelie("Adélie (2003)");
    let deleted = adelie("Adélie (2003) - other cut");
    folder.write_video(&kept, videos::short());
    folder.write_video(&deleted, videos::short());
    folder.write_subtitles("Adélie (2003) - other cut {tmdb-9000001}.en.srt", 1);
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    folder.delete(&deleted);

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(kept, true)]);
    assert_eq!(subtitle_files(&db, source_id).await, Vec::<String>::new());
}

#[database_test]
async fn tells_every_app_that_a_content_left_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    answer_empty_search(&tmdb).await;
    let folder = SourceFolder::new();
    let deleted = adelie("Ad\u{e9}lie (2003)");
    folder.write_video(&deleted, videos::short());
    // A file the Source still lists, so that the import looks for the ones gone from disk
    folder.write_video("Home video (2024).mkv", videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    let context = support::app_context_with(&db, tmdb.metadata_providers()).await;
    media_imports::run(&context, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    let adelie_id = only_content(&db).await;
    let user = support::create_user(&db, "ada").await;
    let mut changes = Box::pin(context.changes.subscribe(&user));

    folder.delete(&deleted);
    media_imports::run(&context, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    // The Movie has no file left: its Play or Request button offers Request once more
    let change = Change::Availability {
        content_id: adelie_id,
    };
    assert_eq!(changes.next().await, Some(change));
}

/// Returns the ID of the one saved Content.
async fn only_content(db: &Pool) -> ContentId {
    sqlx::query_scalar!(r#"SELECT id AS "id: ContentId" FROM contents"#)
        .fetch_one(db)
        .await
        .unwrap()
}

#[database_test]
async fn removes_no_file_when_the_source_lists_none(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    folder.delete(&video);

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video, true)]);
}

#[database_test]
async fn stops_and_removes_no_file_when_the_folder_is_gone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let video = adelie("Adélie (2003)");
    folder.write_video(&video, videos::short());
    let source_id = create_folder_source(&db, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    folder.unmount();

    let result = import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await;

    assert!(result.is_err(), "{result:?}");
    assert_eq!(media_files(&db, source_id).await, [(video, true)]);
    assert!(!is_importing(&db, source_id).await);
}

#[database_test]
async fn imports_the_files_of_the_movies_radarr_downloaded_to_its_root_folder(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    folder.write_video("Adélie (2003)/Adélie (2003).mkv", videos::short());
    folder.write_subtitles("Adélie (2003)/Adélie (2003).en.srt", 1);
    folder.write_video("Other (2003)/Other (2003).mkv", videos::short());
    let mut on_another_profile = fake_servarr::movie(
        1,
        fake_tmdb::MOVIE_ID,
        "Other",
        2003,
        "Other (2003)/Other (2003).mkv",
    );
    on_another_profile["qualityProfileId"] = json!(1);
    radarr
        .answer_movies(vec![
            fake_servarr::movie(
                1,
                fake_tmdb::MOVIE_ID,
                "Adélie",
                2003,
                "Adélie (2003)/Adélie (2003).mkv",
            ),
            on_another_profile,
            json!({
                "id": 7, "tmdbId": 7, "title": "Not downloaded", "year": 2003, "hasFile": false,
                "qualityProfileId": 4, "rootFolderPath": fake_servarr::ROOT_FOLDER,
                "movieFile": null,
            }),
            json!({
                "id": 8, "tmdbId": 8, "title": "Another Library", "year": 2003, "hasFile": true,
                "qualityProfileId": 4, "rootFolderPath": "/other-movies",
                "movieFile": {"path": "/other-movies/Another Library (2003).mkv"},
            }),
        ])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Adélie (2003)/Adélie (2003).mkv".to_owned(), true)]
    );
    assert_eq!(
        subtitle_files(&db, source_id).await,
        ["Adélie (2003)/Adélie (2003).en.srt"]
    );
}

#[database_test]
async fn leaves_out_the_videos_watchclub_doesnt_import(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    folder.write_video("Adélie (2003)/Adélie (2003).mkv", videos::short());
    // Radarr downloads whatever format it finds, and lists it like the others
    folder.write_video("Other (2003)/Other (2003).mov", videos::short());
    radarr
        .answer_movies(vec![
            fake_servarr::movie(
                1,
                fake_tmdb::MOVIE_ID,
                "Adélie",
                2003,
                "Adélie (2003)/Adélie (2003).mkv",
            ),
            fake_servarr::movie(
                2,
                fake_tmdb::MOVIE_ID,
                "Other",
                2003,
                "Other (2003)/Other (2003).mov",
            ),
        ])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Adélie (2003)/Adélie (2003).mkv".to_owned(), true)]
    );
}

#[database_test]
async fn imports_a_file_radarr_lists_twice_once(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    folder.write_video("Adélie (2003)/Adélie (2003).mkv", videos::short());
    let adelie = fake_servarr::movie(
        1,
        fake_tmdb::MOVIE_ID,
        "Adélie",
        2003,
        "Adélie (2003)/Adélie (2003).mkv",
    );
    radarr.answer_movies(vec![adelie.clone(), adelie]).await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Adélie (2003)/Adélie (2003).mkv".to_owned(), true)]
    );
}

#[database_test]
async fn skips_a_file_radarr_lists_that_isnt_on_disk(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    folder.write_video("Adélie (2003)/Adélie (2003).mkv", videos::short());
    radarr
        .answer_movies(vec![
            fake_servarr::movie(
                1,
                fake_tmdb::MOVIE_ID,
                "Adélie",
                2003,
                "Adélie (2003)/Adélie (2003).mkv",
            ),
            fake_servarr::movie(
                1,
                fake_tmdb::MOVIE_ID,
                "Moved away",
                2003,
                "Moved away (2003)/Moved away (2003).mkv",
            ),
        ])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Adélie (2003)/Adélie (2003).mkv".to_owned(), true)]
    );
}

#[database_test]
async fn keeps_the_files_of_a_folder_it_cant_read(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    folder.write_video("Adélie (2003)/Adélie (2003).mkv", videos::short());
    folder.write_subtitles("Adélie (2003)/Adélie (2003).en.srt", 1);
    radarr
        .answer_movies(vec![fake_servarr::movie(
            1,
            fake_tmdb::MOVIE_ID,
            "Adélie",
            2003,
            "Adélie (2003)/Adélie (2003).mkv",
        )])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // A file stands where the Movie's folder was, so reading it fails as a folder WatchClub has no
    // rights on does
    fs::remove_dir_all(folder.0.path().join("Adélie (2003)")).unwrap();
    folder.write("Adélie (2003)", "not a folder");

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Adélie (2003)/Adélie (2003).mkv".to_owned(), true)]
    );
    assert_eq!(
        subtitle_files(&db, source_id).await,
        ["Adélie (2003)/Adélie (2003).en.srt"]
    );
}

#[database_test]
async fn stops_and_removes_no_file_when_a_radarr_sources_folder_is_gone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    folder.write_video("Ad\u{e9}lie (2003)/Ad\u{e9}lie (2003).mkv", videos::short());
    folder.write_video("Other (2003)/Other (2003).mkv", videos::short());
    radarr
        .answer_movies(vec![
            fake_servarr::movie(
                1,
                fake_tmdb::MOVIE_ID,
                "Ad\u{e9}lie",
                2003,
                "Ad\u{e9}lie (2003)/Ad\u{e9}lie (2003).mkv",
            ),
            fake_servarr::movie(
                1,
                fake_tmdb::MOVIE_ID,
                "Other",
                2003,
                "Other (2003)/Other (2003).mkv",
            ),
        ])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // Radarr no longer lists the second Movie, and the Source's disk isn't mounted: nothing says
    // its file is gone
    let smaller_library = FakeServarr::radarr().await;
    smaller_library
        .answer_movies(vec![fake_servarr::movie(
            1,
            fake_tmdb::MOVIE_ID,
            "Ad\u{e9}lie",
            2003,
            "Ad\u{e9}lie (2003)/Ad\u{e9}lie (2003).mkv",
        )])
        .await;
    sources::servarr::update(
        &support::app_context(&db).await,
        source_id,
        smaller_library.source_configuration_in(folder.path()).await,
        Some(&smaller_library.api_key()),
    )
    .await
    .unwrap();
    folder.unmount();

    let result = import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await;

    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        media_files(&db, source_id).await,
        [
            ("Ad\u{e9}lie (2003)/Ad\u{e9}lie (2003).mkv".to_owned(), true),
            ("Other (2003)/Other (2003).mkv".to_owned(), true),
        ]
    );
    assert!(!is_importing(&db, source_id).await);
}

#[database_test]
async fn stops_and_removes_no_file_when_radarr_doesnt_answer(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    folder.write_video("Adélie (2003)/Adélie (2003).mkv", videos::short());
    radarr
        .answer_movies(vec![fake_servarr::movie(
            1,
            fake_tmdb::MOVIE_ID,
            "Adélie",
            2003,
            "Adélie (2003)/Adélie (2003).mkv",
        )])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    let broken_radarr = FakeServarr::radarr().await;
    broken_radarr.fail_to_list_movies().await;
    sources::servarr::update(
        &support::app_context(&db).await,
        source_id,
        broken_radarr.source_configuration_in(folder.path()).await,
        Some(&broken_radarr.api_key()),
    )
    .await
    .unwrap();

    let result = import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await;

    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        media_files(&db, source_id).await,
        [("Adélie (2003)/Adélie (2003).mkv".to_owned(), true)]
    );
    assert!(!is_importing(&db, source_id).await);
}

#[database_test]
async fn imports_the_tv_show_episodes_of_a_folder(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = SourceFolder::new();
    let season = format!(
        "Cinder Cove (2017) {{tmdb-{}}}/Season 01",
        fake_tmdb::TV_SHOW_ID
    );
    let one_episode = format!("{season}/Cinder Cove - S01E01.mkv");
    let two_episodes =
        format!("{season}/Cinder Cove - S01E02-E03 - Keep the Lamps Lit + Rise Early, O Tide.mkv");
    let not_at_tmdb = format!("{season}/Cinder Cove - S01E06.mkv");
    let no_episode = format!("{season}/Cinder Cove.mkv");
    for file in [&one_episode, &two_episodes, &not_at_tmdb, &no_episode] {
        folder.write_video(file, videos::short());
    }
    let source_id = create_folder_source_of(&db, &folder, MediaType::TvShowEpisode).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [
            (no_episode, false),
            (one_episode.clone(), true),
            (two_episodes.clone(), true),
            (not_at_tmdb, false),
        ]
    );
    assert_eq!(
        episode_parts(&db, source_id).await,
        [
            (one_episode, 1, 1, 1),
            (two_episodes.clone(), 1, 2, 1),
            (two_episodes, 1, 3, 1),
        ]
    );
}

#[database_test]
async fn imports_the_files_of_the_tv_show_episodes_sonarr_downloaded_to_its_root_folder(
    db: PgPool,
) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let sonarr = FakeServarr::sonarr().await;
    let folder = SourceFolder::new();
    let one_episode = "Cinder Cove/Season 01/Cinder Cove - S01E01.mkv";
    let two_episodes = "Cinder Cove/Season 01/Cinder Cove - S01E02-E03.mkv";
    let special = "Cinder Cove/Specials/Cinder Cove - S00E01.mkv";
    let on_another_profile = "Other/Season 01/Other - S01E01.mkv";
    for file in [one_episode, two_episodes, special, on_another_profile] {
        folder.write_video(file, videos::short());
    }
    let mut other_series = fake_servarr::series(2, 1, "Other");
    other_series["qualityProfileId"] = json!(1);
    sonarr
        .answer_series(vec![
            fake_servarr::series(1, fake_tmdb::TV_SHOW_ID, "Cinder Cove"),
            other_series,
        ])
        .await;
    sonarr
        .answer_episodes(
            1,
            vec![
                fake_servarr::episode(0, 1, "Behind the Scenes", Some(special)),
                fake_servarr::episode(1, 1, "2:34:56", Some(one_episode)),
                fake_servarr::episode(1, 2, "Keep the Lamps Lit", Some(two_episodes)),
                fake_servarr::episode(1, 3, "Rise Early, O Tide", Some(two_episodes)),
                fake_servarr::episode(1, 4, "The Patience of All Islanders", None),
            ],
        )
        .await;
    sonarr
        .answer_episodes(
            2,
            vec![fake_servarr::episode(
                1,
                1,
                "Pilot",
                Some(on_another_profile),
            )],
        )
        .await;
    let source_id = create_servarr_source(&db, &sonarr, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    // TV Shows are saved without their specials
    assert_eq!(
        media_files(&db, source_id).await,
        [
            (one_episode.to_owned(), true),
            (two_episodes.to_owned(), true),
            (special.to_owned(), false),
        ]
    );
    assert_eq!(
        episode_parts(&db, source_id).await,
        [
            (one_episode.to_owned(), 1, 1, 1),
            (two_episodes.to_owned(), 1, 2, 1),
            (two_episodes.to_owned(), 1, 3, 1),
        ]
    );
}

#[database_test]
async fn skips_a_series_whose_episodes_sonarr_fails_to_list_and_imports_the_others(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let sonarr = FakeServarr::sonarr().await;
    let folder = SourceFolder::new();
    let episode = "Cinder Cove/Season 01/Cinder Cove - S01E01.mkv";
    folder.write_video(episode, videos::short());
    folder.write_video("Broken/Season 01/Broken - S01E01.mkv", videos::short());
    sonarr
        .answer_series(vec![
            fake_servarr::series(1, 1, "Broken"),
            fake_servarr::series(2, fake_tmdb::TV_SHOW_ID, "Cinder Cove"),
        ])
        .await;
    sonarr.fail_to_list_episodes(1).await;
    sonarr
        .answer_episodes(
            2,
            vec![fake_servarr::episode(1, 1, "2:34:56", Some(episode))],
        )
        .await;
    let source_id = create_servarr_source(&db, &sonarr, &folder).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [(episode.to_owned(), true)]
    );
}

#[database_test]
async fn imports_the_files_of_the_sports_events_sportarr_downloaded_to_its_root_folder(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let sportarr_net = sportarr_net_with_events(&["ev-1", "ev-2"]).await;
    let sportarr = FakeServarr::sportarr().await;
    let folder = SourceFolder::new();
    let whole_event = "Boxing/Season 2024/Boxing - S2024E01 - Fight.mkv";
    let prelims = "ICF/Season 2024/ICF - S2024E02 - pt2 - ICF 112 - Prelims.mkv";
    let main_card = "ICF/Season 2024/ICF - S2024E02 - pt3 - ICF 112 - Main Card.mkv";
    let parked = "ICF/Season 2024/.sportarr-parked/ICF - S2024E02 - ICF 112.mkv";
    let on_another_profile = "F1/Season 2024/F1 - S2024E01 - Race.mkv";
    for file in [whole_event, prelims, main_card, parked, on_another_profile] {
        folder.write_video(file, videos::short());
    }
    let mut parked_file = fake_servarr::event_file(parked, None);
    parked_file["isParked"] = json!(true);
    let mut other_event = fake_servarr::sports_event(
        "ev-3",
        "Race",
        &[fake_servarr::event_file(on_another_profile, None)],
    );
    other_event["qualityProfileId"] = json!(1);
    sportarr
        .answer_events(vec![
            fake_servarr::sports_event(
                "ev-1",
                "Fight",
                &[fake_servarr::event_file(whole_event, None)],
            ),
            fake_servarr::sports_event(
                "ev-2",
                "ICF 112",
                &[
                    fake_servarr::event_file(prelims, Some((2, "Prelims"))),
                    fake_servarr::event_file(main_card, Some((3, "Main Card"))),
                    parked_file,
                ],
            ),
            other_event,
            fake_servarr::sports_event("ev-4", "Not downloaded", &[]),
        ])
        .await;
    let source_id = create_servarr_source(&db, &sportarr, &folder).await;

    import(
        &db,
        &sportarr_net.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    // Neither the parked file nor the one on another profile
    assert_eq!(
        sports_event_parts(&db, source_id).await,
        [
            (whole_event.to_owned(), "ev-1".to_owned(), 1, None),
            (
                prelims.to_owned(),
                "ev-2".to_owned(),
                2,
                Some("Prelims".to_owned())
            ),
            (
                main_card.to_owned(),
                "ev-2".to_owned(),
                3,
                Some("Main Card".to_owned())
            ),
        ]
    );
    assert_eq!(media_files(&db, source_id).await.len(), 3);
}

#[database_test]
async fn imports_the_sports_events_of_a_folder_with_the_parts_their_names_give(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let sportarr_net = sportarr_net_with_events(&["ev-1", "ev-2"]).await;
    let folder = SourceFolder::new();
    let whole_event = "Boxing/Season 2024/Boxing - S2024E01 - Fight - sportarr-ev-1.mkv";
    let friday =
        "WRC/Season 2024/WRC - S2024E04 - pt1 - Croatia Rally - Friday - sportarr-ev-2.mkv";
    let saturday =
        "WRC/Season 2024/WRC - S2024E04 - pt2 - Croatia Rally - Saturday - sportarr-ev-2.mkv";
    for file in [whole_event, friday, saturday] {
        folder.write_video(file, videos::short());
    }
    let source_id = create_folder_source_of(&db, &folder, MediaType::SportsEvent).await;

    import(
        &db,
        &sportarr_net.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        sports_event_parts(&db, source_id).await,
        [
            (whole_event.to_owned(), "ev-1".to_owned(), 1, None),
            (friday.to_owned(), "ev-2".to_owned(), 1, None),
            (saturday.to_owned(), "ev-2".to_owned(), 2, None),
        ]
    );
}

#[database_test]
async fn gives_a_part_without_a_name_the_one_a_file_gives_and_keeps_it(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let sportarr_net = sportarr_net_with_events(&["ev-2"]).await;
    // A folder imports the Main Card first, which its name doesn't name
    let folder = SourceFolder::new();
    let main_card = "ICF/Season 2024/ICF - S2024E02 - pt3 - ICF 112 - sportarr-ev-2.mkv";
    folder.write_video(main_card, videos::short());
    let folder_source = create_folder_source_of(&db, &folder, MediaType::SportsEvent).await;
    import(
        &db,
        &sportarr_net.metadata_providers(),
        folder_source,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // Then Sportarr, which names it, then another Sportarr, which names it otherwise
    let mut sportarr_sources = Vec::new();
    for name in ["Main Card", "Main Event"] {
        let sportarr = FakeServarr::sportarr().await;
        let sportarr_folder = SourceFolder::new();
        sportarr_folder.write_video(main_card, videos::short());
        sportarr
            .answer_events(vec![fake_servarr::sports_event(
                "ev-2",
                "ICF 112",
                &[fake_servarr::event_file(main_card, Some((3, name)))],
            )])
            .await;
        let source_id = create_servarr_source(&db, &sportarr, &sportarr_folder).await;
        import(
            &db,
            &sportarr_net.metadata_providers(),
            source_id,
            ImportScope::NewAndChanged,
        )
        .await
        .unwrap();
        sportarr_sources.push((source_id, sportarr_folder));
    }

    for source_id in [folder_source, sportarr_sources[0].0, sportarr_sources[1].0] {
        assert_eq!(
            sports_event_parts(&db, source_id).await,
            [(
                main_card.to_owned(),
                "ev-2".to_owned(),
                3,
                Some("Main Card".to_owned())
            )]
        );
    }
}

#[database_test]
async fn imports_the_ebooks_of_a_folder_as_the_ebook_of_their_book(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let hardcover = hardcover_with_sandglass().await;
    let folder = SourceFolder::new();
    let epub = "Nora Whitlock/Sandglass/Nora Whitlock - Sandglass.epub";
    let pdf = "Nora Whitlock/Sandglass/Nora Whitlock - Sandglass.pdf";
    // A Book's title that ends like a video's extra, which a Source of Ebooks doesn't skip
    let the_other = "Nora Whitlock/The Other.epub";
    // No author: Unmatched
    let without_author = "Sandglass.epub";
    for file in [epub, pdf, the_other, without_author] {
        folder.write(file, "an ebook");
    }
    for other_file in [
        "Nora Whitlock/Sandglass/cover.jpg",
        "Nora Whitlock/Sandglass/metadata.opf",
        "Nora Whitlock/.Sandglass.epub",
        // Formats WatchClub doesn't import
        "Nora Whitlock/Sandglass/Nora Whitlock - Sandglass.fb2",
        "Nora Whitlock/Sandglass/Nora Whitlock - Sandglass.djvu",
    ] {
        folder.write(other_file, "not an ebook");
    }
    let source_id = create_folder_source_of(&db, &folder, MediaType::Ebook).await;

    import(
        &db,
        &hardcover.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [
            (epub.to_owned(), true),
            (pdf.to_owned(), true),
            (the_other.to_owned(), false),
            (without_author.to_owned(), false),
        ]
    );
    assert_eq!(
        ebook_parts(&db, source_id).await,
        [
            (epub.to_owned(), "1".to_owned(), MediaType::Ebook, 1),
            (pdf.to_owned(), "1".to_owned(), MediaType::Ebook, 1),
        ]
    );
    assert_eq!(
        saved_file_contents(&db, source_id, pdf).await,
        ("pdf".to_owned(), None, None)
    );
}

#[database_test]
async fn keeps_the_book_of_a_changed_ebook_without_matching_it_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let hardcover = hardcover_with_sandglass().await;
    let folder = SourceFolder::new();
    let epub = "Nora Whitlock/Sandglass/Nora Whitlock - Sandglass.epub";
    folder.write(epub, "an ebook");
    let source_id = create_folder_source_of(&db, &folder, MediaType::Ebook).await;
    import(
        &db,
        &hardcover.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    // A Hardcover that doesn't answer would fail a match
    let fixed = "an ebook, with its typos fixed";
    folder.write(epub, fixed);
    let unreachable = support::unreachable_metadata_providers();
    import(&db, &unreachable, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    import(&db, &unreachable, source_id, ImportScope::All)
        .await
        .unwrap();

    assert_eq!(
        saved_size(&db, source_id, epub).await,
        i64::try_from(fixed.len()).unwrap()
    );
    assert_eq!(
        ebook_parts(&db, source_id).await,
        [(epub.to_owned(), "1".to_owned(), MediaType::Ebook, 1)]
    );
}

/// The path of Frankenstein's ebook, in Chaptarr's layout, relative to its root folder
const FRANKENSTEIN: &str = "Mary Shelley/Frankenstein/Frankenstein.epub";

/// Has the Chaptarr Source download Frankenstein, Book 10 of Mary Shelley, author 1, which it names
/// by this Hardcover ID, to `FRANKENSTEIN` in the folder.
async fn chaptarr_with_frankenstein(
    chaptarr: &FakeServarr,
    folder: &SourceFolder,
    hardcover_id: Option<i32>,
) {
    folder.write(FRANKENSTEIN, "an ebook");
    chaptarr
        .answer_ebooks(
            vec![fake_servarr::author(1, "Mary Shelley", 1)],
            vec![fake_servarr::book(10, 1, "Frankenstein", hardcover_id)],
            vec![fake_servarr::book_file(10, 1, FRANKENSTEIN)],
        )
        .await;
}

/// Returns the number of searches the Hardcover answered.
async fn hardcover_searches(hardcover: &FakeHardcover) -> usize {
    hardcover
        .server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| String::from_utf8_lossy(&request.body).contains("query SearchBooks("))
        .count()
}

#[database_test]
async fn imports_chaptarrs_ebooks_as_the_book_of_the_hardcover_id_chaptarr_gives(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let hardcover = hardcover_with_sandglass().await;
    let chaptarr = FakeServarr::chaptarr().await;
    let folder = SourceFolder::new();
    chaptarr_with_frankenstein(&chaptarr, &folder, Some(23293)).await;
    let source_id = create_servarr_source(&db, &chaptarr, &folder).await;

    import(
        &db,
        &hardcover.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        ebook_parts(&db, source_id).await,
        [(
            FRANKENSTEIN.to_owned(),
            "23293".to_owned(),
            MediaType::Ebook,
            1
        )]
    );
    assert_eq!(hardcover_searches(&hardcover).await, 0);
}

#[database_test]
async fn searches_chaptarrs_title_and_author_without_a_hardcover_id_hardcover_knows(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let hardcover = hardcover_with_sandglass().await;
    // Deleted as a duplicate
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(body_string_contains(r#""id":99"#))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": {"books_by_pk": null}})),
        )
        .with_priority(1)
        .mount(&hardcover.server)
        .await;

    let sandglass = "Nora Whitlock/Sandglass/Sandglass.epub";
    for hardcover_id in [Some(99), None] {
        let chaptarr = FakeServarr::chaptarr().await;
        let folder = SourceFolder::new();
        folder.write(sandglass, "an ebook");
        chaptarr
            .answer_ebooks(
                vec![fake_servarr::author(1, "Nora Whitlock", 1)],
                vec![fake_servarr::book(10, 1, "Sandglass", hardcover_id)],
                vec![fake_servarr::book_file(10, 1, sandglass)],
            )
            .await;
        let source_id = create_servarr_source(&db, &chaptarr, &folder).await;

        import(
            &db,
            &hardcover.metadata_providers(),
            source_id,
            ImportScope::NewAndChanged,
        )
        .await
        .unwrap();

        assert_eq!(
            ebook_parts(&db, source_id).await,
            [(sandglass.to_owned(), "1".to_owned(), MediaType::Ebook, 1)],
            "{hardcover_id:?}"
        );
    }
}

#[database_test]
async fn gives_a_requested_books_file_the_requested_book_whichever_import_brings_it_in(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let hardcover = hardcover_with_sandglass().await;
    for downloaded_first in [true, false] {
        let chaptarr = FakeServarr::chaptarr().await;
        let folder = SourceFolder::new();
        // Chaptarr names the requested Book, 28722, by another of its Hardcover IDs
        chaptarr_with_frankenstein(&chaptarr, &folder, Some(23293)).await;
        let source_id = create_servarr_source(&db, &chaptarr, &folder).await;
        let requested =
            support::create_content(&db, ContentType::Book, "28722", "Frankenstein", None).await;
        request_from(&db, requested, source_id, 10).await;

        let imported = if downloaded_first {
            import_downloaded_files(&db, &hardcover.metadata_providers(), source_id, &[10]).await
        } else {
            import(
                &db,
                &hardcover.metadata_providers(),
                source_id,
                ImportScope::NewAndChanged,
            )
            .await
        };
        imported.unwrap();

        assert_eq!(
            ebook_parts(&db, source_id).await,
            [(
                FRANKENSTEIN.to_owned(),
                "28722".to_owned(),
                MediaType::Ebook,
                1
            )],
            "downloaded first: {downloaded_first}"
        );
        sqlx::query!("DELETE FROM contents")
            .execute(&db)
            .await
            .unwrap();
    }
}

#[database_test]
async fn gives_a_file_of_a_book_two_requests_name_the_oldest_requests_book(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let hardcover = hardcover_with_sandglass().await;
    let chaptarr = FakeServarr::chaptarr().await;
    let folder = SourceFolder::new();
    chaptarr_with_frankenstein(&chaptarr, &folder, Some(23293)).await;
    let source_id = create_servarr_source(&db, &chaptarr, &folder).await;
    // Two Books that Chaptarr merged into its Book 10
    for hardcover_id in ["28722", "23293"] {
        let requested =
            support::create_content(&db, ContentType::Book, hardcover_id, "Frankenstein", None)
                .await;
        request_from(&db, requested, source_id, 10).await;
    }

    import(
        &db,
        &hardcover.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        ebook_parts(&db, source_id).await,
        [(
            FRANKENSTEIN.to_owned(),
            "28722".to_owned(),
            MediaType::Ebook,
            1
        )]
    );
}

#[database_test]
async fn gives_a_requested_movies_file_the_requested_movie(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    let adelie = "Adélie (2003)/Adélie (2003).mkv";
    folder.write_video(adelie, videos::short());
    // Radarr says another TMDB ID, which TMDB doesn't know
    radarr
        .answer_movies(vec![fake_servarr::movie(7, 1, "Adélie", 2003, adelie)])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    let requested = support::create_content(
        &db,
        ContentType::Movie,
        &fake_tmdb::MOVIE_ID.to_string(),
        "Adélie",
        None,
    )
    .await;
    request_from(&db, requested, source_id, 7).await;

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [(adelie.to_owned(), true)]
    );
}

#[database_test]
async fn dates_a_content_once_when_its_first_file_brings_it_into_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let hardcover = hardcover_with_sandglass().await;
    let folder = SourceFolder::new();
    let epub = "Nora Whitlock/Sandglass/Nora Whitlock - Sandglass.epub";
    folder.write(epub, "an ebook");
    let source_id = create_folder_source_of(&db, &folder, MediaType::Ebook).await;
    let before = jiff::Timestamp::now();
    import(
        &db,
        &hardcover.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    let added_at = added_to_library_at(&db).await.unwrap();

    // A better file replaces it
    folder.delete(epub);
    folder.write(
        "Nora Whitlock/Sandglass/Nora Whitlock - Sandglass.pdf",
        "a better ebook",
    );
    import(
        &db,
        &hardcover.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert!(added_at >= before, "{added_at} < {before}");
    assert_eq!(added_to_library_at(&db).await, Some(added_at));
}

/// Returns when the one saved Content joined the Library, if it did.
async fn added_to_library_at(db: &Pool) -> Option<jiff::Timestamp> {
    sqlx::query_scalar!("SELECT added_to_library_at FROM contents")
        .fetch_one(db)
        .await
        .unwrap()
        .map(jiff_sqlx::Timestamp::to_jiff)
}

#[database_test]
async fn does_nothing_when_the_source_was_deleted(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    let folder = SourceFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    sources::delete(&support::app_context(&db).await, source_id)
        .await
        .unwrap();

    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(media_files(&db, source_id).await, Vec::new());
}

#[database_test]
async fn import_downloaded_files_brings_in_a_movies_file_and_removes_no_other(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    let other = "Other (2003)/Other (2003).mkv";
    folder.write_video(other, videos::short());
    radarr
        .answer_movies(vec![fake_servarr::movie(
            1,
            fake_tmdb::MOVIE_ID,
            "Other",
            2003,
            other,
        )])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // Gone from disk, which only a Media Import notices
    folder.delete(other);
    let adelie = "Adélie (2003)/Adélie (2003).mkv";
    folder.write_video(adelie, videos::short());
    radarr
        .answer_movie(fake_servarr::movie(
            7,
            fake_tmdb::MOVIE_ID,
            "Adélie",
            2003,
            adelie,
        ))
        .await;
    radarr.answer_movie_files(&[7]).await;

    import_downloaded_files(&db, &tmdb.metadata_providers(), source_id, &[7])
        .await
        .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [(adelie.to_owned(), true), (other.to_owned(), true)]
    );
}

#[database_test]
async fn import_downloaded_files_leaves_a_video_without_an_index_to_the_media_import(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    let adelie = "Adélie (2003)/Adélie (2003).mp4";
    folder.write_old_video(adelie, videos::fragmented_mp4());
    let movie = fake_servarr::movie(7, fake_tmdb::MOVIE_ID, "Adélie", 2003, adelie);
    radarr.answer_movie(movie.clone()).await;
    radarr.answer_movies(vec![movie]).await;
    radarr.answer_movie_files(&[7]).await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import_downloaded_files(&db, &tmdb.metadata_providers(), source_id, &[7])
        .await
        .unwrap();
    let after_the_download = media_files(&db, source_id).await;
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(after_the_download, []);
    assert_eq!(
        media_files(&db, source_id).await,
        [(adelie.to_owned(), true)]
    );
}

#[database_test]
async fn import_downloaded_files_brings_in_nothing_of_a_movie_on_another_quality_profile(
    db: PgPool,
) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    let radarr = FakeServarr::radarr().await;
    let folder = SourceFolder::new();
    let adelie = "Adélie (2003)/Adélie (2003).mkv";
    folder.write_video(adelie, videos::short());
    let mut movie = fake_servarr::movie(7, fake_tmdb::MOVIE_ID, "Adélie", 2003, adelie);
    movie["qualityProfileId"] = json!(1);
    radarr.answer_movie(movie).await;
    radarr.answer_movie_files(&[7]).await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import_downloaded_files(&db, &tmdb.metadata_providers(), source_id, &[7])
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, Vec::new());
}

#[database_test]
async fn queue_queues_one_import_at_a_time_for_a_source(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let folder = SourceFolder::new();
    let source_id = create_folder_source(&db, &folder).await;

    media_imports::queue(
        &support::app_context(&db).await,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    let second = media_imports::queue(
        &support::app_context(&db).await,
        source_id,
        ImportScope::All,
    )
    .await;

    assert!(
        matches!(second, Err(QueueImportError::AlreadyImporting)),
        "{second:?}"
    );
    assert_eq!(queued_imports(&db).await, 1);
    assert!(is_importing(&db, source_id).await);
}

#[database_test]
async fn queue_queues_an_import_again_once_the_last_one_finished(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    let folder = SourceFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    media_imports::queue(
        &support::app_context(&db).await,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    import(
        &db,
        &tmdb.metadata_providers(),
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    media_imports::queue(
        &support::app_context(&db).await,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(queued_imports(&db).await, 2);
}

#[database_test]
async fn queue_queues_an_import_again_when_the_last_one_crashed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let folder = SourceFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    media_imports::queue(
        &support::app_context(&db).await,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();
    // An import job stops after 59 minutes, so an older one never finished
    sqlx::query!(
        "UPDATE sources SET last_import_queued_at = now() - interval '2 hours' WHERE id = $1",
        source_id as SourceId,
    )
    .execute(&db)
    .await
    .unwrap();

    media_imports::queue(
        &support::app_context(&db).await,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await
    .unwrap();

    assert_eq!(queued_imports(&db).await, 2);
}

#[database_test]
async fn queue_refuses_a_source_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let folder = SourceFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    sources::delete(&support::app_context(&db).await, source_id)
        .await
        .unwrap();

    let refused = media_imports::queue(
        &support::app_context(&db).await,
        source_id,
        ImportScope::NewAndChanged,
    )
    .await;

    assert!(
        matches!(refused, Err(QueueImportError::NotFound)),
        "{refused:?}"
    );
}

/// Returns whether an import for the Source waits or runs, as its card shows.
async fn is_importing(db: &Pool, source_id: SourceId) -> bool {
    sources::list_with_import_statuses(db)
        .await
        .unwrap()
        .into_iter()
        .find_map(|(source, status)| (source.id() == source_id).then_some(status))
        .expect("the Source is listed")
        .is_importing
}

/// Returns the number of imports in the job queue.
async fn queued_imports(db: &Pool) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM jobs WHERE kind = 'import_media_files'"#
    )
    .fetch_one(db)
    .await
    .unwrap()
}
