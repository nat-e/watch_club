//! The accounts of Users: Setup, which creates the Instance Administrator, the Instance Name,
//! Invitations, the list of Users and their passwords, their Profile Pictures, the sessions that keep
//! them signed in, and User Preferences.
//!
//! Callers reach each part through its module, such as `users::delete`.

pub mod instance_administrator;
pub mod instance_name;
pub mod invitations;
pub mod jobs;
pub mod preferences;
pub mod profile_pictures;
pub mod sessions;
mod token;
pub mod users;
