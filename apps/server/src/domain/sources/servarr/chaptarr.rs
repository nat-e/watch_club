//! Chaptarr's own calls, through the Readarr-compatible API it serves for ebooks: the ebook files of
//! the Books it has, the Books WatchClub asks it to download, and their downloads.
//!
//! Chaptarr lists every Book of each author, with or without a file, which can be thousands per
//! author. So it lists files author by author, and only reads the Books that have one.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use anyhow::{Context, bail};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Map, Value, json};
use tracing::Level;

use super::{
    CommonServarrConfiguration, DownloadState, ITEMS_PER_CALL, LIBRARY_TIMEOUT, MetadataProfile,
    RequestedDownloads, ServarrAppKind, ServarrImportCandidate, ServarrItemId, deletions,
    download_queue,
};
use crate::{
    api_client::ApiClient,
    domain::{
        contents::{
            matching::{BookIdentity, MediaIdentity},
            metadata::HardcoverId,
        },
        library::media_files::ImportCandidate,
    },
};

/// The time Chaptarr has to add a Book, as it first fetches a new author's whole catalog, which
/// takes over 10 s, the time other calls get
const ADD_BOOK_TIMEOUT: Duration = Duration::from_secs(60);

/// Returns the import candidates of the Chaptarr Source: the ebook files of the Books whose author
/// is on its quality profile and in its root folder, with their paths relative to it.
///
/// It takes one call for the authors, one per author with files on the Source's profile and folder,
/// and one per 100 of their Books with files.
pub(super) async fn list_import_candidates(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
) -> anyhow::Result<Vec<ServarrImportCandidate>> {
    let authors = list_held_authors(api, configuration).await?;

    let mut files = Vec::new();
    for author in authors.values().filter(|author| author.has_files()) {
        let author_files: Vec<ChaptarrBookFile> = api
            .get_required("/bookfile", &[], &[("authorId", &author.id.to_string())])
            .await
            .context("failed to list the files of an author in Chaptarr")?;
        files.extend(author_files);
    }
    let book_ids: Vec<ServarrItemId> = files
        .iter()
        .map(|file| file.book_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let books = read_books(api, &book_ids).await?;

    Ok(candidates(configuration, files, &books, &authors))
}

/// Returns Chaptarr's ID of the Book's ebook, after adding it when Chaptarr doesn't list it, with
/// its author when Chaptarr doesn't have them. Chaptarr monitors the Book and searches for the
/// Book, unless Chaptarr already has files of the Book.
///
/// Chaptarr finds the Book by any of the Hardcover IDs Chaptarr merged into the Book, such as a
/// duplicate's. A new author gets the Source's quality profile, root folder and metadata profile,
/// and an author Chaptarr has keeps its own.
///
/// Fails when Chaptarr doesn't know the Book. Also fails while Chaptarr prepares the Book's author:
/// Chaptarr later adds the author by itself, monitors the Book and searches for the Book.
pub(super) async fn find_or_add_book(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    metadata_profile: &MetadataProfile,
    hardcover_id: HardcoverId,
) -> anyhow::Result<ServarrItemId> {
    // Its first answer is the copy Chaptarr has, when it has the ebook: the ebook API leaves out
    // audiobooks
    let found: Vec<Map<String, Value>> = api
        .get_required(
            "/book/lookup",
            &[],
            &[("term", &format!("work:{hardcover_id}"))],
        )
        .await
        .context("failed to look for the Book in Chaptarr")?;
    let Some(mut book) = found.into_iter().next() else {
        bail!("Chaptarr doesn't know the Book");
    };
    if let Some(book_id) = book
        .get("id")
        .and_then(Value::as_i64)
        .and_then(|id| i32::try_from(id).ok())
        .filter(|&id| id > 0)
    {
        let book_id = ServarrItemId::new(book_id);
        let has_files = book.get("hasFiles").and_then(Value::as_bool) == Some(true);
        if !has_files {
            want_book(api, book_id, book).await?;
        }
        return Ok(book_id);
    }

    // The Book as the lookup found it, which Chaptarr adds as is, with what to do with it.
    // Both fields are set, as the lookup returns `ebookMonitored: false`, which wins over
    // `monitored` when Chaptarr adds a Book
    book.insert("monitored".into(), json!(true));
    book.insert("ebookMonitored".into(), json!(true));
    book.insert("addOptions".into(), json!({ "searchForNewBook": true }));
    let author = book
        .get_mut("author")
        .and_then(Value::as_object_mut)
        .context("Chaptarr found the Book without its author")?;
    author.insert(
        "qualityProfileId".into(),
        json!(configuration.quality_profile.id),
    );
    author.insert("metadataProfileId".into(), json!(metadata_profile.id));
    author.insert(
        "rootFolderPath".into(),
        json!(configuration.root_folder_path),
    );
    author.insert("monitored".into(), json!(true));

    let added: AddedBook = api
        .post_within("/book", &book, ADD_BOOK_TIMEOUT)
        .await
        .context("failed to add the Book to Chaptarr")?;
    // Chaptarr answers 202, with no ID, while its metadata server prepares a new author
    let Some(book_id) = added.id else {
        bail!("Chaptarr prepares the Book's author, which it adds later");
    };
    tracing::event!(
        name: "sources.chaptarr.book_added",
        Level::INFO,
        servarr.item_id = %book_id,
        "added a requested Book to Chaptarr, which searches for it",
    );
    Ok(book_id)
}

/// Has Chaptarr monitor the Book it lists, as the lookup found it, and search for it. Chaptarr's
/// contract asks request apps to monitor a Book they request even when it is already, as a lookup
/// changes nothing.
async fn want_book(
    api: &ApiClient,
    book_id: ServarrItemId,
    mut book: Map<String, Value>,
) -> anyhow::Result<()> {
    book.insert("monitored".into(), json!(true));
    api.put::<IgnoredAny>("/book/{id}", &[&book_id.to_string()], &book)
        .await
        .context("failed to have Chaptarr monitor the Book")?;
    api.post::<IgnoredAny>(
        "/command",
        &json!({ "name": "BookSearch", "bookIds": [book_id] }),
    )
    .await
    .context("failed to have Chaptarr search for the Book")?;

    tracing::event!(
        name: "sources.chaptarr.book_wanted",
        Level::INFO,
        servarr.item_id = %book_id,
        "had Chaptarr monitor a requested Book it lists without a file, and search for it",
    );
    Ok(())
}

/// Returns what Chaptarr shows of the Books with these Chaptarr IDs: Downloaded once it has a file,
/// with the files that are the Source's, else what its download queue shows, or Deleted when it no
/// longer has the Book. Leaves out the Books it shows nothing of.
pub(super) async fn check_downloads(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    book_ids: &[ServarrItemId],
) -> anyhow::Result<RequestedDownloads> {
    let BookFiles {
        files,
        missing_book_ids,
    } = list_book_files(api, book_ids).await?;
    let deleted_book_ids = deletions::confirm_deleted_items(
        api,
        ServarrAppKind::Chaptarr,
        "/book/{id}",
        &missing_book_ids,
    )
    .await?;

    let with_file: HashSet<ServarrItemId> = files.iter().map(|file| file.book_id).collect();
    let (downloaded, without_file): (Vec<ServarrItemId>, Vec<ServarrItemId>) = book_ids
        .iter()
        .copied()
        .filter(|book_id| !missing_book_ids.contains(book_id))
        .partition(|book_id| with_file.contains(book_id));

    // Only the Books without a file can be downloading
    let queued =
        download_queue::check_downloads(api, ServarrAppKind::Chaptarr, &without_file).await?;
    let mut states: HashMap<ServarrItemId, DownloadState> = queued
        .into_iter()
        .map(|(book_id, download)| (book_id, download.into()))
        .collect();
    states.extend(
        deleted_book_ids
            .into_iter()
            .map(|book_id| (book_id, DownloadState::Deleted)),
    );
    if downloaded.is_empty() {
        return Ok(RequestedDownloads {
            states,
            candidates: Vec::new(),
        });
    }

    states.extend(
        downloaded
            .iter()
            .map(|book_id| (*book_id, DownloadState::Downloaded)),
    );
    let authors = list_held_authors(api, configuration).await?;
    let books = read_books(api, &downloaded).await?;
    let candidates = candidates(configuration, files, &books, &authors);
    Ok(RequestedDownloads { states, candidates })
}

/// Returns the authors of the Source, those Chaptarr keeps on its quality profile and in its root
/// folder, by Chaptarr's ID. Chaptarr lists them all at once.
async fn list_held_authors(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
) -> anyhow::Result<HashMap<i32, ChaptarrAuthor>> {
    let authors: Vec<ChaptarrAuthor> = api
        .get_required_within("/author", &[], &[], LIBRARY_TIMEOUT)
        .await
        .context("failed to list the authors of the Source's Chaptarr")?;
    Ok(authors
        .into_iter()
        .filter(|author| {
            configuration.holds(
                author.ebook_root_folder_path.as_deref(),
                author.ebook_quality_profile_id,
            )
        })
        .map(|author| (author.id, author))
        .collect())
}

/// Returns the Books with these Chaptarr IDs that Chaptarr has, by ID, 100 per call.
async fn read_books(
    api: &ApiClient,
    book_ids: &[ServarrItemId],
) -> anyhow::Result<HashMap<ServarrItemId, ChaptarrBook>> {
    let mut books = HashMap::with_capacity(book_ids.len());
    for batch in book_ids.chunks(ITEMS_PER_CALL) {
        let book_id_texts: Vec<String> = batch.iter().map(ToString::to_string).collect();
        let query: Vec<(&str, &str)> = book_id_texts
            .iter()
            .map(|book_id| ("bookIds", book_id.as_str()))
            .collect();
        let batch_books: Vec<ChaptarrBook> = api
            .get_required("/book", &[], &query)
            .await
            .context("failed to read Books in Chaptarr")?;
        books.extend(batch_books.into_iter().map(|book| (book.id, book)));
    }
    Ok(books)
}

/// What Chaptarr answers about the files of some Books.
struct BookFiles {
    /// The ebook files of the Books it has
    files: Vec<ChaptarrBookFile>,
    /// The Books it said it doesn't have
    missing_book_ids: Vec<ServarrItemId>,
}

/// Returns the ebook files of the Books with these Chaptarr IDs, 100 Books per call, and which of
/// the Books Chaptarr doesn't have.
///
/// Chaptarr answers 404 for the whole call when it misses one of its Books, without saying which: it
/// then reads each of them, and lists the files of the others. Fails when it misses none.
async fn list_book_files(api: &ApiClient, book_ids: &[ServarrItemId]) -> anyhow::Result<BookFiles> {
    let mut files = Vec::new();
    let mut missing_book_ids = Vec::new();
    for batch in book_ids.chunks(ITEMS_PER_CALL) {
        if let Some(batch_files) = list_files_unless_one_is_missing(api, batch).await? {
            files.extend(batch_files);
            continue;
        }

        let mut remaining_book_ids = Vec::with_capacity(batch.len());
        for &book_id in batch {
            let book: Option<IgnoredAny> = api
                .get("/book/{id}", &[&book_id.to_string()], &[])
                .await
                .context("failed to read a Book in Chaptarr")?;
            if book.is_some() {
                remaining_book_ids.push(book_id);
            } else {
                missing_book_ids.push(book_id);
            }
        }
        if remaining_book_ids.len() == batch.len() {
            bail!("Chaptarr didn't find the files of Books it has");
        }
        if !remaining_book_ids.is_empty() {
            let remaining_files = list_files_unless_one_is_missing(api, &remaining_book_ids)
                .await?
                .context("Chaptarr lost another Book while it listed the files of the others")?;
            files.extend(remaining_files);
        }
    }
    Ok(BookFiles {
        files,
        missing_book_ids,
    })
}

/// Returns the ebook files of these Books, 100 at most, or None when Chaptarr misses one of them.
async fn list_files_unless_one_is_missing(
    api: &ApiClient,
    book_ids: &[ServarrItemId],
) -> anyhow::Result<Option<Vec<ChaptarrBookFile>>> {
    let book_id_texts: Vec<String> = book_ids.iter().map(ToString::to_string).collect();
    let query: Vec<(&str, &str)> = book_id_texts
        .iter()
        .map(|book_id| ("bookId", book_id.as_str()))
        .collect();
    api.get("/bookfile", &[], &query)
        .await
        .context("failed to list the files of Books in Chaptarr")
}

/// Returns the files as import candidates of the Source, with what Chaptarr says of their Book. It
/// leaves out those it keeps outside the root folder, where WatchClub doesn't look, and those of a
/// Book or author that isn't the Source's.
fn candidates(
    configuration: &CommonServarrConfiguration,
    files: Vec<ChaptarrBookFile>,
    books: &HashMap<ServarrItemId, ChaptarrBook>,
    authors: &HashMap<i32, ChaptarrAuthor>,
) -> Vec<ServarrImportCandidate> {
    files
        .into_iter()
        .filter_map(|file| {
            let path = configuration.relative_path(file.path.as_deref()?)?;
            let book = books.get(&file.book_id)?;
            let author = authors.get(&book.author_id)?;

            Some(ServarrImportCandidate {
                item_id: book.id,
                candidate: ImportCandidate {
                    path: path.to_owned(),
                    identity: MediaIdentity::Ebook(BookIdentity {
                        // Bare, as the ebook API gives Hardcover's, or empty when it has none
                        hardcover_id: book
                            .foreign_book_id
                            .as_deref()
                            .and_then(|id| id.parse().ok()),
                        title: book.title.clone().filter(|title| !title.trim().is_empty()),
                        author: author
                            .author_name
                            .clone()
                            .filter(|name| !name.trim().is_empty()),
                    }),
                },
            })
        })
        .collect()
}

/// An author of a Chaptarr library, from `GET /author`, with its ebook settings.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChaptarrAuthor {
    id: i32,
    author_name: Option<String>,
    ebook_quality_profile_id: Option<i32>,
    /// The folder Chaptarr downloads this author's ebooks to, as Chaptarr sees it
    ebook_root_folder_path: Option<String>,
    statistics: Option<AuthorStatistics>,
}

impl ChaptarrAuthor {
    /// Returns whether Chaptarr has files of the author's Books, or doesn't say.
    fn has_files(&self) -> bool {
        self.statistics
            .as_ref()
            .is_none_or(|statistics| statistics.book_file_count > 0)
    }
}

/// What Chaptarr counts of an author's Books.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthorStatistics {
    #[serde(default)]
    book_file_count: u32,
}

/// A Book of a Chaptarr library, from `GET /book?bookIds=…`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChaptarrBook {
    id: ServarrItemId,
    author_id: i32,
    /// The title of its chosen edition, which can be a translation
    title: Option<String>,
    /// One of the Hardcover IDs Chaptarr merged into the Book, which can be a duplicate's
    foreign_book_id: Option<String>,
}

/// A file of a Chaptarr Book, from `GET /bookfile`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChaptarrBookFile {
    book_id: ServarrItemId,
    /// Its path, as Chaptarr sees it
    path: Option<String>,
}

/// Chaptarr's answer to `POST /book`: the Book it added, or none while it prepares the author.
#[derive(Debug, Deserialize)]
struct AddedBook {
    id: Option<ServarrItemId>,
}
