//! The signed-in User, their User Preferences, with how the API sends and takes them, their password,
//! their App Sign-In Link and their Profile Picture.

use std::collections::BTreeSet;

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::CurrentSession,
    domain::accounts::{
        app_sign_in_links,
        preferences::{self, AudioLanguage, Locale, TrackLanguage, UserPreferences},
        profile_pictures::{self, ProfilePictureId, SetProfilePictureError},
        users::{self, ChangePasswordError, CurrentUser, Password, UserId},
    },
    error::{self, ApiError, ErrorBody},
    routes::{Binary, Bytes, Json, users::ApiPasswordError},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(get_current_user))
        .routes(routes!(update_preferences))
        .routes(routes!(change_password))
        .routes(routes!(create_app_sign_in_link))
        .routes(routes!(set_profile_picture, remove_profile_picture))
}

/// Returns the signed-in User.
#[utoipa::path(
    get,
    path = "/me",
    responses((status = OK, body = CurrentUserResponse)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn get_current_user(current_user: CurrentUser) -> Json<CurrentUserResponse> {
    Json(current_user.into())
}

/// Saves the signed-in User's preferences, and returns the User with the new preferences.
#[utoipa::path(
    put,
    path = "/me/preferences",
    request_body = UserPreferencesBody,
    responses((status = OK, body = CurrentUserResponse)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn update_preferences(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Json(body): Json<UserPreferencesBody>,
) -> Result<Json<CurrentUserResponse>, ApiError> {
    let current_user = preferences::save(&context, current_user.id, &body.into()).await?;
    Ok(Json(current_user.into()))
}

/// Changes the signed-in User's password, and signs them out on their other devices.
#[utoipa::path(
    put,
    path = "/me/password",
    request_body = ChangePasswordRequest,
    responses(
        (status = NO_CONTENT, description = "Changed"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<ChangePasswordRequestError>, description = "The current password is wrong, or the new one breaks the rules"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn change_password(
    State(context): State<AppContext>,
    session: CurrentSession,
    Json(request): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ChangePasswordRequestError> {
    let new_password = Password::parse(request.new_password).map_err(ApiPasswordError::from)?;
    users::change_password(
        &context,
        session.user.id,
        &session.token,
        request.current_password,
        new_password,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The signed-in User's current password, and the one they choose instead.
#[derive(Deserialize, ToSchema)]
#[schema(as = PasswordChange)]
struct ChangePasswordRequest {
    #[schema(value_type = String)]
    current_password: SecretString,
    #[schema(value_type = String)]
    new_password: SecretString,
}

/// The failures of a request to change the signed-in User's password.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ChangePasswordRequestError {
    #[error("wrong current password")]
    WrongPassword,
    /// The new password breaks the rules
    #[error(transparent)]
    InvalidPassword {
        #[from]
        reason: ApiPasswordError,
    },
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<ChangePasswordError> for ChangePasswordRequestError {
    fn from(error: ChangePasswordError) -> Self {
        match error {
            ChangePasswordError::WrongPassword => Self::WrongPassword,
            ChangePasswordError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for ChangePasswordRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::WrongPassword | Self::InvalidPassword { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Creates the signed-in User's App Sign-In Link, which signs them in to the mobile app once, for 30
/// minutes. It replaces their last link, which stops working.
#[utoipa::path(
    post,
    path = "/me/app-sign-in-link",
    responses((status = CREATED, body = AppSignInLink)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn create_app_sign_in_link(
    State(context): State<AppContext>,
    current_user: CurrentUser,
) -> Result<(StatusCode, Json<AppSignInLink>), ApiError> {
    let token = app_sign_in_links::create(&context, current_user.id).await?;
    let link = AppSignInLink {
        token: token.expose_secret().to_owned(),
    };
    Ok((StatusCode::CREATED, Json(link)))
}

/// A link that signs a User in to the mobile app once, until it expires.
#[derive(Serialize, ToSchema)]
struct AppSignInLink {
    /// The token in the link
    token: String,
}

/// Makes the image the signed-in User's Profile Picture, in place of the last one, and returns the User
/// with it.
#[utoipa::path(
    put,
    path = "/me/profile-picture",
    request_body(content = inline(Binary), content_type = "application/octet-stream", description = "A JPEG, PNG or WebP image, of up to 2 MB and 4096 pixels wide or high"),
    responses(
        (status = OK, body = CurrentUserResponse),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<SetProfilePictureRequestError>, description = "The body isn't an image the server can read"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn set_profile_picture(
    State(context): State<AppContext>,
    current_user: CurrentUser,
    Bytes(image): Bytes,
) -> Result<Json<CurrentUserResponse>, SetProfilePictureRequestError> {
    let current_user = profile_pictures::set(&context, current_user.id, Vec::from(image)).await?;
    Ok(Json(current_user.into()))
}

/// The failures of a request to save the signed-in User's Profile Picture.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum SetProfilePictureRequestError {
    /// Not a JPEG, PNG or WebP image, or one that is too large or broken
    #[error("the image can't be read")]
    UnreadableImage,
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<SetProfilePictureError> for SetProfilePictureRequestError {
    fn from(error: SetProfilePictureError) -> Self {
        match error {
            SetProfilePictureError::UnreadableImage => Self::UnreadableImage,
            SetProfilePictureError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for SetProfilePictureRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::UnreadableImage => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// Removes the signed-in User's Profile Picture, if any, and returns the User without it.
#[utoipa::path(
    delete,
    path = "/me/profile-picture",
    responses((status = OK, body = CurrentUserResponse)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn remove_profile_picture(
    State(context): State<AppContext>,
    current_user: CurrentUser,
) -> Result<Json<CurrentUserResponse>, ApiError> {
    let current_user = profile_pictures::remove(&context, current_user.id).await?;
    Ok(Json(current_user.into()))
}

/// The signed-in User, including what only this User can see: their User Preferences.
#[derive(Serialize, ToSchema)]
#[schema(as = CurrentUser)]
pub(super) struct CurrentUserResponse {
    id: UserId,
    username: String,
    /// The ID of their Profile Picture, or none without one
    #[schema(required = true)]
    profile_picture_id: Option<ProfilePictureId>,
    is_instance_administrator: bool,
    preferences: UserPreferencesBody,
}

impl From<CurrentUser> for CurrentUserResponse {
    fn from(current_user: CurrentUser) -> Self {
        Self {
            id: current_user.id,
            username: current_user.username,
            profile_picture_id: current_user.profile_picture_id,
            is_instance_administrator: current_user.is_instance_administrator,
            preferences: current_user.preferences.into(),
        }
    }
}

/// A User's personal choices that shape their WatchClub experience.
#[derive(Serialize, Deserialize, ToSchema)]
#[schema(as = UserPreferences)]
struct UserPreferencesBody {
    /// The User's language and country for WatchClub's interface
    locale: Locale,
    /// The User's default language for video playback
    audio_language: AudioLanguage,
    /// The User's default subtitle language for video playback, or none for no subtitles
    // Required even though it can be null, so that leaving it out doesn't turn subtitles off
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    subtitle_language: Option<TrackLanguage>,
    /// The audio languages in which the User watches videos without subtitles
    languages_without_subtitles: BTreeSet<TrackLanguage>,
    /// Whether the User wants the SDH Text Track of each language that has one
    prefers_sdh: bool,
}

impl From<UserPreferences> for UserPreferencesBody {
    fn from(preferences: UserPreferences) -> Self {
        Self {
            locale: preferences.locale,
            audio_language: preferences.audio_language,
            subtitle_language: preferences.subtitle_language,
            languages_without_subtitles: preferences.languages_without_subtitles,
            prefers_sdh: preferences.prefers_sdh,
        }
    }
}

impl From<UserPreferencesBody> for UserPreferences {
    fn from(body: UserPreferencesBody) -> Self {
        Self {
            locale: body.locale,
            audio_language: body.audio_language,
            subtitle_language: body.subtitle_language,
            languages_without_subtitles: body.languages_without_subtitles,
            prefers_sdh: body.prefers_sdh,
        }
    }
}
