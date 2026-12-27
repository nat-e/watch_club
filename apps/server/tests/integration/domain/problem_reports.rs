//! Problem Reports, through `domain::problem_reports`: what a report keeps, the open and the archived
//! lists, their titles, and what deletes a report. Every video plays for 2 hours.

use std::time::Duration;

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::{
            preferences::Locale,
            users::{self, CurrentUser},
        },
        contents::{ContentType, MediaId, MediaType},
        library::media_files::MediaFileId,
        problem_reports::{
            self, BlankReportedDevice, NewProblemReport, ProblemCategory, ProblemComment,
            ProblemReport, ReportProblemError, ReportedDevice,
        },
    },
};
use watch_club_test_macros::database_test;

use crate::support;

/// Saves a Movie with one video, and returns its Media and its video.
async fn create_movie(db: &Pool) -> (MediaId, MediaFileId) {
    let movie =
        support::create_content(db, ContentType::Movie, "9000201", "Example Movie", None).await;
    let media_id = support::media_ids(db, movie).await[0];
    let media_file_id = add_video(db, MediaType::Movie, "Movies/Example Movie.mkv").await;
    support::hold_part(db, media_file_id, media_id, 1).await;
    (media_id, media_file_id)
}

/// Adds an Unmatched video at the path.
async fn add_video(db: &Pool, media_type: MediaType, path: &str) -> MediaFileId {
    let source_id = support::create_filesystem_source(db, media_type).await;
    support::create_media_file(db, source_id, path).await
}

/// Returns a problem with the Media File, with only what a report requires.
fn problem_with(media_file_id: MediaFileId) -> NewProblemReport {
    NewProblemReport {
        media_file_id,
        category: ProblemCategory::Other,
        comment: None,
        position: None,
        audio: None,
        subtitles: None,
        quality: None,
        device: ReportedDevice::parse("Example Browser").unwrap(),
    }
}

async fn report(db: &Pool, reporter: &CurrentUser, problem: NewProblemReport) {
    problem_reports::report_problem(db, reporter.id, problem)
        .await
        .unwrap();
}

async fn open_reports(db: &Pool) -> Vec<ProblemReport> {
    problem_reports::list(db, false, Locale::EnUs)
        .await
        .unwrap()
}

async fn archived_reports(db: &Pool) -> Vec<ProblemReport> {
    problem_reports::list(db, true, Locale::EnUs).await.unwrap()
}

mod problem_comment {
    use super::*;

    #[test]
    fn trims_the_text_and_takes_a_blank_one_as_none() {
        let comment = ProblemComment::parse("  The sound is late \n").unwrap();
        assert_eq!(comment.unwrap().as_str(), "The sound is late");
        assert_eq!(ProblemComment::parse(" \n ").unwrap(), None);
    }

    #[test]
    fn takes_1000_characters_and_no_more() {
        let longest = "é".repeat(1_000);
        let comment = ProblemComment::parse(&format!(" {longest} ")).unwrap();
        assert_eq!(comment.unwrap().as_str(), longest);

        let error = ProblemComment::parse(&"é".repeat(1_001)).unwrap_err();
        assert_eq!(error.max, 1_000);
    }
}

mod reported_device {
    use super::*;

    #[test]
    fn trims_the_name_and_refuses_a_blank_one() {
        let device = ReportedDevice::parse(" Example Browser \n").unwrap();
        assert_eq!(device.as_str(), "Example Browser");
        assert_eq!(ReportedDevice::parse(" \n "), Err(BlankReportedDevice));
    }
}

mod report_problem {
    use super::*;

    #[database_test]
    async fn keeps_what_the_screen_showed(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;

        let problem = NewProblemReport {
            category: ProblemCategory::PictureQuality,
            comment: ProblemComment::parse("Blurry since the start").unwrap(),
            position: Some(Duration::from_millis(2_537_500)),
            audio: Some(" English ".to_owned()),
            subtitles: Some("Off".to_owned()),
            quality: Some("Auto (720p)".to_owned()),
            device: ReportedDevice::parse(" Example Browser ").unwrap(),
            ..problem_with(media_file_id)
        };
        report(&db, &ada, problem).await;

        let reports = open_reports(&db).await;
        assert_eq!(reports.len(), 1);
        let report = &reports[0];
        assert_eq!(report.category, ProblemCategory::PictureQuality);
        assert_eq!(report.comment.as_deref(), Some("Blurry since the start"));
        assert_eq!(report.reported_by.id, ada.id);
        assert_eq!(report.reported_by.username, "ada");
        assert_eq!(report.media_file_id, media_file_id);
        assert_eq!(report.file_name, "Example Movie.mkv");
        assert_eq!(report.position_seconds, Some(2_537.5));
        assert_eq!(report.audio.as_deref(), Some("English"));
        assert_eq!(report.subtitles.as_deref(), Some("Off"));
        assert_eq!(report.quality.as_deref(), Some("Auto (720p)"));
        assert_eq!(report.device, "Example Browser");
        assert_eq!(report.archived_at, None);
    }

    #[database_test]
    async fn takes_blank_names_as_none(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;

        let problem = NewProblemReport {
            audio: Some(String::new()),
            subtitles: Some(" ".to_owned()),
            quality: Some("\n".to_owned()),
            ..problem_with(media_file_id)
        };
        report(&db, &ada, problem).await;

        let report = &open_reports(&db).await[0];
        assert_eq!(report.audio, None);
        assert_eq!(report.subtitles, None);
        assert_eq!(report.quality, None);
        assert_eq!(report.position_seconds, None);
    }

    #[database_test]
    async fn counts_a_position_past_the_end_as_the_end(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;

        let problem = NewProblemReport {
            position: Some(Duration::MAX),
            ..problem_with(media_file_id)
        };
        report(&db, &ada, problem).await;

        assert_eq!(open_reports(&db).await[0].position_seconds, Some(7_200.0));
    }

    #[database_test]
    async fn refuses_a_media_file_that_is_gone_or_an_ebook(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, gone) = create_movie(&db).await;
        delete_media_file(&db, gone).await;
        let source_id = support::create_filesystem_source(&db, MediaType::Ebook).await;
        let ebook = support::create_ebook_file(&db, source_id, "Example Book.epub").await;

        for media_file_id in [gone, ebook] {
            let reported =
                problem_reports::report_problem(&db, ada.id, problem_with(media_file_id)).await;
            assert!(matches!(
                reported,
                Err(ReportProblemError::MediaFileNotFound)
            ));
        }
        assert_eq!(open_reports(&db).await, vec![]);
    }

    #[database_test]
    async fn refuses_a_media_file_that_is_being_deleted(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;
        let mut deletion = db.begin().await.unwrap();
        sqlx::query!(
            "DELETE FROM media_files WHERE id = $1",
            media_file_id as MediaFileId,
        )
        .execute(&mut deletion)
        .await
        .unwrap();

        let (reported, ()) = tokio::join!(
            problem_reports::report_problem(&db, ada.id, problem_with(media_file_id)),
            async {
                support::wait_for_a_blocked_query(&db).await;
                deletion.commit().await.unwrap();
            },
        );

        assert!(matches!(
            reported,
            Err(ReportProblemError::MediaFileNotFound)
        ));
    }
}

mod list {
    use super::*;

    #[database_test]
    async fn lists_the_open_and_the_archived_ones_apart_the_newest_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;
        for category in [
            ProblemCategory::Audio,
            ProblemCategory::Slow,
            ProblemCategory::Player,
        ] {
            let problem = NewProblemReport {
                category,
                ..problem_with(media_file_id)
            };
            report(&db, &ada, problem).await;
        }
        let slow_id = open_reports(&db).await[1].id;

        problem_reports::archive(&db, slow_id).await.unwrap();

        let open: Vec<_> = open_reports(&db)
            .await
            .iter()
            .map(|it| it.category)
            .collect();
        assert_eq!(open, [ProblemCategory::Player, ProblemCategory::Audio]);
        let archived = archived_reports(&db).await;
        assert_eq!(archived.len(), 1);
        assert_eq!(archived[0].id, slow_id);
        assert!(archived[0].archived_at.is_some());
    }

    #[database_test]
    async fn gives_each_report_the_titles_of_what_its_file_holds(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (movie, movie_file) = create_movie(&db).await;

        let tv_show =
            support::create_content(&db, ContentType::TvShow, "9000202", "Example Show", None)
                .await;
        let episodes =
            support::add_episodes(&db, tv_show, &[(1, 1, "First"), (1, 2, "Second")]).await;
        let file_of_two = add_video(&db, MediaType::TvShowEpisode, "S01E01-E02.mkv").await;
        // The other way around: they show in watching order
        support::hold_part(&db, file_of_two, episodes[1], 1).await;
        support::hold_part(&db, file_of_two, episodes[0], 1).await;

        let event = support::create_content(
            &db,
            ContentType::SportsEvent,
            "9000203",
            "Example Race",
            None,
        )
        .await;
        let event_media = support::media_ids(&db, event).await[0];
        let first_part = add_video(&db, MediaType::SportsEvent, "Race - pt1.mkv").await;
        support::hold_part(&db, first_part, event_media, 1).await;
        let second_part = add_video(&db, MediaType::SportsEvent, "Race - pt2.mkv").await;
        support::hold_part(&db, second_part, event_media, 2).await;

        for media_file_id in [movie_file, file_of_two, second_part] {
            report(&db, &ada, problem_with(media_file_id)).await;
        }

        let reports = open_reports(&db).await;
        let titles: Vec<_> = reports
            .iter()
            .map(|report| report.titles.as_ref().unwrap())
            .collect();
        let [race, show, film] = titles[..] else {
            panic!("expected 3 reports, got {}", titles.len());
        };

        assert_eq!(film.content.title, "Example Movie");
        assert_eq!(film.media.len(), 1);
        assert_eq!(film.media[0].id, movie);
        assert_eq!(film.parts, vec![]);

        assert_eq!(show.content.title, "Example Show");
        let episode_titles: Vec<_> = show.media.iter().map(|it| it.title.as_deref()).collect();
        assert_eq!(episode_titles, [Some("First"), Some("Second")]);
        assert_eq!(show.parts, vec![]);

        assert_eq!(race.content.title, "Example Race");
        assert_eq!(race.parts.len(), 1);
        assert_eq!(race.parts[0].number, 2);
    }

    #[database_test]
    async fn gives_the_titles_in_the_locale(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;
        sqlx::query!(
            "UPDATE content_localizations SET title = 'Film exemple' WHERE locale = 'fr-FR'"
        )
        .execute(&db)
        .await
        .unwrap();
        report(&db, &ada, problem_with(media_file_id)).await;

        let reports = problem_reports::list(&db, false, Locale::FrFr)
            .await
            .unwrap();

        let titles = reports[0].titles.as_ref().unwrap();
        assert_eq!(titles.content.title, "Film exemple");
    }

    #[database_test]
    async fn names_an_unmatched_file_without_titles(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;
        report(&db, &ada, problem_with(media_file_id)).await;

        sqlx::query!("DELETE FROM media_file_parts")
            .execute(&db)
            .await
            .unwrap();

        let reports = open_reports(&db).await;
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].titles, None);
        assert_eq!(reports[0].file_name, "Example Movie.mkv");
    }
}

mod archive {
    use super::*;

    #[database_test]
    async fn keeps_the_first_date_when_done_again(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;
        report(&db, &ada, problem_with(media_file_id)).await;
        let report_id = open_reports(&db).await[0].id;

        problem_reports::archive(&db, report_id).await.unwrap();
        let first = archived_reports(&db).await[0].archived_at;
        problem_reports::archive(&db, report_id).await.unwrap();

        assert_eq!(archived_reports(&db).await[0].archived_at, first);
    }
}

mod deletion {
    use super::*;

    #[database_test]
    async fn deleting_the_media_file_deletes_its_reports(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;
        report(&db, &ada, problem_with(media_file_id)).await;

        delete_media_file(&db, media_file_id).await;

        assert_eq!(open_reports(&db).await, vec![]);
    }

    #[database_test]
    async fn deleting_the_user_deletes_their_reports_only(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let remy = support::create_user(&db, "remy").await;
        let (_, media_file_id) = create_movie(&db).await;
        report(&db, &ada, problem_with(media_file_id)).await;
        report(&db, &remy, problem_with(media_file_id)).await;

        users::delete(&support::app_context(&db).await, ada.id)
            .await
            .unwrap();

        let reports = open_reports(&db).await;
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].reported_by.id, remy.id);
    }

    #[database_test]
    async fn replacing_the_files_tracks_keeps_the_names_it_reported(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let (_, media_file_id) = create_movie(&db).await;
        support::create_tracks(&db, media_file_id, 1080, &["en"], &["fr"]).await;
        let problem = NewProblemReport {
            audio: Some("English".to_owned()),
            subtitles: Some("French".to_owned()),
            ..problem_with(media_file_id)
        };
        report(&db, &ada, problem).await;

        // As reading the file again does
        for delete_tracks in ["DELETE FROM audio_tracks", "DELETE FROM text_tracks"] {
            sqlx::query(delete_tracks).execute(&db).await.unwrap();
        }

        let report = &open_reports(&db).await[0];
        assert_eq!(report.audio.as_deref(), Some("English"));
        assert_eq!(report.subtitles.as_deref(), Some("French"));
    }
}

async fn delete_media_file(db: &Pool, media_file_id: MediaFileId) {
    sqlx::query!(
        "DELETE FROM media_files WHERE id = $1",
        media_file_id as MediaFileId,
    )
    .execute(db)
    .await
    .unwrap();
}
