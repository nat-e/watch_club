//! The play state: everything a Content's Play button and poster show the signed-in User. It puts
//! what `requests` and `watch_progress` answer side by side, so that neither depends on the other.

use std::collections::HashMap;

use anyhow::Context;
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::ContentId,
        requests::{self, Availability, AvailabilityError, RequestableContents},
        watch_progress::{self, ContentWatchProgress},
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Query},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new().routes(routes!(get_play_state_by_content))
}

/// Whether a User can play a Content, and what they watch next in it.
#[derive(Debug, Serialize, ToSchema)]
struct PlayState {
    availability: Availability,
    watch_progress: ContentWatchProgress,
}

/// Returns what each Content's Play or Request button and poster show the signed-in User, by
/// Content ID: whether it's in the Library, requested, requestable or not, how far they got in it,
/// and what they watch next.
#[utoipa::path(
    get,
    path = "/contents/play-state",
    params(PlayStateParams),
    responses(
        (status = OK, body = HashMap<ContentId, PlayState>, description = "Each Content's play state, by Content ID"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<GetPlayStateByContentRequestError>, description = "One of the IDs is no Content's"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_play_state_by_content(
    State(db): State<Pool>,
    State(requestable_contents): State<RequestableContents>,
    current_user: CurrentUser,
    Query(params): Query<PlayStateParams>,
) -> Result<Json<HashMap<ContentId, PlayState>>, GetPlayStateByContentRequestError> {
    let content_ids = params.content_ids;
    if content_ids.len() > MAX_CONTENTS_PER_PLAY_STATE_CALL {
        return Err(GetPlayStateByContentRequestError::TooManyContents);
    }

    // Fails for an unknown Content, which `watch_progress` leaves out
    let availabilities =
        requests::availability_by_content(&db, requestable_contents, current_user.id, &content_ids)
            .await?;
    let mut progress_by_content =
        watch_progress::progress_by_content(&db, current_user.id, &content_ids).await?;

    let play_states = availabilities
        .into_iter()
        .map(|(content_id, availability)| {
            let watch_progress = progress_by_content.remove(&content_id).with_context(|| {
                format!("no Watch Progress was read for the Content {content_id}")
            })?;
            let play_state = PlayState {
                availability,
                watch_progress,
            };
            Ok((content_id, play_state))
        })
        .collect::<anyhow::Result<_>>()?;
    Ok(Json(play_states))
}

/// The Contents to read, which repeat the parameter, as Browse's filters do.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PlayStateParams {
    /// The Contents' IDs in WatchClub, such as
    /// `content_ids=01a1f51d-b4d0-7612-b428-7d695b6a08c4&content_ids=…`
    #[param(max_items = 100)]
    content_ids: Vec<ContentId>,
}

// `max_items` above only takes a literal, so this keeps it in step with the limit, which the apps
// read from the document
const _: () = assert!(MAX_CONTENTS_PER_PLAY_STATE_CALL == 100);

/// The most Contents one call can ask the play state of. The apps bundle what a screen shows into
/// one call, and the limit keeps its queries and its URL short
const MAX_CONTENTS_PER_PLAY_STATE_CALL: usize = 100;

/// The failures of a request for the play state of some Contents.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum GetPlayStateByContentRequestError {
    /// One of the IDs is no Content's, which only a bug in the app asks about: WatchClub never
    /// deletes a Content
    #[error("no such Content")]
    UnknownContent,
    /// More Contents than one call takes, which the API's 400 answers: the OpenAPI document gives
    /// the limit as the parameter's `maxItems`
    #[error("at most {MAX_CONTENTS_PER_PLAY_STATE_CALL} Contents at a time")]
    #[serde(skip)]
    TooManyContents,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<AvailabilityError> for GetPlayStateByContentRequestError {
    fn from(error: AvailabilityError) -> Self {
        match error {
            AvailabilityError::UnknownContent => Self::UnknownContent,
            AvailabilityError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for GetPlayStateByContentRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::UnknownContent => StatusCode::UNPROCESSABLE_ENTITY,
            Self::TooManyContents => {
                return ApiError::InvalidRequest(self.to_string()).into_response();
            }
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
