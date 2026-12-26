//! The job that saves a Content again from its Metadata Provider, which a view queues once a day
//! has passed since it was saved.

use serde::{Deserialize, Serialize};

use crate::{
    AppContext,
    domain::contents::{self, ContentId},
    jobs::{Job, JobError},
};

/// The refresh of a Content's metadata, so that its next views show what changed.
#[derive(Debug, Serialize, Deserialize)]
pub struct RefreshContent {
    pub content_id: ContentId,
}

impl Job for RefreshContent {
    const KIND: &'static str = "refresh_content";
    /// One fetch of the Content is enough, however many views ask for it
    const UNIQUE: bool = true;

    async fn run(self, context: &AppContext) -> Result<(), JobError> {
        contents::refresh_from_metadata_provider(context, self.content_id).await?;
        Ok(())
    }
}
