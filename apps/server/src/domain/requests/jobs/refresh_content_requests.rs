//! The job that brings the Content Requests up to date, every 10 seconds.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    domain::requests,
    jobs::{Job, JobContext, JobError},
};

/// The job that brings the Content Requests up to date, every 10 seconds.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RefreshContentRequests {}

impl Job for RefreshContentRequests {
    const KIND: &'static str = "refresh_content_requests";
    const SCHEDULE: Option<&'static str> = Some("*/10 * * * * *");
    /// Trying again is what the next run does, 10 seconds later
    const MAX_ATTEMPTS: i16 = 1;
    /// A Radarr that doesn't answer takes 10 seconds per Source Request to give up on. The next run
    /// waits for this one
    const TIMEOUT: Duration = Duration::from_mins(5);

    async fn run(self, context: &JobContext) -> Result<(), JobError> {
        requests::refresh(&context.db, &context.encryption_key, &context.http_client).await?;
        Ok(())
    }
}
