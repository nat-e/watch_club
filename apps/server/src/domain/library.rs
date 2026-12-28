//! The Library: the Content available on the Instance, through the Media Files that Sources bring.
//!
//! This domain keeps the Media Files, their tracks, the Parts of Media they hold and their Subtitle
//! Files. A Media Import, in `sources`, lists its Source's files and hands them to
//! `media_files::import`, which reads the new and changed videos, matches the new ones to the Media
//! they hold, such as a Movie or TV Show Episodes, and saves them. A Content is in the Library while
//! a Media File holds a Part of one of its Media. Users look through it in Browse, and Home shows
//! what's new in it.

mod browse;
pub mod media_files;
pub mod tracks;

use anyhow::Context;
use sqlx::types::Json;
use sqlx_otel::QueryAnnotateExt;

pub use self::browse::{
    BrowseQuery, FilterChoices, LibraryPage, LibrarySort, browse, filter_choices,
};
use crate::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::{ContentId, ContentType, ExternalContentId, Image, PosterContent},
    },
};

/// A Content in the Library as the database stores it, which queries select into to return a
/// `PosterContent`.
struct PosterContentRow {
    id: ContentId,
    content_type: ContentType,
    main_external_id: String,
    title: String,
    poster: Option<Json<Image>>,
    release_date: Option<jiff_sqlx::Date>,
    rating: Option<f32>,
    original_language: Option<String>,
}

impl TryFrom<PosterContentRow> for PosterContent {
    type Error = anyhow::Error;

    fn try_from(row: PosterContentRow) -> Result<Self, Self::Error> {
        Ok(Self {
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
    }
}

/// Returns the latest Contents of these Content Types to join the Library, `limit` at most, the
/// last added first, with their texts in the Locale.
#[tracing::instrument(skip_all, fields(content.types = ?content_types))]
pub async fn latest_added_contents(
    db: &Pool,
    content_types: &[ContentType],
    locale: Locale,
    limit: u32,
) -> anyhow::Result<Vec<PosterContent>> {
    let rows = sqlx::query_as!(
        PosterContentRow,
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

    rows.into_iter().map(PosterContent::try_from).collect()
}
