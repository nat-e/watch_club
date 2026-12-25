//! Users' Profile Pictures, which the apps show in avatars.

use axum::{
    extract::State,
    http::{
        StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE},
    },
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    domain::accounts::{
        profile_pictures::{self, ProfilePictureFiles, ProfilePictureId},
        users::CurrentUser,
    },
    error::{self, ApiError, ErrorBody},
    routes::{Binary, Path},
};

/// Lets the apps keep a picture for good, as another picture has another ID
const KEEP_FOR_GOOD: &str = "private, max-age=31536000, immutable";

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new().routes(routes!(get_profile_picture))
}

/// Returns a Profile Picture, to any signed-in User. Its content never changes.
#[utoipa::path(
    get,
    path = "/profile-pictures/{profile_picture_id}",
    params(("profile_picture_id" = ProfilePictureId, Path, description = "The Profile Picture's ID")),
    responses(
        (status = OK, body = inline(Binary), content_type = "image/jpeg"),
        (status = NOT_FOUND, body = ErrorBody<GetProfilePictureRequestError>, description = "There's no such Profile Picture"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_profile_picture(
    State(files): State<ProfilePictureFiles>,
    _: CurrentUser,
    Path(profile_picture_id): Path<ProfilePictureId>,
) -> Result<Response, GetProfilePictureRequestError> {
    let jpeg = profile_pictures::read(&files, profile_picture_id)
        .await?
        .ok_or(GetProfilePictureRequestError::NotFound)?;
    let headers = [(CONTENT_TYPE, "image/jpeg"), (CACHE_CONTROL, KEEP_FOR_GOOD)];
    Ok((headers, jpeg).into_response())
}

/// The failures of a request for a Profile Picture.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum GetProfilePictureRequestError {
    #[error("no such Profile Picture")]
    NotFound,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl IntoResponse for GetProfilePictureRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
