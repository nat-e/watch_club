//! The Media File that a Player or a TV plays, with what shows it, and the ones around it.

use std::{collections::HashMap, time::Duration};

use anyhow::Context;
use serde::Serialize;
use utoipa::ToSchema;

use super::{
    GetPlaybackError, PlaybackContent, PlaybackMedia, PlaybackPart,
    store::{self, MediaRow},
    versions::{EpisodeToStart, Video, Videos},
};
use crate::{
    db::Pool,
    domain::{
        accounts::{preferences::Locale, users::UserId},
        contents::{Image, MediaId},
        library::media_files::{self, MediaFileId},
        watch_progress,
    },
};

/// What a Player plays: a Media File, and the ones around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playback {
    pub playing: MediaFileToPlay,
    /// The one that Previous goes to
    pub previous: Option<NeighboringFile>,
    /// The one that Next and the end of the video go to
    pub next: Option<NeighboringFile>,
}

/// A Media File that plays, with what shows it, in the User's Locale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaFileToPlay {
    pub media_file_id: MediaFileId,
    pub duration: Duration,
    pub content: PlaybackContent,
    /// The Media it holds, in watching order: two for a file of two Episodes
    pub media: Vec<PlaybackMedia>,
    /// The Parts to name in its title, in watching order: none when it holds the whole of its Media
    pub parts: Vec<PlaybackPart>,
    /// The picture of its first Media, else its Content's backdrop
    pub image: Option<Image>,
    /// Where the User stopped in it, else its beginning
    pub start: Duration,
}

/// The Media File before or after another one, with its texts in the User's Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct NeighboringFile {
    /// Null for a TV Show Episode that isn't in the Library, which the Player stops before
    #[schema(required = true)]
    pub media_file_id: Option<MediaFileId>,
    /// The Media it holds, in watching order
    pub media: Vec<PlaybackMedia>,
    /// The Parts to name in its title, in watching order: none when it holds the whole of its Media
    pub parts: Vec<PlaybackPart>,
}

/// Returns the Media File as a Player plays it for the User, with the ones it moves to, and its
/// texts in the Locale. `versions` has the rules of what comes before and after it.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_playback(
    db: &Pool,
    user_id: UserId,
    media_file_id: MediaFileId,
    locale: Locale,
) -> Result<Playback, GetPlaybackError> {
    // The videos of its Media and of the Episodes around, which can play before or after it
    let mut snapshot = store::begin_snapshot(db).await?;
    let playing_media_ids = store::read_media_in_file(&mut snapshot, media_file_id).await?;
    let episodes_around = store::read_episodes_around(&mut snapshot, &playing_media_ids).await?;
    let mut media_ids = playing_media_ids.clone();
    media_ids.extend(episodes_around.previous);
    media_ids.extend(episodes_around.next);
    let videos = store::read_videos_of_media(&mut snapshot, &media_ids).await?;

    // They can hold other Media too, such as the Episode after the next one
    media_ids.extend(videos.iter().flat_map(Video::media_ids));
    let titles = MediaTitles::new(store::read_media(&mut snapshot, &media_ids, locale).await?);
    let video_ids: Vec<MediaFileId> = videos.iter().map(|video| video.id).collect();
    let summaries = media_files::list_video_summaries(&mut snapshot, &video_ids).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what a Player plays")?;

    let videos = Videos::new(videos, summaries);
    let playing = videos
        .get(media_file_id)
        .ok_or(GetPlaybackError::NotInLibrary)?;
    let last_played = watch_progress::last_played(db, user_id, &playing_media_ids).await?;
    let previous_episode = episode_to_start(db, user_id, episodes_around.previous).await?;
    let next_episode = episode_to_start(db, user_id, episodes_around.next).await?;

    let next = match videos.after(playing, next_episode) {
        Some(video) => Some(titles.neighboring_file(video)),
        // A missing Episode has no video to play
        None => episodes_around
            .next
            .map(|media_id| titles.missing_episode(media_id)),
    };
    Ok(Playback {
        playing: titles.media_file_to_play(playing, videos.start_of(playing, last_played))?,
        previous: videos
            .before(playing, previous_episode)
            .map(|video| titles.neighboring_file(video)),
        next,
    })
}

/// Returns the TV Show Episode as Play would start it for the User.
async fn episode_to_start(
    db: &Pool,
    user_id: UserId,
    media_id: Option<MediaId>,
) -> anyhow::Result<Option<EpisodeToStart>> {
    let Some(media_id) = media_id else {
        return Ok(None);
    };
    let last_played = watch_progress::last_played(db, user_id, &[media_id]).await?;
    Ok(Some(EpisodeToStart {
        media_id,
        resume_part_number: last_played.map(|it| it.resume_point.part_number),
    }))
}

/// Returns the Media File as it plays for the User, or None when it's gone, or holds no Media.
///
/// Each app of a User on a TV reads it at every report, so it leaves out what `get_playback` reads
/// of the Media Files around.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_media_file_to_play(
    db: &Pool,
    user_id: UserId,
    media_file_id: MediaFileId,
    locale: Locale,
) -> anyhow::Result<Option<MediaFileToPlay>> {
    let mut snapshot = store::begin_snapshot(db).await?;
    let media_ids = store::read_media_in_file(&mut snapshot, media_file_id).await?;
    let videos = store::read_videos_of_media(&mut snapshot, &media_ids).await?;
    let titles = MediaTitles::new(store::read_media(&mut snapshot, &media_ids, locale).await?);
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what a TV plays")?;

    // Nothing here compares them
    let videos = Videos::new(videos, HashMap::new());
    let Some(video) = videos.get(media_file_id) else {
        return Ok(None);
    };
    let last_played = watch_progress::last_played(db, user_id, &media_ids).await?;
    let start = videos.start_of(video, last_played);
    titles.media_file_to_play(video, start).map(Some)
}

/// Returns the Media Files that play after this one, up to `limit`, as the Player would play them,
/// up to the first TV Show Episode missing from the Library.
///
/// It reads each of them as `get_playback` does, so that one place says what plays next. That's a
/// few queries for each: call it when what plays changes, not as it goes.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn list_next_media_files(
    db: &Pool,
    user_id: UserId,
    media_file_id: MediaFileId,
    locale: Locale,
    limit: usize,
) -> anyhow::Result<Vec<MediaFileToPlay>> {
    let mut next_media_files = Vec::new();
    let mut read_media_file_id = media_file_id;

    loop {
        let playback = match get_playback(db, user_id, read_media_file_id, locale).await {
            Ok(playback) => playback,
            // It went away meanwhile, so nothing follows
            Err(GetPlaybackError::NotInLibrary) => break,
            Err(GetPlaybackError::Internal(error)) => return Err(error),
        };
        if read_media_file_id != media_file_id {
            next_media_files.push(playback.playing);
        }

        match playback.next.and_then(|next| next.media_file_id) {
            Some(next_id) if next_media_files.len() < limit => read_media_file_id = next_id,
            _ => break,
        }
    }
    Ok(next_media_files)
}

/// The Media that videos hold, with what shows them, in the User's Locale.
struct MediaTitles(Vec<MediaRow>);

impl MediaTitles {
    const fn new(media: Vec<MediaRow>) -> Self {
        Self(media)
    }

    fn media_file_to_play(
        &self,
        video: &Video,
        start: Duration,
    ) -> anyhow::Result<MediaFileToPlay> {
        let first_media = self
            .0
            .iter()
            .find(|row| row.media_id == video.parts[0].media_id)
            .context("a video's Media wasn't read")?;

        Ok(MediaFileToPlay {
            media_file_id: video.id,
            duration: video.duration,
            content: PlaybackContent {
                id: first_media.content_id,
                external_content_id: first_media.external_content_id.clone(),
                title: first_media.content_title.clone(),
            },
            media: self.media(&video.media_ids()),
            parts: parts_to_name(video),
            image: first_media.image.clone(),
            start,
        })
    }

    fn neighboring_file(&self, video: &Video) -> NeighboringFile {
        NeighboringFile {
            media_file_id: Some(video.id),
            media: self.media(&video.media_ids()),
            parts: parts_to_name(video),
        }
    }

    fn missing_episode(&self, media_id: MediaId) -> NeighboringFile {
        NeighboringFile {
            media_file_id: None,
            media: self.media(&[media_id]),
            parts: Vec::new(),
        }
    }

    /// Returns these Media, in watching order.
    fn media(&self, media_ids: &[MediaId]) -> Vec<PlaybackMedia> {
        self.0
            .iter()
            .filter(|row| media_ids.contains(&row.media_id))
            .map(|row| PlaybackMedia {
                id: row.media_id,
                title: row.media_title.clone(),
                group_number: row.group_number,
                number_in_group: row.number_in_group,
            })
            .collect()
    }
}

/// Returns the Parts to name in the video's title: those of the Media it doesn't hold the whole of.
fn parts_to_name(video: &Video) -> Vec<PlaybackPart> {
    video
        .parts
        .iter()
        .filter(|part| !part.is_of_whole_media)
        .map(|part| PlaybackPart {
            number: part.number,
            name: part.name.clone(),
        })
        .collect()
}
