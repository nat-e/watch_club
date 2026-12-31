//! Open Content: the works in the US public domain, or under a Creative Commons license, that Users
//! can always request.
//!
//! The lists hold well-known works, not every open one. Each entry says its title, its year and why
//! it's open: its age, or a source to check. US rules decide, so other countries may still protect
//! some of them. An entry names a work, not one file of it: a restoration or a translation can be
//! protected.

mod books;
mod movies;
mod tv_shows;

use self::{books::BOOKS, movies::MOVIES, tv_shows::TV_SHOWS};
use super::ExternalContentId;

/// Returns whether the Content is Open Content: in the US public domain, or under a Creative Commons
/// license, and on WatchClub's lists. No Sports Event is, for now.
pub fn is_open_content(id: &ExternalContentId) -> bool {
    match id {
        ExternalContentId::Movie(id) => MOVIES.contains(id),
        ExternalContentId::TvShow(id) => TV_SHOWS.contains(id),
        ExternalContentId::Book(id) => BOOKS.contains(id),
        ExternalContentId::SportsEvent(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashSet, hash::Hash};

    use super::*;

    /// Returns the IDs that a list has more than once.
    fn duplicates<Id: Copy + Eq + Hash>(ids: &[Id]) -> Vec<Id> {
        let mut seen = HashSet::new();
        ids.iter().copied().filter(|id| !seen.insert(*id)).collect()
    }

    #[test]
    fn no_list_has_a_duplicate() {
        assert_eq!(duplicates(MOVIES), []);
        assert_eq!(duplicates(TV_SHOWS), []);
        assert_eq!(duplicates(BOOKS), []);
    }
}
