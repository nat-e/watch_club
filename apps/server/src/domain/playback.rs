//! Playback: Users play Media in the Player, which streams their Media Files in HLS.
//!
//! `get_playback` says what the Player plays for a Media: the Media Files that hold its Parts, in
//! order. Its player then reads each file's streams: `get_master_playlist` gives the User the
//! Qualities, Audio Tracks and Text Track Choices they can play, named in their Locale, and
//! `Streams` gives every viewer the playlists, headers and segments they share. ffmpeg makes the
//! segments from the file the first time a player asks for them, about 2 minutes at a time, into
//! the cache folder.

mod audio;
mod bit_rates;
mod observability;
mod playlists;
mod qualities;
mod runs;
mod segments;
mod store;
mod stream;
mod stream_path;
mod streams;
mod tracks;

use std::{
    cmp::Reverse,
    collections::{BTreeSet, HashMap},
};

use anyhow::Context;
use serde::Serialize;
use utoipa::ToSchema;

pub use self::streams::Streams;
use self::{qualities::qualities, store::HeldPartRow, stream_path::SegmentFormat};
use crate::{
    db::Pool,
    domain::{
        accounts::preferences::{Locale, UserPreferences},
        contents::{ContentId, ExternalContentId, MediaId},
        library::media_files::{self, MediaFileId},
    },
};

/// What the Player plays for a Media: its Media Files in order, and the TV Show Episodes around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playback {
    pub content: PlaybackContent,
    pub media: PlaybackMedia,
    /// Each Part of the Media once, in watching order
    pub media_files: Vec<PlaybackMediaFile>,
    /// The TV Show Episode in the Library before it, which Previous goes to
    pub previous_episode: Option<PlaybackEpisode>,
    /// The next TV Show Episode in the Library that its Media Files don't hold, which Next and the
    /// end of its last Media File go to
    pub next_episode: Option<PlaybackEpisode>,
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
}

/// A Media File the Player plays, with the Parts of the Media it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackMediaFile {
    pub media_file_id: MediaFileId,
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
    /// There's no such Media, or no Media File holds one of its Parts
    #[error("no such Media in the Library")]
    NotInLibrary,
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
/// hold its Parts, in watching order, and the TV Show Episodes it moves to.
///
/// Of several copies of a Part, it plays the one holding the most Parts of the Media, then the
/// oldest, so that a file of two Parts plays instead of their separate files.
#[tracing::instrument(skip_all, fields(media.id = %media_id))]
pub async fn get_playback(
    db: &Pool,
    media_id: MediaId,
    locale: Locale,
) -> Result<Playback, GetPlaybackError> {
    let mut snapshot = store::begin_snapshot(db).await?;

    let media = store::read_media(&mut snapshot, media_id, locale)
        .await?
        .ok_or(GetPlaybackError::NotInLibrary)?;
    let held_parts = store::read_held_parts(&mut snapshot, media_id).await?;
    let media_files = media_files_to_play(&held_parts);

    // The Episodes the Player moves to, which depend on what the files playing already hold
    let media_file_ids_playing: Vec<MediaFileId> = media_files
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
        media_files,
        previous_episode: episodes_around.previous,
        next_episode: episodes_around.next,
    })
}

/// Returns the User's master playlist of the Media File: its Qualities, Audio Tracks and Text
/// Track Choices, named in their Locale, with their Preferred Audio Track and Preferred Text Track
/// as the defaults.
///
/// Every URL it writes carries the stream token, which the player sends back with its next
/// requests.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_master_playlist(
    db: &Pool,
    media_file_id: MediaFileId,
    preferences: &UserPreferences,
    stream_token: &str,
) -> Result<StreamFile, StreamError> {
    let video = media_files::get_video(db, media_file_id)
        .await?
        .ok_or(StreamError::NotFound)?;
    let qualities = qualities(&video);

    Ok(StreamFile::playlist(playlists::master_playlist(
        &video,
        &qualities,
        preferences,
        stream_token,
    )))
}

/// Returns the Media Files the Player plays, in watching order, each Part of the Media once: for
/// each Part not held by a file already playing, the copy holding the most of its Parts, then the
/// oldest.
fn media_files_to_play(held_parts: &[HeldPartRow]) -> Vec<PlaybackMediaFile> {
    let mut parts_held: HashMap<MediaFileId, usize> = HashMap::new();
    for part in held_parts {
        *parts_held.entry(part.media_file_id).or_default() += 1;
    }

    let mut ordered: Vec<&HeldPartRow> = held_parts.iter().collect();
    ordered.sort_by_key(|part| {
        (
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
        // already in watching order
        let file_parts: Vec<&HeldPartRow> = ordered
            .iter()
            .copied()
            .filter(|other| other.media_file_id == part.media_file_id)
            .collect();
        parts_played.extend(file_parts.iter().map(|part| part.part_number));

        media_files.push(PlaybackMediaFile {
            media_file_id: part.media_file_id,
            parts: file_parts
                .iter()
                .map(|part| PlaybackPart {
                    number: part.part_number,
                    name: part.part_name.clone(),
                })
                .collect(),
        });
    }

    media_files
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn id(media_file: u128) -> MediaFileId {
        MediaFileId::from_bytes(*Uuid::from_u128(media_file).as_bytes())
    }

    fn held(media_file: u128, part_number: i32) -> HeldPartRow {
        HeldPartRow {
            media_file_id: id(media_file),
            part_number,
            part_name: None,
        }
    }

    #[test]
    fn plays_one_media_file_of_a_movie() {
        let parts = [held(1, 1), held(2, 1)];

        let media_files = media_files_to_play(&parts);

        assert_eq!(media_files.len(), 1);
        assert_eq!(media_files[0].parts.len(), 1);
    }

    #[test]
    fn plays_the_file_of_several_parts_instead_of_their_own() {
        // A Sports Event whose Prelims and Main Card are in one file, and in two others
        let parts = [held(1, 1), held(2, 1), held(1, 2), held(3, 2)];

        let media_files = media_files_to_play(&parts);

        assert_eq!(media_files.len(), 1);
        assert_eq!(media_files[0].parts.len(), 2);
    }

    #[test]
    fn plays_each_part_once_in_order() {
        let parts = [held(1, 1), held(2, 2)];

        let media_files = media_files_to_play(&parts);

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

        let media_files = media_files_to_play(&parts);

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
}
