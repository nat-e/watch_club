//! Playback: Users play Media in the Player, which streams their Media Files in HLS.
//!
//! `get_playback` says what the Player plays for a Media: the Media Files that hold its Parts, in
//! order, and where the User stopped in them, which `record_position` saves as they play. Its
//! player then reads each file's streams: `get_master_playlist` gives the User the Qualities, Audio
//! Tracks and Text Track Choices they can play, named in their Locale, and `Streams` gives every
//! viewer the playlists, headers and segments they share. ffmpeg makes the segments from the file
//! the first time a player asks for them, about 2 minutes at a time, into the cache folder.
//!
//! The server plays a Media on a TV itself: `media_file_to_play` gives it one Media File at a time,
//! with what follows it, and `stream_choices` the tracks and Qualities it plays.

mod audio;
mod bit_rates;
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
mod tracks;

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap},
    time::Duration,
};

use anyhow::Context;
use serde::Serialize;
use utoipa::ToSchema;

pub use self::{
    media_file_to_play::{MediaFileToPlay, get_media_file_to_play, list_next_media_files},
    stream_choices::{
        LastPlaying, QualityChoice, StreamChoices, TrackChoice, choose_tracks, get_stream_choices,
    },
    streams::Streams,
    tracks::PlayingTracks,
};
use self::{
    store::HeldPart,
    stream_path::{QualityName, SegmentFormat},
};
use crate::{
    AppContext,
    db::{Pool, Transaction},
    domain::{
        accounts::{
            preferences::{Locale, UserPreferences},
            users::UserId,
        },
        contents::{ContentId, ExternalContentId, Image, MediaId},
        library::media_files::{self, MediaFileId},
        watch_progress::{self, LastPlayed, MediaPosition, ResumePoint},
    },
};

/// How long before its end a Media File that another one follows counts as finished. A player's
/// length can fall a few seconds short of the file's, and its last report comes before its end.
const FILE_END: Duration = Duration::from_secs(10);

/// What the Player plays for a Media, and the TV Show Episodes around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playback {
    pub media_to_play: MediaToPlay,
    /// The TV Show Episode in the Library before it, which Previous goes to
    pub previous_episode: Option<PlaybackEpisode>,
    /// The next TV Show Episode, released or in the Library, that its Media Files don't hold, which
    /// Next and the end of its last Media File go to
    pub next_episode: Option<PlaybackEpisode>,
}

/// A Media with the Media Files it plays from, and where the User stopped in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaToPlay {
    pub content: PlaybackContent,
    pub media: PlaybackMedia,
    /// The Media's picture, else its Content's backdrop
    pub image: Option<Image>,
    /// Each Part of the Media once, in watching order
    pub media_files: Vec<PlaybackMediaFile>,
    /// Where the User stopped, or None to play it from its beginning
    pub start: Option<PlaybackStart>,
}

/// The Content of the Media being played, with its texts in the User's Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaybackContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
}

/// The Media being played, with its texts in the User's Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaybackMedia {
    pub id: MediaId,
    /// Its title, such as a TV Show Episode's, or null for a Movie's one Media
    #[schema(required = true)]
    pub title: Option<String>,
    /// The group it's in, such as a TV Show Episode's season
    #[schema(required = true)]
    pub group_number: Option<i32>,
    #[schema(required = true)]
    pub number_in_group: Option<i32>,
}

/// Where the Player starts a Media that its User resumes: at a position in one of its Media Files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackStart {
    pub media_file_id: MediaFileId,
    pub position: Duration,
}

/// A TV Show Episode the Player moves to from the one it plays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaybackEpisode {
    pub id: MediaId,
    /// Its season number
    #[schema(required = true)]
    pub group_number: Option<i32>,
    /// Its number in its season
    #[schema(required = true)]
    pub number_in_group: Option<i32>,
    /// Whether the Player can play it: it never skips a missing one, but stops before it
    pub is_in_library: bool,
}

/// A Media File the Player plays, with the Parts of the Media it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackMediaFile {
    pub media_file_id: MediaFileId,
    /// How long it plays
    pub duration: Duration,
    /// In watching order
    pub parts: Vec<PlaybackPart>,
}

/// A Part of the Media that a Media File holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaybackPart {
    /// From 1, in watching order: 1 for the whole of most Media
    pub number: i32,
    /// Its name from its file's Source, such as Sportarr's Main Card
    #[schema(required = true)]
    pub name: Option<String>,
}

/// The reason the Player can't play a Media.
#[derive(Debug, thiserror::Error)]
pub enum GetPlaybackError {
    /// There's no such Media, or no video holds one of its Parts, as for a Book
    #[error("no such Media in the Library")]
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

/// Where a master playlist plays, which decides the Qualities it lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamTarget<'a> {
    /// A Player, which plays the one its User picks among them all
    Player,
    /// A TV, which can't be told to play one of several: its playlist lists the one with this name
    /// alone. Without it, or when the Media File lacks it, it lists all those a TV is offered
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

/// Returns what the Player plays for the Media, with its texts in the Locale: the Media Files that
/// hold its Parts, in watching order, where the User stopped in them, and the TV Show Episodes it
/// moves to.
///
/// Of several copies of a Part, it plays the one the User last played, else the one holding the
/// most Parts of the Media, then the oldest, so that a file of two Parts plays instead of their
/// separate files.
#[tracing::instrument(skip_all, fields(media.id = %media_id))]
pub async fn get_playback(
    db: &Pool,
    user_id: UserId,
    media_id: MediaId,
    locale: Locale,
) -> Result<Playback, GetPlaybackError> {
    read_playback(db, user_id, media_id, None, locale).await
}

/// Does `get_playback`'s work, also for a Media that already plays from a Media File: it then keeps
/// that one, whichever copy the User last played.
async fn read_playback(
    db: &Pool,
    user_id: UserId,
    media_id: MediaId,
    playing_media_file_id: Option<MediaFileId>,
    locale: Locale,
) -> Result<Playback, GetPlaybackError> {
    let last_played = watch_progress::last_played(db, user_id, media_id).await?;

    let mut snapshot = store::begin_snapshot(db).await?;
    let media_to_play = read_media_to_play(
        &mut snapshot,
        media_id,
        playing_media_file_id,
        last_played,
        locale,
    )
    .await?;

    // The Episodes the Player moves to, which depend on what the files playing already hold
    let media_file_ids_playing: Vec<MediaFileId> = media_to_play
        .media_files
        .iter()
        .map(|media_file| media_file.media_file_id)
        .collect();
    let episodes_around =
        store::read_episodes_around(&mut snapshot, media_id, &media_file_ids_playing).await?;

    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what the Player plays")?;

    Ok(Playback {
        media_to_play,
        previous_episode: episodes_around.previous,
        next_episode: episodes_around.next,
    })
}

/// Reads what the Media plays: from the Media File it already plays from, if any, else from the one
/// the User last played.
async fn read_media_to_play(
    transaction: &mut Transaction,
    media_id: MediaId,
    playing_media_file_id: Option<MediaFileId>,
    last_played: Option<LastPlayed>,
    locale: Locale,
) -> Result<MediaToPlay, GetPlaybackError> {
    let media = store::read_media(transaction, media_id, locale)
        .await?
        .ok_or(GetPlaybackError::NotInLibrary)?;
    let held_parts = store::read_held_parts(transaction, media_id).await?;
    let last_media_file_id = last_played.and_then(|last_played| last_played.media_file_id);
    let media_files =
        media_files_to_play(&held_parts, playing_media_file_id.or(last_media_file_id));
    if media_files.is_empty() {
        return Err(GetPlaybackError::NotInLibrary);
    }

    let start = last_played.and_then(|last_played| start_to_resume(&media_files, last_played));
    Ok(MediaToPlay {
        content: PlaybackContent {
            id: media.content_id,
            external_content_id: media.external_content_id,
            title: media.content_title,
        },
        media: PlaybackMedia {
            id: media.media_id,
            title: media.media_title,
            group_number: media.group_number,
            number_in_group: media.number_in_group,
        },
        image: media.image,
        media_files,
        start,
    })
}

/// Saves that the User is at this position of the Media File, in the progress of each Media it
/// holds, such as both Episodes of a file of two. A Media's progress counts through all the Media
/// Files it plays from, such as the two of a Sports Event.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn record_position(
    context: &AppContext,
    user_id: UserId,
    media_file_id: MediaFileId,
    position: Duration,
) -> Result<(), RecordPositionError> {
    let held_parts = store::read_held_parts_of_media_in_file(&context.db, media_file_id).await?;
    if held_parts.is_empty() {
        return Err(RecordPositionError::NotFound);
    }

    let mut held_parts_by_media: BTreeMap<MediaId, Vec<HeldPart>> = BTreeMap::new();
    for part in held_parts {
        held_parts_by_media
            .entry(part.media_id)
            .or_default()
            .push(part);
    }
    let positions: Vec<MediaPosition> = held_parts_by_media
        .into_iter()
        .filter_map(|(media_id, held_parts)| {
            let media_files = media_files_to_play(&held_parts, Some(media_file_id));
            position_in_media(media_id, &media_files, media_file_id, position)
        })
        .collect();

    watch_progress::record(context, user_id, &positions).await?;
    Ok(())
}

/// Returns the User's master playlist of the Media File: the Qualities its target plays, its Audio
/// Tracks and its Text Track Choices, named in their Locale, with their Preferred Audio Track and
/// Preferred Text Track as the defaults.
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
    let qualities = match target {
        StreamTarget::Player => qualities::qualities(&video),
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
        stream_token,
    )))
}

/// Returns the Media Files the Player plays, in watching order, each Part of the Media once: the
/// one the User last played for the Parts it holds, then, for each Part not held by a file already
/// playing, the copy holding the most of its Parts, then the oldest.
fn media_files_to_play(
    held_parts: &[HeldPart],
    last_media_file_id: Option<MediaFileId>,
) -> Vec<PlaybackMediaFile> {
    let mut parts_held: HashMap<MediaFileId, usize> = HashMap::new();
    for part in held_parts {
        *parts_held.entry(part.media_file_id).or_default() += 1;
    }

    // The file last played goes first, so it takes its Parts before any other copy
    let mut ordered: Vec<&HeldPart> = held_parts.iter().collect();
    ordered.sort_by_key(|part| {
        (
            Some(part.media_file_id) != last_media_file_id,
            part.part_number,
            Reverse(parts_held[&part.media_file_id]),
            part.media_file_id,
        )
    });

    let mut media_files: Vec<PlaybackMediaFile> = Vec::new();
    let mut parts_played: BTreeSet<i32> = BTreeSet::new();

    for part in &ordered {
        if parts_played.contains(&part.part_number) {
            continue;
        }
        // The first file of a Part is the one to play, and it holds every Part it shares with it,
        // already in watching order. Another file can then repeat a Part of the one last played,
        // when the Library has a Media both whole and in pieces: too rare to handle
        let file_parts: Vec<&HeldPart> = ordered
            .iter()
            .copied()
            .filter(|other| other.media_file_id == part.media_file_id)
            .collect();
        parts_played.extend(file_parts.iter().map(|part| part.part_number));

        media_files.push(PlaybackMediaFile {
            media_file_id: part.media_file_id,
            duration: part.duration,
            parts: file_parts
                .iter()
                .map(|part| PlaybackPart {
                    number: part.part_number,
                    name: part.part_name.clone(),
                })
                .collect(),
        });
    }

    media_files.sort_by_key(first_part_number);
    media_files
}

/// Returns the number of the first Part that the Media File holds, which always holds one.
fn first_part_number(media_file: &PlaybackMediaFile) -> i32 {
    media_file.parts[0].number
}

/// Returns where the User stopped in the Media Files to play: in the one they last played, else,
/// when it's gone, in the one that starts with the same Part, such as the better copy that replaced
/// it. None once they finished the Media, or when no file goes that far, so it plays from its
/// beginning.
fn start_to_resume(
    media_files: &[PlaybackMediaFile],
    last_played: LastPlayed,
) -> Option<PlaybackStart> {
    let ResumePoint {
        part_number,
        position,
    } = last_played.resume_point?;

    let media_file = media_files
        .iter()
        .find(|file| Some(file.media_file_id) == last_played.media_file_id)
        .or_else(|| {
            media_files
                .iter()
                .find(|file| first_part_number(file) == part_number)
        })
        .filter(|file| position < file.duration)?;
    Some(PlaybackStart {
        media_file_id: media_file.media_file_id,
        position,
    })
}

/// Returns how far a position in one of the Media Files is in the whole Media, which plays from all
/// of them, or None when that file isn't one of them.
fn position_in_media(
    media_id: MediaId,
    media_files: &[PlaybackMediaFile],
    media_file_id: MediaFileId,
    position: Duration,
) -> Option<MediaPosition> {
    let mut index = media_files
        .iter()
        .position(|file| file.media_file_id == media_file_id)?;
    let mut position = position.min(media_files[index].duration);
    // At the end of a file, the User is at the beginning of the next one, where they resume
    let is_at_file_end = position + FILE_END >= media_files[index].duration;
    if is_at_file_end && index + 1 < media_files.len() {
        index += 1;
        position = Duration::ZERO;
    }

    let length_of = |files: &[PlaybackMediaFile]| files.iter().map(|file| file.duration).sum();
    let before: Duration = length_of(&media_files[..index]);
    let playing = &media_files[index];
    Some(MediaPosition {
        media_id,
        media_file_id: playing.media_file_id,
        position: before + position,
        duration: length_of(media_files),
        resume_point: ResumePoint {
            part_number: first_part_number(playing),
            position,
        },
    })
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn id(media_file: u128) -> MediaFileId {
        MediaFileId::from_bytes(*Uuid::from_u128(media_file).as_bytes())
    }

    /// The Media that every file of a test holds Parts of.
    fn media_id() -> MediaId {
        MediaId::from_bytes(*Uuid::nil().as_bytes())
    }

    /// A Part held by a Media File of an hour.
    fn held(media_file: u128, part_number: i32) -> HeldPart {
        HeldPart {
            media_id: media_id(),
            media_file_id: id(media_file),
            duration: hours(1),
            part_number,
            part_name: None,
        }
    }

    fn hours(count: u64) -> Duration {
        Duration::from_hours(count)
    }

    #[test]
    fn plays_one_media_file_of_a_movie() {
        let parts = [held(1, 1), held(2, 1)];

        let media_files = media_files_to_play(&parts, None);

        assert_eq!(media_files.len(), 1);
        assert_eq!(media_files[0].parts.len(), 1);
    }

    #[test]
    fn plays_the_file_of_several_parts_instead_of_their_own() {
        // A Sports Event whose Prelims and Main Card are in one file, and in two others
        let parts = [held(1, 1), held(2, 1), held(1, 2), held(3, 2)];

        let media_files = media_files_to_play(&parts, None);

        assert_eq!(media_files.len(), 1);
        assert_eq!(media_files[0].parts.len(), 2);
    }

    #[test]
    fn plays_each_part_once_in_order() {
        let parts = [held(1, 1), held(2, 2)];

        let media_files = media_files_to_play(&parts, None);

        assert_eq!(media_files.len(), 2);
        assert_eq!(media_files[0].media_file_id, id(1));
        assert_eq!(media_files[1].parts[0].number, 2);
    }

    #[test]
    fn picks_the_file_holding_the_most_parts_then_the_oldest_from_unsorted_rows() {
        // Unsorted: Part 2 before Part 1, a newer single-Part file before an older one, and a
        // newer two-Part file (id 5) after an older single-Part file (id 1)
        let parts = [
            held(4, 2),
            held(5, 2),
            held(3, 1),
            held(1, 1),
            held(5, 1),
            // Part 3 has two copies of one Part each: the older (id 2) must win over the newer (id 6)
            held(6, 3),
            held(2, 3),
        ];

        let media_files = media_files_to_play(&parts, None);

        assert_eq!(media_files.len(), 2);
        assert_eq!(media_files[0].media_file_id, id(5));
        assert_eq!(
            media_files[0]
                .parts
                .iter()
                .map(|part| part.number)
                .collect::<Vec<_>>(),
            [1, 2],
        );
        assert_eq!(media_files[1].media_file_id, id(2));
        assert_eq!(media_files[1].parts[0].number, 3);
    }

    #[test]
    fn keeps_the_file_last_played_for_its_parts_only() {
        // Two copies of the Prelims and of the Main Card, the first ones the oldest
        let parts = [held(1, 1), held(2, 2), held(3, 1), held(4, 2)];

        let playing = |last_played| {
            media_files_to_play(&parts, Some(id(last_played)))
                .iter()
                .map(|file| file.media_file_id)
                .collect::<Vec<_>>()
        };

        assert_eq!(playing(3), [id(3), id(2)]);
        assert_eq!(playing(4), [id(1), id(4)]);
        // Gone
        assert_eq!(playing(5), [id(1), id(2)]);
    }

    /// Where a User stopped: 30 minutes into the Media File, which starts with the Part.
    fn stopped_in(media_file: Option<u128>, part_number: i32) -> LastPlayed {
        LastPlayed {
            media_file_id: media_file.map(id),
            resume_point: Some(ResumePoint {
                part_number,
                position: hours(1) / 2,
            }),
        }
    }

    #[test]
    fn resumes_in_the_file_last_played_else_in_the_one_with_its_part() {
        let media_files = media_files_to_play(&[held(1, 1), held(2, 2)], None);
        let started_file = |last_played| {
            start_to_resume(&media_files, last_played).map(|start| start.media_file_id)
        };

        assert_eq!(started_file(stopped_in(Some(2), 2)), Some(id(2)));
        assert_eq!(started_file(stopped_in(None, 2)), Some(id(2)));
        assert_eq!(started_file(stopped_in(None, 3)), None);
        let watched = LastPlayed {
            media_file_id: Some(id(2)),
            resume_point: None,
        };
        assert_eq!(started_file(watched), None);
    }

    #[test]
    fn starts_over_when_the_new_copy_is_shorter_than_the_position() {
        let mut short_copy = held(1, 1);
        short_copy.duration = hours(1) / 4;
        let media_files = media_files_to_play(&[short_copy], None);

        assert_eq!(start_to_resume(&media_files, stopped_in(None, 1)), None);
    }

    #[test]
    fn counts_a_position_through_the_files_before_it() {
        let media_files = media_files_to_play(&[held(1, 1), held(2, 2)], None);
        let position_in = |media_file, position| {
            position_in_media(media_id(), &media_files, id(media_file), position).unwrap()
        };

        let in_the_second = position_in(2, hours(1) / 2);
        assert_eq!(in_the_second.position, hours(1) + hours(1) / 2);
        assert_eq!(in_the_second.duration, hours(2));
        assert_eq!(in_the_second.resume_point.part_number, 2);
        assert_eq!(in_the_second.resume_point.position, hours(1) / 2);

        assert_eq!(position_in(2, hours(5)).position, hours(2));
    }

    #[test]
    fn counts_the_last_seconds_of_a_file_as_the_beginning_of_the_next() {
        let media_files = media_files_to_play(&[held(1, 1), held(2, 2)], None);
        let position_in = |media_file, position| {
            position_in_media(media_id(), &media_files, id(media_file), position).unwrap()
        };

        let file_end = hours(1).checked_sub(FILE_END).unwrap();
        for position in [file_end, hours(1), hours(5)] {
            let after_the_first = position_in(1, position);
            assert_eq!(after_the_first.position, hours(1));
            assert_eq!(after_the_first.media_file_id, id(2));
            assert_eq!(after_the_first.resume_point.position, Duration::ZERO);
        }

        let just_before = file_end.checked_sub(Duration::from_millis(1)).unwrap();
        assert_eq!(position_in(1, just_before).media_file_id, id(1));
        // Nothing follows the last one
        assert_eq!(position_in(2, hours(1)).media_file_id, id(2));
    }
}
