use std::{
    fs::{self, File, Permissions},
    os::unix::fs::PermissionsExt,
    sync::Arc,
    time::{Duration, SystemTime},
};

use axum::{
    body::Body,
    http::{
        HeaderName, Request, StatusCode,
        header::{
            ACCEPT_RANGES, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE,
            CONTENT_TYPE, ETAG, IF_NONE_MATCH, IF_RANGE, LAST_MODIFIED, RANGE,
        },
    },
};
use sqlx::PgPool;
use tempfile::TempDir;
use tokio::{net::TcpListener, time::timeout};
use tower::ServiceExt;
use watch_club::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::{ContentType, MediaId, MediaType},
        library::media_files::MediaFileId,
        sources::{self, SourceId},
    },
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, Response};

/// What the files hold: any bytes, as the server sends them without reading them
const FILE_BYTES: &[u8] = b"0123456789";

/// An Instance with a folder of Movies on disk, whose signed-in User downloads the files of one.
struct Instance {
    db: Pool,
    context: AppContext,
    user: CurrentUser,
    browser: Client,
    movies: TempDir,
    source_id: SourceId,
    media_id: MediaId,
}

impl Instance {
    async fn start(db: PgPool) -> Self {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let movies = TempDir::new().unwrap();
        let folder = AbsoluteFolder::parse(movies.path().to_str().unwrap())
            .await
            .unwrap();
        let source = sources::filesystem::create(&context, MediaType::Movie, folder)
            .await
            .unwrap();
        let movie =
            support::create_content(&db, ContentType::Movie, "9000001", "Example Movie", None)
                .await;
        let user = support::create_user(&db, "ada").await;
        let mut browser = Client::with_context(context.clone());
        browser.sign_in(&user).await;
        Self {
            media_id: support::media_ids(&db, movie).await[0],
            source_id: source.id(),
            db,
            context,
            user,
            browser,
            movies,
        }
    }

    /// Writes a file of the Movie, which the Library has under this name.
    async fn add_file(&self, name: &str) -> MediaFileId {
        fs::write(self.movies.path().join(name), FILE_BYTES).unwrap();
        let media_file_id = support::create_media_file(&self.db, self.source_id, name).await;
        support::hold_part(&self.db, media_file_id, self.media_id, 1).await;
        media_file_id
    }

    /// Writes an ebook, which the Library has under this name. It holds the Movie's Part, as a
    /// download only looks at the file.
    async fn add_ebook(&self, name: &str) -> MediaFileId {
        let media_file_id = self.add_file(name).await;
        // As an import saves an ebook, which has nothing of a video
        sqlx::query!(
            r#"
            WITH removed_tracks AS (DELETE FROM video_tracks WHERE media_file_id = $1)
            UPDATE media_files
            SET format = 'epub', duration = NULL, bit_rate = NULL, keyframe_times = NULL,
                keyframe_bytes = NULL
            WHERE id = $1
            "#,
            media_file_id as MediaFileId,
        )
        .execute(&self.db)
        .await
        .unwrap();
        media_file_id
    }

    /// Returns the URL that the Movie's list gives for the file.
    async fn download_url(&mut self, media_file_id: MediaFileId) -> String {
        let path = format!("/api/media/{}/downloads", self.media_id);
        let downloads = self.browser.get(&path).await.body;
        let id = media_file_id.to_string();
        let download = downloads
            .as_array()
            .unwrap()
            .iter()
            .find(|download| download["media_file_id"] == id.as_str())
            .unwrap();
        download["download_url"].as_str().unwrap().to_owned()
    }

    /// Returns a browser that isn't signed in, as a phone's is.
    fn phone_browser(&self) -> Client {
        Client::with_context(self.context.clone())
    }
}

fn header<'a>(response: &'a Response, name: &HeaderName) -> &'a str {
    response.headers[name].to_str().unwrap()
}

#[database_test]
async fn sends_the_file_as_it_is_under_its_own_name(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let name = "Adélie; 100% \"a\"\n.mkv";
    let media_file_id = instance.add_file(name).await;
    let url = instance.download_url(media_file_id).await;
    let mut browser = instance.phone_browser();

    let response = browser.get(&url).await;
    let headers_only = browser.head(&url).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.bytes, FILE_BYTES);
    assert_eq!(headers_only.status, StatusCode::OK, "{headers_only:?}");
    assert_eq!(headers_only.bytes, b"");
    for response in [&response, &headers_only] {
        assert_eq!(
            header(response, &CONTENT_DISPOSITION),
            "attachment; filename=\"Ad_lie; 100_ _a__.mkv\"; \
             filename*=UTF-8''Ad%C3%A9lie%3B%20100%25%20%22a%22%0A.mkv",
        );
        assert_eq!(header(response, &CONTENT_LENGTH), "10");
        assert_eq!(header(response, &CONTENT_TYPE), "video/x-matroska");
        assert_eq!(header(response, &ACCEPT_RANGES), "bytes");
        assert_eq!(header(response, &CACHE_CONTROL), "private, no-cache");
        assert!(response.headers.contains_key(ETAG));
        assert!(response.headers.contains_key(LAST_MODIFIED));
    }
}

#[database_test]
async fn sends_the_range_asked_for(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let media_file_id = instance.add_file("Example Movie.mkv").await;
    let url = instance.download_url(media_file_id).await;
    let browser = &mut instance.browser;

    let rest = browser.get_with_headers(&url, &[(RANGE, "bytes=4-")]).await;
    assert_eq!(rest.status, StatusCode::PARTIAL_CONTENT, "{rest:?}");
    assert_eq!(rest.bytes, b"456789");
    assert_eq!(header(&rest, &CONTENT_RANGE), "bytes 4-9/10");
    assert_eq!(header(&rest, &CONTENT_LENGTH), "6");
    assert!(rest.headers.contains_key(CONTENT_DISPOSITION));

    let past_the_end = browser
        .get_with_headers(&url, &[(RANGE, "bytes=10-")])
        .await;
    assert_eq!(
        past_the_end.status,
        StatusCode::RANGE_NOT_SATISFIABLE,
        "{past_the_end:?}"
    );
    assert_eq!(header(&past_the_end, &CONTENT_RANGE), "bytes */10");
    assert!(!past_the_end.headers.contains_key(CONTENT_DISPOSITION));

    let several = browser
        .get_with_headers(&url, &[(RANGE, "bytes=0-1,2-3")])
        .await;
    assert_eq!(several.status, StatusCode::OK, "{several:?}");
    assert_eq!(several.bytes, FILE_BYTES);
}

#[database_test]
async fn resumes_only_the_file_it_started(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let media_file_id = instance.add_file("Example Movie.mkv").await;
    let url = instance.download_url(media_file_id).await;
    let started = instance.browser.get(&url).await;
    let etag = header(&started, &ETAG);
    let last_modified = header(&started, &LAST_MODIFIED);

    for validator in [etag, last_modified] {
        let resumed = instance
            .browser
            .get_with_headers(&url, &[(RANGE, "bytes=4-"), (IF_RANGE, validator)])
            .await;
        assert_eq!(resumed.status, StatusCode::PARTIAL_CONTENT, "{resumed:?}");
        assert_eq!(resumed.bytes, b"456789");
    }
    let unchanged = instance
        .browser
        .get_with_headers(&url, &[(IF_NONE_MATCH, etag)])
        .await;
    assert_eq!(unchanged.status, StatusCode::NOT_MODIFIED, "{unchanged:?}");
    assert!(!unchanged.headers.contains_key(CONTENT_DISPOSITION));

    // A smaller file replaces it, which ends before the second range
    let path = instance.movies.path().join("Example Movie.mkv");
    fs::write(&path, b"abcdef").unwrap();
    let an_hour_ago = SystemTime::now() - Duration::from_hours(1);
    let file = File::options().write(true).open(&path).unwrap();
    file.set_modified(an_hour_ago).unwrap();
    for range in ["bytes=4-", "bytes=8-"] {
        for validator in [etag, last_modified] {
            let restarted = instance
                .browser
                .get_with_headers(&url, &[(RANGE, range), (IF_RANGE, validator)])
                .await;
            assert_eq!(restarted.status, StatusCode::OK, "{restarted:?}");
            assert_eq!(restarted.bytes, b"abcdef");
        }
    }
}

#[database_test]
async fn refuses_a_token_that_isnt_the_files_or_whose_session_ended(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let media_file_id = instance.add_file("Example Movie.mkv").await;
    let other_file_id = instance.add_file("Example Movie - 4K.mkv").await;
    let url = instance.download_url(media_file_id).await;
    let (path, token) = url.split_once("?token=").unwrap();
    let other_url = instance.download_url(other_file_id).await;
    let (_, other_token) = other_url.split_once("?token=").unwrap();
    let tampered_token: String = token.chars().rev().collect();

    // The browser is signed in, which gives no access without the token
    let without_token = instance.browser.get(path).await;
    assert_eq!(
        without_token.status,
        StatusCode::BAD_REQUEST,
        "{without_token:?}"
    );
    for refused_token in [other_token, &tampered_token] {
        let response = instance
            .browser
            .get(&format!("{path}?token={refused_token}"))
            .await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{response:?}");
    }

    support::expire_sessions(&instance.db, instance.user.id).await;
    let after_session = instance.phone_browser().get(&url).await;
    assert_eq!(
        after_session.status,
        StatusCode::UNAUTHORIZED,
        "{after_session:?}"
    );
}

#[database_test]
async fn sends_an_ebook_under_its_own_name(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let media_file_id = instance.add_ebook("Example Book.epub").await;
    let url = instance.download_url(media_file_id).await;

    let response = instance.phone_browser().get(&url).await;

    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    assert_eq!(response.bytes, FILE_BYTES);
    assert_eq!(header(&response, &CONTENT_TYPE), "application/epub+zip");
    assert_eq!(
        header(&response, &CONTENT_DISPOSITION),
        "attachment; filename=\"Example Book.epub\"; filename*=UTF-8''Example%20Book.epub",
    );
}

#[database_test]
async fn answers_not_found_for_a_file_that_is_gone(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let gone = instance.add_file("Gone.mkv").await;
    let removed = instance.add_file("Removed.mkv").await;
    let gone_url = instance.download_url(gone).await;
    let removed_url = instance.download_url(removed).await;

    fs::remove_file(instance.movies.path().join("Gone.mkv")).unwrap();
    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        removed as MediaFileId
    )
    .execute(&instance.db)
    .await
    .unwrap();
    for url in [gone_url, removed_url] {
        let response = instance.browser.get(&url).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
        assert_eq!(response.body["code"], "not_in_library");
    }
}

#[database_test]
async fn answers_not_found_once_the_file_is_unmatched(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let video = instance.add_file("Example Movie.mkv").await;
    let ebook = instance.add_ebook("Example Book.epub").await;

    for media_file_id in [video, ebook] {
        let url = instance.download_url(media_file_id).await;
        sqlx::query!(
            "DELETE FROM media_file_parts WHERE media_file_id = $1",
            media_file_id as MediaFileId,
        )
        .execute(&instance.db)
        .await
        .unwrap();

        let response = instance.browser.get(&url).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND, "{response:?}");
        assert_eq!(response.body["code"], "not_in_library");
    }
}

#[database_test]
async fn reports_a_file_it_cant_read_without_its_path(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let media_file_id = instance.add_file("Example Movie.mkv").await;
    let url = instance.download_url(media_file_id).await;
    let path = instance.movies.path().join("Example Movie.mkv");
    fs::set_permissions(&path, Permissions::from_mode(0o000)).unwrap();

    let request = Request::get(&url).body(Body::empty()).unwrap();
    let router = watch_club::router(instance.context.clone());
    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let logged = response
        .extensions()
        .get::<Arc<anyhow::Error>>()
        .map(|error| format!("{error:#}"))
        .unwrap();
    assert!(logged.contains(&media_file_id.to_string()), "{logged}");
    assert!(!logged.contains("Example Movie"), "{logged}");
    let answer = instance.browser.get(&url).await;
    assert_eq!(answer.body["code"], "internal_error");
    assert!(!answer.body.to_string().contains("Example Movie"));
}

#[database_test]
async fn lets_the_server_stop_during_a_download(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let media_file_id = instance.add_file("Example Movie.mkv").await;
    let url = instance.download_url(media_file_id).await;
    // Larger than what the connection holds, and sparse, so it takes no time to write
    let file = File::create(instance.movies.path().join("Example Movie.mkv")).unwrap();
    file.set_len(1 << 30).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let shutdown = instance.context.shutdown.clone();
    let server = axum::serve(listener, watch_club::router(instance.context.clone()))
        .with_graceful_shutdown(shutdown.clone().cancelled_owned());
    let server = tokio::spawn(server.into_future());
    let mut download = reqwest::get(format!("http://{address}{url}"))
        .await
        .unwrap();
    download.chunk().await.unwrap().unwrap();

    shutdown.cancel();

    let interrupted = loop {
        match download.chunk().await {
            Ok(Some(_)) => {}
            Ok(None) => break false,
            Err(_) => break true,
        }
    };
    assert!(interrupted, "the browser has to see that bytes are missing");
    timeout(Duration::from_secs(5), server)
        .await
        .expect("the server stops")
        .unwrap()
        .unwrap();
}
