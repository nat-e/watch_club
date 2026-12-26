//! The job that makes the Thumbnails of the Library's videos, every 5 minutes.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    AppContext,
    jobs::{Job, JobError, Queue},
};

/// A look for the videos without Thumbnails, which makes them, one video at a time: the next look
/// waits until this one ends.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MakeThumbnails {}

impl Job for MakeThumbnails {
    const KIND: &'static str = "make_thumbnails";
    /// Takes turns with the search for Markers, which reads the same disks
    const QUEUE: Queue = Queue::Media;
    const SCHEDULE: Option<&'static str> = Some("*/5 * * * *");
    /// A run starts videos for 25 minutes, and the last one can take 30 more
    const TIMEOUT: Duration = Duration::from_mins(59);
    /// The next scheduled run makes what this one didn't
    const MAX_ATTEMPTS: i16 = 1;

    async fn run(self, context: &AppContext) -> Result<(), JobError> {
        context.thumbnails.make_missing(&context.db).await?;
        Ok(())
    }
}
