//! Casting: the ticket that lets a TV take the User's Playback Session over from their Player.

use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    ScreenId,
    observability::{self, CastStep},
    store::{self, NowPlaying},
};
use crate::{
    AppContext,
    domain::{
        accounts::{sessions::SessionId, users::CurrentUser},
        contents::MediaId,
        library::media_files::MediaFileId,
        playback::{self, PlayingTracks},
    },
};

/// What a Player shows when its User casts, which the TV goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerSnapshot {
    pub media_id: MediaId,
    pub media_file_id: MediaFileId,
    pub position: Duration,
    pub is_paused: bool,
    /// None when the Player doesn't know them, which starts the TV on the User's preferred ones
    pub tracks: Option<PlayingTracks>,
    /// The name of the Quality its User picked, or None for Auto
    pub quality: Option<String>,
}

/// What lets a TV take a Playback Session over from the Player that cast to it, then come back when
/// it loses its connection. The TV gets it sealed, as a TV token.
///
/// It holds what the Player showed, so that a cast changes nothing until the TV is there.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TvTicket {
    /// The sign-in of the device that cast, which the TV acts for
    pub(super) session_id: SessionId,
    pub(super) from_screen_id: ScreenId,
    pub(super) tv_screen_id: ScreenId,
    pub(super) tv_name: String,
    pub issued_at: Timestamp,
    pub(super) playing: NowPlaying,
}

/// The reason a Player can't cast.
#[derive(Debug, thiserror::Error)]
pub enum PrepareCastError {
    /// The Media File holds no Part of the Media, or is gone
    #[error("no such video in the Library")]
    NotFound,
    /// The User's Playback Session isn't on this Screen, such as once they played in another Player
    #[error("the User's Playback Session plays on another Screen")]
    PlayingElsewhere,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Returns the ticket that lets a TV of this name go on with what the Player shows. The Player keeps
/// the User's Playback Session until the TV connects, so a cast that fails changes nothing.
///
/// The User's Preferred Audio Track replaces one that the TV isn't offered. Subtitles or a Quality it
/// isn't offered are left out.
#[tracing::instrument(
    skip_all,
    fields(media.id = %shown.media_id, media_file.id = %shown.media_file_id),
)]
pub async fn prepare_cast(
    context: &AppContext,
    user: &CurrentUser,
    session_id: SessionId,
    screen_id: ScreenId,
    tv_name: String,
    shown: PlayerSnapshot,
) -> Result<TvTicket, PrepareCastError> {
    let db = &context.db;
    let PlayerSnapshot {
        media_id,
        media_file_id,
        position,
        is_paused,
        tracks,
        quality,
    } = shown;

    if !store::is_on_screen(db, user.id, screen_id).await? {
        return Err(PrepareCastError::PlayingElsewhere);
    }
    let locale = user.preferences.locale;
    playback::get_media_file_to_play(db, user.id, media_id, media_file_id, locale)
        .await?
        .ok_or(PrepareCastError::NotFound)?;
    let choices = playback::get_stream_choices(db, media_file_id, &user.preferences)
        .await?
        .ok_or(PrepareCastError::NotFound)?;

    let tracks = match tracks {
        Some(shown) => PlayingTracks {
            audio_track_id: shown
                .audio_track_id
                .filter(|&track_id| choices.has_audio_track(track_id))
                .or(choices.preferred_tracks.audio_track_id),
            text_track_id: shown
                .text_track_id
                .filter(|&track_id| choices.has_text_track(track_id)),
        },
        None => choices.preferred_tracks,
    };

    observability::cast_stepped(CastStep::Started);
    Ok(TvTicket {
        session_id,
        from_screen_id: screen_id,
        tv_screen_id: ScreenId(Uuid::new_v4()),
        tv_name,
        issued_at: Timestamp::now(),
        playing: NowPlaying {
            media_id,
            media_file_id,
            tracks,
            quality: quality.filter(|name| choices.has_quality(name)),
            position,
            is_paused,
        },
    })
}
