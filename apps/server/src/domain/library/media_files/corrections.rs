//! Track Corrections: what the Instance Administrator says a track really is, when its file marks it
//! wrongly.
//!
//! A track keeps what its file says next to its correction, which only holds the details that
//! differ. Whatever reads a track takes the correction first, and an import that reads the same file
//! again carries it over to the new track.

use anyhow::Context;
use sqlx::postgres::PgQueryResult;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use super::MediaFileId;
use crate::{
    db::Pool,
    domain::library::tracks::{self, TrackId},
};

/// What a Text Track really is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextTrackCorrection {
    /// However it's written, such as `fr` or `fre`. None goes back to what its file says
    pub language: Option<String>,
    pub is_forced: bool,
    pub is_sdh: bool,
}

/// The reason correcting a track failed.
#[derive(Debug, thiserror::Error)]
pub enum CorrectTrackError {
    /// The Media File has no such track, which is also the case once an import read it again, as its
    /// tracks then have new IDs
    #[error("no such track in the Media File")]
    TrackNotFound,
    #[error("the language is unknown")]
    UnknownLanguage,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Corrects the language of the Media File's Audio Track, however it's written, such as `fr` or
/// `fre`. None goes back to what its file says.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id, track.id = %track_id))]
pub async fn correct_audio_track(
    db: &Pool,
    media_file_id: MediaFileId,
    track_id: TrackId,
    language: Option<&str>,
) -> Result<(), CorrectTrackError> {
    let language = parse_language(language)?;

    let result = sqlx::query!(
        r#"
        UPDATE audio_tracks
        SET corrected_language = nullif($3, language)
        WHERE id = $1 AND media_file_id = $2
        "#,
        track_id as TrackId,
        media_file_id as MediaFileId,
        language,
    )
    .with_operation("UPDATE", "audio_tracks")
    .execute(db)
    .await
    .context("failed to correct the Audio Track")?;
    check_track_found(&result)?;

    tracing::event!(
        name: "library.track.corrected",
        Level::INFO,
        media_file.id = %media_file_id,
        track.id = %track_id,
        track.language = language,
        "corrected an Audio Track by hand",
    );
    Ok(())
}

/// Corrects the details of the Media File's Text Track.
#[tracing::instrument(skip_all, fields(media_file.id = %media_file_id, track.id = %track_id))]
pub async fn correct_text_track(
    db: &Pool,
    media_file_id: MediaFileId,
    track_id: TrackId,
    correction: &TextTrackCorrection,
) -> Result<(), CorrectTrackError> {
    let language = parse_language(correction.language.as_deref())?;

    let result = sqlx::query!(
        r#"
        UPDATE text_tracks
        SET corrected_language = nullif($3, language),
            corrected_is_forced = nullif($4, is_forced),
            corrected_is_sdh = nullif($5, is_sdh)
        WHERE id = $1 AND media_file_id = $2
        "#,
        track_id as TrackId,
        media_file_id as MediaFileId,
        language,
        correction.is_forced,
        correction.is_sdh,
    )
    .with_operation("UPDATE", "text_tracks")
    .execute(db)
    .await
    .context("failed to correct the Text Track")?;
    check_track_found(&result)?;

    tracing::event!(
        name: "library.track.corrected",
        Level::INFO,
        media_file.id = %media_file_id,
        track.id = %track_id,
        track.language = language,
        track.is_forced = correction.is_forced,
        track.is_sdh = correction.is_sdh,
        "corrected a Text Track by hand",
    );
    Ok(())
}

/// Returns the canonical tag of the language, if any, as files' languages are saved.
fn parse_language(language: Option<&str>) -> Result<Option<String>, CorrectTrackError> {
    language
        .map(|language| tracks::canonical_tag(language).ok_or(CorrectTrackError::UnknownLanguage))
        .transpose()
}

/// Fails when the update found no track to correct.
fn check_track_found(result: &PgQueryResult) -> Result<(), CorrectTrackError> {
    if result.rows_affected() == 0 {
        return Err(CorrectTrackError::TrackNotFound);
    }
    Ok(())
}
