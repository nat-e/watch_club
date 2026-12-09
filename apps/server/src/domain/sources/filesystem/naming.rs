//! What a file's path names: its Movie's title, year and IDs, its TV Show's and the TV Show
//! Episodes it holds, its Sports Event's and the Part it holds, or its Book's title and author, and
//! which files and folders an import skips.
//!
//! A port of Jellyfin's naming rules, through Phoenix: `CleanDateTimes` takes the year out of a
//! file's name, `CleanStrings` strips the quality and release details around the title, the
//! bracket forms, such as `{tmdb-603}`, give the IDs, `EpisodeExpressions` read a TV Show
//! Episode's season and number, such as `S01E02`, and `SeasonPathParser` tells a season's folder.
//! Sportarr's names give a Sports Event's sportarr.net ID and Part, such as
//! `sportarr-ev-369605` and `pt2`. They need lookarounds, so they use `fancy-regex` rather than
//! the regex crate. A Book's title and author follow the layouts Readarr, Bookshelf and Calibre
//! write, as Jellyfin's rules have none for books.

use std::{path::Path, sync::LazyLock};

use fancy_regex::Regex;

use crate::{
    domain::contents::{
        matching::{
            BookIdentity, EpisodeIdentity, MovieIdentity, PartIdentity, SportsEventIdentity,
            TvShowEpisodesIdentity, TvShowIdentity,
        },
        metadata::{SportarrId, TmdbId},
    },
    utils::filesystem::{extension, stem},
};

/// The extensions of the video files an import brings in, from Jellyfin's list
const VIDEO_EXTENSIONS: &[&str] = &[
    "001", "3g2", "3gp", "amv", "asf", "asx", "avi", "bin", "bivx", "divx", "dv", "dvr-ms", "f4v",
    "fli", "flv", "ifo", "img", "iso", "m2t", "m2ts", "m2v", "m4v", "mkv", "mk3d", "mov", "mp4",
    "mpe", "mpeg", "mpg", "mts", "mxf", "nrg", "nsv", "nuv", "ogg", "ogm", "ogv", "pva", "qt",
    "rec", "rm", "rmvb", "strm", "svq3", "tp", "ts", "ty", "viv", "vob", "vp3", "webm", "wmv",
    "wtv", "xvid",
];

/// The extensions of the ebook files an import brings in
const EBOOK_EXTENSIONS: &[&str] = &["azw", "azw3", "djvu", "epub", "fb2", "mobi", "pdf"];

/// What separates the parts of a Book's file name, such as its author's name and its title
const BOOK_PART_SEPARATOR: &str = " - ";

/// The extensions a file's name keeps when its title is read, so that a name such as
/// `My Movie 2013.12.09` doesn't lose its `.09`
const MEDIA_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "m4v", "mpg", "mpeg", "ogg", "ogv", "ogm", "wmv", "flv", "webm",
    "ts", "m2ts", "mts", "vob", "iso", "img", "bin", "nrg", "rec", "wtv", "dvr-ms", "3gp", "3g2",
    "asf", "asx", "divx", "dv", "f4v", "ifo", "m2t", "m2v", "mxf", "nsv", "nuv", "pva", "qt", "rm",
    "rmvb", "strm", "svq3", "tp",
];

/// The folders an import never looks into, from Jellyfin's list: other apps' data, and the extras
/// that aren't Media of their own
const IGNORED_FOLDERS: &[&str] = &[
    "metadata",
    "ps3_update",
    "ps3_vprm",
    "extrafanart",
    "extrathumbs",
    ".actors",
    ".wd_tv",
    "lost+found",
    "subs",
    ".snapshots",
    ".snapshot",
    ".zfs",
    "sample",
    "samples",
    "minta",
    "trailers",
    "backdrops",
    "theme-music",
    "behind the scenes",
    "deleted scenes",
    "interviews",
    "scenes",
    "shorts",
    "featurettes",
    "extras",
    "extra",
    "other",
    "clips",
    "temprec",
    "tempsbe",
    "eadir",
    "@eadir",
    "#recycle",
    "@recycle",
    ".@__thumb",
    "$recycle.bin",
    "system volume information",
    ".grab",
];

/// The files an import never brings in, whatever their extension
const IGNORED_FILES: &[&str] = &["small.jpg", "albumart.jpg", "thumbs.db"];

/// The extensions of the files an import never brings in
const IGNORED_EXTENSIONS: &[&str] = &["bts", "sync"];

/// The words that end the name of a sample, which isn't a Movie of its own
const SAMPLE_NAMES: &[&str] = &["sample", "minta"];

/// The words that end the name of an extra, such as a trailer, which isn't a Movie of its own
const EXTRA_NAMES: &[&str] = &[
    "trailer",
    "sample",
    "theme",
    "scene",
    "clip",
    "interview",
    "behindthescenes",
    "deleted",
    "deletedscene",
    "featurette",
    "short",
    "extra",
    "other",
];

/// Jellyfin's `CleanDateTimes`: the year in a file's name, with the title before it
static CLEAN_DATE_TIMES: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    [
        regex(
            r"(.+[^_,.\(\)\[\]\-])[_.\(\)\[\]\-](19[0-9]{2}|20[0-9]{2})(?![0-9]+|\W[0-9]{2}\W[0-9]{2})([ _,.\(\)\[\]\-][^0-9]|).*(19[0-9]{2}|20[0-9]{2})*",
        ),
        regex(
            r"(.+[^_,.\(\)\[\]\-])[ _.\(\)\[\]\-]+(19[0-9]{2}|20[0-9]{2})(?![0-9]+|\W[0-9]{2}\W[0-9]{2})([ _,.\(\)\[\]\-][^0-9]|).*(19[0-9]{2}|20[0-9]{2})*",
        ),
    ]
});

/// Jellyfin's `CleanStrings`: the title in a file's name, without the quality and release details
/// around it. Each keeps what its `cleaned` group holds
static CLEAN_STRINGS: LazyLock<[Regex; 6]> = LazyLock::new(|| {
    [
        regex(
            r"(?i)^\s*(?<cleaned>.+?)[ _,.\(\)\[\]\-](3d|sbs|tab|hsbs|htab|mvc|HDR|HDC|UHD|UltraHD|4k|ac3|dts|custom|dc|divx|divx5|dsr|dsrip|dutch|dvd|dvdrip|dvdscr|dvdscreener|screener|dvdivx|cam|fragment|fs|hdtv|hdrip|hdtvrip|internal|limited|multi|subs|ntsc|ogg|ogm|pal|pdtv|proper|repack|rerip|retail|cd[1-9]|r5|bd5|bd|se|svcd|swedish|german|read.nfo|nfofix|unrated|ws|telesync|ts|telecine|tc|brrip|bdrip|480p|480i|576p|576i|720p|720i|1080p|1080i|2160p|hrhd|hrhdtv|hddvd|bluray|blu-ray|x264|x265|h264|h265|xvid|xvidvd|xxx|www.www|AAC|DTS)(?=[ _,.\(\)\[\]\-]|$)",
        ),
        regex(r"(?i)^\s*(?<cleaned>.+?)((\s*\[[^\]]+\]\s*)+)(\.[^\s]+)?$"),
        regex(r"(?i)^\s*(?<cleaned>.+?)\WE[0-9]+(-|~)E?[0-9]+(\W|$)"),
        regex(r"(?i)^\s*\[[^\]]+\](?!\.\w+$)\s*(?<cleaned>.+)"),
        regex(r"(?i)^\s*(?<cleaned>.+?)\s+-\s+[0-9]+\s*$"),
        regex(
            r"(?i)^\s*(?<cleaned>.+?)(([-._ ](trailer|sample))|-(scene|clip|behindthescenes|deleted|deletedscene|featurette|short|interview|other|extra))$",
        ),
    ]
});

/// An ID written in brackets, such as `{tmdb-603}`, `[tvdbid=73378]` or `[imdbid-tt0133093]`
static BRACKET_ID: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)[\[\(\{]\s*(tmdbid|tmdb|tvdbid|tvdb|imdbid|imdb)\s*[=\-\s]\s*([^\]\)\}]+?)\s*[\]\)\}]",
    )
});

/// An IMDb ID on its own, which says what it is, unlike a TMDB ID
static BARE_IMDB_ID: LazyLock<Regex> = LazyLock::new(|| regex(r"tt\d{7,8}"));

/// A sportarr.net ID, as Sportarr writes it in its names: `sportarr-ev-369605`, whose group is
/// the ID, `ev-369605`
static SPORTARR_ID: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)\bsportarr[-_ ]?(ev-\d+)\b"));

/// The Part of a Sports Event that a name gives, as Sportarr writes it, `pt2`, or as people do,
/// `Part 2`, with the separator before it, such as Sportarr's ` - `, so that removing it leaves
/// the title around it whole. Its group is the Part's number
static SPORTS_EVENT_PART: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)(?:^|\s+-\s+|[ _.\-\(\[])(?:pt|part)[ _.\-]?([0-9]{1,2})(?=[ _.\-\)\]]|$)")
});

/// Jellyfin's `EpisodeExpressions` that give a season and an episode number, in Jellyfin's order:
/// the first that matches a file's name wins. Each runs on the name after a `/`, which their `.*/`
/// expects. Those that give no season, such as an air date or an absolute number, are left out:
/// their files can't match a TV Show Episode
static EPISODE_EXPRESSIONS: LazyLock<[Regex; 7]> = LazyLock::new(|| {
    [
        // S01E02, with the TV Show's name before it
        regex(
            r".*/(?<seriesname>((?![Ss]([0-9]+)[\]\[ ._-]*[Ee]([0-9]+))[^/])*)?[Ss](?<seasonnumber>[0-9]+)[\]\[ ._-]*[Ee](?<epnumber>[0-9]+)([^/]*)$",
        ),
        // Show Season 1 Episode 2
        regex(
            r".*/((?<seriesname>[^/]+?)\s)?[Ss](?:eason)?\s*(?<seasonnumber>[0-9]+)\s+[Ee](?:pisode)?\s*(?<epnumber>[0-9]+).*$",
        ),
        // 1x02, with the TV Show's name before it
        regex(
            r".*/(?<seriesname>((?![sS]?[0-9]{1,4}[xX][0-9]{1,3})[^/])*)?(?:[sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]+))[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>[^/]*)[sS](?<seasonnumber>[0-9]{1,4})[xX.]?[eE](?<epnumber>[0-9]+)[^/]*$",
        ),
        // 1x02 after a separator, such as `.1x02a`
        regex(
            r"[/._ \[\(-](?<seasonnumber>[0-9]+)x(?<epnumber>[0-9]+)(?:(?:[a-i]|\.[1-9])(?![0-9]))?([^/]*)$",
        ),
        regex(r".*/[sS]?(?<seasonnumber>[0-9]+)[xX](?<epnumber>[0-9]+)[^/]*$"),
        regex(r".*/[sS](?<seasonnumber>[0-9]+)[xX]?[eE](?<epnumber>[0-9]+)[^/]*$"),
    ]
});

/// Jellyfin's `MultipleEpisodeExpressions`, then Sonarr's Duplicate style, `S01E01 - S01E02`, which
/// Jellyfin doesn't read: the last episode of a range, such as `S01E01-E03`. `(?![0-9iIpP])` keeps
/// a resolution, such as `-1080p`, from ending a range
static MULTIPLE_EPISODE_EXPRESSIONS: LazyLock<[Regex; 11]> = LazyLock::new(|| {
    [
        regex(
            r".*/[sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3})((-| - )[0-9]{1,4}[eExX](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/[sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3})((-| - )[0-9]{1,4}[xX][eE](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/[sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3})((-| - )?[xXeE](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/[sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3})(-[xE]?[eE]?(?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>((?![sS]?[0-9]{1,4}[xX][0-9]{1,3})[^/])*)?([sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3}))((-| - )[0-9]{1,4}[xXeE](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>((?![sS]?[0-9]{1,4}[xX][0-9]{1,3})[^/])*)?([sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3}))((-| - )[0-9]{1,4}[xX][eE](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>((?![sS]?[0-9]{1,4}[xX][0-9]{1,3})[^/])*)?([sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3}))((-| - )?[xXeE](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>((?![sS]?[0-9]{1,4}[xX][0-9]{1,3})[^/])*)?([sS]?(?<seasonnumber>[0-9]{1,4})[xX](?<epnumber>[0-9]{1,3}))(-[xX]?[eE]?(?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>[^/]*)[sS](?<seasonnumber>[0-9]{1,4})[xX\.]?[eE](?<epnumber>[0-9]{1,3})((-| - )?[xXeE](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>[^/]*)[sS](?<seasonnumber>[0-9]{1,4})[xX\.]?[eE](?<epnumber>[0-9]{1,3})(-[xX]?[eE]?(?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
        regex(
            r".*/(?<seriesname>[^/]*)[sS](?<seasonnumber>[0-9]{1,4})[eE](?<epnumber>[0-9]{1,3})([ ._-]+[sS][0-9]{1,4}[eE](?<endingepnumber>[0-9]{1,3})(?![0-9iIpP]))+[^/]*$",
        ),
    ]
});

/// Jellyfin's `SeasonPathParser`: a season's folder named `S` and its number, such as `S01`, or
/// `Season`, `Series` or `S` and its number, such as `Season 1`
static SEASON_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^[sS]\d{1,4}(?!\d|[eE]\d)(?=\.|_|-|\[|\]|\s|$)"));
static SEASON_WORD: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(season|series|s)\s*\d+$"));

/// Runs of spaces, which separators leave behind
static SPACES: LazyLock<Regex> = LazyLock::new(|| regex(r"\s+"));

/// What's in brackets in a Book's file name, such as Calibre's ID, `(42)`, a year or a series
static BRACKETED: LazyLock<Regex> = LazyLock::new(|| regex(r"\([^)]*\)|\[[^\]]*\]|\{[^}]*\}"));

/// Returns the compiled pattern, which the crate's tests check.
///
/// # Panics
///
/// When the pattern is invalid, which its tests catch.
fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the naming rules' patterns are valid")
}

/// Returns what a video's path says of its Movie: the title and year its name gives, the year its
/// folder's name gives when its own has none, and the IDs written anywhere in the path.
///
/// It takes the whole path, down from the root, as Phoenix does: a Movie's folder names its year
/// and its IDs as well as the file does, wherever the Source's folder stops.
pub(super) fn movie_identity(path: &Path) -> MovieIdentity {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let (title, year) = title_and_year(file_name);
    let ids = PathIds::read(&path.to_string_lossy());

    // A `Movie (Year)/file` folder names the year when the file's name leaves it out
    MovieIdentity {
        tmdb_id: ids.tmdb,
        imdb_id: ids.imdb,
        title,
        year: year.or_else(|| folder_year(path)),
    }
}

/// Returns what a video's path says of its Sports Event: the Part its name gives, such as `pt2`,
/// the title and year the rest of its name gives, the year its folder's name gives when its own
/// has none, and the sportarr.net ID written anywhere in the path, such as `sportarr-ev-369605`.
///
/// A name gives no Part's name, which only Sportarr knows.
pub(super) fn sports_event_identity(path: &Path) -> SportsEventIdentity {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let part = SPORTS_EVENT_PART
        .captures(file_name)
        .ok()
        .flatten()
        .and_then(|found| found[1].parse().ok())
        .filter(|&number| number > 0)
        .map(|number| PartIdentity { number, name: None });
    let path_text = path.to_string_lossy();
    let sportarr_id = SPORTARR_ID
        .captures(path_text.as_ref())
        .ok()
        .flatten()
        .map(|found| SportarrId::new(found[1].to_lowercase()));

    // Neither the Part nor the ID is part of the title, which the search for the Sports Event takes
    let without_part = SPORTS_EVENT_PART.replace_all(file_name, "");
    let without_id = SPORTARR_ID.replace_all(without_part.as_ref(), "");
    let (title, year) = title_and_year(&without_id);

    // A `Season 2024/file` folder names the year when the file's name leaves it out
    SportsEventIdentity {
        sportarr_id,
        title,
        year: year.or_else(|| folder_year(path)),
        part,
    }
}

/// Returns what an ebook's path says of its Book. `folder` is the Source's, which holds the authors'
/// folders.
///
/// Its author is the name of its folder right under the Source's folder, and none when it's right
/// in it. Its title is its name without its extension and what's in brackets, cut at ` - `, without
/// the part that is its author and the parts that are only a number, such as a series' `01`, unless
/// only numbers are left: the last is then its title, such as `1984`. `Dune` is the title of
/// `Frank Herbert/Dune (42)/Dune - Frank Herbert.epub`. Underscores count as spaces.
pub(super) fn book_identity(folder: &Path, path: &Path) -> BookIdentity {
    let relative = path.strip_prefix(folder).unwrap_or(path);
    let mut components = relative.components();
    let file_name = components
        .next_back()
        .and_then(|name| name.as_os_str().to_str())
        .unwrap_or("");
    // The first folder, when the file is in one
    let author = components
        .next()
        .and_then(|name| name.as_os_str().to_str())
        .and_then(book_text);

    let without_brackets = BRACKETED.replace_all(stem(file_name), "");
    let mut parts: Vec<String> = without_brackets
        .replace('_', " ")
        .split(BOOK_PART_SEPARATOR)
        .filter_map(book_text)
        .filter(|part| {
            author
                .as_ref()
                .is_none_or(|author| part.to_lowercase() != author.to_lowercase())
        })
        .collect();

    // A series' number isn't part of the title, unless the title is a number, such as 1984
    let is_number = |part: &String| part.chars().all(|character| character.is_ascii_digit());
    if parts.iter().all(is_number) {
        parts = parts.pop().into_iter().collect();
    } else {
        parts.retain(|part| !is_number(part));
    }

    BookIdentity {
        title: (!parts.is_empty()).then(|| parts.join(BOOK_PART_SEPARATOR)),
        author,
    }
}

/// Returns the text with single spaces, underscores counting as spaces, or None when it's blank.
fn book_text(text: &str) -> Option<String> {
    let spaced = text.replace('_', " ");
    let trimmed = SPACES.replace_all(&spaced, " ").trim().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Returns the year the name of the video's folder gives, such as 1999 for `The Matrix (1999)`.
fn folder_year(path: &Path) -> Option<i16> {
    let folder = path.parent()?.file_name()?.to_str()?;
    title_and_year(folder).1
}

/// Returns what a video's path says of its TV Show Episodes: the season and number of each, and
/// its title, that its name gives, and the title and year of its TV Show's folder, a season
/// folder's parent, and the IDs written anywhere in the path. `folder` is the Source's.
///
/// The TV Show of a file right in the Source's folder, or in a season folder there, is the one its
/// name gives before its numbers, such as `Bonanza` for `Bonanza - S01E26.mkv`.
pub(super) fn tv_show_episodes_identity(folder: &Path, path: &Path) -> TvShowEpisodesIdentity {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let episode_name = EpisodeName::parse(file_name);
    let ids = PathIds::read(&path.to_string_lossy());

    // A folder's IDs aren't part of the TV Show's title, which the search for it takes
    let (title, year) = match tv_show_folder_name(folder, path) {
        Some(name) => title_and_year(&BRACKET_ID.replace_all(name, "")),
        None => (
            episode_name
                .as_ref()
                .and_then(|name| name.tv_show_title.clone()),
            None,
        ),
    };

    TvShowEpisodesIdentity {
        tv_show: TvShowIdentity {
            tmdb_id: ids.tmdb,
            tvdb_id: ids.tvdb,
            imdb_id: ids.imdb,
            title,
            year,
        },
        episodes: episode_name
            .map(EpisodeName::into_episodes)
            .unwrap_or_default(),
    }
}

/// What a video's name says of the TV Show Episodes it holds, such as
/// `The Office (US) - S04E01-E02 - Fun Run.mkv`.
#[derive(Debug, PartialEq, Eq)]
struct EpisodeName {
    /// The TV Show's name before the numbers, if any
    tv_show_title: Option<String>,
    season_number: i32,
    /// The first and last episodes of the range it holds, the same for one episode
    first_episode: i32,
    last_episode: i32,
    /// The text after the numbers, without the release details
    title: Option<String>,
}

impl EpisodeName {
    /// Reads the name of a video, or returns None when it gives no season and episode, with the
    /// first of `EPISODE_EXPRESSIONS` that matches.
    fn parse(file_name: &str) -> Option<Self> {
        // The expressions expect a `/` before the name
        let name = format!("/{}", drop_extension(file_name));
        let found = EPISODE_EXPRESSIONS
            .iter()
            .find_map(|rule| rule.captures(&name).ok().flatten())?;
        let season_number = found.name("seasonnumber")?.as_str().parse().ok()?;
        let first = found.name("epnumber")?;
        let first_episode = first.as_str().parse().ok()?;

        let (last_episode, numbers_end) =
            last_episode(&name, first_episode).unwrap_or((first_episode, first.end()));
        // Sonarr puts the release details in brackets after the title: `Fun Run [WEBDL-1080p]`
        let title = name[numbers_end..].split('[').next().and_then(clean_title);

        Some(Self {
            tv_show_title: found
                .name("seriesname")
                .and_then(|series| clean_title(series.as_str())),
            season_number,
            first_episode,
            last_episode,
            title,
        })
    }

    /// Returns the TV Show Episodes the name gives, in watching order.
    ///
    /// Sonarr joins the titles of a file's episodes with ` + `, but names the halves of one story
    /// by their shared title, `Fun Run` for "Fun Run (1)" and "Fun Run (2)": each half gets its
    /// part number back.
    fn into_episodes(self) -> Vec<EpisodeIdentity> {
        let numbers: Vec<i32> = (self.first_episode..=self.last_episode).collect();
        let titles: Vec<Option<String>> = match &self.title {
            Some(title) if numbers.len() > 1 => {
                let joined: Vec<&str> = title.split(" + ").collect();
                if joined.len() == numbers.len() {
                    joined.into_iter().map(|one| Some(one.to_owned())).collect()
                } else {
                    (1..=numbers.len())
                        .map(|part| Some(format!("{title} ({part})")))
                        .collect()
                }
            }
            title => vec![title.clone(); numbers.len()],
        };

        numbers
            .into_iter()
            .zip(titles)
            .map(|(episode_number, title)| EpisodeIdentity {
                season_number: self.season_number,
                episode_number,
                title,
                air_date: None,
            })
            .collect()
    }
}

/// Returns the last episode of the range a name holds, after the first, with where its number
/// ends, or None when it holds one episode.
fn last_episode(name: &str, first_episode: i32) -> Option<(i32, usize)> {
    MULTIPLE_EPISODE_EXPRESSIONS.iter().find_map(|rule| {
        let found = rule.captures(name).ok().flatten()?;
        let last = found.name("endingepnumber")?;
        let number: i32 = last.as_str().parse().ok()?;
        // A range can't end before it starts: `S03E21 - E2` is a title
        (number >= first_episode).then_some((number, last.end()))
    })
}

/// Returns the name of the TV Show's folder of the video at the path: its folder, or the parent of
/// its season folder, or None when that's the Source's folder.
fn tv_show_folder_name<'a>(folder: &Path, path: &'a Path) -> Option<&'a str> {
    let parent = path.parent()?;
    let parent_name = parent.file_name()?.to_str()?;
    let tv_show_folder = if parent != folder && is_season_folder(parent_name) {
        parent.parent()?
    } else {
        parent
    };

    if tv_show_folder == folder || !tv_show_folder.starts_with(folder) {
        return None;
    }
    tv_show_folder.file_name()?.to_str()
}

/// Returns whether the folder holds a season of a TV Show, from its name, such as `Season 1`,
/// `S01`, `01` or `Specials`.
fn is_season_folder(name: &str) -> bool {
    let lowercase = name.to_lowercase();
    let digits: String = name
        .chars()
        .filter(|character| !matches!(character, ' ' | '.' | '_' | '-' | '[' | ']'))
        .collect();

    lowercase == "specials"
        || (!digits.is_empty() && digits.chars().all(|character| character.is_ascii_digit()))
        || SEASON_PREFIX.is_match(name).unwrap_or(false)
        || SEASON_WORD.is_match(name).unwrap_or(false)
}

/// Returns the title and the year a file's name gives: the year it holds, and the name around it
/// without the quality and release details, such as `(The Matrix, 1999)` for
/// `The Matrix (1999) 1080p.mkv`. Either is None when the name doesn't give it.
fn title_and_year(file_name: &str) -> (Option<String>, Option<i16>) {
    let stem = drop_extension(file_name);
    let (name_without_year, year) = take_year(stem);

    (clean_title(name_without_year), year)
}

/// Returns the text without the quality and release details around it, such as `Amélie` for
/// `Amélie.2001.1080p.BluRay.x264`, or None when nothing is left.
fn clean_title(text: &str) -> Option<String> {
    let mut cleaned = text.to_owned();
    for rule in CLEAN_STRINGS.iter() {
        let inner = rule
            .captures(&cleaned)
            .ok()
            .flatten()
            .and_then(|captures| captures.name("cleaned"))
            .map(|group| group.as_str().to_owned());
        if let Some(inner) = inner {
            cleaned = inner;
        }
    }

    // The separators of a release name, such as `Big.Buck.Bunny`, stand for spaces
    let spaced = cleaned.replace(['.', '_'], " ");
    let title = SPACES
        .replace_all(&spaced, " ")
        .trim_matches(|character: char| character.is_whitespace() || character == '-')
        .to_owned();
    (!title.is_empty()).then_some(title)
}

/// The IDs a path names, in other catalogs.
#[derive(Debug, Default, PartialEq, Eq)]
struct PathIds {
    tmdb: Option<TmdbId>,
    tvdb: Option<u32>,
    imdb: Option<String>,
}

impl PathIds {
    /// Returns the IDs the text names, such as `{tmdb-603}`, `{tvdb-73378}` or `tt0133093` in a
    /// path, the first of each. Only the bracket forms give a TMDB or TVDB ID, as a bare number
    /// could be anything.
    fn read(text: &str) -> Self {
        let mut ids = Self::default();
        for found in BRACKET_ID.captures_iter(text).flatten() {
            let key = found[1].to_lowercase();
            let value = found[2].trim();
            match key.as_str() {
                "tmdbid" | "tmdb" => ids.tmdb = ids.tmdb.or_else(|| value.parse().ok()),
                "tvdbid" | "tvdb" => ids.tvdb = ids.tvdb.or_else(|| value.parse().ok()),
                _ => ids.imdb = ids.imdb.or_else(|| imdb_id_in(value)),
            }
        }

        ids.imdb = ids.imdb.or_else(|| imdb_id_in(text));
        ids
    }
}

/// Returns the IMDb ID the text holds, lowercase, or None when it holds none.
fn imdb_id_in(text: &str) -> Option<String> {
    let found = BARE_IMDB_ID.find(text).ok().flatten()?;
    Some(found.as_str().to_lowercase())
}

/// Returns whether the file is a video an import brings in, from its name.
pub(super) fn is_video(file_name: &str) -> bool {
    extension(file_name).is_some_and(|extension| VIDEO_EXTENSIONS.contains(&extension.as_str()))
}

/// Returns whether the file is an ebook an import brings in, from its name.
pub(super) fn is_ebook(file_name: &str) -> bool {
    extension(file_name).is_some_and(|extension| EBOOK_EXTENSIONS.contains(&extension.as_str()))
}

/// Returns whether an import skips the file, such as a sample or a trailer.
pub(super) fn is_ignored_file(file_name: &str) -> bool {
    let name = file_name.to_lowercase();
    if IGNORED_FILES.contains(&name.as_str())
        || extension(file_name)
            .is_some_and(|extension| IGNORED_EXTENSIONS.contains(&extension.as_str()))
    {
        return true;
    }

    let stem = stem(&name);
    SAMPLE_NAMES
        .iter()
        .chain(EXTRA_NAMES.iter())
        .any(|word| ends_with_word(stem, word))
}

/// Returns whether an import skips the folder and everything in it, such as another app's data or
/// a folder of extras.
pub(super) fn is_ignored_folder(folder_name: &str) -> bool {
    let name = folder_name.to_lowercase();
    IGNORED_FOLDERS.contains(&name.as_str())
}

/// Returns whether the entry is hidden, or holds the images a player shows while seeking, which
/// aren't Media.
pub(super) fn is_hidden_or_trickplay(name: &str) -> bool {
    name.starts_with('.') || name.to_lowercase().contains(".trickplay")
}

/// Returns whether the name is the word, or ends with it after a separator, such as
/// `The Matrix-trailer`.
fn ends_with_word(name: &str, word: &str) -> bool {
    name == word
        || [".", "-", "_", " "]
            .iter()
            .any(|separator| name.ends_with(&format!("{separator}{word}")))
}

/// Returns the file's name without the extension of a media file, keeping any other end, such as
/// the `.09` of `My Movie 2013.12.09`.
fn drop_extension(file_name: &str) -> &str {
    let is_media = extension(file_name)
        .is_some_and(|extension| MEDIA_EXTENSIONS.contains(&extension.as_str()));
    if is_media { stem(file_name) } else { file_name }
}

/// Returns the name without the year it holds, with that year, such as `(The Matrix, 1999)` for
/// `The Matrix (1999)`.
fn take_year(stem: &str) -> (&str, Option<i16>) {
    for rule in CLEAN_DATE_TIMES.iter() {
        let Ok(Some(found)) = rule.captures(stem) else {
            continue;
        };
        let (Some(name), Some(year)) = (found.get(1), found.get(2)) else {
            continue;
        };
        if let Ok(year) = year.as_str().parse() {
            return (name.as_str(), Some(year));
        }
    }

    (stem, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_title_and_year_a_file_name_gives() {
        // Jellyfin's CleanDateTime tests, through Phoenix's port
        let names = [
            (
                "The Wolf of Wall Street (2013).mkv",
                "The Wolf of Wall Street",
                Some(2013),
            ),
            (
                "The Wolf of Wall Street 2001 (2013).mkv",
                "The Wolf of Wall Street 2001",
                Some(2013),
            ),
            ("300 (2006).mkv", "300", Some(2006)),
            (
                "curse.of.chucky.2013.stv.unrated.multi.1080p.bluray.x264-rough",
                "curse of chucky",
                Some(2013),
            ),
            ("Arrival.2016.2160p.Blu-Ray.HEVC.mkv", "Arrival", Some(2016)),
            ("Super movie(2009).mp4", "Super movie", Some(2009)),
            ("Drug War 2013.mp4", "Drug War", Some(2013)),
            (
                "My Movie (1997) - GreatestReleaseGroup 2019.mp4",
                "My Movie",
                Some(1997),
            ),
            ("First Man 2018 1080p.mkv", "First Man", Some(2018)),
            (
                "Maximum Ride - 2016 - WEBDL-1080p - x264 AC3.mkv",
                "Maximum Ride",
                Some(2016),
            ),
            (
                "3.Days.to.Kill.2014.720p.BluRay.x264.YIFY.mkv",
                "3 Days to Kill",
                Some(2014),
            ),
            (
                "Rain Man 1988 REMASTERED 1080p BluRay x264 AAC - Ozlem.mp4",
                "Rain Man",
                Some(1988),
            ),
            ("American.Psycho.mkv", "American Psycho", None),
            ("My Movie 2013.12.09", "My Movie 2013 12 09", None),
        ];

        for (file_name, title, year) in names {
            let found = title_and_year(file_name);
            assert_eq!(
                (found.0.as_deref(), found.1),
                (Some(title), year),
                "{file_name}"
            );
        }
    }

    #[test]
    fn reads_no_title_from_a_name_that_is_only_release_details() {
        assert_eq!(title_and_year(""), (None, None));
    }

    #[test]
    fn strips_the_quality_and_release_details_around_a_title() {
        // Jellyfin's CleanString tests
        let names = [
            ("Super movie 480p.mp4", "Super movie"),
            ("Super movie Multi.mp4", "Super movie"),
            ("Super movie [480p].mp4", "Super movie"),
            ("480 Super movie [tmdbid=12345].mp4", "480 Super movie"),
            (
                "Crouching.Tiger.Hidden.Dragon.4K.UltraHD.HDR.BDrip-HDC.mkv",
                "Crouching Tiger Hidden Dragon",
            ),
            (
                "[HorribleSubs] Made in Abyss - 13 [720p].mkv",
                "Made in Abyss",
            ),
        ];

        for (file_name, title) in names {
            assert_eq!(
                clean_title(file_name).as_deref(),
                Some(title),
                "{file_name}"
            );
        }
    }

    #[test]
    fn reads_what_a_videos_whole_path_says_of_its_movie() {
        let paths = [
            // The file's own name gives everything
            (
                "/media/movies/Am\u{e9}lie (2001) {tmdb-194}.mkv",
                "Am\u{e9}lie",
                Some(2001),
                Some(194),
            ),
            // Its folder gives the year and the ID
            (
                "/media/movies/Am\u{e9}lie (2001) {tmdb-194}/Am\u{e9}lie.mkv",
                "Am\u{e9}lie",
                Some(2001),
                Some(194),
            ),
            // A file right in the Source's folder, whose name is the Movie's
            (
                "/media/Am\u{e9}lie (2001) {tmdb-194}/Am\u{e9}lie.mkv",
                "Am\u{e9}lie",
                Some(2001),
                Some(194),
            ),
        ];

        for (path, title, year, tmdb_id) in paths {
            assert_eq!(
                movie_identity(Path::new(path)),
                MovieIdentity {
                    tmdb_id: tmdb_id.map(TmdbId::new),
                    imdb_id: None,
                    title: Some(title.to_owned()),
                    year,
                },
                "{path}"
            );
        }
    }

    #[test]
    fn reads_what_a_path_says_of_its_sports_event_and_the_part_it_holds() {
        // Sportarr's names, and a release's, whose folder gives its year
        let paths = [
            (
                "/sports/WRC/Season 2024/WRC - S2024E04 - pt2 - WRC Croatia Rally - Saturday - \
                 sportarr-ev-369605.mkv",
                Some("ev-369605"),
                "WRC - S2024E04 - WRC Croatia Rally - Saturday",
                Some(2024),
                Some(2),
            ),
            (
                "/sports/UFC/UFC - s2025e002 - UFC 311 - 1080p - Sportarr-EV-028133.mkv",
                Some("ev-028133"),
                "UFC - s2025e002 - UFC 311",
                None,
                None,
            ),
            (
                "/sports/UFC 294 (2023)/UFC.294.Part.1.Prelims.1080p.WEB-DL.H264-GROUP.mp4",
                None,
                "UFC 294 Prelims",
                Some(2023),
                Some(1),
            ),
            (
                "/sports/UFC.328.Prelims.2026.1080p.WEB-DL.mp4",
                None,
                "UFC 328 Prelims",
                Some(2026),
                None,
            ),
            // A word that only starts with `part` gives no Part
            (
                "/sports/Partizan vs Crvena Zvezda 2024.mkv",
                None,
                "Partizan vs Crvena Zvezda",
                Some(2024),
                None,
            ),
        ];

        for (path, sportarr_id, title, year, part_number) in paths {
            assert_eq!(
                sports_event_identity(Path::new(path)),
                SportsEventIdentity {
                    sportarr_id: sportarr_id.map(SportarrId::new),
                    title: Some(title.to_owned()),
                    year,
                    part: part_number.map(|number| PartIdentity { number, name: None }),
                },
                "{path}"
            );
        }
    }

    #[test]
    fn reads_the_ids_a_path_names_in_brackets() {
        let paths = [
            (
                "The Matrix (1999) {tmdb-603}/The Matrix.mkv",
                Some(603),
                None,
            ),
            ("The Matrix [tmdbid-603].mkv", Some(603), None),
            ("The Matrix [tmdbid=603].mkv", Some(603), None),
            ("The Matrix [imdbid-tt0133093].mkv", None, Some("tt0133093")),
            ("The Matrix tt0133093.mkv", None, Some("tt0133093")),
            (
                "The Matrix {tmdb-603} [imdbid-tt0133093].mkv",
                Some(603),
                Some("tt0133093"),
            ),
            ("The Matrix (1999).mkv", None, None),
        ];

        for (path, tmdb_id, imdb_id) in paths {
            let ids = PathIds::read(path);
            assert_eq!(
                (ids.tmdb.map(|id| id.to_string()), ids.imdb.as_deref()),
                (tmdb_id.map(|id: u32| id.to_string()), imdb_id),
                "{path}"
            );
        }
    }

    /// Returns the season, the first and last episodes, and the title a video's name gives.
    fn episodes_in(file_name: &str) -> Option<(i32, i32, i32, Option<String>)> {
        EpisodeName::parse(file_name).map(|name| {
            (
                name.season_number,
                name.first_episode,
                name.last_episode,
                name.title,
            )
        })
    }

    #[test]
    fn reads_the_season_and_episode_a_file_name_gives() {
        // Jellyfin's EpisodePathParser tests, through Phoenix's port
        let names = [
            ("Foo-S01E01", Some("Foo"), 1, 1),
            ("Foo - S04E011", Some("Foo"), 4, 11),
            ("Foo s01x01", Some("Foo"), 1, 1),
            ("Foo (2019).S04E03", Some("Foo (2019)"), 4, 3),
            ("seriesname S01E02 blah.avi", Some("seriesname"), 1, 2),
            ("Running Man S2017E368.mkv", Some("Running Man"), 2017, 368),
            ("seriesname 01x02 blah.avi", Some("seriesname"), 1, 2),
            (
                "The Simpsons.S25E09.Steal this episode.mp4",
                Some("The Simpsons"),
                25,
                9,
            ),
            ("seriesname S01x02 blah.avi", Some("seriesname"), 1, 2),
            ("seriesname S01xE02 blah.avi", Some("seriesname"), 1, 2),
            (
                "The Wonder Years s04e07 Christmas Party NTSC PDTV.avi",
                Some("The Wonder Years"),
                4,
                7,
            ),
            (
                "The Sopranos Season 3 Episode 09 - The Telltale Moozadell.avi",
                Some("The Sopranos"),
                3,
                9,
            ),
            ("S01E01 - Baud (1).mkv", None, 1, 1),
        ];

        for (file_name, tv_show_title, season, episode) in names {
            let name = EpisodeName::parse(file_name).expect(file_name);
            assert_eq!(
                (
                    name.tv_show_title.as_deref(),
                    name.season_number,
                    name.first_episode
                ),
                (tv_show_title, season, episode),
                "{file_name}"
            );
        }
    }

    #[test]
    fn reads_no_episode_from_a_name_without_a_season() {
        for file_name in [
            "Home video (2024).mkv",
            "[HorribleSubs] Hunter X Hunter - 136[720p].mkv",
            "Show 2019-01-02.mkv",
            "Episode 16.mkv",
        ] {
            assert_eq!(EpisodeName::parse(file_name), None, "{file_name}");
        }
    }

    #[test]
    fn reads_the_last_episode_of_a_range() {
        // Jellyfin's MultiEpisodeTests, through Phoenix's port
        let names = [
            ("4x01 – 20 Hours in America (1).mkv", 1),
            ("01x02 blah.avi", 2),
            ("S01E02 blah.avi", 2),
            ("02x03 - 04 Ep Name.mp4", 3),
            ("My show name 02x03 - 04 Ep Name.mp4", 3),
            ("Elementary - 02x03 - 02x04 - 02x15 - Ep Name.mp4", 15),
            ("02x03-04-15 - Ep Name.mp4", 15),
            ("Elementary - 02x03-E15 - Ep Name.mp4", 15),
            ("Elementary - 02x03 - x04 - x15 - Ep Name.mp4", 15),
            ("Elementary - 02x03x04x15 - Ep Name.mp4", 15),
            ("Elementary - S01E23-E24-E26 - The Woman.mp4", 26),
            ("S2009E23-E24-E26 - The Woman.mp4", 26),
            ("series-s09e14-1080p.mkv", 14),
            ("series-s09e14-720p.mkv", 14),
            ("MOONLIGHTING_s01e01-e04.mkv", 4),
            ("S01E01 The 6-10 to Lubbock [WEBRip-1080p][AV1 Opus].mkv", 1),
            ("S05E23 11-59 [HDTV-1080p][x265 AC3].mkv", 23),
            ("S01E01 1-23-45 [Bluray-1080p][AV1 Opus].mkv", 1),
            (
                "Star Trek Enterprise (2001) - S03E21 - E2 (1080p BluRay x265).mkv",
                21,
            ),
            ("Show - S01E23-24-1080p.mkv", 24),
        ];

        for (file_name, last_episode) in names {
            let name = EpisodeName::parse(file_name).expect(file_name);
            assert_eq!(name.last_episode, last_episode, "{file_name}");
        }
    }

    #[test]
    fn reads_each_of_sonarrs_multi_episode_styles() {
        // Sonarr's FileNameBuilder, with each style of S01E01, S01E02 and S01E03
        for file_name in [
            "Show - S01E01-02-03 - Title.mkv",
            "Show - S01E01 - S01E02 - S01E03 - Title.mkv",
            "Show.S01E01.S01E02.S01E03.Title.mkv",
            "Show - S01E01E02E03 - Title.mkv",
            "Show - S01E01-E02-E03 - Title.mkv",
            "Show - S01E01-03 - Title.mkv",
            "Show - S01E01-E03 - Title.mkv",
        ] {
            assert_eq!(
                episodes_in(file_name),
                Some((1, 1, 3, Some("Title".to_owned()))),
                "{file_name}"
            );
        }
    }

    #[test]
    fn reads_the_title_after_the_episode_numbers() {
        let names = [
            (
                "The Office (US) - S04E02 - Fun Run (2).mkv",
                Some("Fun Run (2)"),
            ),
            (
                "The Office (US) - S04E02 - Fun Run (2) Bluray-1080p.mkv",
                Some("Fun Run (2)"),
            ),
            (
                "Friends (1994) - S01E02 - The One with the Sonogram at the End [WEBDL-1080p][EAC3 5.1][h265]-FTMVHD.mkv",
                Some("The One with the Sonogram at the End"),
            ),
            (
                "The.Office.US.S04E02.Fun.Run.Part.2.720p.HDTV.x264-GRP.mkv",
                Some("Fun Run Part 2"),
            ),
            ("Elementary - 02x03 - Ep Name.mp4", Some("Ep Name")),
            (
                "Star Trek Enterprise (2001) - S03E21 - E2 (1080p BluRay x265).mkv",
                Some("E2"),
            ),
            ("The Office (US) - S04E02.mkv", None),
        ];

        for (file_name, title) in names {
            let name = EpisodeName::parse(file_name).expect(file_name);
            assert_eq!(name.title.as_deref(), title, "{file_name}");
        }
    }

    #[test]
    fn gives_each_episode_of_a_file_its_title() {
        let titles = |file_name: &str| -> Vec<(i32, Option<String>)> {
            EpisodeName::parse(file_name)
                .unwrap()
                .into_episodes()
                .into_iter()
                .map(|episode| (episode.episode_number, episode.title))
                .collect()
        };

        assert_eq!(
            titles("S01E04-E05 - Make It Pay + FidoNet.mkv"),
            [
                (4, Some("Make It Pay".to_owned())),
                (5, Some("FidoNet".to_owned()))
            ]
        );
        // The halves of one story, which Sonarr names by their shared title
        assert_eq!(
            titles("S01E01-E02 - Baud.mkv"),
            [
                (1, Some("Baud (1)".to_owned())),
                (2, Some("Baud (2)".to_owned()))
            ]
        );
        assert_eq!(titles("S01E01-E02.mkv"), [(1, None), (2, None)]);
    }

    #[test]
    fn reads_what_a_videos_path_says_of_its_tv_show() {
        let folder = Path::new("/media/tv");
        let paths = [
            // A season folder in the TV Show's folder, which names its year and ID
            (
                "/media/tv/Bonanza (1959) {tvdb-73378}/Season 01/Bonanza - S01E26 - The Avenger.mkv",
                Some("Bonanza"),
                Some(1959),
                Some(73_378),
            ),
            // The TV Show's folder alone
            (
                "/media/tv/BBS - The Documentary (2005)/S01E03 - SysOps and Users.mkv",
                Some("BBS - The Documentary"),
                Some(2005),
                None,
            ),
            // A folder without a year, whose IDs aren't part of the title
            (
                "/media/tv/Bonanza {tvdb-73378}/S01/Bonanza - S01E26.mkv",
                Some("Bonanza"),
                None,
                Some(73_378),
            ),
            // No TV Show folder: the name gives the TV Show
            (
                "/media/tv/Season 1/Bonanza - S01E26.mkv",
                Some("Bonanza"),
                None,
                None,
            ),
            (
                "/media/tv/Bonanza - S01E26.mkv",
                Some("Bonanza"),
                None,
                None,
            ),
        ];

        for (path, title, year, tvdb_id) in paths {
            let identity = tv_show_episodes_identity(folder, Path::new(path));
            assert_eq!(
                identity.tv_show,
                TvShowIdentity {
                    tmdb_id: None,
                    tvdb_id,
                    imdb_id: None,
                    title: title.map(str::to_owned),
                    year,
                },
                "{path}"
            );
            assert_eq!(identity.episodes.len(), 1, "{path}");
        }
    }

    #[test]
    fn tells_a_season_folder_from_a_tv_shows() {
        for name in [
            "Season 1",
            "season 02",
            "Series 3",
            "S01",
            "S1",
            "01",
            "Specials",
        ] {
            assert!(is_season_folder(name), "{name}");
        }
        for name in ["Bonanza (1959)", "S01E01", "Seasons of Love"] {
            assert!(!is_season_folder(name), "{name}");
        }
    }

    #[test]
    fn reads_a_tvdb_id_in_brackets() {
        let ids = PathIds::read("/tv/Bonanza (1959) {tvdb-73378}/Season 01/Bonanza - S01E26.mkv");

        assert_eq!(ids.tvdb, Some(73_378));
        assert_eq!(PathIds::read("Bonanza [tvdbid=73378]").tvdb, Some(73_378));
    }

    #[test]
    fn brings_in_videos_but_not_other_files() {
        assert!(is_video("The Matrix.mkv"));
        assert!(is_video("The Matrix.MP4"));
        assert!(!is_video("The Matrix.nfo"));
        assert!(!is_video("The Matrix.en.srt"));
        assert!(!is_video("The Matrix"));
    }

    #[test]
    fn skips_the_samples_and_extras_that_sit_next_to_a_movie() {
        assert!(is_ignored_file("sample.mkv"));
        assert!(is_ignored_file("The Matrix-trailer.mkv"));
        assert!(is_ignored_file("The Matrix.sample.mkv"));
        assert!(is_ignored_file("thumbs.db"));
        assert!(!is_ignored_file("The Matrix (1999).mkv"));
    }

    #[test]
    fn brings_in_ebooks_but_not_other_files() {
        assert!(is_ebook("Dune.epub"));
        assert!(is_ebook("Dune.PDF"));
        assert!(is_ebook("Dune.azw3"));
        assert!(!is_ebook("Dune.cbz"));
        assert!(!is_ebook("cover.jpg"));
        assert!(!is_ebook("metadata.opf"));
    }

    #[test]
    fn reads_what_an_ebooks_path_says_of_its_book() {
        let folder = Path::new("/books");
        let paths = [
            // Readarr's and Bookshelf's layout
            (
                "/books/Frank Herbert/Dune/Frank Herbert - Dune.epub",
                Some("Dune"),
                Some("Frank Herbert"),
            ),
            // Calibre's, with its ID in brackets
            (
                "/books/Frank Herbert/Dune (42)/Dune - Frank Herbert.epub",
                Some("Dune"),
                Some("Frank Herbert"),
            ),
            // A series' number, and a series in brackets
            (
                "/books/Brandon Sanderson/Mistborn/01 - The Final Empire [Mistborn #1].epub",
                Some("The Final Empire"),
                Some("Brandon Sanderson"),
            ),
            // A title cut in parts, and underscores for spaces
            (
                "/books/Brandon_Sanderson/Brandon_Sanderson_-_Mistborn_-_The_Final_Empire.epub",
                Some("Mistborn - The Final Empire"),
                Some("Brandon Sanderson"),
            ),
            // A file right in the Source's folder, whose name has its author
            (
                "/books/Frank Herbert - Dune.pdf",
                Some("Frank Herbert - Dune"),
                None,
            ),
            // A name that's only its author
            (
                "/books/Frank Herbert/Frank Herbert.epub",
                None,
                Some("Frank Herbert"),
            ),
            // A title that's a number, alone or after a series' number
            (
                "/books/George Orwell/1984.epub",
                Some("1984"),
                Some("George Orwell"),
            ),
            (
                "/books/George Orwell/01 - 1984.epub",
                Some("1984"),
                Some("George Orwell"),
            ),
        ];

        for (path, title, author) in paths {
            assert_eq!(
                book_identity(folder, Path::new(path)),
                BookIdentity {
                    title: title.map(str::to_owned),
                    author: author.map(str::to_owned),
                },
                "{path}"
            );
        }
    }

    #[test]
    fn skips_the_folders_of_extras_and_of_other_apps() {
        assert!(is_ignored_folder("Extras"));
        assert!(is_ignored_folder("subs"));
        assert!(is_ignored_folder("behind the scenes"));
        assert!(!is_ignored_folder("The Matrix (1999)"));
        assert!(is_hidden_or_trickplay(".hidden"));
        assert!(is_hidden_or_trickplay("The Matrix.trickplay"));
        assert!(!is_hidden_or_trickplay("The Matrix (1999)"));
    }
}
