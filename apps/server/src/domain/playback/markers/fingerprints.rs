//! The fingerprints of the TV Show Episodes' audio, in the data folder: a cache, which the search
//! fills again when it's lost.
//!
//! ```text
//! {DATA_DIR}/fingerprints/{media_file_id}/
//! ├── beginning     its points, as packed little-endian numbers of 32 bits
//! └── end
//! ```

use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::Context;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use super::audio::Fingerprints;
use crate::{
    domain::library::media_files::MediaFileId,
    utils::filesystem::{create_folder, delete_folder, subfolder_names},
};

const BEGINNING_FILE: &str = "beginning";
const END_FILE: &str = "end";

/// The folder of the fingerprints, which has a folder per Media File.
#[derive(Clone, Debug)]
pub(super) struct FingerprintFolder(Arc<Path>);

impl FingerprintFolder {
    pub(super) fn in_data_folder(data_folder: &Path) -> Self {
        Self(data_folder.join("fingerprints").into())
    }

    /// Returns the Media File's fingerprints, or None when one is missing or broken.
    pub(super) async fn read(&self, id: MediaFileId) -> anyhow::Result<Option<Fingerprints>> {
        let folder = self.folder_of(id);
        let beginning = read_points(&folder.join(BEGINNING_FILE)).await?;
        let end = read_points(&folder.join(END_FILE)).await?;
        Ok(beginning
            .zip(end)
            .map(|(beginning, end)| Fingerprints { beginning, end }))
    }

    /// Writes the Media File's fingerprints, in place of those it had.
    pub(super) async fn write(
        &self,
        id: MediaFileId,
        fingerprints: &Fingerprints,
    ) -> anyhow::Result<()> {
        let folder = self.folder_of(id);
        create_folder(&folder).await?;
        write_points(&folder, BEGINNING_FILE, &fingerprints.beginning).await?;
        write_points(&folder, END_FILE, &fingerprints.end).await
    }

    /// Deletes the Media File's fingerprints, if it has any.
    pub(super) async fn delete(&self, id: MediaFileId) -> anyhow::Result<()> {
        delete_folder(&self.folder_of(id)).await
    }

    /// Deletes the fingerprints of every other Media File. It leaves alone what the host or their NAS
    /// put there.
    pub(super) async fn delete_all_but(&self, kept_ids: Vec<MediaFileId>) -> anyhow::Result<()> {
        let folder = Arc::clone(&self.0);
        // Reading and deleting many folders is disk work, which would hold up the runtime
        tokio::task::spawn_blocking(move || {
            let kept_names: HashSet<String> = kept_ids.iter().map(ToString::to_string).collect();
            for name in subfolder_names(&folder)? {
                if is_media_file_folder(&name) && !kept_names.contains(&name) {
                    let path = folder.join(name);
                    std::fs::remove_dir_all(&path)
                        .with_context(|| format!("failed to delete {}", path.display()))?;
                }
            }
            Ok(())
        })
        .await
        .context("the cleanup of the fingerprints panicked")?
    }

    fn folder_of(&self, id: MediaFileId) -> PathBuf {
        self.0.join(id.to_string())
    }
}

/// Returns whether a folder of this name is a Media File's: a UUID as WatchClub writes it.
fn is_media_file_folder(name: &str) -> bool {
    Uuid::try_parse(name).is_ok_and(|id| id.to_string() == name)
}

/// Returns the points the file holds, or None when it's missing, or ends in the middle of one.
async fn read_points(path: &Path) -> anyhow::Result<Option<Vec<u32>>> {
    let bytes = match tokio::fs::read(path).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        bytes => bytes.with_context(|| format!("failed to read {}", path.display()))?,
    };
    let (points, rest) = bytes.as_chunks();
    if !rest.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        points
            .iter()
            .map(|&point| u32::from_le_bytes(point))
            .collect(),
    ))
}

/// Writes the points aside, then moves them in place once the disk holds them all: a crash or a power
/// cut never leaves half of them.
async fn write_points(folder: &Path, name: &str, points: &[u32]) -> anyhow::Result<()> {
    let bytes: Vec<u8> = points.iter().copied().flat_map(u32::to_le_bytes).collect();
    let (path, partial) = (folder.join(name), folder.join(format!("{name}.tmp")));

    let write = async {
        let mut file = tokio::fs::File::create(&partial).await?;
        file.write_all(&bytes).await?;
        file.sync_all().await?;
        tokio::fs::rename(&partial, &path).await
    };
    write
        .await
        .with_context(|| format!("failed to write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::is_media_file_folder;

    #[test]
    fn only_takes_its_own_folders_for_a_media_files() {
        assert!(is_media_file_folder("01a1f51d-b4d0-7612-b428-7d695b6a08c4"));
        for name in [
            "",
            "@eaDir",
            "01a1f51db4d07612b4287d695b6a08c4",
            "01A1F51D-B4D0-7612-B428-7D695B6A08C4",
        ] {
            assert!(!is_media_file_folder(name), "{name}");
        }
    }
}
