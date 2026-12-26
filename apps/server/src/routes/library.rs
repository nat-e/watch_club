//! Browse, where Users look through the Library, and what's new in it, which Home shows, with how
//! the API takes and sends them. It puts what `library` and `conversations` answer side by side, so
//! that neither depends on the other.

use std::collections::HashMap;

use axum::extract::State;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, OpenApi, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::{CurrentUser, UserSummary},
        contents::{ContentId, ContentType, ExternalContentId, Genre, Image},
        conversations,
        library::{self, BrowseQuery, FilterChoices, LibraryContent, LibrarySort},
    },
    error::ApiError,
    routes::{Json, Query},
};

/// The most Contents each list of what's new holds
const MAX_NEW_CONTENTS_PER_LIST: u32 = 12;

/// Returns the Library's routes, with the schemas their parameters use.
pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::with_openapi(LibrarySchemas::openapi())
        .routes(routes!(browse))
        .routes(routes!(list_filter_choices))
        .routes(routes!(list_new_contents))
}

/// The schemas that only Browse's parameters use, such as `LibrarySort`. Without them, the OpenAPI
/// document refers to a `LibrarySort` it lacks, and the apps' client has no such type.
// TODO: remove once utoipa adds the schemas of parameters to the document, as it does those of
// request bodies and responses: https://github.com/juhaku/utoipa/issues/1165
#[derive(OpenApi)]
#[openapi(components(schemas(LibrarySort)))]
struct LibrarySchemas;

/// A Content in the Library, as its poster shows it to the signed-in User, with its texts in one
/// Locale.
#[derive(Serialize, ToSchema)]
#[schema(as = LibraryContent)]
struct LibraryContentResponse {
    id: ContentId,
    #[serde(flatten)]
    external_content_id: ExternalContentId,
    title: String,
    #[schema(required = true)]
    poster: Option<Image>,
    /// The day it came out, first aired or takes place
    #[schema(value_type = Option<String>, format = Date, required = true)]
    release_date: Option<Date>,
    /// The average of its votes out of 10, to one decimal, or null when too few people voted
    #[schema(required = true)]
    rating: Option<f32>,
    /// Its original language, as an ISO 639-1 code such as `fr`
    #[schema(required = true)]
    original_language: Option<String>,
    /// The other Users who recommended it to the User, the latest recommendation first
    recommenders: Vec<UserSummary>,
}

/// Returns the Contents as the API sends them, each with its recommenders, or none when
/// `recommenders_by_content` leaves it out.
fn build_content_responses(
    contents: Vec<LibraryContent>,
    recommenders_by_content: &HashMap<ContentId, Vec<UserSummary>>,
) -> Vec<LibraryContentResponse> {
    contents
        .into_iter()
        .map(|content| LibraryContentResponse {
            id: content.id,
            external_content_id: content.external_content_id,
            title: content.title,
            poster: content.poster,
            release_date: content.release_date,
            rating: content.rating,
            original_language: content.original_language,
            recommenders: recommenders_by_content
                .get(&content.id)
                .cloned()
                .unwrap_or_default(),
        })
        .collect()
}

/// A page of the Library, as posters show it to the signed-in User: 40 Contents at most.
#[derive(Serialize, ToSchema)]
#[schema(as = LibraryPage)]
struct LibraryPageResponse {
    contents: Vec<LibraryContentResponse>,
    /// The `after` of the next page, which is this page's last Content, or null on the last page
    #[schema(required = true)]
    next_after: Option<ContentId>,
}

/// Returns a page of Browse: the Library's Content of the Content Type that matches every filter, in
/// the sort's order, with their texts in the signed-in User's Locale, and who recommended each to
/// them.
#[utoipa::path(
    get,
    path = "/library",
    params(BrowseParams),
    responses((status = OK, body = LibraryPageResponse)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn browse(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Query(params): Query<BrowseParams>,
) -> Result<Json<LibraryPageResponse>, ApiError> {
    let query = BrowseQuery {
        content_type: params.content_type,
        genres: params.genres,
        decades: params.decades,
        original_languages: params.original_languages,
        min_rating: params.min_rating,
        not_watched_by: params.not_watched.then_some(current_user.id),
        recommended_to: params.recommended.then_some(current_user.id),
        sort: params.sort,
    };
    let locale = current_user.preferences.locale;
    let page = library::browse(&db, &query, params.after, locale).await?;

    let content_ids: Vec<ContentId> = page.contents.iter().map(|content| content.id).collect();
    let recommenders_by_content =
        conversations::recommenders_by_content(&db, current_user.id, &content_ids).await?;

    Ok(Json(LibraryPageResponse {
        contents: build_content_responses(page.contents, &recommenders_by_content),
        next_after: page.next_after,
    }))
}

/// What Browse shows, and the Content its page starts after. A filter left out keeps everything,
/// and a list repeats its parameter, such as `genres=drama&genres=comedy`.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct BrowseParams {
    content_type: ContentType,
    /// Keeps the Content with any of these Genres
    #[serde(default)]
    genres: Vec<Genre>,
    /// Keeps the Content released in any of these decades, each its first year, such as 1990
    #[serde(default)]
    decades: Vec<i32>,
    /// Keeps the Content in any of these original languages, as ISO 639-1 codes such as `fr`
    #[serde(default)]
    original_languages: Vec<String>,
    /// Keeps the Content rated at least this, out of 10
    #[param(maximum = 10)]
    min_rating: Option<u8>,
    /// Keeps the Content the User hasn't Watched, what they're in the middle of included
    #[serde(default)]
    not_watched: bool,
    /// Keeps the Content other Users recommended to the User
    #[serde(default)]
    recommended: bool,
    /// Recently added by default
    #[serde(default)]
    sort: LibrarySort,
    /// The Content the page starts after: the previous page's `next_after`. The first page by
    /// default
    after: Option<ContentId>,
}

/// Returns the genres, decades and original languages of the Library's Content of the Content
/// Type, which Browse offers to filter it by.
#[utoipa::path(
    get,
    path = "/library/filter-choices",
    params(FilterChoicesParams),
    responses((status = OK, body = FilterChoices)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_filter_choices(
    State(db): State<Pool>,
    _: CurrentUser,
    Query(params): Query<FilterChoicesParams>,
) -> Result<Json<FilterChoices>, ApiError> {
    let choices = library::filter_choices(&db, params.content_type).await?;
    Ok(Json(choices))
}

/// The Content Type whose choices to return.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct FilterChoicesParams {
    content_type: ContentType,
}

/// What's new in the Library, as Home shows it.
#[derive(Serialize, ToSchema)]
#[schema(as = NewContents)]
struct NewContentsResponse {
    movies_and_tv_shows: Vec<LibraryContentResponse>,
    sports_events: Vec<LibraryContentResponse>,
    books: Vec<LibraryContentResponse>,
}

/// Returns the latest Contents to join the Library, the last added first, 12 at most in each list,
/// with their texts in the signed-in User's Locale, and who recommended each to them.
#[utoipa::path(
    get,
    path = "/library/new",
    responses((status = OK, body = NewContentsResponse)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn list_new_contents(
    State(db): State<Pool>,
    current_user: CurrentUser,
) -> Result<Json<NewContentsResponse>, ApiError> {
    let locale = current_user.preferences.locale;
    let latest = async |content_types: &[ContentType]| {
        library::latest_added_contents(&db, content_types, locale, MAX_NEW_CONTENTS_PER_LIST).await
    };

    let movies_and_tv_shows = latest(&[ContentType::Movie, ContentType::TvShow]).await?;
    let sports_events = latest(&[ContentType::SportsEvent]).await?;
    let books = latest(&[ContentType::Book]).await?;

    let content_ids: Vec<ContentId> = [&movies_and_tv_shows, &sports_events, &books]
        .into_iter()
        .flatten()
        .map(|content| content.id)
        .collect();
    let recommenders_by_content =
        conversations::recommenders_by_content(&db, current_user.id, &content_ids).await?;

    Ok(Json(NewContentsResponse {
        movies_and_tv_shows: build_content_responses(movies_and_tv_shows, &recommenders_by_content),
        sports_events: build_content_responses(sports_events, &recommenders_by_content),
        books: build_content_responses(books, &recommenders_by_content),
    }))
}
