//! The domain, which the API in `routes` uses.
//!
//! Its functions fail with an `anyhow::Error` when callers can only report the failure, such as the
//! database being down. A function whose callers handle some failures, such as a missing Source,
//! has its own error type, whose `Internal` variant holds the others.

pub mod accounts;
pub mod activity_feed;
pub mod contents;
pub mod conversations;
pub mod kindles;
pub mod library;
pub mod mail_server;
pub mod playback;
pub mod playback_sessions;
pub mod playlists;
pub mod problem_reports;
pub mod requests;
pub mod sources;
pub mod watch_progress;
