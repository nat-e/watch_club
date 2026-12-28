//! The Users Watching Now, as every User sees them: `Screens` knows whose Screen is connected and isn't
//! paused.

use anyhow::Context;
use serde::Serialize;
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use crate::{
    AppContext,
    domain::{
        accounts::{
            preferences::Locale,
            users::{CurrentUser, UserId, UserSummary},
        },
        contents::{ContentId, ExternalContentId, Image, MediaNumbers},
        library::media_files::MediaFileId,
    },
};

/// A User Watching Now, as every User sees them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct UserWatchingNow {
    pub user: UserSummary,
    pub content: WatchingNowContent,
    /// The Media playing, in watching order: two for a file of two Episodes
    pub media: Vec<MediaNumbers>,
}

/// The Content that a User Watching Now plays, with its texts in one Locale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct WatchingNowContent {
    pub id: ContentId,
    #[serde(flatten)]
    pub external_content_id: ExternalContentId,
    pub title: String,
    #[schema(required = true)]
    pub poster: Option<Image>,
}

/// Returns the Users Watching Now, with their texts in the User's Locale: the User first, then the
/// others, the last to start first. It leaves out those deleted since, or whose Media File is gone.
#[tracing::instrument(skip_all)]
pub async fn list_watching_now(
    context: &AppContext,
    user: &CurrentUser,
) -> anyhow::Result<Vec<UserWatchingNow>> {
    let (user_ids, media_file_ids): (Vec<UserId>, Vec<MediaFileId>) = context
        .screens
        .list_watching_for(user.id)
        .into_iter()
        .unzip();
    if user_ids.is_empty() {
        return Ok(Vec::new());
    }

    let rows = sqlx::query!(
        r#"
        SELECT u.id AS user_id, u.username, u.profile_picture_id, c.id AS content_id,
            c.content_type, c.main_external_id, l.title, l.poster,
            playing.media AS "media!: Json<Vec<MediaNumbers>>"
        FROM unnest($1::uuid[], $2::uuid[]) WITH ORDINALITY AS w (user_id, media_file_id, place)
        JOIN users u ON u.id = w.user_id
        CROSS JOIN LATERAL (
            SELECT m.content_id,
                json_agg(json_build_object(
                    'group_number', m.group_number, 'number_in_group', m.number_in_group
                ) ORDER BY o.watching_order) AS media
            FROM (
                -- A file can hold several Parts of a Media
                SELECT DISTINCT p.media_id
                FROM media_file_parts f
                JOIN media_parts p ON p.id = f.media_part_id
                WHERE f.media_file_id = w.media_file_id
            ) held
            JOIN media m ON m.id = held.media_id
            JOIN media_in_watching_order o ON o.media_id = m.id
            GROUP BY m.content_id
        ) playing
        JOIN contents c ON c.id = playing.content_id
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $3
        ORDER BY w.place
        "#,
        &user_ids as &[UserId],
        &media_file_ids as &[MediaFileId],
        user.preferences.locale as Locale,
    )
    .with_operation("SELECT", "users")
    .fetch_all(&context.db)
    .await
    .context("failed to read who is Watching Now")?;

    let users = rows.into_iter().map(|row| {
        Ok(UserWatchingNow {
            user: UserSummary {
                id: row.user_id,
                username: row.username,
                profile_picture_id: row.profile_picture_id,
            },
            content: WatchingNowContent {
                id: row.content_id,
                external_content_id: ExternalContentId::from_saved(
                    row.content_type,
                    &row.main_external_id,
                )?,
                title: row.title,
                poster: row.poster.map(|Json(poster)| poster),
            },
            media: row.media.0,
        })
    });
    users.collect()
}
