//! Reading pieces of a file where they sit, which the MP4 and AVI indexes need: both say where
//! their tables are, so reading one is a few reads and seeks rather than a read of the file.

use std::{io::SeekFrom, path::Path};

use anyhow::Context;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
};

/// A file being read piece by piece, wherever its index says they are.
pub(super) struct FileReader {
    file: File,
    /// Its bytes, which say where its last piece ends
    pub(super) size: u64,
}

impl FileReader {
    pub(super) async fn open(path: &Path) -> anyhow::Result<Self> {
        let file = File::open(path)
            .await
            .context("failed to open the video to read its index")?;
        let size = file
            .metadata()
            .await
            .context("failed to measure the video")?
            .len();
        Ok(Self { file, size })
    }

    /// Returns this many bytes of the file, from this place in it.
    ///
    /// It fails when the file ends before them, as a file cut short does, and when they're more
    /// than this computer can hold at once.
    pub(super) async fn read_at(&mut self, position: u64, length: u64) -> anyhow::Result<Vec<u8>> {
        let length = usize::try_from(length).context("the video's index is longer than memory")?;
        self.file
            .seek(SeekFrom::Start(position))
            .await
            .context("failed to move through the video")?;

        let mut bytes = vec![0; length];
        self.file
            .read_exact(&mut bytes)
            .await
            .context("failed to read the video, which ends in the middle of its index")?;
        Ok(bytes)
    }
}
