//! The Activity Feed: what the Users finished playing lately.

use axum::extract::State;
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        activity_feed::{self, FeedCursor, FeedPage},
    },
    error::ApiError,
    routes::{Json, Query},
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new().routes(routes!(list_activity_feed))
}

/// Returns a page of the Activity Feed, what every User finished playing, the latest first, with its
/// texts in the signed-in User's Locale. The User's own entries are in it too.
#[utoipa::path(
    get,
    path = "/activity-feed",
    params(ActivityFeedParams),
    responses((status = OK, body = FeedPage, description = "The page. Empty when nothing is left after the cursor")),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_activity_feed(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Query(params): Query<ActivityFeedParams>,
) -> Result<Json<FeedPage>, ApiError> {
    let page = activity_feed::list(&db, params.after, current_user.preferences.locale).await?;
    Ok(Json(page))
}

/// Where a page of the Activity Feed starts.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ActivityFeedParams {
    /// The previous page's `next_after`, as it came, or none for the first page
    #[param(value_type = Option<String>)]
    after: Option<FeedCursor>,
}
