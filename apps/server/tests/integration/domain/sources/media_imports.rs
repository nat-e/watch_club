//! Media Imports, through `domain::sources::media_imports`: what an import brings in from a
//! folder and from Radarr, what it skips, what it removes, and when another import can be queued.

use std::fs;

use serde_json::json;
use sqlx::PgPool;
use tempfile::TempDir;
use watch_club::{
    db::Pool,
    domain::{
        contents::MediaType,
        sources::{
            self, SourceId,
            media_imports::{self, ImportScope, QueueImportError},
        },
    },
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path},
};

use crate::support::{self, FakeServarr, FakeTmdb, fake_servarr, fake_tmdb};

/// A folder of Movies on the server, which a Source brings in.
struct MovieFolder(TempDir);

impl MovieFolder {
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

    /// Deletes a file, as someone who moved a Movie away does.
    fn delete(&self, path: &str) {
        fs::remove_file(self.0.path().join(path)).unwrap();
    }

    /// Deletes the folder itself, as an unmounted disk leaves it.
    fn unmount(&self) {
        fs::remove_dir_all(self.0.path()).unwrap();
    }
}

/// Returns the name of a video of the Movie of `fixtures/tmdb`, Amélie, whose name gives its TMDB
/// ID, such as `Amélie (2001) {tmdb-194}.mkv`.
fn amelie(file_name: &str) -> String {
    format!("{file_name} {{tmdb-{}}}.mkv", fake_tmdb::MOVIE_ID)
}

/// Creates a Filesystem Source of the Movies in the folder, and returns its ID.
async fn create_folder_source(db: &Pool, folder: &MovieFolder) -> SourceId {
    let path = AbsoluteFolder::parse(folder.path()).await.unwrap();
    sources::filesystem::create(db, MediaType::Movie, path)
        .await
        .unwrap()
        .id()
}

/// Creates a Source of the app, which downloads to the folder, and returns its ID.
async fn create_servarr_source(db: &Pool, app: &FakeServarr, folder: &MovieFolder) -> SourceId {
    let configuration = app.source_configuration_in(folder.path()).await;
    sources::servarr::create(
        db,
        &support::encryption_key(),
        app.app(),
        configuration,
        &app.api_key(),
    )
    .await
    .unwrap()
    .id()
}

/// Runs an import of the Source's files in the scope, which finds Movies at this TMDB.
async fn import(
    db: &Pool,
    tmdb: &FakeTmdb,
    source_id: SourceId,
    scope: ImportScope,
) -> anyhow::Result<()> {
    media_imports::run(
        db,
        &tmdb.metadata_providers(),
        &support::encryption_key(),
        &support::http_client(),
        source_id,
        scope,
    )
    .await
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
    let folder = MovieFolder::new();
    let video = amelie("Amélie (2001)");
    folder.write(&format!("Amélie (2001)/{video}"), "a video");
    folder.write("Amélie (2001)/Amélie (2001) {tmdb-194}.en.srt", "subtitles");
    // Not a Movie of its own
    folder.write("Amélie (2001)/Amélie (2001)-trailer.mkv", "a trailer");
    folder.write("Amélie (2001)/Extras/Making of.mkv", "an extra");
    folder.write(".hidden/Amélie (2001).mkv", "a hidden copy");
    let source_id = create_folder_source(&db, &folder).await;

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [(format!("Amélie (2001)/{video}"), true)]
    );
    assert_eq!(
        subtitle_files(&db, source_id).await,
        ["Amélie (2001)/Amélie (2001) {tmdb-194}.en.srt"]
    );
}

#[database_test]
async fn imports_a_file_whose_movie_it_doesnt_find_as_unmatched(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    answer_empty_search(&tmdb).await;
    let folder = MovieFolder::new();
    folder.write("Home video (2024).mkv", "a video");
    let source_id = create_folder_source(&db, &folder).await;

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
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
    let folder = MovieFolder::new();
    folder.write(&amelie("Amélie (2001)"), "a video");
    folder.write("Home video (2024).mkv", "a video");
    let source_id = create_folder_source(&db, &folder).await;

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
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
    let folder = MovieFolder::new();
    let video = amelie("Amélie (2001)");
    folder.write(&video, "a video");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    // A file the import leaves alone keeps the Part this takes away
    unlink_parts(&db, source_id).await;

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video, false)]);
}

#[database_test]
async fn imports_every_file_again_with_the_scope_all(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = MovieFolder::new();
    let video = amelie("Amélie (2001)");
    folder.write(&video, "a video");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    unlink_parts(&db, source_id).await;

    import(&db, &tmdb, source_id, ImportScope::All)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video, true)]);
}

#[database_test]
async fn imports_a_file_that_changed_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = MovieFolder::new();
    let video = amelie("Amélie (2001)");
    folder.write(&video, "a video");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    unlink_parts(&db, source_id).await;
    folder.write(&video, "a video in another quality");

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video.clone(), true)]);
    assert_eq!(
        saved_size(&db, source_id, &video).await,
        i64::try_from("a video in another quality".len()).unwrap()
    );
}

#[database_test]
async fn saves_the_subtitle_files_that_changed_without_matching_their_video_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = MovieFolder::new();
    let video = amelie("Amélie (2001)");
    folder.write(&video, "a video");
    folder.write("Amélie (2001) {tmdb-194}.en.srt", "subtitles");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    unlink_parts(&db, source_id).await;
    // Bazarr downloaded another language and replaced the first one
    folder.write("Amélie (2001) {tmdb-194}.fr.srt", "des sous-titres");
    folder.write("Amélie (2001) {tmdb-194}.en.srt", "other subtitles");

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(
        subtitle_files(&db, source_id).await,
        [
            "Amélie (2001) {tmdb-194}.en.srt",
            "Amélie (2001) {tmdb-194}.fr.srt",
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
    let folder = MovieFolder::new();
    folder.write(&amelie("Amélie (2001)"), "a video");
    folder.write("Amélie (2001) {tmdb-194}.en.srt", "subtitles");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    folder.delete("Amélie (2001) {tmdb-194}.en.srt");

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(subtitle_files(&db, source_id).await, Vec::<String>::new());
}

#[database_test]
async fn removes_the_media_files_that_are_gone_from_disk(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = MovieFolder::new();
    let kept = amelie("Amélie (2001)");
    let deleted = amelie("Amélie (2001) - other cut");
    folder.write(&kept, "a video");
    folder.write(&deleted, "another video");
    folder.write("Amélie (2001) - other cut {tmdb-194}.en.srt", "subtitles");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    folder.delete(&deleted);

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(kept, true)]);
    assert_eq!(subtitle_files(&db, source_id).await, Vec::<String>::new());
}

#[database_test]
async fn removes_no_file_when_the_source_lists_none(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = MovieFolder::new();
    let video = amelie("Amélie (2001)");
    folder.write(&video, "a video");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    folder.delete(&video);

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, [(video, true)]);
}

#[database_test]
async fn stops_and_removes_no_file_when_the_folder_is_gone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let folder = MovieFolder::new();
    let video = amelie("Amélie (2001)");
    folder.write(&video, "a video");
    let source_id = create_folder_source(&db, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    folder.unmount();

    let result = import(&db, &tmdb, source_id, ImportScope::NewAndChanged).await;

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
    let folder = MovieFolder::new();
    folder.write("Amélie (2001)/Amélie (2001).mkv", "a video");
    folder.write("Amélie (2001)/Amélie (2001).en.srt", "subtitles");
    folder.write("Other (2001)/Other (2001).mkv", "another video");
    let mut on_another_profile = fake_servarr::movie(
        fake_tmdb::MOVIE_ID,
        "Other",
        2001,
        "Other (2001)/Other (2001).mkv",
    );
    on_another_profile["qualityProfileId"] = json!(1);
    radarr
        .answer_movies(vec![
            fake_servarr::movie(
                fake_tmdb::MOVIE_ID,
                "Amélie",
                2001,
                "Amélie (2001)/Amélie (2001).mkv",
            ),
            on_another_profile,
            json!({
                "id": 7, "tmdbId": 7, "title": "Not downloaded", "year": 2001, "hasFile": false,
                "qualityProfileId": 4, "rootFolderPath": fake_servarr::ROOT_FOLDER,
                "movieFile": null,
            }),
            json!({
                "id": 8, "tmdbId": 8, "title": "Another Library", "year": 2001, "hasFile": true,
                "qualityProfileId": 4, "rootFolderPath": "/other-movies",
                "movieFile": {"path": "/other-movies/Another Library (2001).mkv"},
            }),
        ])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Amélie (2001)/Amélie (2001).mkv".to_owned(), true)]
    );
    assert_eq!(
        subtitle_files(&db, source_id).await,
        ["Amélie (2001)/Amélie (2001).en.srt"]
    );
}

#[database_test]
async fn skips_a_file_radarr_lists_that_isnt_on_disk(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = MovieFolder::new();
    folder.write("Amélie (2001)/Amélie (2001).mkv", "a video");
    radarr
        .answer_movies(vec![
            fake_servarr::movie(
                fake_tmdb::MOVIE_ID,
                "Amélie",
                2001,
                "Amélie (2001)/Amélie (2001).mkv",
            ),
            fake_servarr::movie(
                fake_tmdb::MOVIE_ID,
                "Moved away",
                2001,
                "Moved away (2001)/Moved away (2001).mkv",
            ),
        ])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Amélie (2001)/Amélie (2001).mkv".to_owned(), true)]
    );
}

#[database_test]
async fn keeps_the_files_of_a_folder_it_cant_read(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = MovieFolder::new();
    folder.write("Amélie (2001)/Amélie (2001).mkv", "a video");
    folder.write("Amélie (2001)/Amélie (2001).en.srt", "subtitles");
    radarr
        .answer_movies(vec![fake_servarr::movie(
            fake_tmdb::MOVIE_ID,
            "Amélie",
            2001,
            "Amélie (2001)/Amélie (2001).mkv",
        )])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    // A file stands where the Movie's folder was, so reading it fails as a folder WatchClub has no
    // rights on does
    fs::remove_dir_all(folder.0.path().join("Amélie (2001)")).unwrap();
    folder.write("Amélie (2001)", "not a folder");

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(
        media_files(&db, source_id).await,
        [("Amélie (2001)/Amélie (2001).mkv".to_owned(), true)]
    );
    assert_eq!(
        subtitle_files(&db, source_id).await,
        ["Amélie (2001)/Amélie (2001).en.srt"]
    );
}

#[database_test]
async fn stops_and_removes_no_file_when_a_radarr_sources_folder_is_gone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;
    let radarr = FakeServarr::radarr().await;
    let folder = MovieFolder::new();
    folder.write("Am\u{e9}lie (2001)/Am\u{e9}lie (2001).mkv", "a video");
    folder.write("Other (2001)/Other (2001).mkv", "another video");
    radarr
        .answer_movies(vec![
            fake_servarr::movie(
                fake_tmdb::MOVIE_ID,
                "Am\u{e9}lie",
                2001,
                "Am\u{e9}lie (2001)/Am\u{e9}lie (2001).mkv",
            ),
            fake_servarr::movie(
                fake_tmdb::MOVIE_ID,
                "Other",
                2001,
                "Other (2001)/Other (2001).mkv",
            ),
        ])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    // Radarr no longer lists the second Movie, and the Source's disk isn't mounted: nothing says
    // its file is gone
    let smaller_library = FakeServarr::radarr().await;
    smaller_library
        .answer_movies(vec![fake_servarr::movie(
            fake_tmdb::MOVIE_ID,
            "Am\u{e9}lie",
            2001,
            "Am\u{e9}lie (2001)/Am\u{e9}lie (2001).mkv",
        )])
        .await;
    sources::servarr::update(
        &db,
        &support::encryption_key(),
        source_id,
        smaller_library.source_configuration_in(folder.path()).await,
        Some(&smaller_library.api_key()),
    )
    .await
    .unwrap();
    folder.unmount();

    let result = import(&db, &tmdb, source_id, ImportScope::NewAndChanged).await;

    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        media_files(&db, source_id).await,
        [
            ("Am\u{e9}lie (2001)/Am\u{e9}lie (2001).mkv".to_owned(), true),
            ("Other (2001)/Other (2001).mkv".to_owned(), true),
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
    let folder = MovieFolder::new();
    folder.write("Amélie (2001)/Amélie (2001).mkv", "a video");
    radarr
        .answer_movies(vec![fake_servarr::movie(
            fake_tmdb::MOVIE_ID,
            "Amélie",
            2001,
            "Amélie (2001)/Amélie (2001).mkv",
        )])
        .await;
    let source_id = create_servarr_source(&db, &radarr, &folder).await;
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    let broken_radarr = FakeServarr::radarr().await;
    broken_radarr.fail_to_list_movies().await;
    sources::servarr::update(
        &db,
        &support::encryption_key(),
        source_id,
        broken_radarr.source_configuration_in(folder.path()).await,
        Some(&broken_radarr.api_key()),
    )
    .await
    .unwrap();

    let result = import(&db, &tmdb, source_id, ImportScope::NewAndChanged).await;

    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        media_files(&db, source_id).await,
        [("Amélie (2001)/Amélie (2001).mkv".to_owned(), true)]
    );
    assert!(!is_importing(&db, source_id).await);
}

#[database_test]
async fn does_nothing_when_the_source_was_deleted(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let tmdb = FakeTmdb::start().await;
    let folder = MovieFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    sources::delete(&db, source_id).await.unwrap();

    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(media_files(&db, source_id).await, Vec::new());
}

#[database_test]
async fn queue_queues_one_import_at_a_time_for_a_source(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let folder = MovieFolder::new();
    let source_id = create_folder_source(&db, &folder).await;

    media_imports::queue(&db, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    let second = media_imports::queue(&db, source_id, ImportScope::All).await;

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
    let folder = MovieFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    media_imports::queue(&db, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();
    import(&db, &tmdb, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    media_imports::queue(&db, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(queued_imports(&db).await, 2);
}

#[database_test]
async fn queue_queues_an_import_again_when_the_last_one_crashed(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let folder = MovieFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    media_imports::queue(&db, source_id, ImportScope::NewAndChanged)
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

    media_imports::queue(&db, source_id, ImportScope::NewAndChanged)
        .await
        .unwrap();

    assert_eq!(queued_imports(&db).await, 2);
}

#[database_test]
async fn queue_refuses_a_source_that_cant_import_yet(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let sonarr = FakeServarr::sonarr().await;
    let folder = MovieFolder::new();
    let tv_shows = sources::filesystem::create(
        &db,
        MediaType::TvShowEpisode,
        AbsoluteFolder::parse(folder.path()).await.unwrap(),
    )
    .await
    .unwrap();
    let sonarr_source = create_servarr_source(&db, &sonarr, &folder).await;

    for source_id in [tv_shows.id(), sonarr_source] {
        let refused = media_imports::queue(&db, source_id, ImportScope::NewAndChanged).await;

        assert!(
            matches!(refused, Err(QueueImportError::NotFound)),
            "{refused:?}"
        );
    }
    assert_eq!(queued_imports(&db).await, 0);
}

#[database_test]
async fn queue_refuses_a_source_that_doesnt_exist(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let folder = MovieFolder::new();
    let source_id = create_folder_source(&db, &folder).await;
    sources::delete(&db, source_id).await.unwrap();

    let refused = media_imports::queue(&db, source_id, ImportScope::NewAndChanged).await;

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
        .expect("the Source imports")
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
