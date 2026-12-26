//! The job that finds the Markers of the Library's videos, every 5 minutes.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    AppContext,
    jobs::{Job, JobError, Queue},
};

/// A look for the videos whose Markers weren't searched, which searches them, one video at a time:
/// the next look waits until this one ends.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FindMarkers {}

impl Job for FindMarkers {
    const KIND: &'static str = "find_markers";
    /// Takes turns with the making of Thumbnails, which reads the same disks
    const QUEUE: Queue = Queue::Media;
    const SCHEDULE: Option<&'static str> = Some("*/5 * * * *");
    /// A run starts videos for 25 minutes, and the last one can take 22 more
    const TIMEOUT: Duration = Duration::from_mins(59);
    /// The next scheduled run finds what this one didn't
    const MAX_ATTEMPTS: i16 = 1;

    async fn run(self, context: &AppContext) -> Result<(), JobError> {
        context.marker_search.find_missing(&context.db).await?;
        Ok(())
    }
}
