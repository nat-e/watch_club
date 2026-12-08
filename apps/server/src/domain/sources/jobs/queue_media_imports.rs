//! The job that queues an import of the new and changed files of every Source that imports, every
//! 15 minutes.

use serde::{Deserialize, Serialize};
use tracing::Level;

use crate::{
    domain::{
        library::media_files::ImportScope,
        sources::{
            self,
            media_imports::{self, QueueImportError},
        },
    },
    jobs::{Job, JobContext, JobError},
};

/// The round of imports that keeps the Library current, until Sources tell WatchClub what changed.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct QueueMediaImports {}

impl Job for QueueMediaImports {
    const KIND: &'static str = "queue_media_imports";
    const SCHEDULE: Option<&'static str> = Some("*/15 * * * *");

    async fn run(self, context: &JobContext) -> Result<(), JobError> {
        let sources = sources::list(&context.db).await?;

        let mut queued = 0;
        for source in sources.iter().filter(|source| source.can_import()) {
            match media_imports::queue(&context.db, source.id(), ImportScope::NewAndChanged).await {
                Ok(()) => queued += 1,
                // The Source is already importing, or was deleted since it was listed
                Err(QueueImportError::AlreadyImporting | QueueImportError::NotFound) => {}
                Err(QueueImportError::Internal(error)) => return Err(error.into()),
            }
        }
        tracing::event!(
            name: "sources.imports.queued",
            Level::INFO,
            import.queued = queued,
            "queued the imports of the Sources' new and changed files",
        );

        Ok(())
    }
}
