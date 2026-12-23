//! Playlists: the signed-in User's Playlists, their Contents, sharing them, and the Playlists that
//! hold a Content, with how the API takes and sends them.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize, de::IntoDeserializer};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::{CurrentUser, UserId},
        contents::{ContentId, ContentType, ExternalContentId},
        playlists::{
            self, AddToPlaylistError, HeldContent, MyPlaylists, ParsePlaylistNameError,
            PlaylistAccess, PlaylistAccessError, PlaylistId, PlaylistItemId, PlaylistItemsPage,
            PlaylistName, SharePlaylistError, UserAccess,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path, Query},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(list_my_playlists, create_playlist))
        .routes(routes!(rename_playlist, delete_playlist))
        .routes(routes!(list_playlist_items))
        .routes(routes!(add_to_playlist, remove_from_playlist))
        .routes(routes!(list_held_contents))
        .routes(routes!(list_playlist_access, share_playlist))
        .routes(routes!(count_shared_unseen_playlists))
        .routes(routes!(mark_shared_playlists_seen))
        .routes(routes!(list_playlists_holding_content))
}

/// Returns the signed-in User's Playlists: those they own, the oldest first, then those shared with
/// them, the last shared first, with their posters in the User's Locale.
#[utoipa::path(
    get,
    path = "/playlists",
    responses((status = OK, body = MyPlaylists)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_my_playlists(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<MyPlaylists>, ApiError> {
    let locale = current_user.preferences.locale;
    let my_playlists = playlists::list_for_user(&db, current_user.id, locale).await?;
    Ok(Json(my_playlists))
}

/// Creates an empty, private Playlist that the signed-in User owns.
#[utoipa::path(
    post,
    path = "/playlists",
    request_body = PlaylistNameRequest,
    responses(
        (status = CREATED, body = NewPlaylist),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<CreatePlaylistRequestError>, description = "The name is blank or too long"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn create_playlist(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Json(request): Json<PlaylistNameRequest>,
) -> Result<(StatusCode, Json<NewPlaylist>), CreatePlaylistRequestError> {
    let name = PlaylistName::parse(&request.name)?;
    let id = playlists::create(&db, current_user.id, name).await?;
    Ok((StatusCode::CREATED, Json(NewPlaylist { id })))
}

/// A Playlist's name.
#[derive(Deserialize, ToSchema)]
#[schema(as = NewPlaylistName)]
struct PlaylistNameRequest {
    /// 1 to 30 characters, without the spaces around it
    name: String,
}

/// The Playlist that was created.
#[derive(Serialize, ToSchema)]
struct NewPlaylist {
    id: PlaylistId,
}

/// Renames the Playlist, if the signed-in User owns it and it isn't To Watch.
#[utoipa::path(
    patch,
    path = "/playlists/{playlist_id}",
    params(("playlist_id" = PlaylistId, Path, description = "The Playlist's ID")),
    request_body = PlaylistNameRequest,
    responses(
        (status = NO_CONTENT, description = "Renamed"),
        (status = FORBIDDEN, body = ErrorBody<RenamePlaylistRequestError>, description = "The User doesn't own it, or it's To Watch"),
        (status = NOT_FOUND, body = ErrorBody<RenamePlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<RenamePlaylistRequestError>, description = "The name is blank or too long"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn rename_playlist(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(playlist_id): Path<PlaylistId>,
    Json(request): Json<PlaylistNameRequest>,
) -> Result<StatusCode, RenamePlaylistRequestError> {
    let name = PlaylistName::parse(&request.name)?;
    playlists::rename(&db, current_user.id, playlist_id, name).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes the Playlist, if the signed-in User owns it, for the Users it's shared with too.
#[utoipa::path(
    delete,
    path = "/playlists/{playlist_id}",
    params(("playlist_id" = PlaylistId, Path, description = "The Playlist's ID")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = FORBIDDEN, body = ErrorBody<PlaylistRequestError>, description = "The User doesn't own it"),
        (status = NOT_FOUND, body = ErrorBody<PlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn delete_playlist(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(playlist_id): Path<PlaylistId>,
) -> Result<StatusCode, PlaylistRequestError> {
    playlists::delete(&db, current_user.id, playlist_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns a page of the Playlist's Contents, the last added first, with their texts in the
/// signed-in User's Locale, if they can see it.
#[utoipa::path(
    get,
    path = "/playlists/{playlist_id}/items",
    params(
        ("playlist_id" = PlaylistId, Path, description = "The Playlist's ID"),
        PlaylistItemsParams,
    ),
    responses(
        (status = OK, body = PlaylistItemsPage),
        (status = NOT_FOUND, body = ErrorBody<PlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_playlist_items(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(playlist_id): Path<PlaylistId>,
    Query(params): Query<PlaylistItemsParams>,
) -> Result<Json<PlaylistItemsPage>, PlaylistRequestError> {
    let locale = current_user.preferences.locale;
    let page =
        playlists::list_items(&db, current_user.id, playlist_id, params.after, locale).await?;
    Ok(Json(page))
}

/// The item a page of a Playlist starts after.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PlaylistItemsParams {
    /// The previous page's `next_after`, or none for the first page
    after: Option<PlaylistItemId>,
}

/// Adds the Content to the Playlist, if the signed-in User owns it or can Edit it. Does nothing when
/// the Playlist holds it already.
#[utoipa::path(
    put,
    path = "/playlists/{playlist_id}/items/{content_id}",
    params(
        ("playlist_id" = PlaylistId, Path, description = "The Playlist's ID"),
        ("content_id" = ContentId, Path, description = "The Content's ID in WatchClub"),
    ),
    responses(
        (status = NO_CONTENT, description = "The Playlist holds the Content"),
        (status = FORBIDDEN, body = ErrorBody<AddToPlaylistRequestError>, description = "The User can only View the Playlist"),
        (status = NOT_FOUND, body = ErrorBody<AddToPlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User, or there's no such Content"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn add_to_playlist(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path((playlist_id, content_id)): Path<(PlaylistId, ContentId)>,
) -> Result<StatusCode, AddToPlaylistRequestError> {
    playlists::add_content(&db, current_user.id, playlist_id, content_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes the Content from the Playlist, if the signed-in User owns it or can Edit it. Does nothing
/// when the Playlist doesn't hold it.
#[utoipa::path(
    delete,
    path = "/playlists/{playlist_id}/items/{content_id}",
    params(
        ("playlist_id" = PlaylistId, Path, description = "The Playlist's ID"),
        ("content_id" = ContentId, Path, description = "The Content's ID in WatchClub"),
    ),
    responses(
        (status = NO_CONTENT, description = "The Playlist doesn't hold the Content"),
        (status = FORBIDDEN, body = ErrorBody<PlaylistRequestError>, description = "The User can only View the Playlist"),
        (status = NOT_FOUND, body = ErrorBody<PlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn remove_from_playlist(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path((playlist_id, content_id)): Path<(PlaylistId, ContentId)>,
) -> Result<StatusCode, PlaylistRequestError> {
    playlists::remove_content(&db, current_user.id, playlist_id, content_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns those of the search results that the Playlist holds, with their IDs in WatchClub, if the
/// signed-in User can see it.
#[utoipa::path(
    get,
    path = "/playlists/{playlist_id}/held",
    params(
        ("playlist_id" = PlaylistId, Path, description = "The Playlist's ID"),
        HeldContentsParams,
    ),
    responses(
        (status = OK, body = Vec<HeldContent>),
        (status = NOT_FOUND, body = ErrorBody<PlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_held_contents(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(playlist_id): Path<PlaylistId>,
    Query(params): Query<HeldContentsParams>,
) -> Result<Json<Vec<HeldContent>>, PlaylistRequestError> {
    let external_content_ids: Vec<ExternalContentId> =
        params.ids.into_iter().map(|id| id.0).collect();
    let held =
        playlists::held_contents(&db, current_user.id, playlist_id, &external_content_ids).await?;
    Ok(Json(held))
}

/// The search results to look for in a Playlist.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct HeldContentsParams {
    /// Each search result's Content Type and External ID, such as `movie:9000003`, a parameter each:
    /// `ids=movie:9000003&ids=tv_show:9000005`
    #[serde(default)]
    #[param(value_type = Vec<String>)]
    ids: Vec<ExternalContentIdParam>,
}

/// A search result's External Content ID, as `held` takes it: its Content Type and its External ID,
/// with a colon between them, such as `movie:9000003`.
#[derive(Deserialize)]
#[serde(try_from = "String")]
struct ExternalContentIdParam(ExternalContentId);

impl TryFrom<String> for ExternalContentIdParam {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        // A Content Type has no colon, unlike some External IDs
        let invalid =
            || format!("{text} isn't a Content Type and an External ID, such as movie:9000003");
        let (content_type, external_id) = text.split_once(':').ok_or_else(invalid)?;
        let content_type = ContentType::deserialize(content_type.into_deserializer())
            .map_err(|_: serde::de::value::Error| invalid())?;
        let external_content_id =
            ExternalContentId::parse(content_type, external_id).ok_or_else(invalid)?;
        Ok(Self(external_content_id))
    }
}

/// Returns every other User, with their Playlist Access to the Playlist, if the signed-in User owns
/// it: those with access first, then by Username.
#[utoipa::path(
    get,
    path = "/playlists/{playlist_id}/access",
    params(("playlist_id" = PlaylistId, Path, description = "The Playlist's ID")),
    responses(
        (status = OK, body = Vec<UserAccess>),
        (status = FORBIDDEN, body = ErrorBody<PlaylistRequestError>, description = "The User doesn't own it"),
        (status = NOT_FOUND, body = ErrorBody<PlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_playlist_access(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(playlist_id): Path<PlaylistId>,
) -> Result<Json<Vec<UserAccess>>, PlaylistRequestError> {
    let accesses = playlists::list_access(&db, current_user.id, playlist_id).await?;
    Ok(Json(accesses))
}

/// Shares the Playlist, if the signed-in User owns it, with exactly these Users: the others lose
/// their access. It's Shared Unseen for those who didn't have access. A User given twice gets their
/// last access, and the owner among them counts for nothing.
#[utoipa::path(
    put,
    path = "/playlists/{playlist_id}/access",
    params(("playlist_id" = PlaylistId, Path, description = "The Playlist's ID")),
    request_body = Vec<ShareRequest>,
    responses(
        (status = NO_CONTENT, description = "Shared with exactly these Users"),
        (status = FORBIDDEN, body = ErrorBody<SharePlaylistRequestError>, description = "The User doesn't own it"),
        (status = NOT_FOUND, body = ErrorBody<SharePlaylistRequestError>, description = "There's no such Playlist, or it isn't shared with the User"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<SharePlaylistRequestError>, description = "One of the Users doesn't exist"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn share_playlist(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(playlist_id): Path<PlaylistId>,
    Json(request): Json<Vec<ShareRequest>>,
) -> Result<StatusCode, SharePlaylistRequestError> {
    let accesses = request
        .into_iter()
        .map(|share| (share.user_id, share.access));
    playlists::share(&db, current_user.id, playlist_id, accesses).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A User to share a Playlist with, and their Playlist Access.
#[derive(Deserialize, ToSchema)]
#[schema(as = Share)]
struct ShareRequest {
    user_id: UserId,
    access: PlaylistAccess,
}

/// Returns the number of the signed-in User's Shared Unseen Playlists, those shared with them since
/// they last left their Playlists, which the link to Playlists shows.
#[utoipa::path(
    get,
    path = "/playlists/unseen-count",
    responses((status = OK, body = SharedUnseenCount)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn count_shared_unseen_playlists(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<SharedUnseenCount>, ApiError> {
    let count = playlists::count_shared_unseen(&db, current_user.id).await?;
    Ok(Json(SharedUnseenCount { count }))
}

/// The number of a User's Shared Unseen Playlists.
#[derive(Debug, Serialize, ToSchema)]
struct SharedUnseenCount {
    count: i64,
}

/// Saves that the signed-in User saw the Playlists shared with them, which are no longer Shared
/// Unseen. The apps call it when the User leaves their Playlists.
#[utoipa::path(
    put,
    path = "/playlists/seen",
    responses((status = NO_CONTENT, description = "None of the Playlists shared with the User is Shared Unseen")),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn mark_shared_playlists_seen(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<StatusCode, ApiError> {
    playlists::mark_shared_seen(&db, current_user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns the IDs of the signed-in User's Playlists, owned or shared with them, that hold the
/// Content, which its page shows.
#[utoipa::path(
    get,
    path = "/contents/{content_id}/playlists",
    params(("content_id" = ContentId, Path, description = "The Content's ID in WatchClub")),
    responses((status = OK, body = Vec<PlaylistId>)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_playlists_holding_content(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Path(content_id): Path<ContentId>,
) -> Result<Json<Vec<PlaylistId>>, ApiError> {
    let playlist_ids = playlists::holding(&db, current_user.id, content_id).await?;
    Ok(Json(playlist_ids))
}

/// The failures of a request about a Playlist that only its access decides.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum PlaylistRequestError {
    /// No such Playlist, or it isn't shared with the User: the API doesn't tell which
    #[error("no such Playlist")]
    NotFound,
    /// The User's Playlist Access doesn't allow it
    #[error("the User isn't allowed to do this to the Playlist")]
    NotAllowed,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<PlaylistAccessError> for PlaylistRequestError {
    fn from(error: PlaylistAccessError) -> Self {
        match error {
            PlaylistAccessError::NotFound => Self::NotFound,
            PlaylistAccessError::NotAllowed => Self::NotAllowed,
            PlaylistAccessError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for PlaylistRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::NotAllowed => StatusCode::FORBIDDEN,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to create a Playlist.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum CreatePlaylistRequestError {
    /// Nothing but spaces
    #[error("the name is empty")]
    NameEmpty,
    #[error("the name is longer than {max} characters")]
    NameTooLong { max: usize },
    #[error(transparent)]
    #[serde(skip)]
    Internal(#[from] anyhow::Error),
}

impl From<ParsePlaylistNameError> for CreatePlaylistRequestError {
    fn from(error: ParsePlaylistNameError) -> Self {
        match error {
            ParsePlaylistNameError::Empty => Self::NameEmpty,
            ParsePlaylistNameError::TooLong { max } => Self::NameTooLong { max },
        }
    }
}

impl IntoResponse for CreatePlaylistRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NameEmpty | Self::NameTooLong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to rename a Playlist.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum RenamePlaylistRequestError {
    /// No such Playlist, or it isn't shared with the User: the API doesn't tell which
    #[error("no such Playlist")]
    NotFound,
    /// The User doesn't own it, or it's To Watch, which has no name
    #[error("the User isn't allowed to rename the Playlist")]
    NotAllowed,
    /// Nothing but spaces
    #[error("the name is empty")]
    NameEmpty,
    #[error("the name is longer than {max} characters")]
    NameTooLong { max: usize },
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<PlaylistAccessError> for RenamePlaylistRequestError {
    fn from(error: PlaylistAccessError) -> Self {
        match error {
            PlaylistAccessError::NotFound => Self::NotFound,
            PlaylistAccessError::NotAllowed => Self::NotAllowed,
            PlaylistAccessError::Internal(error) => Self::Internal(error),
        }
    }
}

impl From<ParsePlaylistNameError> for RenamePlaylistRequestError {
    fn from(error: ParsePlaylistNameError) -> Self {
        match error {
            ParsePlaylistNameError::Empty => Self::NameEmpty,
            ParsePlaylistNameError::TooLong { max } => Self::NameTooLong { max },
        }
    }
}

impl IntoResponse for RenamePlaylistRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::NotAllowed => StatusCode::FORBIDDEN,
            Self::NameEmpty | Self::NameTooLong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to add a Content to a Playlist.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum AddToPlaylistRequestError {
    /// No such Playlist, or it isn't shared with the User: the API doesn't tell which
    #[error("no such Playlist")]
    PlaylistNotFound,
    /// The User can only View the Playlist
    #[error("the User can't add Content to the Playlist")]
    NotAllowed,
    #[error("no such Content")]
    ContentNotFound,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<AddToPlaylistError> for AddToPlaylistRequestError {
    fn from(error: AddToPlaylistError) -> Self {
        match error {
            AddToPlaylistError::PlaylistNotFound => Self::PlaylistNotFound,
            AddToPlaylistError::NotAllowed => Self::NotAllowed,
            AddToPlaylistError::ContentNotFound => Self::ContentNotFound,
            AddToPlaylistError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for AddToPlaylistRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::PlaylistNotFound | Self::ContentNotFound => StatusCode::NOT_FOUND,
            Self::NotAllowed => StatusCode::FORBIDDEN,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to share a Playlist.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum SharePlaylistRequestError {
    /// No such Playlist, or it isn't shared with the User: the API doesn't tell which
    #[error("no such Playlist")]
    NotFound,
    /// The User doesn't own it
    #[error("only the owner shares a Playlist")]
    NotAllowed,
    #[error("a User to share the Playlist with doesn't exist")]
    UnknownUser,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<SharePlaylistError> for SharePlaylistRequestError {
    fn from(error: SharePlaylistError) -> Self {
        match error {
            SharePlaylistError::PlaylistNotFound => Self::NotFound,
            SharePlaylistError::NotAllowed => Self::NotAllowed,
            SharePlaylistError::UnknownUser => Self::UnknownUser,
            SharePlaylistError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for SharePlaylistRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::NotAllowed => StatusCode::FORBIDDEN,
            Self::UnknownUser => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
