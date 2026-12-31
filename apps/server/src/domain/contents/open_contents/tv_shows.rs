//! The TV Shows that are Open Content.

use crate::domain::contents::metadata::TmdbId;

/// TV Shows that ended, whose rights holder released every episode under a Creative Commons license.
pub(super) const TV_SHOWS: &[TmdbId] = &[
    TmdbId::new(91461), // The Scene (2004): CC BY-NC-ND 2.5, https://web.archive.org/web/20081217034722/http://www.welcometothescene.com/
    TmdbId::new(84836), // BBS: The Documentary (2005): CC BY-SA 4.0, https://archive.org/details/BBS_Documentary_DVD_Set
    TmdbId::new(33050), // Pioneer One (2010): CC BY-NC-SA 3.0, https://web.archive.org/web/20130113053136/http://vodo.net/pioneerone
];
