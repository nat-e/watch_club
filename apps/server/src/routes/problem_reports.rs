//! Problem Reports: any User reports a problem with the video they're playing, and the Instance
//! Administrator lists the reports and archives them.

use std::time::Duration;

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    AppContext,
    auth::InstanceAdministrator,
    db::Pool,
    domain::{
        accounts::users::CurrentUser,
        library::media_files::MediaFileId,
        problem_reports::{
            self, ArchiveProblemReportError, NewProblemReport, ProblemCategory, ProblemComment,
            ProblemCommentTooLong, ProblemReport, ProblemReportId, ReportProblemError,
        },
    },
    error::{self, ApiError, ErrorBody},
    routes::{Json, Path, Query},
    utils::time::deserialize_optional_seconds,
};

pub(super) fn routes() -> OpenApiRouter<AppContext> {
    OpenApiRouter::new()
        .routes(routes!(list_problem_reports, report_problem))
        .routes(routes!(archive_problem_report))
}

/// Reports a problem that the signed-in User has with a video, with what their Screen shows. Blank
/// details, track names and Quality count as none.
#[utoipa::path(
    post,
    path = "/problem-reports",
    request_body = ProblemReportBody,
    responses(
        (status = NO_CONTENT, description = "Reported to the Instance Administrator"),
        (status = NOT_FOUND, body = ErrorBody<ReportProblemRequestError>, description = "There's no such video"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody<ReportProblemRequestError>, description = "The details are too long"),
    ),
    security(("session_cookie" = []), ("session_token" = [])),
)]
async fn report_problem(
    State(db): State<Pool>,
    current_user: CurrentUser,
    Json(body): Json<ProblemReportBody>,
) -> Result<StatusCode, ReportProblemRequestError> {
    let comment = match body.comment.as_deref() {
        Some(text) => ProblemComment::parse(text)?,
        None => None,
    };
    let problem = NewProblemReport {
        media_file_id: body.media_file_id,
        category: body.category,
        comment,
        position: body.position,
        audio: body.audio,
        subtitles: body.subtitles,
        quality: body.quality,
        device: body.device,
    };
    problem_reports::report_problem(&db, current_user.id, problem).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What's wrong with a video, and what the Screen that plays it shows.
#[derive(Deserialize, ToSchema)]
#[schema(as = NewProblemReport)]
struct ProblemReportBody {
    media_file_id: MediaFileId,
    category: ProblemCategory,
    /// The details, up to 1,000 characters
    comment: Option<String>,
    /// From the beginning of the Media File. Past its end, it counts as its end. Null when the video
    /// didn't load
    #[serde(
        default,
        rename = "position_seconds",
        deserialize_with = "deserialize_optional_seconds"
    )]
    #[schema(value_type = Option<f64>, minimum = 0)]
    position: Option<Duration>,
    /// The Audio Track, as the Screen names it
    audio: Option<String>,
    /// The Text Track, as the Screen names it, Off included
    subtitles: Option<String>,
    /// As the Screen names it
    quality: Option<String>,
    /// The browser, the phone or the TV, which can't be blank
    #[serde(deserialize_with = "deserialize_device")]
    device: String,
}

/// Reads the name of a device, and refuses a blank one.
fn deserialize_device<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let device = String::deserialize(deserializer)?;
    if device.trim().is_empty() {
        return Err(D::Error::custom("the device is blank"));
    }
    Ok(device)
}

/// Returns the open or the archived Problem Reports, the newest first, with their texts in the
/// Instance Administrator's Locale.
#[utoipa::path(
    get,
    path = "/problem-reports",
    params(ListParams),
    responses((status = OK, body = Vec<ProblemReport>)),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn list_problem_reports(
    State(db): State<Pool>,
    InstanceAdministrator(administrator): InstanceAdministrator,
    Query(params): Query<ListParams>,
) -> Result<Json<Vec<ProblemReport>>, ApiError> {
    let locale = administrator.preferences.locale;
    let reports = problem_reports::list(&db, params.archived, locale).await?;
    Ok(Json(reports))
}

/// Which Problem Reports to list.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListParams {
    /// The archived ones, rather than the open ones
    #[serde(default)]
    archived: bool,
}

/// Archives the Problem Report, which can't be undone. Doing it again changes nothing.
#[utoipa::path(
    put,
    path = "/problem-reports/{problem_report_id}/archived",
    params(("problem_report_id" = ProblemReportId, Path, description = "The Problem Report's ID")),
    responses(
        (status = NO_CONTENT, description = "Archived"),
        (status = NOT_FOUND, body = ErrorBody<ArchiveProblemReportRequestError>, description = "There's no such Problem Report"),
    ),
    security(("session_cookie" = ["instance_administrator"]), ("session_token" = ["instance_administrator"])),
)]
async fn archive_problem_report(
    State(db): State<Pool>,
    _: InstanceAdministrator,
    Path(problem_report_id): Path<ProblemReportId>,
) -> Result<StatusCode, ArchiveProblemReportRequestError> {
    problem_reports::archive(&db, problem_report_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The failures of a request to report a problem.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ReportProblemRequestError {
    /// There's no such Media File, or it isn't a video
    #[error("no such video in the Library")]
    NotFound,
    #[error("the comment is longer than {max} characters")]
    CommentTooLong { max: usize },
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<ProblemCommentTooLong> for ReportProblemRequestError {
    fn from(ProblemCommentTooLong { max }: ProblemCommentTooLong) -> Self {
        Self::CommentTooLong { max }
    }
}

impl From<ReportProblemError> for ReportProblemRequestError {
    fn from(error: ReportProblemError) -> Self {
        match error {
            ReportProblemError::MediaFileNotFound => Self::NotFound,
            ReportProblemError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for ReportProblemRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::CommentTooLong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}

/// The failures of a request to archive a Problem Report.
#[derive(Debug, Serialize, ToSchema, thiserror::Error)]
#[serde(tag = "code", rename_all = "snake_case")]
enum ArchiveProblemReportRequestError {
    #[error("no such Problem Report")]
    NotFound,
    #[error(transparent)]
    #[serde(skip)]
    Internal(anyhow::Error),
}

impl From<ArchiveProblemReportError> for ArchiveProblemReportRequestError {
    fn from(error: ArchiveProblemReportError) -> Self {
        match error {
            ArchiveProblemReportError::NotFound => Self::NotFound,
            ArchiveProblemReportError::Internal(error) => Self::Internal(error),
        }
    }
}

impl IntoResponse for ArchiveProblemReportRequestError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal(error) => return ApiError::from(error).into_response(),
        };
        error::response(status, &self)
    }
}
