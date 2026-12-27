//! Casting: the ticket that lets a TV take the User's Playback Session over from their Player.

use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    PlayerReportError, ScreenId,
    observability::{self, CastStep},
    store::{self, NowPlaying},
};
use crate::{
    AppContext,
    domain::{
        accounts::{sessions::SessionId, users::CurrentUser},
        library::media_files::MediaFileId,
        playback::{self, PlayingTracks},
    },
    utils::time::deserialize_seconds,
};

/// What a Player shows: as its User casts, for the TV to go on from there, or each time that a Player
/// in a browser reports to the Remote.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, ToSchema)]
pub struct PlayerSnapshot {
    /// The one the Player plays
    pub media_file_id: MediaFileId,
    /// From the beginning of the Media File
    #[serde(rename = "position_seconds", deserialize_with = "deserialize_seconds")]
    #[schema(value_type = f64, minimum = 0)]
    pub position: Duration,
    pub is_paused: bool,
    /// Null when the Player can't tell them. The TV then starts on the User's preferred ones, while the
    /// Remote shows none as picked
    #[schema(required = true)]
    pub tracks: Option<PlayingTracks>,
    /// The name of the Quality the User picked, such as `720p`, or null for Auto. The TV goes on in it.
    /// The Remote doesn't offer it for a Player
    #[schema(required = true)]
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

/// Returns the ticket that lets a TV of this name go on with what the Player shows. The Player keeps
/// the User's Playback Session until the TV connects, so a cast that fails changes nothing.
///
/// The User's Preferred Audio Track replaces one that the TV isn't offered, and the Text Track Choice
/// in the same language a Text Track shown before the User changed Prefer SDH. Other subtitles, such
/// as a Forced Text Track, turn them off, and a Quality it isn't offered is left out.
#[tracing::instrument(skip_all, fields(media_file.id = %shown.media_file_id))]
pub async fn prepare_cast(
    context: &AppContext,
    user: &CurrentUser,
    session_id: SessionId,
    screen_id: ScreenId,
    tv_name: String,
    shown: PlayerSnapshot,
) -> Result<TvTicket, PlayerReportError> {
    let db = &context.db;
    let PlayerSnapshot {
        media_file_id,
        position,
        is_paused,
        tracks,
        quality,
    } = shown;

    if !store::is_on_player(db, user.id, screen_id).await? {
        return Err(PlayerReportError::PlayingElsewhere);
    }
    let choices = playback::get_stream_choices(db, media_file_id, &user.preferences)
        .await?
        .ok_or(PlayerReportError::NotFound)?;

    let tracks = match tracks {
        Some(shown) => PlayingTracks {
            audio_track_id: shown
                .audio_track_id
                .filter(|&track_id| choices.has_audio_track(track_id))
                .or(choices.preferred_tracks.audio_track_id),
            text_track_id: shown
                .text_track_id
                .and_then(|track_id| choices.text_track_choice(track_id)),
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
            media_file_id,
            tracks,
            quality: quality.filter(|name| choices.has_quality(name)),
            position,
            is_paused,
        },
    })
}
