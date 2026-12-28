//! The Thumbnails of the Library's videos: the job makes them from real videos that an import
//! brought in, and the endpoints give them.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use watch_club::{
    AppContext,
    db::Pool,
    domain::{
        contents::MediaType,
        library::media_files::{self, ImportScope, MediaFileId},
        playback::{Thumbnails, jobs::MakeThumbnails},
        sources::{self, SourceId, media_imports},
    },
    jobs::{self, JobState},
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeTmdb, videos};

/// An Instance with a folder of Movies, whose signed-in User asks for their Thumbnails.
struct Instance {
    context: AppContext,
    browser: Client,
    source_id: SourceId,
    movies: TempDir,
    data: TempDir,
    /// Stops the server's runs, as a shutdown does
    shutdown: CancellationToken,
    /// Finds no Movie, so every file is Unmatched
    _tmdb: FakeTmdb,
}

impl Instance {
    async fn start(db: &Pool) -> Self {
        let tmdb = FakeTmdb::start().await;
        tmdb.answer(
            "/search/movie",
            json!({"page": 1, "results": [], "total_pages": 1, "total_results": 0}),
        )
        .await;
        let movies = TempDir::new().unwrap();
        // ffmpeg would take a `%` in its arguments for a part of the sheets' names
        let data = TempDir::with_prefix("100%d").unwrap();
        let shutdown = CancellationToken::new();
        let context = AppContext {
            thumbnails: Thumbnails::in_data_folder(data.path(), shutdown.clone()),
            ..support::app_context_with(db, tmdb.metadata_providers()).await
        };

        let folder = AbsoluteFolder::parse(movies.path().to_str().unwrap())
            .await
            .unwrap();
        let source = sources::filesystem::create(&context, MediaType::Movie, folder)
            .await
            .unwrap();
        let user = support::create_user(db, "ada").await;
        let mut browser = Client::with_context(context.clone());
        browser.sign_in(&user).await;
        Self {
            context,
            browser,
            source_id: source.id(),
            movies,
            data,
            shutdown,
            _tmdb: tmdb,
        }
    }

    /// Returns the path of a Movie's file, such as `One (2001).mkv`.
    fn movie(&self, name: &str) -> PathBuf {
        self.movies.path().join(name)
    }

    /// Copies the video there, and imports the new and changed files. Returns its Media File's ID.
    async fn import(&self, name: &str, video: &Path) -> MediaFileId {
        fs::copy(video, self.movie(name)).unwrap();
        self.import_scope(ImportScope::NewAndChanged).await;
        sqlx::query_scalar!(
            r#"SELECT id AS "id: MediaFileId" FROM media_files WHERE path = $1"#,
            name,
        )
        .fetch_one(&self.context.db)
        .await
        .unwrap()
    }

    async fn import_scope(&self, scope: ImportScope) {
        media_imports::run(&self.context, self.source_id, scope)
            .await
            .unwrap();
    }

    /// Runs the job that makes the missing Thumbnails, and returns the state it ends in.
    async fn make_thumbnails(&self) -> JobState {
        let db = &self.context.db;
        let id = jobs::enqueue(db, MakeThumbnails {}).await.unwrap().unwrap();
        jobs::run_due_jobs_until_idle(&self.context).await.unwrap();
        sqlx::query_scalar!("SELECT state FROM jobs WHERE id = $1", id as jobs::JobId)
            .fetch_one(db)
            .await
            .unwrap()
    }

    /// Returns what the endpoint answers for the Media File: its Thumbnails, or null.
    async fn thumbnails(&mut self, id: MediaFileId) -> Value {
        let response = self
            .browser
            .get(&format!("/api/media-files/{id}/thumbnails"))
            .await;
        assert_eq!(response.status, StatusCode::OK, "{response:?}");
        response.body
    }

    /// Returns the folder that holds a folder per video.
    fn video_folders(&self) -> PathBuf {
        self.data.path().join("thumbnails/v1")
    }

    /// Returns the path of each video's folder, in order.
    fn list_video_folders(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.video_folders()) else {
            return Vec::new();
        };
        let mut folders: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).collect();
        folders.sort();
        folders
    }
}

/// Returns the number of sheets the endpoint listed, or 0 for null.
fn sheet_count(thumbnails: &Value) -> usize {
    thumbnails["sheet_urls"].as_array().map_or(0, Vec::len)
}

/// Returns when each file of the folder was written, to tell whether it's made again.
fn written_at(folder: &Path) -> Vec<SystemTime> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().modified().unwrap())
        .collect()
}

#[database_test]
async fn makes_the_sheets_that_an_h264_and_an_hdr_video_need(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    let h264 = instance
        .import("One (2001).mkv", videos::two_sheets_mkv())
        .await;
    let hdr = instance.import("Two (2002).mkv", videos::hdr_mkv()).await;

    let before = instance.thumbnails(h264).await;
    let state = instance.make_thumbnails().await;

    assert_eq!(before, Value::Null);
    assert_eq!(state, JobState::Completed);
    for (id, count) in [(h264, 2), (hdr, 1)] {
        let thumbnails = instance.thumbnails(id).await;
        assert_eq!(sheet_count(&thumbnails), count, "{thumbnails}");
        assert_eq!(thumbnails["interval_seconds"], 5.0);
        assert_eq!(thumbnails["columns"], 10);
        assert_eq!(thumbnails["rows"], 10);
        // The videos are 64 × 48
        assert_eq!(thumbnails["width"], 320);
        assert_eq!(thumbnails["height"], 240);

        for url in thumbnails["sheet_urls"].as_array().unwrap() {
            let sheet = instance.browser.get(url.as_str().unwrap()).await;
            assert_eq!(sheet.status, StatusCode::OK, "{url}");
            assert_eq!(sheet.headers["content-type"], "image/webp");
            assert_eq!(sheet.headers["cache-control"], "private, max-age=86400");
            assert_eq!(image_size(&sheet.bytes), "3200,2400");
        }
    }
}

/// Returns the width and height of the picture, as ffprobe reads them.
fn image_size(picture: &[u8]) -> String {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("sheet.webp");
    fs::write(&path, picture).unwrap();
    let output = Command::new("ffprobe")
        .args(["-loglevel", "error", "-show_entries", "stream=width,height"])
        .args(["-of", "csv=p=0"])
        .arg(&path)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[database_test]
async fn makes_them_up_to_where_the_frames_of_a_damaged_video_stop(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    // Read whole, so it must have settled
    let settled = instance.movie("settled.mkv");
    fs::copy(videos::zeroed_end_mkv(), &settled).unwrap();
    let an_hour_ago = SystemTime::now() - Duration::from_hours(1);
    let file = File::options().write(true).open(&settled).unwrap();
    file.set_modified(an_hour_ago).unwrap();
    instance.import_scope(ImportScope::NewAndChanged).await;
    let id = sqlx::query_scalar!(r#"SELECT id AS "id: MediaFileId" FROM media_files"#)
        .fetch_one(&db)
        .await
        .unwrap();

    instance.make_thumbnails().await;

    // The file states 510 seconds, which take 2 sheets, and holds under 500 of them
    assert_eq!(sheet_count(&instance.thumbnails(id).await), 1);
}

#[database_test]
async fn makes_them_again_only_for_a_changed_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    let id = instance.import("One (2001).mkv", videos::long()).await;
    instance.make_thumbnails().await;
    let folders = instance.list_video_folders();
    let first_made_at = written_at(&folders[0]);

    // Neither another run nor reading everything again makes any
    instance.make_thumbnails().await;
    instance.import_scope(ImportScope::All).await;
    instance.make_thumbnails().await;
    assert_eq!(instance.list_video_folders(), folders);
    assert_eq!(written_at(&folders[0]), first_made_at);

    instance.import("One (2001).mkv", videos::long_mkv()).await;
    let after_the_change = instance.thumbnails(id).await;
    instance.make_thumbnails().await;

    assert_eq!(after_the_change, Value::Null);
    assert_eq!(sheet_count(&instance.thumbnails(id).await), 1);
    let new_folders = instance.list_video_folders();
    assert_eq!(new_folders.len(), 1, "{new_folders:?}");
    assert_ne!(new_folders, folders);
}

#[database_test]
async fn makes_lost_folders_again_and_deletes_only_its_own(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    let id = instance.import("One (2001).mkv", videos::long()).await;
    instance.make_thumbnails().await;

    fs::remove_dir_all(&instance.list_video_folders()[0]).unwrap();
    let lost = instance.thumbnails(id).await;
    instance.make_thumbnails().await;
    assert_eq!(lost, Value::Null);
    assert_eq!(sheet_count(&instance.thumbnails(id).await), 1);

    // What a killed run and an older WatchClub left, and what isn't WatchClub's
    let thumbnails = instance.data.path().join("thumbnails");
    let half_made = thumbnails.join("making/half-made");
    let older_format = thumbnails.join("v0/anything");
    let others = [
        instance.data.path().join("v0/kept"),
        thumbnails.join("kept"),
        thumbnails.join("v1/@eaDir"),
    ];
    for folder in others.iter().chain([&half_made, &older_format]) {
        fs::create_dir_all(folder).unwrap();
    }
    let elsewhere = TempDir::new().unwrap();
    fs::write(elsewhere.path().join("0.webp"), "kept").unwrap();
    let link = instance.video_folders().join(format!("{id}-1-1"));
    std::os::unix::fs::symlink(elsewhere.path(), &link).unwrap();

    media_files::delete_media_file(&instance.context, id)
        .await
        .unwrap();
    instance.make_thumbnails().await;

    let left: Vec<PathBuf> = instance
        .list_video_folders()
        .into_iter()
        .filter(|path| *path != link)
        .collect();
    assert_eq!(left, [others[2].clone()]);
    assert!(!half_made.exists());
    assert!(!older_format.exists());
    for kept in others.iter().chain([&elsewhere.path().join("0.webp")]) {
        assert!(kept.exists(), "{}", kept.display());
    }
}

#[database_test]
async fn waits_a_day_to_try_a_video_ffmpeg_cannot_read_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    let other = instance.import("One (2001).mkv", videos::long()).await;
    // The newest, so the run starts with it
    let broken = instance.import("Two (2002).mkv", videos::long()).await;
    fs::write(instance.movie("Two (2002).mkv"), "not a video").unwrap();

    assert_eq!(instance.make_thumbnails().await, JobState::Completed);
    assert_eq!(instance.thumbnails(broken).await, Value::Null);
    assert_eq!(sheet_count(&instance.thumbnails(other).await), 1);

    // Its file reads again, but its mark is fresh
    fs::copy(videos::long(), instance.movie("Two (2002).mkv")).unwrap();
    instance.make_thumbnails().await;
    assert_eq!(instance.thumbnails(broken).await, Value::Null);

    let mark = instance
        .list_video_folders()
        .into_iter()
        .find(|folder| fs::read_dir(folder).unwrap().next().is_none())
        .unwrap();
    let over_a_day_ago = SystemTime::now() - Duration::from_hours(25);
    File::open(mark)
        .unwrap()
        .set_modified(over_a_day_ago)
        .unwrap();
    instance.make_thumbnails().await;
    assert_eq!(sheet_count(&instance.thumbnails(broken).await), 1);
}

#[database_test]
async fn tries_a_missing_file_again_at_the_next_run(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    let id = instance.import("One (2001).mkv", videos::long()).await;
    let away = instance.movie("away");

    fs::rename(instance.movie("One (2001).mkv"), &away).unwrap();
    let state = instance.make_thumbnails().await;
    let while_away = instance.thumbnails(id).await;
    fs::rename(&away, instance.movie("One (2001).mkv")).unwrap();
    instance.make_thumbnails().await;

    assert_eq!(state, JobState::Completed);
    assert_eq!(while_away, Value::Null);
    assert_eq!(sheet_count(&instance.thumbnails(id).await), 1);
}

#[database_test]
async fn stops_ffmpeg_and_leaves_nothing_when_the_server_stops(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    instance.import("One (2001).mkv", videos::long()).await;
    let _pipe = videos::replace_with_silent_pipe(&instance.movie("One (2001).mkv"));
    // Only ffmpeg's command names it
    let folder = instance.movies.path().to_str().unwrap();

    let run_until_ffmpeg_reads = async {
        tokio::join!(instance.make_thumbnails(), async {
            while !videos::is_in_a_running_command(folder) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(instance.data.path().join("thumbnails/making").exists());
            instance.shutdown.cancel();
        })
    };
    let (state, ()) = tokio::time::timeout(Duration::from_secs(30), run_until_ffmpeg_reads)
        .await
        .expect("the run ends with the server");

    assert_eq!(state, JobState::Completed);
    assert!(
        !videos::is_in_a_running_command(folder),
        "ffmpeg still runs"
    );
    assert!(!instance.data.path().join("thumbnails/making").exists());
    assert_eq!(instance.list_video_folders(), Vec::<PathBuf>::new());
}

#[database_test]
async fn protects_the_sheets_with_the_token_of_their_media_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    let id = instance.import("One (2001).mkv", videos::long()).await;
    let other = instance.import("Two (2002).mkv", videos::long()).await;
    instance.make_thumbnails().await;
    let thumbnails = instance.thumbnails(id).await;
    let url = thumbnails["sheet_urls"][0].as_str().unwrap();
    let (path, token) = url.split_once("?token=").unwrap();
    let of_the_other = path.replace(&id.to_string(), &other.to_string());
    let past_the_last = path.replace("thumbnails/0", "thumbnails/1");

    let mut signed_out = Client::with_context(instance.context.clone());
    for (url, status) in [
        // The token is all a sheet needs, on any origin
        (url.to_owned(), StatusCode::OK),
        (path.to_owned(), StatusCode::BAD_REQUEST),
        (
            format!("{of_the_other}?token={token}"),
            StatusCode::UNAUTHORIZED,
        ),
        (
            format!("{past_the_last}?token={token}"),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let response = signed_out.get(&url).await;
        assert_eq!(response.status, status, "{url}");
        assert_eq!(response.headers["access-control-allow-origin"], "*");
    }

    instance.browser.post_without_body("/api/auth/logout").await;
    let after_sign_out = signed_out.get(url).await;
    assert_eq!(after_sign_out.status, StatusCode::UNAUTHORIZED);
}

#[database_test]
async fn lists_them_to_signed_in_users_only(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let mut instance = Instance::start(&db).await;
    let id = instance.import("One (2001).mkv", videos::long()).await;
    let ebook = support::create_ebook_file(&db, instance.source_id, "Sandglass.epub").await;
    let url = format!("/api/media-files/{id}/thumbnails");

    let signed_in = instance.browser.get(&url).await;
    let signed_out = Client::with_context(instance.context.clone())
        .get(&url)
        .await;
    let not_a_video = instance
        .browser
        .get(&format!("/api/media-files/{ebook}/thumbnails"))
        .await;

    assert_eq!(signed_in.status, StatusCode::OK);
    // Unlike the sheets, it goes by the User's session, so no other origin reads it
    assert!(
        !signed_in
            .headers
            .contains_key("access-control-allow-origin")
    );
    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);
    assert_eq!(not_a_video.status, StatusCode::NOT_FOUND);
    assert_eq!(not_a_video.body["code"], "not_in_library");
}
