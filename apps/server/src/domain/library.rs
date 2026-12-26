//! The Library: the Content available on the Instance, through the Media Files that Sources bring.
//!
//! This domain keeps the Media Files, their tracks, the Parts of Media they hold and their Subtitle
//! Files. A Media Import, in `sources`, lists its Source's files and hands them to
//! `media_files::import`, which reads the new and changed videos, matches the new ones to the Media
//! they hold, such as a Movie or TV Show Episodes, and saves them. A Content is in the Library while
//! a Media File holds a Part of one of its Media. Users look through it in Browse, and Home shows
//! what's new in it.

mod browse;
mod latest;
pub mod media_files;
pub mod tracks;

pub use self::browse::{
    BrowseQuery, FilterChoices, LibraryContent, LibraryPage, LibrarySort, browse, filter_choices,
};
pub use self::latest::latest_added_contents;
