//! The Markers of the Library's videos: the Intro, the Recap and the Credits of Movies and TV Show
//! Episodes, which a job finds ahead of playing.
//!
//! They come from the names of a video's chapters, which `chapters` reads, else from the audio that
//! the TV Show Episodes of a season share, which `audio` compares. When in doubt, a video gets none:
//! Credits that come too early would cut its last scene.
//!
//! The database keeps what was searched, for which version of each file. A new video, a changed file
//! and a match to another season are then the same case: a search that isn't there, or that wasn't
//! compared with its season. A search that couldn't read its video only counts for a day, then the
//! video is read again: until that works, what was found stays. The data folder keeps the audio's
//! fingerprints, so that a new Episode is compared with its season without reading the other files
//! again.

mod audio;
mod chapters;
mod fingerprints;
mod programs;
mod store;

use std::{collections::HashMap, io, ops::ControlFlow, path::Path, time::Duration};

use anyhow::Context;
use serde::Serialize;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::Level;
use utoipa::ToSchema;

pub(super) use self::store::read_markers;
use self::{
    audio::{Episode, Fingerprints},
    fingerprints::FingerprintFolder,
    programs::ReadError,
    store::{LibraryVideo, Season},
};
use crate::{
    db::Pool,
    domain::library::media_files::{self, SavedVideo, VideoVersion},
};

/// How long a run goes on starting videos. With the 22 minutes that the last one can take, it stays
/// under the hour a job gets
const RUN_DURATION: Duration = Duration::from_mins(25);

/// How long before the end of a video its Credits can end: what follows them for longer is a scene
/// that nobody should miss
const LONGEST_AFTER_CREDITS: Duration = Duration::from_mins(1);

/// A part of a Media File's video that the Player acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    pub kind: MarkerKind,
    /// From the beginning of the video, as `end`
    pub start: Duration,
    /// The first moment after it
    pub end: Duration,
}

/// The kind of a Marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, sqlx::Type, ToSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "marker_kind", rename_all = "snake_case")]
pub enum MarkerKind {
    Intro,
    Recap,
    Credits,
}

/// Where a Marker comes from. A chapter's wins over one from the audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(type_name = "marker_source", rename_all = "snake_case")]
enum MarkerSource {
    Chapter,
    Audio,
}

impl Marker {
    /// Returns the Marker, cut at the end of its video of this duration, or None when it's in a place
    /// where no Marker of its kind can be: whatever it comes from, it's then wrong.
    fn in_plausible_place(
        kind: MarkerKind,
        start: Duration,
        end: Duration,
        duration: Duration,
    ) -> Option<Self> {
        let end = end.min(duration);
        let is_plausible = match kind {
            MarkerKind::Credits => start >= duration / 2 && end + LONGEST_AFTER_CREDITS >= duration,
            MarkerKind::Intro | MarkerKind::Recap => end <= duration / 2,
        };
        (is_plausible && start < end).then_some(Self { kind, start, end })
    }
}

/// The search for the Markers of the Library's videos, with the fingerprints it keeps in the data
/// folder.
#[derive(Clone, Debug)]
pub struct MarkerSearch {
    fingerprints: FingerprintFolder,
    shutdown: CancellationToken,
}

/// What a run did so far, which it logs once it ends.
struct Run {
    started_at: Instant,
    searched_count: usize,
    found_counts: HashMap<(MarkerSource, MarkerKind), usize>,
    /// The errors of the files that didn't open
    not_opened: Vec<io::Error>,
}

/// The Movies' videos or a season's, in the season's order.
struct VideoGroup {
    /// None for Movies, which share no audio
    season: Option<Season>,
    videos: Vec<LibraryVideo>,
}

/// What a video says of its Markers.
struct VideoFindings {
    chapter_markers: Vec<Marker>,
    /// None for a Movie, and for an Episode without audio, or whose audio can't be read
    fingerprints: Option<Fingerprints>,
    /// Whether its chapters or its audio can't be read
    is_unreadable: bool,
}

/// How the reading of a video went.
enum VideoReading {
    Read(VideoFindings),
    /// The file doesn't open: the next run tries it again
    NotOpened(io::Error),
}

/// What became of the fingerprints of an Episode that the data folder lost.
enum Regenerated {
    Made(Fingerprints),
    /// Its file opens, but has no audio that can be read anymore
    Unavailable,
    /// Its file changed, is gone or doesn't open: the season waits for the next run
    NotNow,
    /// The server is stopping
    Stopped,
}

impl MarkerSearch {
    /// The search that keeps its fingerprints in this data folder, which it doesn't touch until
    /// `find_missing` runs. Its runs end when `shutdown` is cancelled.
    pub fn in_data_folder(data_folder: &Path, shutdown: CancellationToken) -> Self {
        Self {
            fingerprints: FingerprintFolder::in_data_folder(data_folder),
            shutdown,
        }
    }

    /// Finds the Markers of the videos not searched yet, that changed since, or that couldn't be read
    /// over a day ago, and compares again the seasons they're in. It starts with the Movie or the
    /// season that was last added to.
    ///
    /// It stops starting videos after 25 minutes, and leaves the rest to the next run. Two runs
    /// can't share a data folder at once.
    pub async fn find_missing(&self, db: &Pool) -> anyhow::Result<()> {
        let kept_ids = store::list_ids_with_fingerprints(db).await?;
        self.fingerprints.delete_all_but(kept_ids).await?;

        let mut run = Run::start();
        let groups = group_videos(store::list_videos(db).await?);
        for group in groups.into_iter().filter(VideoGroup::is_due) {
            if self.has_to_stop(&run) {
                break;
            }
            if self.search_group(db, group, &mut run).await?.is_break() {
                break;
            }
        }
        run.log();
        Ok(())
    }

    /// Searches the group's videos that need it, then compares its season. Breaks when the run has to
    /// stop.
    async fn search_group(
        &self,
        db: &Pool,
        group: VideoGroup,
        run: &mut Run,
    ) -> anyhow::Result<ControlFlow<()>> {
        for listed in group.videos.iter().filter(|video| video.search.is_none()) {
            if self.has_to_stop(run) {
                return Ok(ControlFlow::Break(()));
            }
            // Read again, as an import can change or remove it during a run
            let Some(video) = media_files::get_video(db, listed.version.media_file_id).await?
            else {
                continue;
            };
            let search = self.search_video(db, &video, group.season.is_some(), run);
            if search.await?.is_break() {
                return Ok(ControlFlow::Break(()));
            }
        }

        match group.season {
            Some(season) => self.compare_season(db, season, run).await,
            None => Ok(ControlFlow::Continue(())),
        }
    }

    /// Reads the video, and saves its search with the Markers of its chapters. A file that doesn't open
    /// is left for the next run, and one that still can't be read keeps its last search for another
    /// day. Breaks when the server stops, without saving anything.
    #[tracing::instrument(
        name = "playback.markers.search",
        skip_all,
        fields(media_file.id = %video.version.media_file_id),
    )]
    async fn search_video(
        &self,
        db: &Pool,
        video: &SavedVideo,
        is_episode: bool,
        run: &mut Run,
    ) -> anyhow::Result<ControlFlow<()>> {
        // Dropping the reading kills its ffprobe or its ffmpeg
        let reading = self
            .shutdown
            .run_until_cancelled(read_video(video, is_episode));
        let Some(reading) = reading.await else {
            return Ok(ControlFlow::Break(()));
        };
        let findings = match reading? {
            VideoReading::Read(findings) => findings,
            VideoReading::NotOpened(error) => {
                run.not_opened.push(error);
                return Ok(ControlFlow::Continue(()));
            }
        };

        // An earlier search of the same file may have found more than this partial reading
        if findings.is_unreadable && store::postpone_retry(db, &video.version).await? {
            return Ok(ControlFlow::Continue(()));
        }

        // Before the search is saved, so that a current one never comes with an older file's
        let id = video.version.media_file_id;
        if let Some(fingerprints) = &findings.fingerprints {
            self.fingerprints.write(id, fingerprints).await?;
        }
        if store::save_search(db, &video.version, &findings).await? {
            if findings.fingerprints.is_none() {
                self.fingerprints.delete(id).await?;
            }
            run.searched_count += 1;
            run.count_found(MarkerSource::Chapter, &findings.chapter_markers);
        }
        Ok(ControlFlow::Continue(()))
    }

    /// Compares the audio of the season's searched Episodes, unless it was done since their searches,
    /// and saves the Markers they share. Breaks when the run has to stop, without saving anything.
    async fn compare_season(
        &self,
        db: &Pool,
        season: Season,
        run: &mut Run,
    ) -> anyhow::Result<ControlFlow<()>> {
        if self.shutdown.is_cancelled() {
            return Ok(ControlFlow::Break(()));
        }
        // Listed only now, with the searches this run just saved
        let searched_episodes = store::list_season_episodes(db, season).await?;
        if !searched_episodes.iter().any(|it| it.needs_comparison) {
            return Ok(ControlFlow::Continue(()));
        }

        let mut versions = Vec::with_capacity(searched_episodes.len());
        let mut episodes = Vec::with_capacity(searched_episodes.len());
        for searched in searched_episodes {
            if self.shutdown.is_cancelled() {
                return Ok(ControlFlow::Break(()));
            }
            let version = searched.version;
            let mut fingerprints = None;
            if searched.has_fingerprints {
                fingerprints = self.fingerprints.read(version.media_file_id).await?;
                if fingerprints.is_none() {
                    if self.has_to_stop(run) {
                        return Ok(ControlFlow::Break(()));
                    }
                    fingerprints = match self.regenerate_fingerprints(db, &version, run).await? {
                        Regenerated::Made(fingerprints) => Some(fingerprints),
                        Regenerated::Unavailable => None,
                        Regenerated::NotNow => return Ok(ControlFlow::Continue(())),
                        Regenerated::Stopped => return Ok(ControlFlow::Break(())),
                    };
                }
            }

            versions.push(version);
            episodes.push(Episode {
                duration: searched.duration,
                media_ids: searched.media_ids,
                chapter_kinds: searched.chapter_kinds,
                fingerprints,
            });
        }
        if self.shutdown.is_cancelled() {
            return Ok(ControlFlow::Break(()));
        }

        // Minutes of computing for a long season, which would hold up the async runtime
        let shutdown = self.shutdown.clone();
        let shared = tokio::task::spawn_blocking(move || {
            audio::find_shared_markers(&episodes, || shutdown.is_cancelled())
        });
        let Some(shared) = shared.await.context("comparing a season panicked")? else {
            return Ok(ControlFlow::Break(()));
        };
        if self.shutdown.is_cancelled() {
            return Ok(ControlFlow::Break(()));
        }

        for (version, markers) in versions.iter().zip(shared) {
            if store::save_comparison(db, version, season, &markers).await? {
                run.count_found(MarkerSource::Audio, &markers);
            }
        }
        Ok(ControlFlow::Continue(()))
    }

    /// Makes the fingerprints of an Episode again, which the data folder should have for this version of
    /// its file.
    async fn regenerate_fingerprints(
        &self,
        db: &Pool,
        version: &VideoVersion,
        run: &mut Run,
    ) -> anyhow::Result<Regenerated> {
        let id = version.media_file_id;
        let video = media_files::get_video(db, id).await?;
        let Some(video) = video.filter(|video| video.version == *version) else {
            return Ok(Regenerated::NotNow);
        };

        let reading = self
            .shutdown
            .run_until_cancelled(Fingerprints::read(&video))
            .await;
        match reading {
            None => return Ok(Regenerated::Stopped),
            Some(Ok(Some(fingerprints))) => {
                self.fingerprints.write(id, &fingerprints).await?;
                return Ok(Regenerated::Made(fingerprints));
            }
            Some(Ok(None)) => {}
            Some(Err(ReadError::Unreadable(reason))) => log_unreadable(version, &reason),
            Some(Err(ReadError::NotOpened(error))) => {
                run.not_opened.push(error);
                return Ok(Regenerated::NotNow);
            }
            Some(Err(ReadError::Internal(error))) => return Err(error),
        }

        store::forget_fingerprints(db, version).await?;
        self.fingerprints.delete(id).await?;
        Ok(Regenerated::Unavailable)
    }

    /// Returns whether the run can't start another video: it took its 25 minutes, or the server stops.
    fn has_to_stop(&self, run: &Run) -> bool {
        self.shutdown.is_cancelled() || run.started_at.elapsed() >= RUN_DURATION
    }
}

impl VideoGroup {
    /// Returns whether a video of the group has no current search, or has one that wasn't compared with
    /// its season.
    fn is_due(&self) -> bool {
        self.videos.iter().any(|video| match &video.search {
            None => true,
            Some(search) => self.season.is_some() && search.compared_season != self.season,
        })
    }
}

impl Run {
    fn start() -> Self {
        Self {
            started_at: Instant::now(),
            searched_count: 0,
            found_counts: HashMap::new(),
            not_opened: Vec::new(),
        }
    }

    fn count_found(&mut self, source: MarkerSource, markers: &[Marker]) {
        for marker in markers {
            *self.found_counts.entry((source, marker.kind)).or_default() += 1;
        }
    }

    fn log(&self) {
        // One log for them all: an offline NAS would otherwise fill the logs every 5 minutes
        if let Some(error) = self.not_opened.first() {
            tracing::event!(
                name: "playback.markers.files_not_opened",
                Level::WARN,
                playback.markers.video_count = self.not_opened.len(),
                exception.message = %error,
                "couldn't open videos to find their Markers, which the next run tries again",
            );
        }

        if self.searched_count > 0 || !self.found_counts.is_empty() {
            let found = |source, kind| self.found_counts.get(&(source, kind)).copied();
            tracing::event!(
                name: "playback.markers.found",
                Level::INFO,
                playback.markers.video_count = self.searched_count,
                playback.markers.chapter.intro_count =
                    found(MarkerSource::Chapter, MarkerKind::Intro).unwrap_or(0),
                playback.markers.chapter.recap_count =
                    found(MarkerSource::Chapter, MarkerKind::Recap).unwrap_or(0),
                playback.markers.chapter.credits_count =
                    found(MarkerSource::Chapter, MarkerKind::Credits).unwrap_or(0),
                playback.markers.audio.intro_count =
                    found(MarkerSource::Audio, MarkerKind::Intro).unwrap_or(0),
                playback.markers.audio.credits_count =
                    found(MarkerSource::Audio, MarkerKind::Credits).unwrap_or(0),
                "searched videos for their Markers, and compared their seasons",
            );
        }
    }
}

/// Returns the videos by season, with the Movies' one by one, the group of the newest Media File
/// first. The videos of a season keep their order.
fn group_videos(videos: Vec<LibraryVideo>) -> Vec<VideoGroup> {
    let mut groups = Vec::new();
    let mut seasons: HashMap<Season, Vec<LibraryVideo>> = HashMap::new();
    for video in videos {
        match video.season {
            Some(season) => seasons.entry(season).or_default().push(video),
            None => groups.push(VideoGroup {
                season: None,
                videos: vec![video],
            }),
        }
    }
    groups.extend(seasons.into_iter().map(|(season, videos)| VideoGroup {
        season: Some(season),
        videos,
    }));

    let newest_id = |group: &VideoGroup| {
        let ids = group.videos.iter().map(|video| video.version.media_file_id);
        ids.max()
    };
    groups.sort_by_key(|group| std::cmp::Reverse(newest_id(group)));
    groups
}

/// Reads what the video says of its Markers: its chapters, and an Episode's audio. The two fail apart:
/// one that can't be read is logged and left out. It only fails when the programs that read the file
/// don't run.
async fn read_video(video: &SavedVideo, is_episode: bool) -> anyhow::Result<VideoReading> {
    let mut is_unreadable = false;
    let chapter_markers = match chapters::read_markers(video).await {
        Ok(chapter_markers) => chapter_markers,
        Err(ReadError::Unreadable(reason)) => {
            log_unreadable(&video.version, &reason);
            is_unreadable = true;
            Vec::new()
        }
        Err(ReadError::NotOpened(error)) => return Ok(VideoReading::NotOpened(error)),
        Err(ReadError::Internal(error)) => return Err(error),
    };
    if !is_episode {
        return Ok(VideoReading::Read(VideoFindings {
            chapter_markers,
            fingerprints: None,
            is_unreadable,
        }));
    }

    let fingerprints = match Fingerprints::read(video).await {
        Ok(fingerprints) => fingerprints,
        Err(ReadError::Unreadable(reason)) => {
            log_unreadable(&video.version, &reason);
            is_unreadable = true;
            None
        }
        Err(ReadError::NotOpened(error)) => return Ok(VideoReading::NotOpened(error)),
        Err(ReadError::Internal(error)) => return Err(error),
    };
    Ok(VideoReading::Read(VideoFindings {
        chapter_markers,
        fingerprints,
        is_unreadable,
    }))
}

fn log_unreadable(version: &VideoVersion, reason: &str) {
    tracing::event!(
        name: "playback.markers.failed",
        Level::WARN,
        media_file.id = %version.media_file_id,
        exception.message = %reason,
        "couldn't read a video to find its Markers, which waits a day",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    /// Returns whether a Marker is kept there, in a video of 1000 seconds.
    fn is_kept(kind: MarkerKind, start: u64, end: u64) -> bool {
        Marker::in_plausible_place(kind, seconds(start), seconds(end), seconds(1000)).is_some()
    }

    #[test]
    fn keeps_credits_in_the_second_half_that_end_in_the_last_minute() {
        assert!(is_kept(MarkerKind::Credits, 500, 1000));
        assert!(is_kept(MarkerKind::Credits, 900, 940));
        assert!(!is_kept(MarkerKind::Credits, 499, 1000));
        assert!(!is_kept(MarkerKind::Credits, 900, 939));
    }

    #[test]
    fn keeps_an_intro_and_a_recap_that_end_in_the_first_half() {
        for kind in [MarkerKind::Intro, MarkerKind::Recap] {
            assert!(is_kept(kind, 0, 500), "{kind:?}");
            assert!(!is_kept(kind, 0, 501), "{kind:?}");
        }
    }

    #[test]
    fn cuts_a_marker_at_the_end_of_its_video() {
        let past_the_end = Marker::in_plausible_place(
            MarkerKind::Credits,
            seconds(900),
            seconds(1010),
            seconds(1000),
        );

        assert_eq!(past_the_end.unwrap().end, seconds(1000));
        assert!(!is_kept(MarkerKind::Credits, 1000, 1010), "nothing is left");
    }
}
