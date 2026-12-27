//! Content search, with how the API takes it.

use std::num::NonZeroU32;

use axum::extract::State;
use serde::Deserialize;
use utoipa::{IntoParams, OpenApi};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        contents::{self, SearchResults, SearchScope, metadata::MetadataProviders},
    },
    error::ApiError,
    routes::{Json, Query},
};

/// Returns the search's route, with the schemas its parameters use.
pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::with_openapi(SearchSchemas::openapi()).routes(routes!(search))
}

/// The schemas that only the search's parameters use, such as `SearchScope`. Without them, the
/// OpenAPI document refers to a `SearchScope` it lacks, and the apps' client has no such type.
// TODO: remove once utoipa adds the schemas of parameters to the document, as it does those of
// request bodies and responses: https://github.com/juhaku/utoipa/issues/1165
#[derive(OpenApi)]
#[openapi(components(schemas(SearchScope)))]
struct SearchSchemas;

/// Returns a page of the Content of the scope that matches the query, the closest first, with their
/// texts in the signed-in User's language when they have them. Looks for them at their Metadata
/// Provider, or only in the Library with `in_library`.
#[utoipa::path(
    get,
    path = "/search",
    params(SearchParams),
    responses((status = OK, body = SearchResults)),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn search(
    State(db): State<Pool>,
    State(metadata_providers): State<MetadataProviders>,
    current_user: CurrentUser,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResults>, ApiError> {
    let page = params.page.unwrap_or(NonZeroU32::MIN);
    let locale = current_user.preferences.locale;
    let results = if params.in_library {
        contents::search_in_library(&db, &params.query, params.scope, page, locale).await?
    } else {
        contents::search(
            &metadata_providers,
            &params.query,
            params.scope,
            page,
            locale,
        )
        .await?
    };
    Ok(Json(results))
}

/// A search, and the page of its results to return.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct SearchParams {
    /// The words to look for, such as a title. A blank query matches nothing
    query: String,
    /// The Content Types to look for
    scope: SearchScope,
    /// The page to return, from 1, the default: the previous page's `next_page`
    #[param(value_type = Option<u32>, minimum = 1)]
    page: Option<NonZeroU32>,
    /// Keeps only the Content in the Library, found by its original title or its title in any Locale
    #[serde(default)]
    in_library: bool,
}
