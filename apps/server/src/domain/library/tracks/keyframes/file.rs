//! Reading pieces of a file where they sit, which every index needs: a file says where its tables
//! are, so reading one is a few reads rather than a read of the file.

use std::{fs::File, os::unix::fs::FileExt, path::Path};

use anyhow::Context;

/// The longest piece read into memory. The index of a long film takes a few megabytes, so a file
/// that says far more is damaged
const PIECE_MAX_LENGTH: u64 = 128 * 1024 * 1024;

/// A file being read piece by piece, wherever its index says they are.
///
/// Each read says where it starts, so the file keeps no place of its own: nothing a reader did
/// before changes what the next read gives.
pub(super) struct FileReader {
    file: File,
    /// Its bytes, which say where its last piece ends
    pub(super) size: u64,
}

impl FileReader {
    pub(super) fn open(path: &Path) -> anyhow::Result<Self> {
        let file = File::open(path).context("failed to open the video to read its index")?;
        let size = file
            .metadata()
            .context("failed to measure the video")?
            .len();
        Ok(Self { file, size })
    }

    /// Returns this many bytes of the file, from this place in it.
    ///
    /// It fails when the file ends before them, as a file cut short does, and when they're over
    /// 128 MB, before it takes any memory for them.
    pub(super) fn read_at(&self, position: u64, length: u64) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(
            length <= PIECE_MAX_LENGTH,
            "a part of the video's index is too long"
        );
        let end = position.checked_add(length);
        anyhow::ensure!(
            end.is_some_and(|end| end <= self.size),
            "the video ends in the middle of its index"
        );

        let length = usize::try_from(length).context("the video's index is longer than memory")?;
        let mut bytes = vec![0; length];
        self.file
            .read_exact_at(&mut bytes, position)
            .context("failed to read the video's index")?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::NamedTempFile;

    use super::*;

    #[test]
    fn reads_only_what_the_file_holds() {
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"0123456789").unwrap();
        let file = FileReader::open(file.path()).unwrap();

        assert_eq!(file.read_at(7, 3).unwrap(), b"789");
        assert!(file.read_at(7, 4).is_err());
        assert!(file.read_at(u64::MAX, 1).is_err());
    }

    #[test]
    fn refuses_a_piece_far_longer_than_an_index() {
        let file = NamedTempFile::new().unwrap();
        // Zeros, which take no room on the disk
        file.as_file().set_len(PIECE_MAX_LENGTH + 1).unwrap();
        let file = FileReader::open(file.path()).unwrap();

        assert!(file.read_at(0, PIECE_MAX_LENGTH + 1).is_err());
    }
}
