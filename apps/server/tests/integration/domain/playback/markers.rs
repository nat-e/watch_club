//! The Markers of the Library's videos: the job finds them in real videos that an import brought in,
//! and `get_playback` gives them. Every video lasts 2 minutes, so the Intro and the Credits are looked
//! for in its first and last 30 seconds.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde_json::json;
use sqlx::PgPool;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use watch_club::{
    AppContext,
    db::Pool,
    domain::{
        accounts::{jobs::DeleteExpiredSessions, users::CurrentUser},
        contents::{ContentId, ContentType, MediaId, MediaType},
        library::media_files::{self, ImportScope, MediaFileId},
        playback::{
            self, MarkerKind, MarkerSearch, MediaFileToOpen, StartFrom, Thumbnails,
            jobs::{FindMarkers, MakeThumbnails},
        },
        sources::{self, SourceId, media_imports},
    },
    jobs::{self, JobId, JobState},
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;

use crate::support::{
    self, FakeTmdb,
    videos::{self, Score},
};

/// The melodies of the season's Intro and Credits
const INTRO: u32 = 900;
const CREDITS: u32 = 901;

/// The index of a stream that no video has
const NO_STREAM: i32 = 9;

/// An Instance with a TV Show, and a folder of videos that the tests match to its Episodes.
struct Instance {
    context: AppContext,
    user: CurrentUser,
    source_id: SourceId,
    videos: TempDir,
    data: TempDir,
    /// Stops the server's runs, as a shutdown does
    shutdown: CancellationToken,
    tv_show: ContentId,
    /// Finds nothing, so every file is Unmatched until a test matches it
    _tmdb: FakeTmdb,
}

impl Instance {
    async fn start(db: &Pool) -> Self {
        let tmdb = FakeTmdb::start().await;
        tmdb.answer(
            "/search/tv",
            json!({"page": 1, "results": [], "total_pages": 1, "total_results": 0}),
        )
        .await;
        let (videos, data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let shutdown = CancellationToken::new();
        let context = AppContext {
            marker_search: MarkerSearch::in_data_folder(data.path(), shutdown.clone()),
            thumbnails: Thumbnails::in_data_folder(data.path(), shutdown.clone()),
            ..support::app_context_with(db, tmdb.metadata_providers()).await
        };

        let folder = AbsoluteFolder::parse(videos.path().to_str().unwrap())
            .await
            .unwrap();
        let source = sources::filesystem::create(&context, MediaType::TvShowEpisode, folder)
            .await
            .unwrap();
        let tv_show =
            support::create_content(db, ContentType::TvShow, "9000201", "Example Show", None).await;
        Self {
            user: support::create_user(db, "ada").await,
            context,
            source_id: source.id(),
            videos,
            data,
            shutdown,
            tv_show,
            _tmdb: tmdb,
        }
    }

    fn db(&self) -> &Pool {
        &self.context.db
    }

    fn path(&self, name: &str) -> PathBuf {
        self.videos.path().join(format!("{name}.mkv"))
    }

    /// Writes the video, in place of the one with this name if any, and imports it. Returns its Media
    /// File, which holds nothing yet when it's new.
    async fn import(&self, name: &str, score: &Score<'_>) -> MediaFileId {
        videos::write_scored(&self.path(name), score);
        self.import_scope(ImportScope::NewAndChanged).await;
        sqlx::query_scalar!(
            r#"SELECT id AS "id: MediaFileId" FROM media_files WHERE path = $1"#,
            format!("{name}.mkv"),
        )
        .fetch_one(self.db())
        .await
        .unwrap()
    }

    async fn import_scope(&self, scope: ImportScope) {
        media_imports::run(&self.context, self.source_id, scope)
            .await
            .unwrap();
    }

    /// Adds the Episode to the TV Show.
    async fn add_episode(&self, season: i32, number: i32) -> MediaId {
        support::add_episodes(self.db(), self.tv_show, &[(season, number, "Episode")]).await[0]
    }

    /// Imports a video that plays the score as this Episode of season 1, and returns its Media File.
    async fn import_episode(&self, number: i32, score: &Score<'_>) -> MediaFileId {
        let media_file_id = self.import(&format!("Episode {number}"), score).await;
        let episode = self.add_episode(1, number).await;
        support::hold_part(self.db(), media_file_id, episode, 1).await;
        media_file_id
    }

    /// Imports a video of Episode `number` of season 1, which plays its `melodies`.
    async fn import_plain_episode(&self, number: u32) -> MediaFileId {
        let number_in_season = i32::try_from(number).unwrap();
        self.import_episode(number_in_season, &playing(&melodies(number)))
            .await
    }

    /// Runs the job that finds the Markers, which has to complete.
    async fn find_markers(&self) {
        let id = jobs::enqueue(self.db(), FindMarkers {})
            .await
            .unwrap()
            .unwrap();
        jobs::run_due_jobs_until_idle(&self.context).await.unwrap();
        assert_eq!(self.job_state(id).await, JobState::Completed);
    }

    async fn job_state(&self, id: JobId) -> JobState {
        sqlx::query_scalar!("SELECT state FROM jobs WHERE id = $1", id as JobId)
            .fetch_one(self.db())
            .await
            .unwrap()
    }

    /// Returns the Markers the Player gets, each with its start and end, to the nearest second.
    async fn markers(&self, id: MediaFileId) -> Vec<(MarkerKind, u64, u64)> {
        let seconds = |time: Duration| (time + Duration::from_millis(500)).as_secs();
        playback::get_playback(
            self.db(),
            &self.user,
            MediaFileToOpen {
                media_file_id: id,
                start_from: StartFrom::Beginning,
                last_playing: None,
                is_for_chromecast: false,
            },
        )
        .await
        .unwrap()
        .markers
        .into_iter()
        .map(|marker| (marker.kind, seconds(marker.start), seconds(marker.end)))
        .collect()
    }

    /// Returns whether the Player gets an Intro at about these seconds: a point of a fingerprint covers
    /// 2.5 seconds of audio.
    async fn has_intro_at(&self, id: MediaFileId, start: u64, end: u64) -> bool {
        self.markers(id).await.iter().any(|marker| {
            marker.0 == MarkerKind::Intro
                && marker.1.abs_diff(start) <= 3
                && marker.2.abs_diff(end) <= 3
        })
    }

    async fn has_intro(&self, id: MediaFileId) -> bool {
        let markers = self.markers(id).await;
        markers.iter().any(|(kind, ..)| *kind == MarkerKind::Intro)
    }

    /// Returns each saved search, with the season it was compared in and the transaction that last
    /// wrote it: the same as before when a run did nothing.
    async fn searches(&self) -> BTreeMap<MediaFileId, (bool, Option<i32>, String)> {
        sqlx::query!(
            r#"
            SELECT media_file_id, has_fingerprints, compared_season,
                xmin::text AS "written_by!"
            FROM marker_searches
            "#
        )
        .fetch_all(self.db())
        .await
        .unwrap()
        .into_iter()
        .map(|row| {
            let search = (row.has_fingerprints, row.compared_season, row.written_by);
            (row.media_file_id, search)
        })
        .collect()
    }

    /// Makes every search that couldn't read its video that many hours older.
    async fn age_unreadable_searches(&self, hours: i32) {
        sqlx::query!(
            r#"
            UPDATE marker_searches SET unreadable_at = unreadable_at - make_interval(hours => $1)
            WHERE unreadable_at IS NOT NULL
            "#,
            hours,
        )
        .execute(self.db())
        .await
        .unwrap();
    }

    /// Has the audio of the video read from this stream of its file: ffmpeg fails when there's none.
    async fn set_audio_stream(&self, id: MediaFileId, stream_index: i32) {
        sqlx::query!(
            "UPDATE audio_tracks SET stream_index = $2 WHERE media_file_id = $1",
            id as MediaFileId,
            stream_index,
        )
        .execute(self.db())
        .await
        .unwrap();
    }

    /// Returns the folder that holds a folder per video.
    fn fingerprints(&self) -> PathBuf {
        self.data.path().join("fingerprints")
    }

    /// Returns when the Media File's fingerprints were written, or None without any.
    fn fingerprints_written_at(&self, id: MediaFileId) -> Option<SystemTime> {
        let file = self.fingerprints().join(id.to_string()).join("end");
        Some(fs::metadata(file).ok()?.modified().unwrap())
    }

    /// Runs the job while the video is a pipe that says nothing, and does this once a program reads
    /// it. The job has to complete within the 8 seconds that a shutdown leaves it.
    async fn find_markers_while_reading(&self, video: &Path, act: impl AsyncFnOnce()) {
        let path = video.to_str().unwrap();
        let run = async {
            tokio::join!(self.find_markers(), async {
                wait_until(async || videos::is_in_a_running_command(path)).await;
                act().await;
                let acted_at = tokio::time::Instant::now();
                wait_until(async || !videos::is_in_a_running_command(path)).await;
                assert!(acted_at.elapsed() < Duration::from_secs(8));
            })
        };
        tokio::time::timeout(Duration::from_secs(60), run)
            .await
            .expect("the run ends");
    }
}

/// Waits until the condition is true, for up to 30 seconds.
async fn wait_until(is_true: impl AsyncFn() -> bool) {
    let wait = async {
        while !is_true().await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), wait)
        .await
        .expect("it comes true within 30 seconds");
}

/// Returns the melodies of an Episode whose Intro plays from 5 to 20 seconds, and whose Credits play
/// from 100 to 120 seconds, among its own.
const fn melodies(own: u32) -> [(u32, u32); 4] {
    [(own, 5), (INTRO, 15), (own + 100, 80), (CREDITS, 20)]
}

/// Returns the score of a video that only plays these melodies.
fn playing(melodies: &[(u32, u32)]) -> Score<'_> {
    Score {
        melodies,
        ..Score::default()
    }
}

#[database_test]
async fn takes_a_movies_markers_from_its_chapters_alone(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let score = Score {
        melodies: &melodies(1),
        chapters: &[
            ("Recap", 0, 10),
            ("Opening Credits", 10, 30),
            ("The Paper Comet", 30, 110),
            ("End Credits", 110, 120),
        ],
        ..Score::default()
    };
    let movie = support::create_content(&db, ContentType::Movie, "9000202", "Example", None).await;
    let movie_file = instance.import("Movie", &score).await;
    let movie_media = support::media_ids(&db, movie).await[0];
    support::hold_part(&db, movie_file, movie_media, 1).await;
    let event =
        support::create_content(&db, ContentType::SportsEvent, "9000203", "Cup", None).await;
    let event_file = instance.import("Event", &score).await;
    let event_media = support::media_ids(&db, event).await[0];
    support::hold_part(&db, event_file, event_media, 1).await;

    instance.find_markers().await;

    assert_eq!(
        instance.markers(movie_file).await,
        [
            (MarkerKind::Recap, 0, 10),
            (MarkerKind::Intro, 10, 30),
            (MarkerKind::Credits, 110, 120),
        ],
    );
    assert_eq!(instance.markers(event_file).await, []);
    let searches = instance.searches().await;
    assert_eq!(searches.keys().collect::<Vec<_>>(), [&movie_file]);
    assert!(!searches[&movie_file].0);
    assert!(!instance.fingerprints().exists());
}

#[database_test]
async fn finds_what_two_episodes_share_once_the_second_is_in(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let first = instance.import_plain_episode(1).await;

    instance.find_markers().await;
    let alone = instance.markers(first).await;
    let written_at = instance.fingerprints_written_at(first);
    // Its audio starts 5 seconds after its video, so all its melodies come later
    let late = Score {
        melodies: &melodies(2),
        audio_delay: 5,
        ..Score::default()
    };
    let second = instance.import_episode(2, &late).await;
    instance.find_markers().await;

    assert_eq!(alone, []);
    assert!(written_at.is_some());
    assert_eq!(instance.fingerprints_written_at(first), written_at);
    assert!(instance.has_intro_at(first, 5, 20).await);
    assert!(instance.has_intro_at(second, 10, 25).await);
    for (id, start) in [(first, 100), (second, 105)] {
        let markers = instance.markers(id).await;
        let (kind, credits_start, _) = markers[1];
        assert_eq!(kind, MarkerKind::Credits, "{markers:?}");
        assert!(credits_start.abs_diff(start) <= 3, "{markers:?}");
    }
}

#[database_test]
async fn prefers_a_chapter_to_the_audio(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let chaptered = Score {
        melodies: &melodies(1),
        chapters: &[("Intro", 3, 40), ("Scene", 40, 120)],
        ..Score::default()
    };
    let first = instance.import_episode(1, &chaptered).await;
    let unheard = instance.import_episode(2, &chaptered).await;
    instance.set_audio_stream(unheard, NO_STREAM).await;
    instance.find_markers().await;

    let third = instance.import_plain_episode(3).await;
    instance.find_markers().await;

    let intro = (MarkerKind::Intro, 3, 40);
    assert_eq!(instance.markers(first).await[0], intro);
    assert_eq!(instance.markers(first).await[1].0, MarkerKind::Credits);
    assert_eq!(instance.markers(unheard).await, [intro]);
    assert!(!instance.searches().await[&unheard].0);
    // Its own comes from the audio it shares with the first
    assert!(instance.has_intro_at(third, 5, 20).await);
}

#[database_test]
async fn searches_a_file_again_only_once_it_changes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let first = instance.import_plain_episode(1).await;
    let second = instance.import_plain_episode(2).await;
    instance.find_markers().await;
    let searches = instance.searches().await;
    let written_at = instance.fingerprints_written_at(first);

    instance.import_scope(ImportScope::All).await;
    instance.find_markers().await;
    assert_eq!(instance.searches().await, searches);
    assert_eq!(instance.fingerprints_written_at(first), written_at);
    assert!(instance.has_intro(first).await);

    // The other release has its Intro later
    let moved = [(3, 12), (INTRO, 15), (103, 73), (CREDITS, 20)];
    instance.import("Episode 1", &playing(&moved)).await;
    let after_the_change = instance.markers(first).await;
    instance.find_markers().await;

    assert_eq!(after_the_change, []);
    assert_ne!(instance.fingerprints_written_at(first), written_at);
    assert!(instance.has_intro_at(first, 12, 27).await);
    assert!(instance.has_intro_at(second, 5, 20).await);
}

#[database_test]
async fn does_nothing_again_for_what_gives_no_marker(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let silent = playing(&[(0, 120)]);
    let without_audio = instance.import_episode(1, &Score::default()).await;
    let silent_ones = [
        instance.import_episode(2, &silent).await,
        instance.import_episode(3, &silent).await,
    ];
    let broken = instance.import_episode(4, &silent).await;
    fs::write(instance.path("Episode 4"), "not a video").unwrap();
    // Alone in its season
    let alone = instance.import("Alone", &playing(&melodies(1))).await;
    let special = instance.add_episode(0, 1).await;
    support::hold_part(&db, alone, special, 1).await;

    instance.find_markers().await;
    let searches = instance.searches().await;
    instance.find_markers().await;

    assert_eq!(instance.searches().await, searches);
    let compared = |id| (searches[&id].0, searches[&id].1);
    assert_eq!(compared(without_audio), (false, Some(1)));
    assert_eq!(compared(broken), (false, Some(1)));
    assert_eq!(compared(alone), (true, Some(0)));
    for id in silent_ones {
        assert_eq!(compared(id), (true, Some(1)));
        assert_eq!(instance.markers(id).await, []);
    }
}

#[database_test]
async fn tries_an_unreadable_video_again_once_a_day(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let movie = support::create_content(&db, ContentType::Movie, "9000202", "Example", None).await;
    let movie_file = instance.import("Movie", &Score::default()).await;
    let movie_media = support::media_ids(&db, movie).await[0];
    support::hold_part(&db, movie_file, movie_media, 1).await;
    let episode_file = instance.import_plain_episode(1).await;
    for name in ["Movie", "Episode 1"] {
        fs::write(instance.path(name), "not a video").unwrap();
    }
    instance.find_markers().await;
    let first_searches = instance.searches().await;

    instance.find_markers().await;
    assert_eq!(instance.searches().await, first_searches);

    instance.age_unreadable_searches(23).await;
    let before_a_day = instance.searches().await;
    instance.find_markers().await;
    assert_eq!(instance.searches().await, before_a_day);

    instance.age_unreadable_searches(2).await;
    let before_the_retry = instance.searches().await;
    instance.find_markers().await;
    let second_searches = instance.searches().await;
    for id in [movie_file, episode_file] {
        assert_ne!(second_searches[&id], before_the_retry[&id]);
    }

    // It failed again, so it waits another day
    instance.find_markers().await;
    assert_eq!(instance.searches().await, second_searches);
}

#[database_test]
async fn keeps_the_markers_of_chapters_that_cannot_be_read_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let chaptered = Score {
        melodies: &melodies(1),
        chapters: &[("Intro", 3, 40), ("Scene", 40, 120)],
        ..Score::default()
    };
    let unheard = instance.import_episode(1, &chaptered).await;
    instance.set_audio_stream(unheard, NO_STREAM).await;
    instance.find_markers().await;
    let intro = (MarkerKind::Intro, 3, 40);
    assert_eq!(instance.markers(unheard).await, [intro]);

    // ffprobe fails too this time
    fs::write(instance.path("Episode 1"), "not a video").unwrap();
    instance.age_unreadable_searches(25).await;
    let before_the_retry = instance.searches().await;
    instance.find_markers().await;

    assert_ne!(instance.searches().await, before_the_retry);
    assert_eq!(instance.markers(unheard).await, [intro]);
}

#[database_test]
async fn keeps_the_audio_of_an_episode_that_cannot_be_read_again(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let other = instance.import_plain_episode(1).await;
    let retried = instance.import_plain_episode(2).await;
    instance.find_markers().await;
    let written_at = instance.fingerprints_written_at(retried);
    assert!(written_at.is_some());
    let markers = instance.markers(retried).await;
    assert!(instance.has_intro(retried).await);

    // As if ffprobe had failed to read its chapters a day ago, but ffmpeg had read its audio
    sqlx::query!(
        "UPDATE marker_searches SET unreadable_at = now() - interval '25 hours' WHERE media_file_id = $1",
        retried as MediaFileId,
    )
    .execute(&db)
    .await
    .unwrap();
    instance.set_audio_stream(retried, NO_STREAM).await;
    let before_the_retry = instance.searches().await;
    instance.find_markers().await;

    let searches = instance.searches().await;
    assert_ne!(searches[&retried], before_the_retry[&retried]);
    assert_eq!(
        (searches[&retried].0, searches[&retried].1),
        (true, Some(1))
    );
    assert_eq!(instance.fingerprints_written_at(retried), written_at);
    assert_eq!(instance.markers(retried).await, markers);
    assert_eq!(
        searches[&other], before_the_retry[&other],
        "the season isn't compared again"
    );

    // It waits another day, as after any failure
    instance.find_markers().await;
    assert_eq!(instance.searches().await, searches);
}

#[database_test]
async fn finds_the_markers_of_a_video_that_can_be_read_a_day_later(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let other = instance.import_plain_episode(1).await;
    let chaptered = Score {
        melodies: &melodies(2),
        chapters: &[("Intro", 3, 40), ("Scene", 40, 120)],
        ..Score::default()
    };
    let unheard = instance.import_episode(2, &chaptered).await;
    instance.set_audio_stream(unheard, NO_STREAM).await;
    instance.find_markers().await;
    let intro = (MarkerKind::Intro, 3, 40);
    assert_eq!(instance.markers(unheard).await, [intro]);
    assert_eq!(instance.markers(other).await, []);

    instance.set_audio_stream(unheard, 0).await;
    instance.age_unreadable_searches(25).await;
    assert_eq!(instance.markers(unheard).await, [intro], "until its retry");
    instance.find_markers().await;

    let markers = instance.markers(unheard).await;
    assert_eq!(markers[0], intro);
    assert_eq!(markers[1].0, MarkerKind::Credits);
    assert!(instance.has_intro_at(other, 5, 20).await);

    // Both are read now, so no day makes them searched again
    let searches = instance.searches().await;
    instance.age_unreadable_searches(25).await;
    instance.find_markers().await;
    assert_eq!(instance.searches().await, searches);
}

#[database_test]
async fn compares_a_file_in_the_season_of_its_first_episode(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let last_of_season_1 = instance.import_episode(9, &playing(&melodies(1))).await;
    let first_of_season_2 = instance.add_episode(2, 1).await;
    support::hold_part(&db, last_of_season_1, first_of_season_2, 1).await;
    let misplaced = instance.import("Misplaced", &playing(&melodies(2))).await;
    let second_of_season_2 = instance.add_episode(2, 2).await;
    support::hold_part(&db, misplaced, second_of_season_2, 1).await;

    instance.find_markers().await;
    let searches = instance.searches().await;
    instance.find_markers().await;
    assert_eq!(instance.searches().await, searches);
    assert_eq!(searches[&last_of_season_1].1, Some(1));
    assert_eq!(searches[&misplaced].1, Some(2));
    assert!(!instance.has_intro(misplaced).await);

    let written_at = instance.fingerprints_written_at(misplaced);
    let in_season_1 = instance.add_episode(1, 2).await;
    media_files::match_by_hand(&instance.context, misplaced, &BTreeSet::from([in_season_1]))
        .await
        .unwrap();
    instance.find_markers().await;

    assert_eq!(instance.searches().await[&misplaced].1, Some(1));
    assert_eq!(instance.fingerprints_written_at(misplaced), written_at);
    assert!(instance.has_intro(misplaced).await);
    assert!(instance.has_intro(last_of_season_1).await);
}

#[database_test]
async fn tries_a_file_that_does_not_open_at_the_next_run(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let first = instance.import_plain_episode(1).await;
    let second = instance.import_plain_episode(2).await;
    let (path, away) = (instance.path("Episode 1"), instance.path("away"));
    fs::rename(&path, &away).unwrap();

    instance.find_markers().await;
    let while_missing = instance.searches().await;

    // It opens, then its disk goes offline while a program reads it
    fs::copy(&away, &path).unwrap();
    let pipe = videos::replace_with_silent_pipe(&path);
    instance
        .find_markers_while_reading(&path, async || {
            fs::remove_file(&path).unwrap();
            drop(pipe);
        })
        .await;
    let after_going_offline = instance.searches().await;
    fs::rename(&away, &path).unwrap();
    instance.find_markers().await;

    assert_eq!(while_missing.keys().collect::<Vec<_>>(), [&second]);
    assert_eq!(after_going_offline, while_missing);
    assert!(instance.has_intro(first).await);
    assert!(instance.has_intro(second).await);
}

#[database_test]
async fn saves_nothing_of_a_file_deleted_meanwhile(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let other = instance.import_plain_episode(1).await;
    let read = instance.import_plain_episode(2).await;
    let path = instance.path("Episode 2");
    let pipe = videos::replace_with_silent_pipe(&path);

    instance
        .find_markers_while_reading(&path, async || {
            media_files::delete_media_file(&instance.context, read)
                .await
                .unwrap();
            // It opens, but the program that reads the pipe fails
            fs::remove_file(&path).unwrap();
            fs::write(&path, "not a video").unwrap();
            drop(pipe);
        })
        .await;

    let searches = instance.searches().await;
    assert_eq!(searches.keys().collect::<Vec<_>>(), [&other]);

    // Deleting one with a search takes its search, its Markers, then its folder
    media_files::delete_media_file(&instance.context, other)
        .await
        .unwrap();
    assert!(instance.searches().await.is_empty());
    assert!(instance.fingerprints_written_at(other).is_some());
    instance.find_markers().await;
    assert_eq!(instance.fingerprints_written_at(other), None);
}

#[database_test]
async fn compares_the_others_when_a_file_is_deleted_or_unreadable_meanwhile(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let lost = instance.import_plain_episode(1).await;
    let deleted = instance.import_plain_episode(2).await;
    let third = instance.import_plain_episode(3).await;
    instance.find_markers().await;
    let fourth = instance.import_plain_episode(4).await;
    fs::remove_dir_all(instance.fingerprints().join(lost.to_string())).unwrap();
    let (path, away) = (instance.path("Episode 1"), instance.path("away"));
    fs::copy(&path, &away).unwrap();
    let pipe = videos::replace_with_silent_pipe(&path);

    // The season is listed, and the run makes the lost fingerprints again
    instance
        .find_markers_while_reading(&path, async || {
            media_files::delete_media_file(&instance.context, deleted)
                .await
                .unwrap();
            fs::remove_file(&path).unwrap();
            fs::write(&path, "not a video").unwrap();
            drop(pipe);
        })
        .await;

    let searches = instance.searches().await;
    assert_eq!(
        searches.keys().collect::<Vec<_>>(),
        [&lost, &third, &fourth]
    );
    // Its audio can't be read anymore, and the next run doesn't try it again
    assert!(!searches[&lost].0);
    assert!(instance.has_intro(third).await);
    assert!(instance.has_intro(fourth).await);
    instance.find_markers().await;
    assert_eq!(instance.searches().await, searches);

    // A day later, it can be read again
    fs::rename(&away, &path).unwrap();
    instance.age_unreadable_searches(25).await;
    instance.find_markers().await;
    assert!(instance.searches().await[&lost].0);
    assert!(instance.fingerprints_written_at(lost).is_some());
    assert!(instance.has_intro(lost).await);
}

#[database_test]
async fn makes_lost_fingerprints_again_and_deletes_only_its_own_folders(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let first = instance.import_plain_episode(1).await;
    let second = instance.import_plain_episode(2).await;
    instance.find_markers().await;

    fs::remove_dir_all(instance.fingerprints()).unwrap();
    let not_ours = instance.fingerprints().join("@eaDir");
    let of_no_video = instance
        .fingerprints()
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&not_ours).unwrap();
    fs::create_dir_all(&of_no_video).unwrap();
    instance.find_markers().await;
    assert!(instance.has_intro(first).await);
    assert!(instance.has_intro(second).await);
    assert!(not_ours.exists());
    assert!(!of_no_video.exists());

    let third = instance.import_plain_episode(3).await;
    instance.find_markers().await;

    for id in [first, second, third] {
        assert!(instance.has_intro(id).await);
        assert!(instance.fingerprints_written_at(id).is_some());
    }
}

#[database_test]
async fn saves_nothing_of_what_it_does_when_the_server_stops(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    let first = instance.import_plain_episode(1).await;
    instance.find_markers().await;
    let before = instance.searches().await;
    let second = instance.import_plain_episode(2).await;
    // The run reads the second one, then ffmpeg has to read the first one again
    fs::remove_dir_all(instance.fingerprints()).unwrap();
    let path = instance.path("Episode 1");
    let _pipe = videos::replace_with_silent_pipe(&path);

    instance
        .find_markers_while_reading(&path, async || instance.shutdown.cancel())
        .await;

    let searches = instance.searches().await;
    assert_eq!(searches[&first], before[&first]);
    assert_eq!(searches[&second].1, None, "it isn't compared");
    assert_eq!(instance.fingerprints_written_at(first), None);
    assert!(!instance.has_intro(second).await);
}

#[database_test]
async fn never_reads_videos_for_thumbnails_and_markers_at_once(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::start(&db).await;
    instance.import_episode(1, &Score::default()).await;
    let path = instance.path("Episode 1");
    let _pipe = videos::replace_with_silent_pipe(&path);
    let thumbnails = jobs::enqueue(&db, MakeThumbnails {})
        .await
        .unwrap()
        .unwrap();
    let markers = jobs::enqueue(&db, FindMarkers {}).await.unwrap().unwrap();
    let other = jobs::enqueue(&db, DeleteExpiredSessions {})
        .await
        .unwrap()
        .unwrap();

    let runner = jobs::run(instance.context.clone(), instance.shutdown.clone());
    let check = async {
        wait_until(async || videos::is_in_a_running_command(path.to_str().unwrap())).await;
        wait_until(async || instance.job_state(other).await == JobState::Completed).await;
        // Longer than an idle queue waits before it looks for jobs again
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let states = (
            instance.job_state(thumbnails).await,
            instance.job_state(markers).await,
        );
        instance.shutdown.cancel();
        states
    };
    let (run, states) = tokio::join!(runner, check);

    run.unwrap();
    assert_eq!(states, (JobState::Executing, JobState::Available));
}
