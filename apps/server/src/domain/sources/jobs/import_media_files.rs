//! The job that runs a Media Import, which `media_imports::queue` queues.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        library::media_files::ImportScope,
        sources::{SourceId, media_imports},
    },
    jobs::{Job, JobContext, JobError},
};

/// The import of a Source's files in the scope, which brings them in as Media Files.
#[derive(Debug, Serialize, Deserialize)]
pub struct ImportMediaFiles {
    pub source_id: SourceId,
    pub scope: ImportScope,
}

impl Job for ImportMediaFiles {
    const KIND: &'static str = "import_media_files";
    /// A first import of a large Library takes most of an hour, which is all a job gets
    const TIMEOUT: Duration = Duration::from_mins(59);
    /// Trying again would start the import over, which the next scheduled one does anyway
    const MAX_ATTEMPTS: i16 = 1;

    async fn run(self, context: &JobContext) -> Result<(), JobError> {
        media_imports::run(
            &context.db,
            &context.metadata_providers,
            &context.encryption_key,
            &context.http_client,
            self.source_id,
            self.scope,
        )
        .await?;
        Ok(())
    }
}
