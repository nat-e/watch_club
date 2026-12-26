//! Problem Reports: Users report what's wrong with the Media File they're playing, from the Player or
//! the Remote, and the Instance Administrator reads the reports and archives those they handled.
//!
//! A report keeps the names of the tracks and the Quality that the Screen showed, rather than their
//! IDs, as reading a file again replaces its tracks. Its titles are those of what its Media File
//! holds when it's read, so matching the file by hand corrects them.

use std::{
    fmt::{self, Display, Formatter},
    time::Duration,
};

use anyhow::Context;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    db::Pool,
    domain::{
        accounts::{
            preferences::Locale,
            users::{UserId, UserSummary},
        },
        library::media_files::MediaFileId,
        playback::{self, MediaFileTitles},
    },
    utils::filesystem::file_name,
};

/// The unique ID of a Problem Report. A `UUIDv7`, so IDs sort by when they were reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct ProblemReportId(Uuid);

impl Display for ProblemReportId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// What's wrong, as the User picks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "problem_category", rename_all = "snake_case")]
pub enum ProblemCategory {
    /// Wrong language, out of sync, missing or bad sound
    Audio,
    /// Wrong language, out of sync, missing or wrong text
    Subtitles,
    /// Blurry, blocky or glitchy picture
    PictureQuality,
    /// Slow to start, or keeps stopping to load
    Slow,
    /// Not the Media the User picked
    WrongVideo,
    /// The Player shows an error, or a button does nothing
    Player,
    Other,
}

/// The details a User adds: 1 to 1,000 characters, without the spaces around them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProblemComment(String);

impl ProblemComment {
    pub const MAX_LENGTH: usize = 1_000;

    /// Trims the text and checks its length. Returns None for a blank text.
    pub fn parse(text: &str) -> Result<Option<Self>, ProblemCommentTooLong> {
        let text = text.trim();
        if text.chars().count() > Self::MAX_LENGTH {
            return Err(ProblemCommentTooLong {
                max: Self::MAX_LENGTH,
            });
        }
        Ok((!text.is_empty()).then(|| Self(text.to_owned())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The details have more characters than a Problem Report takes.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("the comment is longer than {max} characters")]
pub struct ProblemCommentTooLong {
    pub max: usize,
}

/// The name of what plays the video: the browser, the phone or the TV. Never blank, without the spaces
/// around it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct ReportedDevice(String);

impl ReportedDevice {
    /// Trims the name, and refuses a blank one.
    pub fn parse(name: &str) -> Result<Self, BlankReportedDevice> {
        let name = name.trim();
        if name.is_empty() {
            return Err(BlankReportedDevice);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ReportedDevice {
    type Error = BlankReportedDevice;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        Self::parse(&name)
    }
}

/// The name of the device is blank.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("the device is blank")]
pub struct BlankReportedDevice;

/// A problem to report, with what the Screen showed: None for what it didn't know.
#[derive(Clone, Debug)]
pub struct NewProblemReport {
    pub media_file_id: MediaFileId,
    pub category: ProblemCategory,
    pub comment: Option<ProblemComment>,
    /// In the Media File. Past its end, it counts as its end
    pub position: Option<Duration>,
    /// The Audio Track's name. Blank counts as None, as for the subtitles and the Quality
    pub audio: Option<String>,
    /// The Text Track's name, or the name of having none, such as Off
    pub subtitles: Option<String>,
    pub quality: Option<String>,
    pub device: ReportedDevice,
}

/// A Problem Report, as the Instance Administrator reads it.
#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
pub struct ProblemReport {
    pub id: ProblemReportId,
    pub category: ProblemCategory,
    /// The details the User added
    #[schema(required = true)]
    pub comment: Option<String>,
    pub reported_by: UserSummary,
    #[schema(value_type = String, format = DateTime)]
    pub reported_at: Timestamp,
    /// None while it's open
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub archived_at: Option<Timestamp>,
    pub media_file_id: MediaFileId,
    /// Without its folders
    pub file_name: String,
    /// What the file holds now, or None once it's Unmatched
    #[schema(required = true)]
    pub titles: Option<MediaFileTitles>,
    /// None when the video didn't load
    #[schema(required = true)]
    pub position_seconds: Option<f64>,
    /// The Audio Track, as the Screen named it, or None when it wasn't known
    #[schema(required = true)]
    pub audio: Option<String>,
    /// The Text Track, as the Screen named it, Off included, or None when it wasn't known
    #[schema(required = true)]
    pub subtitles: Option<String>,
    /// As the Screen named it, or None when it wasn't known
    #[schema(required = true)]
    pub quality: Option<String>,
    /// The browser, the phone or the TV
    pub device: String,
}

/// The reason a problem can't be reported.
#[derive(Debug, thiserror::Error)]
pub enum ReportProblemError {
    /// There's no such Media File, or it isn't a video
    #[error("no such video in the Library")]
    MediaFileNotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a Problem Report can't be archived.
#[derive(Debug, thiserror::Error)]
pub enum ArchiveProblemReportError {
    #[error("no such Problem Report")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Saves a problem that the User has with a Media File.
#[tracing::instrument(skip_all, fields(media_file.id = %problem.media_file_id))]
pub async fn report_problem(
    db: &Pool,
    reporter_id: UserId,
    problem: NewProblemReport,
) -> Result<(), ReportProblemError> {
    let NewProblemReport {
        media_file_id,
        category,
        comment,
        position,
        audio,
        subtitles,
        quality,
        device,
    } = problem;

    let problem_report_id = sqlx::query_scalar!(
        r#"
        INSERT INTO problem_reports (
            reporter_id, media_file_id, category, comment, position, audio, subtitles, quality,
            device
        )
        SELECT $1, id, $3, $4,
            -- `least` alone would replace a null with the duration
            CASE WHEN $5::float8 IS NOT NULL
                THEN make_interval(secs => least($5, extract(epoch FROM duration)::float8))
            END,
            $6, $7, $8, $9
        FROM media_files
        -- Only a video has a duration
        WHERE id = $2 AND duration IS NOT NULL
        -- Waits for a Media Import that deletes it, and then finds no file, rather than break the
        -- reference
        FOR KEY SHARE
        RETURNING id
        "#,
        reporter_id as UserId,
        media_file_id as MediaFileId,
        category as ProblemCategory,
        comment.as_ref().map(ProblemComment::as_str),
        position.map(|position| position.as_secs_f64()),
        shown_name(audio.as_deref()),
        shown_name(subtitles.as_deref()),
        shown_name(quality.as_deref()),
        device.as_str(),
    )
    .with_operation("INSERT", "problem_reports")
    .fetch_optional(db)
    .await
    .context("failed to save a Problem Report")?
    .ok_or(ReportProblemError::MediaFileNotFound)?;

    // Without what the User wrote, their device or the names of the tracks
    tracing::event!(
        name: "problem_reports.reported",
        Level::INFO,
        problem_report.id = %problem_report_id,
        media_file.id = %media_file_id,
        problem_report.category = ?category,
        "reported a problem",
    );
    Ok(())
}

/// Returns the name that the Screen showed, without the spaces around it, or None for a blank one.
fn shown_name(name: Option<&str>) -> Option<&str> {
    name.map(str::trim).filter(|name| !name.is_empty())
}

/// Returns the open or the archived Problem Reports, the newest first, with their texts in the
/// Locale.
#[tracing::instrument(skip_all)]
pub async fn list(
    db: &Pool,
    is_archived: bool,
    locale: Locale,
) -> anyhow::Result<Vec<ProblemReport>> {
    let rows = sqlx::query!(
        r#"
        SELECT r.id, r.category, r.comment, r.inserted_at, r.archived_at, r.media_file_id,
            extract(epoch FROM r.position)::float8 AS position_seconds, r.audio, r.subtitles,
            r.quality, r.device, f.path, u.id AS reporter_id, u.username, u.profile_picture_id
        FROM problem_reports r
        JOIN media_files f ON f.id = r.media_file_id
        JOIN users u ON u.id = r.reporter_id
        WHERE (r.archived_at IS NOT NULL) = $1
        ORDER BY r.id DESC
        "#,
        is_archived,
    )
    .with_operation("SELECT", "problem_reports")
    .fetch_all(db)
    .await
    .context("failed to list the Problem Reports")?;

    let media_file_ids: Vec<MediaFileId> = rows.iter().map(|row| row.media_file_id).collect();
    let titles = playback::titles_by_media_file(db, &media_file_ids, locale).await?;

    Ok(rows
        .into_iter()
        .map(|row| ProblemReport {
            id: row.id,
            category: row.category,
            comment: row.comment,
            reported_by: UserSummary {
                id: row.reporter_id,
                username: row.username,
                profile_picture_id: row.profile_picture_id,
            },
            reported_at: row.inserted_at.to_jiff(),
            archived_at: row.archived_at.map(jiff_sqlx::Timestamp::to_jiff),
            media_file_id: row.media_file_id,
            file_name: file_name(&row.path).to_owned(),
            // Several reports can be about one file
            titles: titles.get(&row.media_file_id).cloned(),
            position_seconds: row.position_seconds,
            audio: row.audio,
            subtitles: row.subtitles,
            quality: row.quality,
            device: row.device,
        })
        .collect())
}

/// Sets a handled Problem Report aside. Doing it again keeps the first date.
#[tracing::instrument(skip_all, fields(problem_report.id = %problem_report_id))]
pub async fn archive(
    db: &Pool,
    problem_report_id: ProblemReportId,
) -> Result<(), ArchiveProblemReportError> {
    let archived = sqlx::query!(
        "UPDATE problem_reports SET archived_at = coalesce(archived_at, now()) WHERE id = $1",
        problem_report_id as ProblemReportId,
    )
    .with_operation("UPDATE", "problem_reports")
    .execute(db)
    .await
    .context("failed to archive a Problem Report")?;

    if archived.rows_affected() == 0 {
        return Err(ArchiveProblemReportError::NotFound);
    }
    Ok(())
}
