//! The migrations that change the data an instance already has. Each test fills a database as it was
//! before the migration, with queries that are only checked as they run, as its schema is an older one.

use serde_json::{Value, json};
use sqlx::{PgPool, migrate::Migrator};
use uuid::Uuid;
use watch_club_test_macros::database_test;

use crate::support::{self, FakeTmdb, fake_tmdb};

static MIGRATIONS: Migrator = sqlx::migrate!();

mod add_polish_texts {
    use watch_club::jobs;

    use super::*;

    /// The last migration before Polish
    const BEFORE_POLISH: i64 = 20_261_227_100_000;
    const ADD_POLISH_TEXTS: i64 = 20_261_227_110_001;

    #[database_test(unmigrated)]
    async fn copies_the_english_texts_as_polish_and_leaves_the_rest(db: PgPool) {
        MIGRATIONS.run_to(BEFORE_POLISH, &db).await.unwrap();
        insert_every_type_of_content(&db).await;
        sqlx::query(
            "INSERT INTO users (username, password_hash, locale, audio_language, subtitle_language,
                languages_without_subtitles, prefers_sdh)
            VALUES ('ada', 'hash', 'fr-FR', 'original', 'fr', '{fr}', false)",
        )
        .execute(&db)
        .await
        .unwrap();
        let texts_before = [texts(&db, "en-US").await, texts(&db, "fr-FR").await];
        let users_before = users(&db).await;

        MIGRATIONS.run_to(ADD_POLISH_TEXTS, &db).await.unwrap();

        let [english, french] = &texts_before;
        assert_eq!(english.as_array().unwrap().len(), 8, "{english}");
        assert_ne!(english, french);
        assert_eq!(&texts(&db, "pl-PL").await, english);
        assert_eq!(
            [texts(&db, "en-US").await, texts(&db, "fr-FR").await],
            texts_before
        );
        assert_eq!(users(&db).await, users_before);
    }

    #[database_test(unmigrated)]
    async fn queues_one_refresh_per_tmdb_content_newest_first(db: PgPool) {
        MIGRATIONS.run_to(BEFORE_POLISH, &db).await.unwrap();
        let [movie, tv_show] = insert_every_type_of_content(&db).await;
        // The TV Show is the last one added to the Library, and the Movie isn't in it
        sqlx::query("UPDATE contents SET added_to_library_at = now() WHERE id = $1")
            .bind(tv_show)
            .execute(&db)
            .await
            .unwrap();
        let already_waiting = insert_content(&db, "movie", "tmdb", "9000003").await;
        sqlx::query(
            "INSERT INTO jobs (queue, kind, args, max_attempts, is_unique)
            VALUES ('default', 'refresh_content', jsonb_build_object('content_id', $1), 3, true)",
        )
        .bind(already_waiting)
        .execute(&db)
        .await
        .unwrap();

        MIGRATIONS.run_to(ADD_POLISH_TEXTS, &db).await.unwrap();

        let refreshed: Vec<Uuid> = sqlx::query_scalar(
            "SELECT (args ->> 'content_id')::uuid FROM jobs
            WHERE kind = 'refresh_content'
            ORDER BY priority, run_at",
        )
        .fetch_all(&db)
        .await
        .unwrap();
        assert_eq!(refreshed, [already_waiting, tv_show, movie]);
    }

    #[database_test(unmigrated)]
    async fn queues_nothing_on_an_empty_database(db: PgPool) {
        MIGRATIONS.run(&db).await.unwrap();

        let queued: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(queued, 0);
    }

    #[database_test(unmigrated)]
    async fn the_refreshes_replace_the_copies_with_tmdbs_polish_texts(db: PgPool) {
        migrate_with_a_movie(&db).await;
        let mut details = fake_tmdb::fixture("movie_details");
        push(
            &mut details["translations"]["translations"],
            json!({
                "iso_3166_1": "PL",
                "iso_639_1": "pl",
                "data": { "title": "Latarnia Adélie", "overview": "Adélie dziedziczy latarnię." },
            }),
        );
        push(
            &mut details["images"]["posters"],
            json!({
                "aspect_ratio": 0.667,
                "height": 3000,
                "iso_3166_1": "PL",
                "iso_639_1": "pl",
                "file_path": "/adelie-poster-pl.jpg",
                "vote_average": 5.0,
                "vote_count": 2,
                "width": 2000,
            }),
        );
        let tmdb = FakeTmdb::start().await;
        tmdb.answer(&format!("/movie/{}", fake_tmdb::MOVIE_ID), details)
            .await;
        let context = support::app_context_with(
            &watch_club::db::instrument(db.clone()),
            tmdb.metadata_providers(),
        )
        .await;

        jobs::run_due_jobs_until_idle(&context).await.unwrap();

        let (title, overview, poster) = polish_texts(&db).await;
        assert_eq!(title, "Latarnia Adélie");
        assert_eq!(overview, "Adélie dziedziczy latarnię.");
        assert!(
            poster.to_string().contains("adelie-poster-pl.jpg"),
            "{poster}"
        );
    }

    #[database_test(unmigrated)]
    async fn the_english_texts_stay_while_tmdb_is_down(db: PgPool) {
        migrate_with_a_movie(&db).await;
        // Nothing answers its Metadata Providers
        let context = support::app_context(&watch_club::db::instrument(db.clone())).await;

        jobs::run_due_jobs_until_idle(&context).await.unwrap();

        let attempts: i16 =
            sqlx::query_scalar("SELECT attempt FROM jobs WHERE kind = 'refresh_content'")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(attempts, 1);
        let (title, overview, poster) = polish_texts(&db).await;
        assert_eq!(title, "English title");
        assert_eq!(overview, "English overview");
        assert_eq!(poster, json!([]));
    }

    /// Runs every migration on a database that had the Movie of `fixtures/tmdb` before Polish, and
    /// makes its refresh due.
    async fn migrate_with_a_movie(db: &PgPool) {
        MIGRATIONS.run_to(BEFORE_POLISH, db).await.unwrap();
        insert_content(db, "movie", "tmdb", &fake_tmdb::MOVIE_ID.to_string()).await;
        MIGRATIONS.run(db).await.unwrap();
        sqlx::query("UPDATE jobs SET run_at = now() - interval '1 minute'")
            .execute(db)
            .await
            .unwrap();
    }

    /// Saves a Content of each type, and returns those of TMDB: a Movie and a TV Show.
    async fn insert_every_type_of_content(db: &PgPool) -> [Uuid; 2] {
        insert_content(db, "sports_event", "sportarr", "ev-0900001").await;
        insert_content(db, "book", "hardcover", "9100001").await;
        [
            insert_content(db, "movie", "tmdb", "9000001").await,
            insert_content(db, "tv_show", "tmdb", "9000002").await,
        ]
    }

    /// Saves a Content with one Media, both with English and French texts.
    async fn insert_content(
        db: &PgPool,
        content_type: &str,
        metadata_provider: &str,
        external_id: &str,
    ) -> Uuid {
        sqlx::query_scalar(
            "WITH content AS (
                INSERT INTO contents (content_type, metadata_provider, external_ids,
                    original_title, genres, metadata_refreshed_at)
                VALUES ($1::content_type, $2::metadata_provider, jsonb_build_object($2, $3),
                    'Original title', '{}', now())
                RETURNING id
            ),
            content_texts AS (
                INSERT INTO content_localizations
                    (content_id, locale, title, overview, poster, trailer_url)
                SELECT id, locale::locale, language || ' title', language || ' overview', '[]',
                    'https://www.youtube.com/watch?v=' || language
                FROM content, (VALUES ('en-US', 'English'), ('fr-FR', 'French')) t (locale, language)
            ),
            media AS (
                INSERT INTO media (content_id, media_type)
                SELECT id, CASE $1
                    WHEN 'tv_show' THEN 'tv_show_episode'
                    WHEN 'book' THEN 'ebook'
                    ELSE $1
                END::media_type
                FROM content
                RETURNING id
            ),
            media_texts AS (
                INSERT INTO media_localizations (media_id, locale, title, overview)
                SELECT id, locale::locale, language || ' media title', NULL
                FROM media, (VALUES ('en-US', 'English'), ('fr-FR', 'French')) t (locale, language)
            )
            SELECT id FROM content",
        )
        .bind(content_type)
        .bind(metadata_provider)
        .bind(external_id)
        .fetch_one(db)
        .await
        .unwrap()
    }

    /// Returns the texts of every Content and Media in the Locale, without naming it.
    async fn texts(db: &PgPool, locale: &str) -> Value {
        sqlx::query_scalar(
            "SELECT coalesce(jsonb_agg(texts ORDER BY texts::text), '[]')
            FROM (
                SELECT to_jsonb(l) - 'locale' FROM content_localizations l
                WHERE locale = $1::locale
                UNION ALL
                SELECT to_jsonb(l) - 'locale' FROM media_localizations l
                WHERE locale = $1::locale
            ) t (texts)",
        )
        .bind(locale)
        .fetch_one(db)
        .await
        .unwrap()
    }

    /// Returns every User, with their preferences.
    async fn users(db: &PgPool) -> Value {
        sqlx::query_scalar("SELECT jsonb_agg(to_jsonb(u)) FROM users u")
            .fetch_one(db)
            .await
            .unwrap()
    }

    /// Returns the Polish title, overview and poster of the only Content.
    async fn polish_texts(db: &PgPool) -> (String, String, Value) {
        sqlx::query_as(
            "SELECT title, overview, poster FROM content_localizations WHERE locale = 'pl-PL'",
        )
        .fetch_one(db)
        .await
        .unwrap()
    }

    /// Adds the item to the JSON array.
    fn push(array: &mut Value, item: Value) {
        array.as_array_mut().unwrap().push(item);
    }
}
