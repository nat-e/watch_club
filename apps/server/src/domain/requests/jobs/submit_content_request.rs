//! The job that asks the Sources to download the Content of a new Content Request, which
//! `requests::request_content` queues.

use serde::{Deserialize, Serialize};

use crate::{
    AppContext,
    domain::{contents::ContentId, requests::source_requests},
    jobs::{Job, JobError},
};

/// The job that asks the Sources to download the Content of a new Content Request, and tries again
/// when one fails.
#[derive(Debug, Serialize, Deserialize)]
pub struct SubmitContentRequest {
    pub content_id: ContentId,
}

impl Job for SubmitContentRequest {
    const KIND: &'static str = "submit_content_request";
    /// Over about 7 minutes, for a Radarr that restarts
    const MAX_ATTEMPTS: i16 = 5;

    async fn run(self, context: &AppContext) -> Result<(), JobError> {
        source_requests::submit(context, self.content_id).await?;
        Ok(())
    }
}
