//! The background jobs of the Contents domain, one kind per file. `crate::jobs` runs them.

mod refresh_content;

pub use self::refresh_content::RefreshContent;
