//! The background jobs of the Playback domain, one kind per file. `crate::jobs` runs them.

mod make_thumbnails;

pub use self::make_thumbnails::MakeThumbnails;
