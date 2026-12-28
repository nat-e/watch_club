//! The Content of poster cards, such as those of Browse, Home and My Requests, as the API sends it.
//! It puts a Content beside who recommended it to the User, which `conversations` answers, so that
//! the domains that list Content don't depend on that one.

use jiff::civil::Date;
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    db::Pool,
    domain::{
        accounts::users::{UserId, UserSummary},
        contents::{ContentId, ExternalContentId, Image, PosterContent},
        conversations,
    },
};

/// A Content, as its poster card shows it to the signed-in User, with its texts in one Locale.
#[derive(Serialize, ToSchema)]
#[schema(as = PosterContent)]
pub(super) struct PosterContentResponse {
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

impl PosterContentResponse {
    fn new(content: PosterContent, recommenders: Vec<UserSummary>) -> Self {
        Self {
            id: content.id,
            external_content_id: content.external_content_id,
            title: content.title,
            poster: content.poster,
            release_date: content.release_date,
            rating: content.rating,
            original_language: content.original_language,
            recommenders,
        }
    }
}

/// Returns the lists of Contents as the API sends them, in the same order, each Content with who
/// recommended it to the User. It reads them for all the lists at once.
pub(super) async fn add_recommenders<const LIST_COUNT: usize>(
    db: &Pool,
    user_id: UserId,
    lists: [Vec<PosterContent>; LIST_COUNT],
) -> anyhow::Result<[Vec<PosterContentResponse>; LIST_COUNT]> {
    let content_ids: Vec<ContentId> = lists.iter().flatten().map(|content| content.id).collect();
    let recommenders_by_content =
        conversations::recommenders_by_content(db, user_id, &content_ids).await?;

    let build_response = |content: PosterContent| {
        let recommenders = recommenders_by_content.get(&content.id).cloned();
        PosterContentResponse::new(content, recommenders.unwrap_or_default())
    };
    Ok(lists.map(|contents| contents.into_iter().map(build_response).collect()))
}
