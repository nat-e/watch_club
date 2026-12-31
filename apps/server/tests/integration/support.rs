//! Test data, inserted directly, and the client that calls the API.

mod client;
mod database;
pub mod fake_hardcover;
pub mod fake_mail_server;
mod fake_screens;
pub mod fake_servarr;
pub mod fake_sportarr;
pub mod fake_tmdb;
pub mod images;
pub mod videos;

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use axum::http::StatusCode;
use secrecy::ExposeSecret;
use serde::Serialize;
use serde_json::json;
use sqlx::postgres::PgBindIterExt;
use tokio::time;
use tokio_util::sync::CancellationToken;
use watch_club::{
    AppContext, AppsSentry,
    api_client::HttpClient,
    changes::Changes,
    db::Pool,
    domain::{
        accounts::{
            app_sign_in_links,
            invitations::InvitationId,
            preferences::{AudioLanguage, Locale, TrackLanguage, UserPreferences},
            profile_pictures::{self, ProfilePictureFiles, ProfilePictureId},
            sessions,
            users::{self, CurrentUser, UserId},
        },
        contents::{
            ContentId, ContentType, MediaId, MediaType,
            metadata::{MetadataProvider, MetadataProviders},
        },
        conversations::{self, ConversationId, MessageText},
        library::media_files::{MediaFileId, WholeReads},
        mail_server,
        playback::{MarkerKind, MarkerSearch, PlayingTracks, Streams, Thumbnails},
        playback_sessions::{
            self, PlayOutcome, PlayerSnapshot, Screen, ScreenConnection, ScreenKind, ScreenReport,
            ScreenTicket, Screens, ShownPlayback,
        },
        requests::{self, RequestableContents},
        sources::{
            self, SourceId,
            servarr::{CommonServarrConfiguration, QualityProfile, ServarrAppKind},
        },
    },
    utils::encryption::{EncryptedSecret, EncryptionKey},
};

pub use self::{
    client::{Client, Response},
    database::TestDatabase,
    fake_hardcover::FakeHardcover,
    fake_mail_server::FakeMailServer,
    fake_screens::{FakeScreen, ScreenServer},
    fake_servarr::FakeServarr,
    fake_sportarr::FakeSportarr,
    fake_tmdb::FakeTmdb,
};

/// Every test User's password
pub const PASSWORD: &str = "passw0rd";

/// Hashes of `PASSWORD` that the Elixir app's `bcrypt_elixir` made, with each of its prefixes
pub const BCRYPT_2A_HASH: &str = "$2a$04$V6.jkdMUfc7RX7NNsV0OvO5VNdADckLYqMZ5Hed4/MJffqMd/gjrO";
pub const BCRYPT_2B_HASH: &str = "$2b$04$G84dDzsZvRPsfFFF2sH07OmZDW.0lXx6hMhxzXB85X8eOTxVGteve";

/// The key the test apps encrypt the secrets they store with
pub const ENCRYPTION_KEY: &str = "q5OMH0wWDIQnaWrTU+zAPahOTWVdTpqo8uUpKzVZ1Ag=";

/// The IDs of two Screens of a User, on two of their devices
pub const PHONE: &str = "0b9d2f4e-6a1c-4d38-8e57-1f2a3b4c5d6e";
pub const LAPTOP: &str = "7c3e5a90-2b4d-4f61-8a09-9e8d7c6b5a4f";

/// A database URL nothing listens on, so a server that gets past its settings fails fast
pub const UNREACHABLE_DATABASE_URL: &str = "postgres://localhost:1/watch_club";

/// Runs the server's binary with only these environment variables, as tests can't change their
/// own process's variables without `unsafe`, and returns what it printed when it failed to start. It
/// runs in a folder of its own, where it can make its default data folder.
pub fn server_startup_error(vars: &[(&str, &str)]) -> String {
    let working_directory = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watch_club"))
        .current_dir(&working_directory)
        .env_clear()
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    assert!(!output.status.success());
    String::from_utf8(output.stderr).unwrap()
}

/// Returns the key the test apps encrypt the secrets they store with, `ENCRYPTION_KEY`.
pub fn encryption_key() -> EncryptionKey {
    EncryptionKey::from_base64(ENCRYPTION_KEY).unwrap()
}

/// Returns a key other than `ENCRYPTION_KEY`, as when the host changed it: it can't decrypt the
/// secrets that the test apps stored.
pub fn another_encryption_key() -> EncryptionKey {
    EncryptionKey::from_base64("fRBMVNwYcSGHtIBQQ9gNFrz7cnWZsvMBYFxufHx2N+k=").unwrap()
}

/// Returns the connections that the test apps call other services through. Each test gets its own,
/// as connections don't outlive the test's runtime.
pub fn http_client() -> HttpClient {
    HttpClient::new().unwrap()
}

/// Returns the API key that the Source with this ID saved, as the table stores it.
pub async fn saved_api_key(db: &Pool, source_id: &str) -> EncryptedSecret {
    sqlx::query_scalar!(
        r#"SELECT api_key_encrypted AS "api_key!" FROM sources WHERE id = $1::text::uuid"#,
        source_id,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Returns the context a test app runs with: this database, an Instance with the default settings,
/// Metadata Providers that nothing answers, and the tests' `ENCRYPTION_KEY`. It lets Users request
/// every Content, unlike the server's default.
pub async fn app_context(db: &Pool) -> AppContext {
    app_context_with(db, unreachable_metadata_providers()).await
}

/// Returns the context a test app runs with, which finds Content at these Metadata Providers. It lets
/// Users request every Content, unlike the server's default.
#[expect(
    clippy::unused_async,
    reason = "nearly every test waits for it, here or through `app_context` and `Client`"
)]
pub async fn app_context_with(db: &Pool, metadata_providers: MetadataProviders) -> AppContext {
    let changes = Changes::new(CancellationToken::new());
    AppContext {
        db: db.clone(),
        apps_sentry: AppsSentry {
            web_dsn: None,
            mobile_dsn: None,
            environment: "production".into(),
        },
        metadata_providers,
        encryption_key: encryption_key(),
        requestable_contents: RequestableContents::All,
        profile_picture_files: ProfilePictureFiles::in_data_folder(&temporary_folder()),
        streams: streams(db),
        thumbnails: Thumbnails::in_data_folder(&temporary_folder(), CancellationToken::new()),
        marker_search: MarkerSearch::in_data_folder(&temporary_folder(), CancellationToken::new()),
        whole_reads: WholeReads::new(CancellationToken::new()),
        http_client: http_client(),
        screens: Screens::new(changes.clone()),
        changes,
        shutdown: CancellationToken::new(),
    }
}

/// Returns the path of a folder of the caller's own, which nothing made yet. Removing the worktree
/// deletes it.
pub fn temporary_folder() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(uuid::Uuid::new_v4().to_string())
}

/// Returns the streams of a test, in a cache folder of its own, which is only made when the test
/// plays something.
fn streams(db: &Pool) -> Streams {
    Streams::in_cache_folder(db.clone(), &temporary_folder())
}

/// Returns the Metadata Providers of an instance whose calls to them fail, as nothing answers them.
pub fn unreachable_metadata_providers() -> MetadataProviders {
    MetadataProviders {
        tmdb: fake_tmdb::unreachable(),
        sportarr: fake_sportarr::unreachable(),
        hardcover: fake_hardcover::unreachable(),
    }
}

/// Creates a User who signs in with `PASSWORD`, with a new User's preferences in English.
pub async fn create_user(db: &Pool, username: &str) -> CurrentUser {
    insert_user(db, username, false).await
}

/// Creates the Instance Administrator, who signs in with `PASSWORD`.
pub async fn create_instance_administrator(db: &Pool) -> CurrentUser {
    insert_user(db, "admin", true).await
}

/// Creates the Instance Administrator, and returns a client signed in as them.
pub async fn admin_browser(db: &Pool) -> Client {
    let admin = create_instance_administrator(db).await;
    let mut browser = Client::new(db).await;
    browser.sign_in(&admin).await;
    browser
}

/// Creates a User, and returns a client signed in as them.
pub async fn user_browser(db: &Pool, username: &str) -> Client {
    let user = create_user(db, username).await;
    let mut browser = Client::new(db).await;
    browser.sign_in(&user).await;
    browser
}

/// Has the Instance send its emails through the fake mail server.
pub async fn set_up_mail_server(db: &Pool, server: &FakeMailServer) {
    mail_server::set_up(&app_context(db).await, server.domain_settings())
        .await
        .unwrap();
}

/// Connects a Kindle for the signed-in User of `browser`, and returns its ID.
pub async fn connect_kindle(browser: &mut Client, address: &str) -> String {
    let kindle = json!({ "address": address, "name": null });
    let connected = browser.post("/api/me/kindles", kindle).await;
    assert_eq!(connected.status, StatusCode::CREATED, "{connected:?}");
    connected.body["id"].as_str().unwrap().to_owned()
}

async fn insert_user(db: &Pool, username: &str, is_instance_administrator: bool) -> CurrentUser {
    let preferences = UserPreferences::new(Locale::EnUs);
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO users (
            username, password_hash, locale, audio_language, subtitle_language,
            languages_without_subtitles, prefers_sdh, is_instance_administrator
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id
        "#,
        username,
        password_auth::generate_hash(PASSWORD),
        preferences.locale as Locale,
        preferences.audio_language as AudioLanguage,
        preferences.subtitle_language as Option<TrackLanguage>,
        preferences.languages_without_subtitles.iter().bind_iter() as _,
        preferences.prefers_sdh,
        is_instance_administrator,
    )
    .fetch_one(db)
    .await
    .unwrap();
    CurrentUser {
        id,
        username: username.to_owned(),
        profile_picture_id: None,
        is_instance_administrator,
        preferences,
    }
}

/// Returns the hash of the User's password, as the table stores it.
pub async fn saved_password_hash(db: &Pool, user_id: UserId) -> String {
    sqlx::query_scalar!(
        "SELECT password_hash FROM users WHERE id = $1",
        user_id as UserId,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Gives the User this password hash, such as one that the Elixir app made.
pub async fn set_password_hash(db: &Pool, user_id: UserId, password_hash: &str) {
    sqlx::query!(
        "UPDATE users SET password_hash = $2 WHERE id = $1",
        user_id as UserId,
        password_hash,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Gives the User a Profile Picture, and returns its ID.
pub async fn give_profile_picture(context: &AppContext, user_id: UserId) -> ProfilePictureId {
    profile_pictures::set(context, user_id, images::png(&images::plain(images::RED)))
        .await
        .unwrap()
        .profile_picture_id
        .unwrap()
}

/// Ends the User's sessions as if their lifetime had run out.
pub async fn expire_sessions(db: &Pool, user_id: UserId) {
    sqlx::query!(
        "UPDATE sessions SET expires_at = now() - interval '1 second' WHERE user_id = $1",
        user_id as UserId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Creates an Invitation with this code, which works for a week, and returns its ID.
pub async fn create_invitation(db: &Pool, code: &str, max_uses: Option<i64>) -> InvitationId {
    sqlx::query_scalar!(
        r#"
        INSERT INTO invitations (code, max_uses, expires_at)
        VALUES ($1, $2, now() + interval '7 days')
        RETURNING id
        "#,
        code,
        max_uses,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Makes the Invitation expire, as if its time had run out.
pub async fn expire_invitation(db: &Pool, invitation_id: InvitationId) {
    sqlx::query!(
        "UPDATE invitations SET expires_at = now() - interval '1 second' WHERE id = $1",
        invitation_id as InvitationId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Creates an App Sign-In Link for the User, as they do in the web app, and returns its token.
pub async fn create_app_sign_in_link(db: &Pool, user_id: UserId) -> String {
    let token = app_sign_in_links::create(&app_context(db).await, user_id)
        .await
        .unwrap();
    token.expose_secret().to_owned()
}

/// Makes the User's App Sign-In Link expire, as if its time had run out.
pub async fn expire_app_sign_in_link(db: &Pool, user_id: UserId) {
    sqlx::query!(
        "UPDATE app_sign_in_links SET expires_at = now() - interval '1 second' WHERE user_id = $1",
        user_id as UserId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Creates a Password Reset Link for the User, as the Instance Administrator does, and returns its
/// token.
pub async fn create_password_reset_link(db: &Pool, user_id: UserId) -> String {
    let token = users::create_password_reset_link(&app_context(db).await, user_id)
        .await
        .unwrap();
    token.expose_secret().to_owned()
}

/// Makes the User's Password Reset Link expire, as if its time had run out.
pub async fn expire_password_reset_link(db: &Pool, user_id: UserId) {
    sqlx::query!(
        "UPDATE password_reset_links SET expires_at = now() - interval '1 second' WHERE user_id = $1",
        user_id as UserId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Saves a Content of the type, with this External ID and title in every Locale, released on this
/// day, such as `2003-10-08`, and returns its ID. A Movie, a Sports Event or a Book gets its one
/// Media, and a TV Show none.
pub async fn create_content(
    db: &Pool,
    content_type: ContentType,
    external_id: &str,
    title: &str,
    release_date: Option<&str>,
) -> ContentId {
    let metadata_provider = content_type.metadata_provider();
    let catalog = match metadata_provider {
        MetadataProvider::Tmdb => "tmdb",
        MetadataProvider::Sportarr => "sportarr",
        MetadataProvider::Hardcover => "hardcover",
    };
    sqlx::query_scalar!(
        r#"
        WITH content AS (
            INSERT INTO contents (
                content_type, metadata_provider, external_ids, original_title, release_date,
                genres, metadata_refreshed_at
            )
            VALUES ($1, $2, jsonb_build_object($3::text, $4::text), $5, $6::text::date, '{}', now())
            RETURNING id, content_type
        ),
        localizations AS (
            INSERT INTO content_localizations (content_id, locale, title)
            SELECT content.id, locale, $5
            FROM content, unnest(enum_range(NULL::locale)) AS locale
        ),
        media AS (
            INSERT INTO media (content_id, media_type)
            SELECT id, CASE content_type WHEN 'book' THEN 'ebook' ELSE content_type::text END::media_type
            FROM content
            WHERE content_type <> 'tv_show'
        )
        SELECT id FROM content
        "#,
        content_type as ContentType,
        metadata_provider as MetadataProvider,
        catalog,
        external_id,
        title,
        release_date,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Brings the Content into the Library, as an import does: a Media File of a Filesystem Source
/// holds a Part of its first Media, and the Content joins the Library now, unless it already had.
/// Returns that Media, which Play opens.
pub async fn add_to_library(db: &Pool, content_id: ContentId) -> MediaId {
    let first_media = sqlx::query!(
        r#"
        SELECT id AS "id: MediaId", media_type AS "media_type: MediaType"
        FROM media
        WHERE content_id = $1
        ORDER BY group_number, number_in_group
        LIMIT 1
        "#,
        content_id as ContentId,
    )
    .fetch_one(db)
    .await
    .unwrap();

    let source_id = create_filesystem_source(db, first_media.media_type).await;
    let media_file_id = create_media_file(db, source_id, "movie.mkv").await;
    hold_part(db, media_file_id, first_media.id, 1).await;

    sqlx::query!(
        r#"
        UPDATE contents
        SET added_to_library_at = coalesce(added_to_library_at, now())
        WHERE id = $1
        "#,
        content_id as ContentId,
    )
    .execute(db)
    .await
    .unwrap();

    first_media.id
}

/// Returns the oldest Media File that holds a Part of the Media.
pub async fn media_file_of(db: &Pool, media_id: MediaId) -> MediaFileId {
    sqlx::query_scalar!(
        r#"
        SELECT f.media_file_id AS "media_file_id: MediaFileId"
        FROM media_file_parts f
        JOIN media_parts p ON p.id = f.media_part_id
        WHERE p.media_id = $1
        ORDER BY f.media_file_id
        LIMIT 1
        "#,
        media_id as MediaId,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Has the User request the Content, which a Source can download: `downloader_source`'s.
pub async fn request_content(db: &Pool, user_id: UserId, content_id: ContentId) {
    downloader_source(db, content_id).await;
    requests::request_content(&app_context(db).await, user_id, content_id)
        .await
        .unwrap();
}

/// Has a Source of the app that downloads the Content's type show its Content Request Downloaded,
/// as Radarr does once it has the Movie's file, so that the refresh of Content Requests completes it
/// once the Content is in the Library. Nothing calls the Source's app: a Downloaded Source Request
/// isn't followed.
pub async fn finish_download(db: &Pool, content_id: ContentId) {
    let source_id = downloader_source(db, content_id).await;
    sqlx::query!(
        r#"
        INSERT INTO source_requests (content_id, source_id, item_id, download_state)
        VALUES ($1, $2, 1, 'downloaded')
        "#,
        content_id as ContentId,
        source_id as SourceId,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Returns the oldest Source of the app that downloads the Content's type. Without any, creates one
/// that has no app at its URL.
async fn downloader_source(db: &Pool, content_id: ContentId) -> SourceId {
    let content_type = sqlx::query_scalar!(
        r#"SELECT content_type AS "content_type: ContentType" FROM contents WHERE id = $1"#,
        content_id as ContentId,
    )
    .fetch_one(db)
    .await
    .unwrap();
    let app = ServarrAppKind::downloader_of(content_type);

    let source = sources::list(db)
        .await
        .unwrap()
        .into_iter()
        .find(|source| source.source_type() == app.into());
    match source {
        Some(source) => source.id(),
        None => create_unreachable_app_source(db, app).await,
    }
}

/// Creates a Source of the app, with no app at its URL, and returns its ID.
pub async fn create_unreachable_app_source(db: &Pool, app: ServarrAppKind) -> SourceId {
    let common = CommonServarrConfiguration {
        url: "http://localhost:1".parse().unwrap(),
        quality_profile: QualityProfile {
            id: 1,
            name: "Any".to_owned(),
        },
        root_folder_path: "/downloads".to_owned(),
        local_root_folder_path: None,
    };
    sources::servarr::create(
        &app_context(db).await,
        fake_servarr::configuration_of(app, common),
        &fake_servarr::API_KEY.into(),
    )
    .await
    .unwrap()
    .id()
}

/// Creates a Source of the fake app, and returns its ID.
pub async fn create_app_source(db: &Pool, app: &FakeServarr) -> SourceId {
    watch_club::domain::sources::servarr::create(
        &app_context(db).await,
        app.source_configuration(),
        &app.api_key(),
    )
    .await
    .unwrap()
    .id()
}

/// Creates a Filesystem Source of the Media Type, of the folder `/media`, and returns its ID.
pub async fn create_filesystem_source(db: &Pool, media_type: MediaType) -> SourceId {
    sqlx::query_scalar!(
        r#"
        INSERT INTO sources (source_type, media_type, path)
        VALUES ('filesystem', $1, '/media')
        RETURNING id
        "#,
        media_type as MediaType,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Saves an Unmatched Media File of the Source at the path, a video of 2 hours in 1080p with two
/// Keyframes, as an import does, and returns its ID.
pub async fn create_media_file(db: &Pool, source_id: SourceId, path: &str) -> MediaFileId {
    sqlx::query_scalar!(
        r#"
        WITH media_file AS (
            INSERT INTO media_files (
                source_id, path, size, modified_at, changed_at, format, duration, bit_rate,
                keyframe_times, keyframe_bytes
            )
            VALUES ($1, $2, 4000000000, now(), now(), 'matroska,webm', interval '2 hours', 4444444,
                ARRAY[0, 6], ARRAY[500, 500])
            RETURNING id
        )
        INSERT INTO video_tracks (media_file_id, stream_index, codec, width, height, is_default)
        SELECT id, 0, 'h264', 1920, 1080, true
        FROM media_file
        RETURNING media_file_id AS "id: MediaFileId"
        "#,
        source_id as SourceId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Saves an Unmatched ebook of the Source at the path, which has none of what a video's Media File
/// has, and returns its ID.
pub async fn create_ebook_file(db: &Pool, source_id: SourceId, path: &str) -> MediaFileId {
    sqlx::query_scalar!(
        r#"
        INSERT INTO media_files (source_id, path, size, modified_at, changed_at, format)
        VALUES ($1, $2, 1000000, now(), now(), 'epub')
        RETURNING id AS "id: MediaFileId"
        "#,
        source_id as SourceId,
        path,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Marks the Text Track as a Forced Text Track.
pub async fn mark_as_forced(db: &Pool, text_track_id: &str) {
    sqlx::query!(
        "UPDATE text_tracks SET is_forced = true WHERE id = $1::text::uuid",
        text_track_id,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Saves the tracks of the Media File: an H.264 video of this height, which plays at 5 Mbit/s, and
/// Audio Tracks and Text Tracks in these languages.
pub async fn create_tracks(
    db: &Pool,
    media_file_id: MediaFileId,
    height: i32,
    audio_languages: &[&str],
    text_languages: &[&str],
) {
    let owned =
        |languages: &[&str]| -> Vec<String> { languages.iter().map(ToString::to_string).collect() };
    sqlx::query!(
        r#"
        WITH video AS (
            INSERT INTO video_tracks (
                media_file_id, stream_index, codec, profile, level, width, height, frame_rate,
                bit_rate, bit_depth, is_default
            )
            VALUES ($1, 0, 'h264', 'High', 40, $2 * 16 / 9, $2, 24, 4000000, 8, true)
            -- In place of the one that `create_media_file` gave it
            ON CONFLICT (media_file_id, stream_index) DO UPDATE
            SET profile = excluded.profile, level = excluded.level, width = excluded.width,
                height = excluded.height, frame_rate = excluded.frame_rate,
                bit_rate = excluded.bit_rate, bit_depth = excluded.bit_depth
        ),
        audio AS (
            INSERT INTO audio_tracks (
                media_file_id, stream_index, codec, language, channels, is_default, is_commentary,
                is_audio_description
            )
            SELECT $1, number, 'aac', language, 2, number = 1, false, false
            FROM unnest($3::text[]) WITH ORDINALITY AS a (language, number)
        ),
        -- Its Keyframes are at 0 and 6 seconds: the bytes between them, then those of the rest
        bytes AS (
            UPDATE media_files
            SET keyframe_bytes = ARRAY[
                5000000 / 8 * 6, (5000000 / 8 * (extract(epoch FROM duration) - 6))::bigint
            ]
            WHERE id = $1
        )
        INSERT INTO text_tracks (
            media_file_id, stream_index, codec, language, is_default, is_forced, is_sdh
        )
        SELECT $1, 100 + number, 'subrip', language, false, false, false
        FROM unnest($4::text[]) WITH ORDINALITY AS t (language, number)
        "#,
        media_file_id as MediaFileId,
        height,
        &owned(audio_languages),
        &owned(text_languages),
    )
    .execute(db)
    .await
    .unwrap();
}

/// Saves the Markers of the Media File as its file is now, as a search of its chapters does: the kind
/// of each, with the seconds it starts and ends at.
pub async fn create_markers(
    db: &Pool,
    media_file_id: MediaFileId,
    markers: &[(MarkerKind, f64, f64)],
) {
    let kinds: Vec<MarkerKind> = markers.iter().map(|it| it.0).collect();
    let starts: Vec<f64> = markers.iter().map(|it| it.1).collect();
    let ends: Vec<f64> = markers.iter().map(|it| it.2).collect();
    sqlx::query!(
        r#"
        WITH search AS (
            INSERT INTO marker_searches (media_file_id, size, modified_at, has_fingerprints)
            SELECT id, size, modified_at, true FROM media_files WHERE id = $1
            RETURNING media_file_id
        )
        INSERT INTO markers (media_file_id, kind, source, start_seconds, end_seconds)
        SELECT media_file_id, kind, 'chapter', start_seconds, end_seconds
        FROM search, unnest($2::marker_kind[], $3::float8[], $4::float8[])
            AS found (kind, start_seconds, end_seconds)
        "#,
        media_file_id as MediaFileId,
        &kinds as &[MarkerKind],
        &starts,
        &ends,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Makes the Media File hold the Part with this number of the Media, which it creates unless it
/// exists.
pub async fn hold_part(db: &Pool, media_file_id: MediaFileId, media_id: MediaId, number: i32) {
    sqlx::query!(
        r#"
        WITH part AS (
            INSERT INTO media_parts (media_id, number)
            VALUES ($2, $3)
            ON CONFLICT (media_id, number) DO UPDATE SET number = excluded.number
            RETURNING id
        )
        INSERT INTO media_file_parts (media_file_id, media_part_id)
        SELECT $1, id FROM part
        "#,
        media_file_id as MediaFileId,
        media_id as MediaId,
        number,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Returns the IDs of the Content's Media, in order, such as a TV Show's Episodes by season and
/// number.
pub async fn media_ids(db: &Pool, content_id: ContentId) -> Vec<MediaId> {
    sqlx::query_scalar!(
        "SELECT id FROM media WHERE content_id = $1 ORDER BY group_number, number_in_group",
        content_id as ContentId,
    )
    .fetch_all(db)
    .await
    .unwrap()
}

/// Adds TV Show Episodes to the TV Show, each in its season with its number, titled in every
/// Locale, and returns their IDs, in the same order.
pub async fn add_episodes(
    db: &Pool,
    tv_show_id: ContentId,
    episodes: &[(i32, i32, &str)],
) -> Vec<MediaId> {
    let mut media_ids = Vec::new();
    for (season, number, title) in episodes {
        let media_id = sqlx::query_scalar!(
            r#"
            WITH episode AS (
                INSERT INTO media (content_id, media_type, group_number, number_in_group)
                VALUES ($1, 'tv_show_episode', $2, $3)
                RETURNING id
            ),
            localizations AS (
                INSERT INTO media_localizations (media_id, locale, title)
                SELECT episode.id, locale, $4
                FROM episode, unnest(enum_range(NULL::locale)) AS locale
            )
            SELECT id FROM episode
            "#,
            tv_show_id as ContentId,
            season,
            number,
            title,
        )
        .fetch_one(db)
        .await
        .unwrap();
        media_ids.push(media_id);
    }
    media_ids
}

/// Sets the day the Media comes out, such as `2017-03-07`.
pub async fn set_release_date(db: &Pool, media_id: MediaId, release_date: &str) {
    sqlx::query!(
        "UPDATE media SET release_date = $2::text::date WHERE id = $1",
        media_id as MediaId,
        release_date,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Adds a season 1 of Episodes that are all released to the TV Show, numbered from 1, and returns
/// their IDs.
pub async fn add_released_season(db: &Pool, tv_show_id: ContentId, count: i32) -> Vec<MediaId> {
    let episodes: Vec<_> = (1..=count).map(|number| (1, number, "Episode")).collect();
    let media_ids = add_episodes(db, tv_show_id, &episodes).await;
    for &media_id in &media_ids {
        set_release_date(db, media_id, "2017-03-07").await;
    }
    media_ids
}

/// Brings the Media, such as a TV Show Episode, into the Library, in a Media File of its own.
pub async fn add_media_to_library(db: &Pool, media_id: MediaId) {
    let media_type = sqlx::query_scalar!(
        "SELECT media_type FROM media WHERE id = $1",
        media_id as MediaId,
    )
    .fetch_one(db)
    .await
    .unwrap();
    let source_id = create_filesystem_source(db, media_type).await;
    let media_file_id = create_media_file(db, source_id, "episode.mkv").await;
    hold_part(db, media_file_id, media_id, 1).await;
}

/// Has the sender recommend the Content to the recipients, with this text, and returns the
/// Conversation it starts.
pub async fn recommend_content(
    db: &Pool,
    sender: &CurrentUser,
    content_id: ContentId,
    recipients: &[&CurrentUser],
    text: Option<&str>,
) -> ConversationId {
    let recipient_ids: Vec<UserId> = recipients.iter().map(|recipient| recipient.id).collect();
    let text = text.map(|text| MessageText::parse(text).unwrap());
    conversations::recommend_content(
        &app_context(db).await,
        sender.id,
        content_id,
        &recipient_ids,
        text,
    )
    .await
    .unwrap()
}

/// Plays the Media File on the Screen with this ID, as the signed-in User of `browser` who presses
/// Play.
pub async fn play(
    browser: &mut Client,
    screen_id: &str,
    media_file_id: impl Serialize,
) -> Response {
    let body = json!({
        "screen": { "id": screen_id, "kind": "phone", "name": "iPhone" },
        "media_file_id": media_file_id,
        "take_over": false,
    });
    browser.put("/api/me/playback-session", body).await
}

/// Has the User watch the Media File on a Screen, from another sign-in, until it's dropped.
pub async fn watch(
    context: &AppContext,
    user: &CurrentUser,
    media_file_id: MediaFileId,
) -> ScreenConnection {
    let (_, session) = sessions::sign_in(context, &user.username, PASSWORD.into())
        .await
        .unwrap();
    let ticket = ScreenTicket {
        session_id: session.id(),
        screen: a_screen(LAPTOP, ScreenKind::Browser),
        is_chromecast: false,
    };
    let played = playback_sessions::play(
        context,
        user,
        session.id(),
        ticket.screen.clone(),
        media_file_id,
        true,
    )
    .await;
    assert!(matches!(played, Ok(PlayOutcome::Here(..))), "{played:?}");

    let connection = ScreenConnection::open(context.clone(), ticket)
        .await
        .unwrap()
        .unwrap();
    let report = ScreenReport::Shown(shown(media_file_id, 60));
    assert!(connection.handle_report(report).await.unwrap());
    connection
}

/// Returns a Screen with this ID, named after its kind.
pub fn a_screen(id: &str, kind: ScreenKind) -> Screen {
    let name = match kind {
        ScreenKind::Browser => "Chrome on Mac",
        ScreenKind::Phone => "iPhone",
        ScreenKind::Tv => "Living Room",
    };
    Screen {
        id: serde_json::from_value(id.into()).unwrap(),
        kind,
        name: name.to_owned(),
    }
}

/// Returns what a Screen shows as it plays the Media File, at this second, without any track.
pub fn shown(media_file_id: MediaFileId, second: u64) -> ShownPlayback {
    ShownPlayback {
        snapshot: PlayerSnapshot {
            media_file_id,
            position: Duration::from_secs(second),
            is_paused: false,
            tracks: PlayingTracks::default(),
            quality: None,
        },
        audio_tracks: Vec::new(),
        text_tracks: Vec::new(),
        qualities: Vec::new(),
    }
}

/// Returns the Screen token of an answer to `play`.
pub fn screen_token(played: &Response) -> &str {
    played.body["screen_token"].as_str().unwrap()
}

/// Saves a position from the Screen with this token.
pub async fn save_position(
    client: &mut Client,
    screen_token: &str,
    media_file_id: impl Serialize,
    position_seconds: f64,
) {
    let position = json!({
        "media_file_id": media_file_id,
        "position_seconds": position_seconds,
    });
    let response = client
        .put_as_screen("/api/screen/position", screen_token, position)
        .await;
    assert_eq!(response.status, StatusCode::NO_CONTENT, "{response:?}");
}

/// Returns once a query of the test's database waits for another transaction to end.
pub async fn wait_for_a_blocked_query(db: &Pool) {
    let blocked = async {
        loop {
            let is_blocked = sqlx::query_scalar!(
                r#"
                SELECT EXISTS (
                    SELECT FROM pg_stat_activity
                    WHERE datname = current_database() AND wait_event = 'transactionid'
                ) AS "is_blocked!"
                "#
            )
            .fetch_one(db)
            .await
            .unwrap();
            if is_blocked {
                return;
            }
            time::sleep(Duration::from_millis(10)).await;
        }
    };
    time::timeout(Duration::from_secs(10), blocked)
        .await
        .expect("a query waits for another transaction");
}

/// Waits until the condition is true, for up to 30 seconds.
pub async fn wait_until(is_true: impl AsyncFn() -> bool) {
    let wait = async {
        while !is_true().await {
            time::sleep(Duration::from_millis(20)).await;
        }
    };
    time::timeout(Duration::from_secs(30), wait)
        .await
        .expect("it comes true within 30 seconds");
}
