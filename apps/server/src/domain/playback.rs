//! Playback: Users play Media in the Player, which streams their Media Files in HLS.
//!
//! `list_versions` says which Media Files Play can start a Media with. A Player and a TV then play one
//! Media File at a time: `get_playback` gives the Player where to start it, from the position that
//! `record_position` saves as it plays, and the ones before and after it, as `versions` has the
//! rules. `get_media_file_to_play` and `list_next_media_files` describe what a TV plays, and
//! `get_next_media_file_id` says what it moves to. `stream_choices` gives the tracks and Qualities to
//! pick from, and the tracks that a file starts with.
//! `titles_by_media_file` names Media Files that don't play, such as those of Problem Reports.
//!
//! A player reads the file's streams: `get_master_playlist` gives the User the Qualities, Audio
//! Tracks and Text Track Choices they can play, named in their Locale, and `Streams` gives every
//! viewer the playlists, headers and segments they share. ffmpeg makes the segments from the file
//! the first time a player asks for them, about 2 minutes at a time, into the cache folder.
//!
//! `Thumbnails` are the small pictures of a video that the seek bars show, which a job makes ahead of
//! playing. `MarkerSearch` finds the Markers of a video, such as its Intro, in another job: the Player
//! offers to skip some, and `record_position` counts a Media as Watched from its Credits.

mod audio;
mod bit_rates;
pub mod jobs;
mod markers;
mod media_file_to_play;
mod observability;
mod playlists;
mod qualities;
mod runs;
mod segments;
mod store;
mod stream;
mod stream_choices;
mod stream_path;
mod streams;
mod thumbnails;
mod tracks;
mod versions;

use std::time::Duration;

use anyhow::Context;
use serde::Serialize;
use utoipa::ToSchema;

pub use self::{
    markers::{Marker, MarkerKind, MarkerSearch},
    media_file_to_play::{
        MediaFileTitles, MediaFileToPlay, NeighboringFile, Playback, PlaybackContent,
        PlaybackMedia, PlaybackPart, StartFrom, get_media_file_to_play, get_next_media_file_id,
        get_playback, list_next_media_files, titles_by_media_file,
    },
    stream_choices::{
        AudioTrackChoice, LastPlaying, QualityChoice, StreamChoices, TrackChoice, choose_tracks,
        get_stream_choices,
    },
    streams::Streams,
    thumbnails::{ThumbnailLayout, Thumbnails},
    tracks::PlayingTracks,
};
use self::{
    stream_path::{QualityName, SegmentFormat},
    versions::{SummarizedVideo, Video, Videos},
};
use crate::{
    AppContext,
    db::{self, Pool, Transaction},
    domain::{
        accounts::{preferences::UserPreferences, users::UserId},
        contents::MediaId,
        library::{
            media_files::{self, MediaFileId},
            tracks::Definition,
        },
        watch_progress::{self, MediaPosition, ResumePoint},
    },
};

/// How long before its end a Media File that another one follows counts as finished. A player's
/// length can fall a few seconds short of the file's, and its last report comes before its end.
const FILE_END: Duration = Duration::from_secs(10);

/// How long a video that ffprobe or ffmpeg couldn't read waits before a job tries it again, for its
/// Thumbnails as for its Markers: a busy disk may be why
const RETRY_UNREADABLE_AFTER: Duration = Duration::from_hours(24);

/// A Media File that Play can start a Media with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Version {
    pub media_file_id: MediaFileId,
    /// Without its folders
    pub file_name: String,
    pub definition: Definition,
    /// In any HDR format, such as HDR10 or Dolby Vision
    pub is_hdr: bool,
    /// In bytes
    pub size: i64,
    /// Each once, in the file's order, as BCP 47 tags such as `fr-CA`, without commentaries and
    /// audio descriptions
    pub audio_languages: Vec<String>,
}

/// The reason a Media or a Media File can't play.
#[derive(Debug, thiserror::Error)]
pub enum GetPlaybackError {
    /// There's no such Media File, or no video holds a Part of the Media, as for a Book
    #[error("no such video in the Library")]
    NotInLibrary,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a User's position in a Media File isn't saved.
#[derive(Debug, thiserror::Error)]
pub enum RecordPositionError {
    /// There's no such video, or it holds no Media
    #[error("no such video in the Library")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// A playlist, a header or a segment, as a stream request answers with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamFile {
    pub bytes: Vec<u8>,
    /// Its MIME type, such as `video/mp4`
    pub content_type: &'static str,
}

/// Where a master playlist plays, which decides the Qualities it lists, and its default tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamTarget<'a> {
    /// A Player, which plays the one its User picks among them all. It starts in the languages of the
    /// Media File it played before this one, if any
    Player { last: Option<LastPlaying> },
    /// A TV, which can't be told to play one of several: its playlist lists the one with this name
    /// alone. Without it, or when the Media File lacks it, it lists all those a TV is offered. The
    /// server tells the TV which tracks to play
    Tv { quality_name: Option<&'a str> },
}

/// The reason a file of a stream can't be served.
#[derive(Debug, thiserror::Error)]
pub enum StreamError {
    /// There's no such Media File, playlist, track or segment
    #[error("no such file in the stream")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl StreamFile {
    fn playlist(playlist: String) -> Self {
        Self {
            bytes: playlist.into_bytes(),
            content_type: "application/vnd.apple.mpegurl",
        }
    }

    fn header(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            content_type: "video/mp4",
        }
    }

    /// A segment as its stream's format is served: an fMP4 segment, or a WebVTT one.
    fn segment(bytes: Vec<u8>, format: SegmentFormat) -> Self {
        Self {
            bytes,
            content_type: format.content_type(),
        }
    }
}

/// Returns the Versions of the Media, one at least, the one to suggest first. `versions` has the
/// rules.
#[tracing::instrument(skip_all, fields(media.id = %media_id))]
pub async fn list_versions(
    db: &Pool,
    user_id: UserId,
    media_id: MediaId,
) -> Result<Vec<Version>, GetPlaybackError> {
    let mut snapshot = db::begin_snapshot(db).await?;
    let videos = store::read_videos_of_media(&mut snapshot, &[media_id]).await?;
    if videos.is_empty() {
        return Err(GetPlaybackError::NotInLibrary);
    }

    let last_played = watch_progress::last_played(&mut snapshot, user_id, &[media_id]).await?;
    let last_media_file_id =
        watch_progress::last_media_file_of_content(&mut snapshot, user_id, media_id).await?;
    // With the last one played, which can be of another Media
    let compared_ids: Vec<MediaFileId> = videos
        .iter()
        .map(|video| video.id)
        .chain(last_media_file_id)
        .collect();
    let summaries = media_files::list_video_summaries(&mut snapshot, &compared_ids).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of a Media's Versions")?;

    let last_video = last_media_file_id.and_then(|id| Some((id, summaries.get(&id)?.clone())));
    let videos = Videos::new(videos, summaries);
    let resume_part_number = last_played.map(|it| it.resume_point.part_number);
    let versions = videos.versions_to_pick(
        media_id,
        resume_part_number,
        last_video.as_ref().map(|(id, summary)| (*id, summary)),
    );
    Ok(versions
        .into_iter()
        .map(|SummarizedVideo { video, summary }| Version {
            media_file_id: video.id,
            file_name: summary.file_name.clone(),
            definition: summary.definition,
            is_hdr: summary.is_hdr,
            size: summary.size,
            audio_languages: summary.audio_languages.clone(),
        })
        .collect())
}

/// Reads the videos that hold a Part of these Media, for the rules to choose among.
async fn read_videos(snapshot: &mut Transaction, media_ids: &[MediaId]) -> anyhow::Result<Videos> {
    let videos = store::read_videos_of_media(snapshot, media_ids).await?;
    let video_ids: Vec<MediaFileId> = videos.iter().map(|video| video.id).collect();
    let summaries = media_files::list_video_summaries(snapshot, &video_ids).await?;
    Ok(Videos::new(videos, summaries))
}

/// Saves that the User is at this position of the Media File, in the progress of each Media it
/// holds, such as both Episodes of a file of two. A Media's progress counts through all the Media
/// Files it plays from when this one plays, such as the two of a Sports Event.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn record_position(
    context: &AppContext,
    user_id: UserId,
    media_file_id: MediaFileId,
    position: Duration,
) -> Result<(), RecordPositionError> {
    let playing = store::read_video(&context.db, media_file_id)
        .await?
        .ok_or(RecordPositionError::NotFound)?;
    let markers = markers::read_markers(&context.db, media_file_id).await?;
    let credits_start = markers
        .iter()
        .find(|marker| marker.kind == MarkerKind::Credits)
        .map(|credits| credits.start);

    // Each viewer's Player reports every 10 seconds, and most videos play alone: only the others are
    // compared with the rest of their Media
    let positions: Vec<MediaPosition> = if playing.holds_its_whole_media() {
        let position_in = |media_id| {
            position_in_media(
                media_id,
                &[&playing],
                media_file_id,
                position,
                credits_start,
            )
        };
        playing
            .media_ids()
            .into_iter()
            .filter_map(position_in)
            .collect()
    } else {
        let mut snapshot = db::begin_snapshot(&context.db).await?;
        let videos = read_videos(&mut snapshot, &playing.media_ids()).await?;
        snapshot
            .commit()
            .await
            .context("failed to end the snapshot of the Media playing")?;

        // It can have gone since
        let playing = videos
            .get(media_file_id)
            .ok_or(RecordPositionError::NotFound)?;
        let position_in = |media_id| {
            let playing_media = videos.playing_media(playing, media_id);
            position_in_media(
                media_id,
                &playing_media,
                media_file_id,
                position,
                credits_start,
            )
        };
        playing
            .video
            .media_ids()
            .into_iter()
            .filter_map(position_in)
            .collect()
    };

    watch_progress::record(context, user_id, &positions).await?;
    Ok(())
}

/// Returns the User's master playlist of the Media File: the Qualities its target plays, its Audio
/// Tracks and its Text Track Choices, named in their Locale, with the ones it starts with as the
/// defaults.
///
/// Every URL it writes carries the stream token, which the player sends back with its next
/// requests.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_master_playlist(
    db: &Pool,
    media_file_id: MediaFileId,
    preferences: &UserPreferences,
    target: StreamTarget<'_>,
    stream_token: &str,
) -> Result<StreamFile, StreamError> {
    let video = media_files::get_video(db, media_file_id)
        .await?
        .ok_or(StreamError::NotFound)?;
    let last = match target {
        StreamTarget::Player { last } => last,
        StreamTarget::Tv { .. } => None,
    };
    let first_tracks = stream_choices::choose_first_tracks(db, &video, preferences, last).await?;
    let qualities = match target {
        StreamTarget::Player { .. } => qualities::qualities(&video),
        StreamTarget::Tv { quality_name } => {
            let picked_name = quality_name.and_then(QualityName::parse);
            let offered = qualities::qualities_for_tv(&video);
            let picked = offered
                .iter()
                .find(|quality| Some(quality.name) == picked_name);
            match picked {
                Some(picked) => vec![picked.clone()],
                None => offered,
            }
        }
    };

    Ok(StreamFile::playlist(playlists::master_playlist(
        &video,
        &qualities,
        preferences,
        first_tracks,
        stream_token,
    )))
}

/// Returns how far a position in one of the videos is in the whole Media, which plays from all of
/// them, or None when that video isn't one of them. `credits_start` is where that video's Credits
/// start, if it has some.
fn position_in_media(
    media_id: MediaId,
    videos: &[&Video],
    media_file_id: MediaFileId,
    position: Duration,
    credits_start: Option<Duration>,
) -> Option<MediaPosition> {
    let mut index = videos.iter().position(|video| video.id == media_file_id)?;
    let mut position = position.min(videos[index].duration);
    // Those of a file that another one follows come in the middle of the Media
    let is_last_file = index + 1 == videos.len();
    let has_reached_credits = is_last_file && credits_start.is_some_and(|start| position >= start);

    // At the end of a file, the User is at the beginning of the next one, where they resume
    let is_at_file_end = position + FILE_END >= videos[index].duration;
    if is_at_file_end && !is_last_file {
        index += 1;
        position = Duration::ZERO;
    }

    let length_of = |videos: &[&Video]| videos.iter().map(|video| video.duration).sum();
    let before: Duration = length_of(&videos[..index]);
    let playing = videos[index];
    Some(MediaPosition {
        media_id,
        media_file_id: playing.id,
        position: before + position,
        duration: length_of(videos),
        has_reached_credits,
        resume_point: ResumePoint {
            part_number: playing.first_part_number(media_id)?,
            position,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::{
        versions::tests::{file_id, media_id, video},
        *,
    };

    fn hours(count: u64) -> Duration {
        Duration::from_hours(count)
    }

    /// Returns the User's position in Media 1, which plays from these videos of an hour, when they
    /// are at this position of one of them.
    fn position_in(playing: &[&Video], number: u128, position: Duration) -> MediaPosition {
        position_in_media(media_id(1), playing, file_id(number), position, None).unwrap()
    }

    #[test]
    fn counts_a_position_through_the_files_before_it() {
        let (first, second) = (video(1, &[(1, 1)]), video(2, &[(1, 2)]));
        let playing = [&first, &second];

        let in_the_second = position_in(&playing, 2, hours(1) / 2);

        assert_eq!(in_the_second.position, hours(1) + hours(1) / 2);
        assert_eq!(in_the_second.duration, hours(2));
        assert_eq!(in_the_second.resume_point.part_number, 2);
        assert_eq!(in_the_second.resume_point.position, hours(1) / 2);
        assert_eq!(position_in(&playing, 2, hours(5)).position, hours(2));
    }

    #[test]
    fn counts_the_last_seconds_of_a_file_as_the_beginning_of_the_next() {
        let (first, second) = (video(1, &[(1, 1)]), video(2, &[(1, 2)]));
        let playing = [&first, &second];

        let file_end = hours(1).checked_sub(FILE_END).unwrap();
        for position in [file_end, hours(1), hours(5)] {
            let after_the_first = position_in(&playing, 1, position);
            assert_eq!(after_the_first.position, hours(1));
            assert_eq!(after_the_first.media_file_id, file_id(2));
            assert_eq!(after_the_first.resume_point.position, Duration::ZERO);
        }

        let just_before = file_end.checked_sub(Duration::from_millis(1)).unwrap();
        assert_eq!(
            position_in(&playing, 1, just_before).media_file_id,
            file_id(1)
        );
        // Nothing follows the last one
        assert_eq!(position_in(&playing, 2, hours(1)).media_file_id, file_id(2));
    }
}
