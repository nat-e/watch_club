//! The background jobs of the Accounts domain, one kind per file. `crate::jobs` runs them.

mod delete_expired_sessions;

pub use self::delete_expired_sessions::DeleteExpiredSessions;
