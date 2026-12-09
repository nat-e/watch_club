//! The job that brings the Content Requests up to date, every 30 seconds.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    domain::requests,
    jobs::{Job, JobContext, JobError},
};

/// The job that brings the Content Requests up to date, every 30 seconds.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RefreshContentRequests {}

impl Job for RefreshContentRequests {
    const KIND: &'static str = "refresh_content_requests";
    const SCHEDULE: Option<&'static str> = Some("*/30 * * * * *");
    /// Trying again is what the next run does, 30 seconds later
    const MAX_ATTEMPTS: i16 = 1;
    /// A Radarr that doesn't answer takes 10 seconds per call to give up on, and bringing in a file
    /// reads it with ffprobe. The next run waits for this one
    const TIMEOUT: Duration = Duration::from_mins(5);

    async fn run(self, context: &JobContext) -> Result<(), JobError> {
        requests::refresh(
            &context.db,
            &context.metadata_providers,
            &context.encryption_key,
            &context.http_client,
        )
        .await?;
        Ok(())
    }
}
