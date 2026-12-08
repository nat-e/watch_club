//! The Library: the Content available on the Instance, through the Media Files that Sources bring.
//!
//! This domain keeps the Media Files, their tracks, the Parts of Media they hold and their Subtitle
//! Files. A Media Import, in `sources`, lists its Source's files and hands them to
//! `media_files::import`, which reads the new and changed videos, matches the new ones to the Media
//! they hold, such as a Movie or TV Show Episodes, and saves them.

pub mod media_files;
pub mod tracks;
