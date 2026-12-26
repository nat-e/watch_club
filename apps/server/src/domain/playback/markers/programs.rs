//! Running ffprobe and ffmpeg on a video, at the lowest priority, to read what they write.

use std::{ffi::OsStr, io, path::Path, process::Stdio, time::Duration};

use anyhow::Context;
use tokio::{io::AsyncReadExt, process::Command, time};

use super::super::runs::last_error_lines;

/// The reason a video isn't read.
#[derive(Debug, thiserror::Error)]
pub(super) enum ReadError {
    /// The file doesn't open, as when a NAS is offline: the next run tries it again
    #[error("the file doesn't open")]
    NotOpened(#[source] io::Error),
    /// The file opens but can't be read, with why, such as a program that took too long: it's tried
    /// again after a day
    #[error("{0}")]
    Unreadable(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Runs the program, ffprobe or ffmpeg, on the video at the path, which its arguments name, and
/// returns what it writes on its output. It's killed after the timeout, and when the caller drops this.
pub(super) async fn read_output(
    program: &str,
    arguments: &[&OsStr],
    path: &Path,
    timeout: Duration,
) -> Result<Vec<u8>, ReadError> {
    // The program fails on a file that doesn't open as on one it can't read
    tokio::fs::File::open(path)
        .await
        .map_err(ReadError::NotOpened)?;

    // At the lowest priority, so that the server and its streams go first
    let mut running = Command::new("nice")
        .args(["-n", "19", program])
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("failed to start {program}"))?;
    let mut stdout = running.stdout.take().expect("its output is a pipe");
    let stderr = running.stderr.take().expect("its errors are a pipe");

    let mut output = Vec::new();
    let ended = time::timeout(timeout, async {
        let (read, errors) =
            tokio::join!(stdout.read_to_end(&mut output), last_error_lines(stderr));
        read?;
        io::Result::Ok((running.wait().await?, errors))
    });
    let failure = match ended.await {
        Ok(Ok((status, _))) if status.success() => return Ok(output),
        Ok(Ok((status, errors))) => format!("{program} {status}: {errors}"),
        Ok(Err(error)) => {
            let error = anyhow::Error::new(error).context(format!("failed to run {program}"));
            return Err(error.into());
        }
        Err(_) => {
            running
                .kill()
                .await
                .with_context(|| format!("failed to stop {program}"))?;
            format!("{program} took over {timeout:?}")
        }
    };

    // The disk can go offline while the program reads, which says nothing of the file
    match tokio::fs::File::open(path).await {
        Ok(_) => Err(ReadError::Unreadable(failure)),
        Err(error) => Err(ReadError::NotOpened(error)),
    }
}
