//! The background jobs of the Playback domain, one kind per file. `crate::jobs` runs them.

mod find_markers;
mod make_thumbnails;

pub use self::{find_markers::FindMarkers, make_thumbnails::MakeThumbnails};
