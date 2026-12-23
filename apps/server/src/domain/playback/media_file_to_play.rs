//! The Media Files a TV plays, one at a time, with what the Remote and the TV show of each: the one
//! playing, and those that follow it.

use std::time::Duration;

use anyhow::Context;

use super::{
    GetPlaybackError, MediaToPlay, PlaybackContent, PlaybackMedia, PlaybackPart,
    read_media_to_play, read_playback, store,
};
use crate::{
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::UserId},
        contents::{Image, MediaId},
        library::media_files::MediaFileId,
        watch_progress,
    },
};

/// A Media File that plays for a Media, with what shows it, in the User's Locale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaFileToPlay {
    pub content: PlaybackContent,
    pub media: PlaybackMedia,
    /// The Media's picture, else its Content's backdrop
    pub image: Option<Image>,
    pub media_file_id: MediaFileId,
    pub duration: Duration,
    /// The Parts to name in its title, in watching order: none when it's the only file its Media
    /// plays from
    pub parts: Vec<PlaybackPart>,
    /// Where the User stopped in it, else its beginning
    pub start: Duration,
}

impl MediaToPlay {
    /// Returns the Media File that the User starts with: the one they stopped in, else the first.
    pub fn first_to_play(&self) -> MediaFileToPlay {
        let index = self
            .start
            .and_then(|start| self.index_of(start.media_file_id))
            .unwrap_or(0);
        self.media_file_to_play(index)
    }

    /// Returns the place of the Media File among those the Media plays from.
    fn index_of(&self, media_file_id: MediaFileId) -> Option<usize> {
        self.media_files
            .iter()
            .position(|file| file.media_file_id == media_file_id)
    }

    /// Returns the Media File at this place, among those the Media plays from.
    fn media_file_to_play(&self, index: usize) -> MediaFileToPlay {
        let media_file = &self.media_files[index];
        let parts = if self.media_files.len() > 1 {
            media_file.parts.clone()
        } else {
            Vec::new()
        };
        let start = self
            .start
            .filter(|start| start.media_file_id == media_file.media_file_id)
            .map_or(Duration::ZERO, |start| start.position);

        MediaFileToPlay {
            content: self.content.clone(),
            media: self.media.clone(),
            image: self.image.clone(),
            media_file_id: media_file.media_file_id,
            duration: media_file.duration,
            parts,
            start,
        }
    }
}

/// Returns the Media File as it plays for the Media, or None when it holds none of its Parts.
///
/// Each app of a User on a TV reads it at every report, so it leaves out what `get_playback` reads
/// of the TV Show Episodes around.
#[tracing::instrument(skip_all, fields(media.id = %media_id, media_file.id = %media_file_id))]
pub async fn get_media_file_to_play(
    db: &Pool,
    user_id: UserId,
    media_id: MediaId,
    media_file_id: MediaFileId,
    locale: Locale,
) -> anyhow::Result<Option<MediaFileToPlay>> {
    let last_played = watch_progress::last_played(db, user_id, media_id).await?;

    let mut snapshot = store::begin_snapshot(db).await?;
    let read = read_media_to_play(
        &mut snapshot,
        media_id,
        Some(media_file_id),
        last_played,
        locale,
    )
    .await;
    let media_to_play = match read {
        Ok(media_to_play) => media_to_play,
        Err(GetPlaybackError::NotInLibrary) => return Ok(None),
        Err(GetPlaybackError::Internal(error)) => return Err(error),
    };
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what a TV plays")?;

    Ok(media_to_play
        .index_of(media_file_id)
        .map(|index| media_to_play.media_file_to_play(index)))
}

/// Returns the Media Files that play after this one, up to `limit`, as the Player would play them:
/// the Media's next ones, then those of the next TV Show Episodes, up to the first Episode missing
/// from the Library.
///
/// It reads each Media as `get_playback` does, so that one place says what plays next. That's a few
/// queries for each of them: call it when what plays changes, not as it goes.
#[tracing::instrument(skip_all, fields(media.id = %media_id, media_file.id = %media_file_id))]
pub async fn list_next_media_files(
    db: &Pool,
    user_id: UserId,
    media_id: MediaId,
    media_file_id: MediaFileId,
    locale: Locale,
    limit: usize,
) -> anyhow::Result<Vec<MediaFileToPlay>> {
    let mut next_media_files = Vec::new();
    let mut media_to_read = Some((media_id, Some(media_file_id)));

    while let Some((media_id, playing_media_file_id)) = media_to_read {
        let playback =
            match read_playback(db, user_id, media_id, playing_media_file_id, locale).await {
                Ok(playback) => playback,
                // Its last Media File went away, so nothing follows
                Err(GetPlaybackError::NotInLibrary) => break,
                Err(GetPlaybackError::Internal(error)) => return Err(error),
            };
        let media_to_play = &playback.media_to_play;

        let first_index = match playing_media_file_id {
            Some(playing) => match media_to_play.index_of(playing) {
                Some(index) => index + 1,
                // It no longer holds the Media, so nothing follows it
                None => break,
            },
            None => 0,
        };
        let following = first_index..media_to_play.media_files.len();
        next_media_files.extend(following.map(|index| media_to_play.media_file_to_play(index)));

        media_to_read = playback
            .next_episode
            .filter(|episode| episode.is_in_library && next_media_files.len() < limit)
            .map(|episode| (episode.id, None));
    }

    next_media_files.truncate(limit);
    Ok(next_media_files)
}
