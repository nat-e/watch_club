//! The Media File that a Screen plays, with what shows it, and the ones around it.

use std::{collections::HashMap, time::Duration};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    GetPlaybackError,
    markers::{self, Marker},
    qualities::{qualities, qualities_for_chromecast},
    read_videos,
    store::{self, MediaRow},
    stream_choices::{
        LastPlaying, QualityChoice, TrackChoice, TrackChoices, choose_starting_tracks,
    },
    tracks::PlayingTracks,
    versions::{self, Video},
};
use crate::{
    db::{self, Pool, Transaction},
    domain::{
        accounts::{preferences::Locale, users::CurrentUser},
        contents::{ContentId, ExternalContentId, Image, MediaId},
        library::media_files::{self, MediaFileId},
        watch_progress,
    },
};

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

/// A Part of the Media that a Media File holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlaybackPart {
    /// From 1, in watching order: 1 for the whole of most Media
    pub number: i32,
    /// Its name from its file's Source, such as Sportarr's Main Card
    #[schema(required = true)]
    pub name: Option<String>,
}

/// Where a Media File starts when a Player plays it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartFrom {
    /// Where the User stopped in it, else its beginning, as when they press Play
    LastPosition,
    /// As when the Player moves to it from another one
    Beginning,
}

/// A Media File that a Screen is about to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaFileToOpen {
    pub media_file_id: MediaFileId,
    pub start_from: StartFrom,
    /// What the Screen played before, if anything, whose languages it goes on in
    pub last_playing: Option<LastPlaying>,
    /// Whether it plays on a Chromecast, which can't play every Quality
    pub is_for_chromecast: bool,
}

/// What a Screen plays: a Media File, and the ones around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playback {
    pub playing: MediaFileToPlay,
    /// Where it starts
    pub start: Duration,
    /// Those of the Media File playing, by start
    pub markers: Vec<Marker>,
    /// The ones the User can pick, in the order of its master playlist
    pub audio_tracks: Vec<TrackChoice>,
    /// Its Text Track Choices, in the order of its master playlist
    pub text_tracks: Vec<TrackChoice>,
    pub starting_tracks: PlayingTracks,
    /// Those that the Screen may play, the best first
    pub qualities: Vec<QualityChoice>,
    /// The one its texts are in
    pub locale: Locale,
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
}

/// What shows a Media File, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaFileTitles {
    pub content: PlaybackContent,
    /// The Media it holds, in watching order: two for a file of two Episodes
    pub media: Vec<PlaybackMedia>,
    /// The Parts to name in its title, in watching order: none when it holds the whole of its Media
    pub parts: Vec<PlaybackPart>,
    /// The picture of its first Media, else its Content's backdrop
    #[schema(required = true)]
    pub image: Option<Image>,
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

/// Returns the Media File as a Screen plays it for the User, with where it starts and on which tracks,
/// the ones it moves to, and its texts in their Locale. `versions` has the rules of what comes before
/// and after it.
///
/// After another one of the same Content, it starts on the tracks in the same languages, else on the
/// User's preferred ones. After itself, as when the User moves it to another Screen, it goes on with
/// the very same tracks.
#[tracing::instrument(skip_all, fields(media_file.id = %opened.media_file_id))]
pub async fn get_playback(
    db: &Pool,
    user: &CurrentUser,
    opened: MediaFileToOpen,
) -> Result<Playback, GetPlaybackError> {
    let preferences = &user.preferences;
    let MediaFileToOpen {
        media_file_id,
        start_from,
        last_playing,
        is_for_chromecast,
    } = opened;

    let mut snapshot = db::begin_snapshot(db).await?;
    let playing_media_ids = store::read_media_in_video(&mut snapshot, media_file_id).await?;
    if playing_media_ids.is_empty() {
        return Err(GetPlaybackError::NotInLibrary);
    }

    let previous_media_id = store::read_previous_episode(&mut snapshot, &playing_media_ids).await?;
    let next_media_id = store::read_next_episode(&mut snapshot, &playing_media_ids).await?;

    // The videos of its Media and of the Episodes around, which can play before or after it
    let mut media_ids = playing_media_ids.clone();
    media_ids.extend(previous_media_id);
    media_ids.extend(next_media_id);
    let videos = read_videos(&mut snapshot, &media_ids).await?;
    // They can hold other Media too, such as the Episode after the next one
    media_ids.extend(videos.iter().flat_map(Video::media_ids));
    let titles =
        MediaTitles::new(store::read_media(&mut snapshot, &media_ids, preferences.locale).await?);
    let last_played = match start_from {
        StartFrom::LastPosition => {
            watch_progress::last_played(&mut snapshot, user.id, &playing_media_ids).await?
        }
        StartFrom::Beginning => None,
    };
    let markers = markers::read_markers(&mut snapshot, media_file_id).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what a Screen plays")?;

    let video = media_files::get_video(db, media_file_id)
        .await?
        .ok_or(GetPlaybackError::NotInLibrary)?;
    let tracks = TrackChoices::new(&video, preferences);
    let starting_tracks = choose_starting_tracks(db, &video, preferences, last_playing).await?;
    let qualities = if is_for_chromecast {
        qualities_for_chromecast(&video)
    } else {
        qualities(&video)
    };

    let playing = videos
        .get(media_file_id)
        .ok_or(GetPlaybackError::NotInLibrary)?;
    let start = versions::start_of(&playing.video, videos.iter(), last_played);
    let next = match videos.after(playing, next_media_id) {
        Some(next) => Some(titles.neighboring_file(&next.video)),
        // A missing Episode has no video to play
        None => next_media_id.map(|media_id| titles.missing_episode(media_id)),
    };
    Ok(Playback {
        playing: titles.media_file_to_play(&playing.video)?,
        start,
        markers,
        audio_tracks: tracks.audio,
        text_tracks: tracks.text,
        starting_tracks,
        qualities: qualities.iter().map(QualityChoice::from).collect(),
        locale: preferences.locale,
        previous: videos
            .before(playing, previous_media_id)
            .map(|previous| titles.neighboring_file(&previous.video)),
        next,
    })
}

/// Returns the Media File as it plays, with its texts in the Locale, or None when it's gone, or holds
/// no Media.
///
/// Each app of a User on a TV reads it at every report, so it leaves out what `get_playback` reads
/// of the Media Files around.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_media_file_to_play(
    db: &Pool,
    media_file_id: MediaFileId,
    locale: Locale,
) -> anyhow::Result<Option<MediaFileToPlay>> {
    let mut snapshot = db::begin_snapshot(db).await?;
    let media_file = read_media_file_to_play(&mut snapshot, media_file_id, locale).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what a TV plays")?;
    Ok(media_file)
}

/// Does what `get_media_file_to_play` does, in the caller's snapshot.
async fn read_media_file_to_play(
    snapshot: &mut Transaction,
    media_file_id: MediaFileId,
    locale: Locale,
) -> anyhow::Result<Option<MediaFileToPlay>> {
    let Some(video) = store::read_video(&mut *snapshot, media_file_id).await? else {
        return Ok(None);
    };
    let titles = MediaTitles::new(store::read_media(snapshot, &video.media_ids(), locale).await?);
    titles.media_file_to_play(&video).map(Some)
}

/// Returns the titles of these Media Files, in the Locale, leaving out those that hold no Media.
#[tracing::instrument(skip_all, fields(media_files.count = media_file_ids.len()))]
pub async fn titles_by_media_file(
    db: &Pool,
    media_file_ids: &[MediaFileId],
    locale: Locale,
) -> anyhow::Result<HashMap<MediaFileId, MediaFileTitles>> {
    if media_file_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let mut snapshot = db::begin_snapshot(db).await?;
    let videos = store::read_videos_by_id(&mut snapshot, media_file_ids).await?;
    if videos.is_empty() {
        snapshot
            .commit()
            .await
            .context("failed to end the snapshot of Media Files' titles")?;
        return Ok(HashMap::new());
    }

    let media_ids: Vec<MediaId> = videos.iter().flat_map(Video::media_ids).collect();
    let titles = MediaTitles::new(store::read_media(&mut snapshot, &media_ids, locale).await?);
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of Media Files' titles")?;

    videos
        .iter()
        .map(|video| Ok((video.id, titles.media_file_titles(video)?)))
        .collect()
}

/// Returns the Media Files that play after this one, up to `limit`, as the Player would play them,
/// up to the first TV Show Episode missing from the Library.
///
/// That's a few queries for each of them: call it when what plays changes, not as it goes.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn list_next_media_files(
    db: &Pool,
    media_file_id: MediaFileId,
    locale: Locale,
    limit: usize,
) -> anyhow::Result<Vec<MediaFileToPlay>> {
    let mut snapshot = db::begin_snapshot(db).await?;
    let mut next_media_files = Vec::new();
    let mut playing_id = media_file_id;

    while next_media_files.len() < limit {
        let Some(next_id) = read_next_media_file_id(&mut snapshot, playing_id).await? else {
            break;
        };
        let next = read_media_file_to_play(&mut snapshot, next_id, locale)
            .await?
            .context("the video that plays next is gone from its own snapshot")?;
        next_media_files.push(next);
        playing_id = next_id;
    }

    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what plays next")?;
    Ok(next_media_files)
}

/// Returns the Media File that plays once this one ended, or None after the last, or before a TV
/// Show Episode missing from the Library. It's the one that `get_playback` names as the next.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id))]
pub async fn get_next_media_file_id(
    db: &Pool,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<MediaFileId>> {
    let mut snapshot = db::begin_snapshot(db).await?;
    let next_id = read_next_media_file_id(&mut snapshot, media_file_id).await?;
    snapshot
        .commit()
        .await
        .context("failed to end the snapshot of what plays next")?;
    Ok(next_id)
}

/// Does what `get_next_media_file_id` does, in the caller's snapshot.
async fn read_next_media_file_id(
    snapshot: &mut Transaction,
    media_file_id: MediaFileId,
) -> anyhow::Result<Option<MediaFileId>> {
    let mut media_ids = store::read_media_in_video(snapshot, media_file_id).await?;
    if media_ids.is_empty() {
        return Ok(None);
    }

    let next_media_id = store::read_next_episode(snapshot, &media_ids).await?;
    media_ids.extend(next_media_id);
    let videos = read_videos(snapshot, &media_ids).await?;

    let next = videos
        .get(media_file_id)
        .and_then(|playing| videos.after(playing, next_media_id));
    Ok(next.map(|next| next.video.id))
}

/// The Media that videos hold, with what shows them, in the User's Locale.
struct MediaTitles(Vec<MediaRow>);

impl MediaTitles {
    const fn new(media: Vec<MediaRow>) -> Self {
        Self(media)
    }

    fn media_file_to_play(&self, video: &Video) -> anyhow::Result<MediaFileToPlay> {
        let MediaFileTitles {
            content,
            media,
            parts,
            image,
        } = self.media_file_titles(video)?;
        Ok(MediaFileToPlay {
            media_file_id: video.id,
            duration: video.duration,
            content,
            media,
            parts,
            image,
        })
    }

    fn media_file_titles(&self, video: &Video) -> anyhow::Result<MediaFileTitles> {
        let first_media = self
            .0
            .iter()
            .find(|row| row.media_id == video.parts[0].media_id)
            .context("a video's Media wasn't read")?;

        Ok(MediaFileTitles {
            content: PlaybackContent {
                id: first_media.content_id,
                external_content_id: first_media.external_content_id.clone(),
                title: first_media.content_title.clone(),
            },
            media: self.media(&video.media_ids()),
            parts: parts_to_name(video),
            image: first_media.image.clone(),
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
