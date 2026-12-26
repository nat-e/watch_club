//! What's new in the Library: the Content that joined it last, which Home shows.

use anyhow::Context;
use sqlx_otel::QueryAnnotateExt;

use crate::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::{ContentType, ExternalContentId},
        library::LibraryContent,
    },
};

/// Returns the latest Contents of these Content Types to join the Library, `limit` at most, the
/// last added first, with their texts in the Locale.
#[tracing::instrument(skip_all, fields(content.types = ?content_types))]
pub async fn latest_added_contents(
    db: &Pool,
    content_types: &[ContentType],
    locale: Locale,
    limit: u32,
) -> anyhow::Result<Vec<LibraryContent>> {
    let rows = sqlx::query!(
        r#"
        SELECT c.id, c.content_type, c.main_external_id, l.title, l.poster, c.release_date,
            c.rating, c.original_language
        FROM contents c
        JOIN content_localizations l ON l.content_id = c.id AND l.locale = $2
        WHERE c.content_type = ANY($1)
            AND EXISTS (SELECT FROM media_in_library i WHERE i.content_id = c.id)
        ORDER BY c.added_to_library_at DESC, c.id DESC
        LIMIT $3
        "#,
        content_types as &[ContentType],
        locale as Locale,
        i64::from(limit),
    )
    .with_operation("SELECT", "contents")
    .fetch_all(db)
    .await
    .context("failed to list the latest Contents to join the Library")?;

    rows.into_iter()
        .map(|row| {
            Ok(LibraryContent {
                id: row.id,
                external_content_id: ExternalContentId::from_saved(
                    row.content_type,
                    &row.main_external_id,
                )?,
                title: row.title,
                poster: row.poster.map(|poster| poster.0),
                release_date: row.release_date.map(jiff_sqlx::Date::to_jiff),
                rating: row.rating,
                original_language: row.original_language,
            })
        })
        .collect()
}
