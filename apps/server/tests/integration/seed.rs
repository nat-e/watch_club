//! The development seed, through its binary, which reads the dev catalog of the repository it runs
//! in.

use std::{fs, path::Path, process::Command};

use sqlx::{ConnectOptions, PgPool};
use tempfile::TempDir;
use watch_club_test_macros::database_test;

use crate::support::FakeServarr;

/// The API key of the dev catalog's Radarr
const CATALOG_RADARR_API_KEY: &str = "bda1c59d732041b6b519f84d38478ca0";

/// A URL that no app answers
const UNREACHABLE_URL: &str = "http://127.0.0.1:1";

/// Returns a repository with the dev catalog's folders, empty.
fn repository_with_catalog() -> TempDir {
    let repository = tempfile::tempdir().unwrap();
    let status = Command::new("git")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .args(["init", "--quiet"])
        .current_dir(&repository)
        .status()
        .unwrap();
    assert!(status.success());
    for folder in ["movies", "tv", "sports", "books", "radarr"] {
        fs::create_dir_all(repository.path().join("tmp/catalog").join(folder)).unwrap();
    }
    repository
}

/// Runs the seed in the repository on the test's database, with the dev catalog's Radarr at the URL
/// and its other apps unreachable, and returns what it printed.
async fn run_seed(db: &PgPool, repository: &Path, radarr_url: &str) -> String {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_seed"))
        // The host's variables, such as those Git sets for hooks, would change what the seed does
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .current_dir(repository)
        .env("DATABASE_URL", db.connect_options().to_url_lossy().as_str())
        .env("PORT", "4000")
        .env("TMDB_API_TOKEN", "tmdb-token")
        .env("HARDCOVER_API_TOKEN", "hardcover-token")
        .env("RADARR_URL", radarr_url)
        .env("SONARR_URL", UNREACHABLE_URL)
        .env("SPORTARR_URL", UNREACHABLE_URL)
        .env("CHAPTARR_URL", UNREACHABLE_URL)
        .output()
        .await
        .unwrap();

    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{errors}");
    String::from_utf8(output.stdout).unwrap()
}

/// Returns the number of Users, of Sources, and of jobs that import every Source.
async fn seeded_counts(db: &PgPool) -> (i64, i64, i64) {
    let counts = sqlx::query!(
        r#"
        SELECT
            (SELECT count(*) FROM users) AS "users!",
            (SELECT count(*) FROM sources) AS "sources!",
            (SELECT count(*) FROM jobs WHERE kind = 'queue_media_imports') AS "imports!"
        "#
    )
    .fetch_one(db)
    .await
    .unwrap();
    (counts.users, counts.sources, counts.imports)
}

#[database_test]
async fn adds_the_apps_at_the_urls_of_the_environment(db: PgPool) {
    let repository = repository_with_catalog();
    let radarr = FakeServarr::radarr_with_api_key(CATALOG_RADARR_API_KEY).await;

    let printed = run_seed(&db, repository.path(), &radarr.url()).await;

    assert!(
        printed.contains("Added the dev catalog's Radarr as a Source"),
        "{printed}"
    );
    // The Sources of the four folders, and Radarr's
    assert_eq!(seeded_counts(&db).await, (1, 5, 1));
}

#[database_test]
async fn skips_the_apps_that_refuse_the_api_key(db: PgPool) {
    let repository = repository_with_catalog();
    let radarr = FakeServarr::radarr().await;

    let printed = run_seed(&db, repository.path(), &radarr.url()).await;

    assert!(
        printed.contains("The dev catalog's Radarr wasn't added"),
        "{printed}"
    );
    assert_eq!(seeded_counts(&db).await, (1, 4, 1));
}

#[database_test]
async fn adds_nothing_the_second_time(db: PgPool) {
    let repository = repository_with_catalog();
    let radarr = FakeServarr::radarr_with_api_key(CATALOG_RADARR_API_KEY).await;

    let first = run_seed(&db, repository.path(), &radarr.url()).await;
    let second = run_seed(&db, repository.path(), &radarr.url()).await;

    assert!(
        first.contains("Queued an import of every Source, which the server runs"),
        "{first}"
    );
    assert!(
        second.contains("An import of every Source already waits or runs"),
        "{second}"
    );
    assert_eq!(seeded_counts(&db).await, (1, 5, 1));
}
