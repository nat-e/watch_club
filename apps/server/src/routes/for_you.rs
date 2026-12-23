//! For You: what was addressed to the signed-in User lately. It merges what `conversations`,
//! `requests` and `playlists` answer, so that none depends on the others.

use std::cmp::Reverse;

use axum::extract::State;
use jiff::Timestamp;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        conversations::{self, ReceivedRecommendation},
        playlists::{self, SharedPlaylist},
        requests::{self, CompletedRequest},
    },
    error::ApiError,
    routes::Json,
};

/// The most items For You holds
const MAX_ITEMS: u8 = 5;

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new().routes(routes!(list_for_you))
}

/// Something addressed to a User.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ForYouItem {
    /// A Content that somebody else recommended to them
    Recommendation(ReceivedRecommendation),
    /// A Completed Content Request they follow
    CompletedRequest(CompletedRequest),
    /// A Playlist shared with them
    SharedPlaylist(SharedPlaylist),
}

impl ForYouItem {
    /// Returns when it was recommended, completed or shared.
    const fn addressed_at(&self) -> Timestamp {
        match self {
            Self::Recommendation(recommendation) => recommendation.recommended_at,
            Self::CompletedRequest(request) => request.completed_at,
            Self::SharedPlaylist(playlist) => playlist.shared_at,
        }
    }
}

/// Returns the signed-in User's For You, the newest first, seen or not: the 5 latest among the
/// recommendations others made to them, the Completed Content Requests they follow whose Content is
/// in the Library, and the Playlists shared with them, with their texts in the User's Locale.
#[utoipa::path(
    get,
    path = "/for-you",
    responses((status = OK, body = Vec<ForYouItem>, description = "The User's For You")),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_for_you(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<Vec<ForYouItem>>, ApiError> {
    let user_id = current_user.id;
    let locale = current_user.preferences.locale;
    let limit = i64::from(MAX_ITEMS);

    // The latest of each kind, so the latest of all are among them
    let recommendations =
        conversations::latest_received_recommendations(&db, user_id, locale, limit).await?;
    let completed_requests =
        requests::latest_completed_requests(&db, user_id, locale, limit).await?;
    let shared_playlists = playlists::latest_shared_playlists(&db, user_id, locale, limit).await?;

    let mut items: Vec<ForYouItem> = recommendations
        .into_iter()
        .map(ForYouItem::Recommendation)
        .chain(
            completed_requests
                .into_iter()
                .map(ForYouItem::CompletedRequest),
        )
        .chain(shared_playlists.into_iter().map(ForYouItem::SharedPlaylist))
        .collect();
    items.sort_by_key(|item| Reverse(item.addressed_at()));
    items.truncate(usize::from(MAX_ITEMS));
    Ok(Json(items))
}
