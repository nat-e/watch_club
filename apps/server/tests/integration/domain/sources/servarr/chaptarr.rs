//! Chaptarr's listing of the ebook files of a Source, through `ServarrApp`: which files it keeps,
//! what it says of their Book, and the calls it takes.

use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        contents::{
            matching::{BookIdentity, MediaIdentity},
            metadata::HardcoverId,
        },
        library::media_files::ImportCandidate,
        sources::{
            SourceId,
            servarr::{ServarrApp, ServarrImportCandidate, ServarrItemId},
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support::{
    self, FakeServarr,
    fake_servarr::{ROOT_FOLDER, author, book, book_file},
};

/// Returns the app of the Source with this ID.
async fn connect(db: &Pool, source_id: SourceId) -> ServarrApp {
    ServarrApp::connect(
        db,
        &support::encryption_key(),
        &support::http_client(),
        source_id,
    )
    .await
    .unwrap()
}

/// Returns the candidate of an ebook at this path, of the Book with this Chaptarr ID, with what
/// Chaptarr says of it.
fn candidate(
    book_id: i32,
    path: &str,
    hardcover_id: Option<i32>,
    title: &str,
    author: &str,
) -> ServarrImportCandidate {
    ServarrImportCandidate {
        item_id: ServarrItemId::new(book_id),
        candidate: ImportCandidate {
            path: path.to_owned(),
            identity: MediaIdentity::Ebook(BookIdentity {
                hardcover_id: hardcover_id.map(HardcoverId::new),
                title: Some(title.to_owned()),
                author: Some(author.to_owned()),
            }),
        },
    }
}

/// Returns an author like `author`'s, on this quality profile and in this root folder.
fn author_elsewhere(id: i32, name: &str, quality_profile_id: i32, root_folder: &str) -> Value {
    let mut author = author(id, name, 1);
    author["ebookQualityProfileId"] = json!(quality_profile_id);
    author["ebookRootFolderPath"] = json!(root_folder);
    author
}

#[database_test]
async fn lists_the_ebooks_of_the_authors_on_the_sources_profile_and_in_its_folder(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let chaptarr = FakeServarr::chaptarr().await;
    let source_id = support::create_app_source(&db, &chaptarr).await;
    chaptarr
        .answer_ebooks(
            vec![
                author(1, "Jane Austen", 3),
                author(2, "Mary Wollstonecraft Shelley", 1),
                author_elsewhere(3, "Herman Melville", 1, ROOT_FOLDER),
                author_elsewhere(4, "Nora Whitlock", 4, "/audiobooks"),
            ],
            vec![
                book(10, 1, "Pride and Prejudice", Some(194_793)),
                book(20, 2, "Frankenstein", None),
                book(30, 3, "Moby Dick", Some(1_788_666)),
                book(40, 4, "Sandglass", Some(9_100_010)),
            ],
            vec![
                book_file(
                    10,
                    1,
                    "Jane Austen/Pride and Prejudice/Pride and Prejudice.epub",
                ),
                book_file(
                    10,
                    1,
                    "Jane Austen/Pride and Prejudice/Pride and Prejudice.azw3",
                ),
                // Not an ebook WatchClub imports
                book_file(
                    10,
                    1,
                    "Jane Austen/Pride and Prejudice/Pride and Prejudice.fb2",
                ),
                book_file(20, 2, "Mary Shelley/Frankenstein/Frankenstein.epub"),
                book_file(30, 3, "Herman Melville/Moby Dick/Moby Dick.epub"),
                book_file(40, 4, "Nora Whitlock/Sandglass/Sandglass.epub"),
            ],
        )
        .await;

    let mut candidates = connect(&db, source_id)
        .await
        .list_import_candidates()
        .await
        .unwrap();

    candidates.sort_by(|one, other| one.candidate.path.cmp(&other.candidate.path));
    assert_eq!(
        candidates,
        [
            candidate(
                10,
                "Jane Austen/Pride and Prejudice/Pride and Prejudice.azw3",
                Some(194_793),
                "Pride and Prejudice",
                "Jane Austen",
            ),
            candidate(
                10,
                "Jane Austen/Pride and Prejudice/Pride and Prejudice.epub",
                Some(194_793),
                "Pride and Prejudice",
                "Jane Austen",
            ),
            candidate(
                20,
                "Mary Shelley/Frankenstein/Frankenstein.epub",
                None,
                "Frankenstein",
                "Mary Wollstonecraft Shelley",
            ),
        ]
    );
}

#[database_test]
async fn leaves_out_a_file_outside_the_sources_root_folder(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let chaptarr = FakeServarr::chaptarr().await;
    let source_id = support::create_app_source(&db, &chaptarr).await;
    let mut elsewhere = book_file(10, 1, "Pride and Prejudice.epub");
    elsewhere["path"] = json!("/downloads/Pride and Prejudice.epub");
    chaptarr
        .answer_ebooks(
            vec![author(1, "Jane Austen", 1)],
            vec![book(10, 1, "Pride and Prejudice", Some(194_793))],
            vec![elsewhere],
        )
        .await;

    let candidates = connect(&db, source_id)
        .await
        .list_import_candidates()
        .await
        .unwrap();

    assert_eq!(candidates, []);
}

#[database_test]
async fn asks_for_the_files_of_each_author_with_files_and_reads_100_books_per_call(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let chaptarr = FakeServarr::chaptarr().await;
    let source_id = support::create_app_source(&db, &chaptarr).await;
    // 3 authors with 250 Books with files, and 1,000 Books without, which Chaptarr never reads
    let authors = vec![
        author(1, "Jane Austen", 100),
        author(2, "Mary Wollstonecraft Shelley", 100),
        author(3, "Herman Melville", 50),
        author(4, "Nora Whitlock", 0),
    ];
    let mut books = Vec::new();
    let mut files = Vec::new();
    for book_id in 1..=1250 {
        let author_id = match book_id {
            1..=100 => 1,
            101..=200 => 2,
            201..=250 => 3,
            _ => 4,
        };
        books.push(book(book_id, author_id, &format!("Book {book_id}"), None));
        if book_id <= 250 {
            files.push(book_file(
                book_id,
                author_id,
                &format!("Author {author_id}/Book {book_id}/Book {book_id}.epub"),
            ));
        }
    }
    chaptarr.answer_ebooks(authors, books, files).await;

    let candidates = connect(&db, source_id)
        .await
        .list_import_candidates()
        .await
        .unwrap();

    assert_eq!(candidates.len(), 250);
    let mut file_queries = chaptarr
        .received_queries("GET", "/ebook/api/v1/bookfile")
        .await;
    file_queries.sort();
    assert_eq!(file_queries, ["authorId=1", "authorId=2", "authorId=3"]);
    let books_per_call: Vec<usize> = chaptarr
        .received_queries("GET", "/ebook/api/v1/book")
        .await
        .iter()
        .map(|query| query.split('&').count())
        .collect();
    assert_eq!(books_per_call, [100, 100, 50]);
}

#[database_test]
async fn lists_the_files_of_downloaded_books_that_are_the_sources(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let chaptarr = FakeServarr::chaptarr().await;
    let source_id = support::create_app_source(&db, &chaptarr).await;
    chaptarr
        .answer_ebooks(
            vec![
                author(1, "Jane Austen", 2),
                author_elsewhere(3, "Herman Melville", 1, ROOT_FOLDER),
            ],
            vec![
                book(10, 1, "Pride and Prejudice", Some(194_793)),
                book(11, 1, "Emma", Some(1)),
                book(30, 3, "Moby Dick", Some(1_788_666)),
            ],
            vec![
                book_file(
                    10,
                    1,
                    "Jane Austen/Pride and Prejudice/Pride and Prejudice.epub",
                ),
                book_file(11, 1, "Jane Austen/Emma/Emma.epub"),
                book_file(30, 3, "Herman Melville/Moby Dick/Moby Dick.epub"),
            ],
        )
        .await;

    let candidates = connect(&db, source_id)
        .await
        .check_downloads(&[ServarrItemId::new(10), ServarrItemId::new(30)])
        .await
        .unwrap()
        .candidates;

    assert_eq!(
        candidates,
        [candidate(
            10,
            "Jane Austen/Pride and Prejudice/Pride and Prejudice.epub",
            Some(194_793),
            "Pride and Prejudice",
            "Jane Austen",
        )]
    );
}
