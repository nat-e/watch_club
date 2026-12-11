//! Filesystem Sources: a folder on the server, whose files and subfolders' files all have one Media
//! Type.
//!
//! An import of one lists the videos or ebooks in its folder, with what their paths say of their
//! Movie, TV Show Episodes, Sports Event or Book, which `naming` reads.

pub(super) mod naming;

use std::path::Path;

use anyhow::Context;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use walkdir::{DirEntry, WalkDir};

use super::{Source, SourceId, UpdateSourceError};
use crate::{
    AppContext,
    domain::{
        contents::{MediaType, matching::MediaIdentity},
        library::media_files::{self, ImportCandidate},
    },
    utils::filesystem::AbsoluteFolder,
};

/// Creates a Filesystem Source of the folder, whose files have the Media Type, and returns it.
#[tracing::instrument(skip_all)]
pub async fn create(
    context: &AppContext,
    media_type: MediaType,
    path: AbsoluteFolder,
) -> anyhow::Result<Source> {
    let db = &context.db;
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO sources (source_type, media_type, path)
        VALUES ('filesystem', $1, $2)
        RETURNING id
        "#,
        media_type,
        &path as &AbsoluteFolder,
    )
    .with_operation("INSERT", "sources")
    .fetch_one(db)
    .await
    .context("failed to create the Filesystem Source")?;

    Ok(Source::Filesystem {
        id,
        media_type,
        path,
    })
}

/// Gives the Filesystem Source with this ID another folder, and returns it.
#[tracing::instrument(skip_all, fields(source.id = %id))]
pub async fn update(
    context: &AppContext,
    id: SourceId,
    path: AbsoluteFolder,
) -> Result<Source, UpdateSourceError> {
    let db = &context.db;
    let media_type = sqlx::query_scalar!(
        r#"
        UPDATE sources
        SET path = $2
        WHERE id = $1 AND source_type = 'filesystem'
        RETURNING media_type
        "#,
        id as SourceId,
        &path as &AbsoluteFolder,
    )
    .with_operation("UPDATE", "sources")
    .fetch_optional(db)
    .await
    .context("failed to update the Filesystem Source")?
    .ok_or(UpdateSourceError::NotFound)?;

    Ok(Source::Filesystem {
        id,
        media_type,
        path,
    })
}

/// How a Filesystem Source finds the files of its Media Type in its folder.
#[derive(Clone, Copy)]
struct FileRules {
    /// The Media Type of the Source's files, which says which of them the Library imports
    media_type: MediaType,
    /// Whether an import skips the file by its name, though the Library imports its format, such
    /// as a video's sample or extra
    skips: fn(&str) -> bool,
    /// What a file's path says of its Media, from the Source's folder and the file's path
    identify: fn(&Path, &Path) -> MediaIdentity,
}

/// Returns the import candidates in the folder and its subfolders: the video or ebook files, as
/// the Media Type says, with their paths relative to the folder, and what their path names of
/// their Media, from Jellyfin's naming rules for videos.
///
/// It skips what isn't Media of its own: hidden entries, symlinks, the folders other apps keep
/// their data in, and a video's samples and extras. A subfolder it can't read is logged and
/// skipped, while a missing folder fails the import, as a Source whose disk isn't mounted must
/// remove no file.
pub(super) async fn list_import_candidates(
    folder: &Path,
    media_type: MediaType,
) -> anyhow::Result<Vec<ImportCandidate>> {
    let rules = match media_type {
        MediaType::Movie => FileRules {
            media_type,
            skips: naming::is_sample_or_extra,
            identify: |_, path| MediaIdentity::Movie(naming::movie_identity(path)),
        },
        MediaType::TvShowEpisode => FileRules {
            media_type,
            skips: naming::is_sample_or_extra,
            identify: |folder, path| {
                MediaIdentity::TvShowEpisodes(naming::tv_show_episodes_identity(folder, path))
            },
        },
        MediaType::SportsEvent => FileRules {
            media_type,
            skips: naming::is_sample_or_extra,
            identify: |_, path| MediaIdentity::SportsEvent(naming::sports_event_identity(path)),
        },
        // Not the rules that skip a video's samples and extras by name, which would skip Books
        // such as The Other
        MediaType::Ebook => FileRules {
            media_type,
            skips: |_| false,
            identify: |folder, path| MediaIdentity::Ebook(naming::book_identity(folder, path)),
        },
    };

    let folder = folder.to_owned();
    // Reading a folder blocks, and a large Library has thousands of them
    tokio::task::spawn_blocking(move || walk_folder(&folder, rules))
        .await
        .context("failed to list the Source's folder")?
}

/// Walks the folder, which blocks, and returns the files in it that an import brings in, in path
/// order, with what they read of their Media from the folder and their path.
fn walk_folder(folder: &Path, rules: FileRules) -> anyhow::Result<Vec<ImportCandidate>> {
    let mut candidates = Vec::new();
    let mut entries = WalkDir::new(folder)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter();

    while let Some(entry) = entries.next() {
        let entry = match entry {
            Ok(entry) => entry,
            // The folder itself: the import stops rather than remove every Media File of a Source
            // whose disk isn't mounted
            Err(error) if error.depth() == 0 => {
                return Err(anyhow::Error::new(error).context("failed to read the Source's folder"));
            }
            Err(error) => {
                tracing::event!(
                    name: "sources.filesystem.unreadable_folder",
                    Level::WARN,
                    exception.message = %format_args!("{error:#}"),
                    "skipped a folder of a Source that WatchClub can't read",
                );
                continue;
            }
        };

        // The folder itself, which no rule applies to
        if entry.depth() == 0 {
            continue;
        }
        let Some(name) = entry.file_name().to_str() else {
            report_unreadable_name(&entry);
            if entry.file_type().is_dir() {
                entries.skip_current_dir();
            }
            continue;
        };

        if entry.file_type().is_dir() {
            if naming::is_hidden_or_trickplay(name) || naming::is_ignored_folder(name) {
                entries.skip_current_dir();
            }
            continue;
        }
        // A symlink can lead anywhere, such as back into the folder
        let is_taken = entry.file_type().is_file()
            && !naming::is_hidden_or_trickplay(name)
            && media_files::imports_file(rules.media_type, name)
            && !(rules.skips)(name);
        if !is_taken {
            continue;
        }

        // The whole path says what the file's Media are, while the Media File keeps the path under
        // the Source's folder, so that moving the folder keeps its files
        match relative_path(folder, entry.path()) {
            Some(path) => candidates.push(ImportCandidate {
                path,
                identity: (rules.identify)(folder, entry.path()),
            }),
            None => report_unreadable_name(&entry),
        }
    }

    Ok(candidates)
}

/// Returns the entry's path under the folder, or None when it isn't text.
fn relative_path(folder: &Path, path: &Path) -> Option<String> {
    let relative: &Path = path.strip_prefix(folder).ok()?;
    Some(relative.to_str()?.to_owned())
}

/// Logs that an entry's path isn't text, which WatchClub can't store.
fn report_unreadable_name(entry: &DirEntry) {
    tracing::event!(
        name: "sources.filesystem.unreadable_name",
        Level::WARN,
        // With a placeholder for the characters that aren't text
        file.path = %entry.path().display(),
        "skipped an entry of a Source whose path isn't text",
    );
}
