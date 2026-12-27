//! Casting: the Screen token that lets a TV take the User's Playback Session over from their Player.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    Screen, ScreenId, ScreenKind, ScreenRequestError, ScreenTicket,
    observability::{self, CastStep},
};
use crate::{
    AppContext,
    domain::{
        accounts::{sessions::SessionId, users::CurrentUser},
        library::media_files::MediaFileId,
        playback::{self, PlayingTracks},
    },
    utils::time::{deserialize_seconds, serialize_seconds},
};

/// What a Screen shows: each time it says so, or as its User casts, for the TV to go on from there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PlayerSnapshot {
    /// The one the Screen plays
    pub media_file_id: MediaFileId,
    /// From the beginning of the Media File
    #[serde(
        rename = "position_seconds",
        deserialize_with = "deserialize_seconds",
        serialize_with = "serialize_seconds"
    )]
    #[schema(value_type = f64, minimum = 0)]
    pub position: Duration,
    /// A video that loads isn't paused
    pub is_paused: bool,
    pub tracks: PlayingTracks,
    /// The name of the Quality the User picked, such as `720p`, or null for Auto
    #[schema(required = true)]
    pub quality: Option<String>,
}

/// Lets a TV of this name go on with what the Player shows, and returns what its Screen token seals.
/// The Player keeps the User's Playback Session until the TV connects, within 30 seconds, so a cast
/// that fails changes nothing.
#[tracing::instrument(skip_all, fields(media_file.id = %shown.media_file_id))]
pub async fn prepare_cast(
    context: &AppContext,
    user: &CurrentUser,
    session_id: SessionId,
    player_id: ScreenId,
    tv_name: String,
    shown: PlayerSnapshot,
) -> Result<ScreenTicket, ScreenRequestError> {
    if !playback::can_play(&context.db, shown.media_file_id).await? {
        return Err(ScreenRequestError::NotFound);
    }

    let tv = Screen {
        id: ScreenId(Uuid::new_v4()),
        kind: ScreenKind::Tv,
        name: tv_name,
    };
    if !context
        .screens
        .wait_for_cast(user.id, player_id, tv.id, shown)
    {
        return Err(ScreenRequestError::PlayingElsewhere);
    }

    observability::cast_stepped(CastStep::Started);
    Ok(ScreenTicket {
        session_id,
        screen: tv,
        is_chromecast: true,
    })
}
