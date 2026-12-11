//! The Media Browser, through `library::media_files`: the Media Files it lists, how its search,
//! filters and sorts narrow and order them, its pages, and matching a Media File by hand or
//! removing it.

use std::{collections::BTreeSet, num::NonZeroU32};

use futures_util::StreamExt as _;
use sqlx::PgPool;
use watch_club::{
    changes::{Audience, Change},
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::{ContentId, ContentType, MediaId, MediaType},
        library::{
            self, BrowseQuery, LibrarySort,
            media_files::{
                self, HeldPart, MatchByHandError, MediaFileId, MediaFilePage, MediaFileQuery,
                MediaFileSort, RemoveMediaFileError, SortDirection,
            },
            tracks::{AudioTrack, TextTrack, VideoTrack},
        },
        requests,
        sources::SourceId,
    },
};
use watch_club_test_macros::database_test;

use crate::support;

/// Returns the Media Browser's query of every Media File, the latest added first.
fn every_file() -> MediaFileQuery {
    MediaFileQuery {
        search: String::new(),
        source_id: None,
        only_unmatched: false,
        sort: MediaFileSort::Added,
        direction: SortDirection::Descending,
    }
}

/// Returns the page of the Media Browser with this number, in English.
async fn page(db: &Pool, query: &MediaFileQuery, number: u32) -> MediaFilePage {
    media_files::list(db, query, NonZeroU32::new(number).unwrap(), Locale::EnUs)
        .await
        .unwrap()
}

/// Returns the paths of the first page of the Media Browser, in English.
async fn paths(db: &Pool, query: &MediaFileQuery) -> Vec<String> {
    paths_of(&page(db, query, 1).await)
}

fn paths_of(page: &MediaFilePage) -> Vec<String> {
    page.media_files
        .iter()
        .map(|media_file| media_file.path.clone())
        .collect()
}

/// Saves a Movie, whose External ID is a number, outside the Library, and returns its ID and its
/// Media's.
async fn create_movie(db: &Pool, external_id: u32, title: &str) -> (ContentId, MediaId) {
    let movie_id = support::create_content(
        db,
        ContentType::Movie,
        &external_id.to_string(),
        title,
        Some("2001-04-25"),
    )
    .await;
    (movie_id, support::media_ids(db, movie_id).await[0])
}

/// Saves a TV Show, whose External ID is a number, with its first two TV Show Episodes, and returns
/// their IDs.
async fn create_tv_show(db: &Pool, external_id: u32, title: &str) -> Vec<MediaId> {
    let tv_show_id = support::create_content(
        db,
        ContentType::TvShow,
        &external_id.to_string(),
        title,
        Some("2019-05-06"),
    )
    .await;
    support::add_episodes(
        db,
        tv_show_id,
        &[(1, 1, "1:23:45"), (1, 2, "Please Remain Calm")],
    )
    .await
}

/// Returns the Media the Media File holds, each with its Part's number.
async fn held(db: &Pool, media_file_id: MediaFileId) -> Vec<(MediaId, i32)> {
    sqlx::query!(
        r#"
        SELECT p.media_id, p.number
        FROM media_file_parts fp
        JOIN media_parts p ON p.id = fp.media_part_id
        WHERE fp.media_file_id = $1
        ORDER BY p.media_id
        "#,
        media_file_id as MediaFileId,
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.media_id, row.number))
    .collect()
}

/// Matches the Media File by hand to the Media.
async fn match_by_hand(
    db: &Pool,
    media_file_id: MediaFileId,
    media_ids: &[MediaId],
) -> Result<(), MatchByHandError> {
    let media_ids: BTreeSet<MediaId> = media_ids.iter().copied().collect();
    media_files::match_by_hand(&support::app_context(db).await, media_file_id, &media_ids).await
}

/// Saves a Media File and removes it, and returns its ID, which no Media File has anymore.
async fn removed_media_file(db: &Pool, source_id: SourceId) -> MediaFileId {
    let media_file_id = support::create_media_file(db, source_id, "Gone.mkv").await;
    media_files::delete_media_file(&support::app_context(db).await, media_file_id)
        .await
        .unwrap();
    media_file_id
}

mod list {
    use super::*;

    #[database_test]
    async fn lists_every_sources_files_the_latest_added_first(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let movies = support::create_filesystem_source(&db, MediaType::Movie).await;
        let books = support::create_filesystem_source(&db, MediaType::Ebook).await;
        support::create_media_file(&db, movies, "Amélie.mkv").await;
        support::create_media_file(&db, books, "Frankenstein.epub").await;
        support::create_media_file(&db, movies, "Brazil.mkv").await;
        let oldest_first = MediaFileQuery {
            direction: SortDirection::Ascending,
            ..every_file()
        };

        assert_eq!(
            paths(&db, &every_file()).await,
            ["Brazil.mkv", "Frankenstein.epub", "Amélie.mkv"]
        );
        assert_eq!(
            paths(&db, &oldest_first).await,
            ["Amélie.mkv", "Frankenstein.epub", "Brazil.mkv"]
        );
    }

    #[database_test]
    async fn lists_each_files_content_parts_and_tracks(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let episodes = create_tv_show(&db, 87108, "Chernobyl").await;
        let path = "Chernobyl/Season 1/Chernobyl S01E01-E02.mkv";
        let media_file_id = support::create_media_file(&db, source_id, path).await;
        support::hold_part(&db, media_file_id, episodes[1], 1).await;
        support::hold_part(&db, media_file_id, episodes[0], 1).await;
        sqlx::query!(
            r#"
            WITH video AS (
                INSERT INTO video_tracks (
                    media_file_id, stream_index, codec, width, height, hdr_format, is_default
                )
                VALUES ($1, 0, 'hevc', 3840, 2160, 'hdr10', true)
            ),
            audio AS (
                INSERT INTO audio_tracks (
                    media_file_id, stream_index, codec, language, channels, is_default,
                    is_commentary, is_audio_description
                )
                VALUES ($1, 1, 'eac3', 'en', 6, true, false, false)
            ),
            subtitle_file AS (
                INSERT INTO subtitle_files (media_file_id, path, size, modified_at, changed_at)
                VALUES ($1, 'Chernobyl/Season 1/Chernobyl S01E01-E02.fr.srt', 1, now(), now())
                RETURNING id
            )
            INSERT INTO text_tracks (
                media_file_id, subtitle_file_id, stream_index, codec, language, title,
                is_default, is_forced, is_sdh
            )
            SELECT $1, subtitle_file.id, 0, 'subrip', 'fr', 'fr', false, false, false
            FROM subtitle_file
            UNION ALL
            SELECT $1, NULL, 2, 'subrip', 'en', 'SDH', false, false, true
            "#,
            media_file_id as MediaFileId,
        )
        .execute(&db)
        .await
        .unwrap();
        support::create_media_file(&db, source_id, "Unknown/Show S01E01.mkv").await;

        let page = page(&db, &every_file(), 1).await;

        let unmatched = &page.media_files[0];
        assert_eq!(unmatched.content, None);
        assert_eq!(unmatched.parts, []);
        let media_file = &page.media_files[1];
        assert_eq!(media_file.id, media_file_id);
        assert_eq!(media_file.source_id, source_id);
        assert_eq!(media_file.media_type, MediaType::TvShowEpisode);
        assert_eq!(media_file.path, path);
        assert_eq!(media_file.duration_seconds, Some(7200.0));
        let content = media_file.content.as_ref().unwrap();
        assert_eq!(content.title, "Chernobyl");
        assert_eq!(content.external_content_id.external_id(), "87108");
        assert_eq!(
            media_file.parts,
            [
                HeldPart {
                    media_id: episodes[0],
                    group_number: Some(1),
                    number_in_group: Some(1),
                    title: Some("1:23:45".to_owned()),
                    number: 1,
                    name: None,
                },
                HeldPart {
                    media_id: episodes[1],
                    group_number: Some(1),
                    number_in_group: Some(2),
                    title: Some("Please Remain Calm".to_owned()),
                    number: 1,
                    name: None,
                },
            ]
        );
        assert_eq!(
            media_file.video_tracks,
            [VideoTrack {
                stream_index: 0,
                codec: "hevc".to_owned(),
                profile: None,
                level: None,
                width: 3840,
                height: 2160,
                frame_rate: None,
                bit_rate: None,
                bit_depth: None,
                hdr_format: Some(watch_club::domain::library::tracks::HdrFormat::Hdr10),
                is_default: true,
            }]
        );
        assert_eq!(
            media_file.audio_tracks,
            [AudioTrack {
                stream_index: 1,
                codec: "eac3".to_owned(),
                language: Some("en".to_owned()),
                title: None,
                channels: Some(6),
                is_default: true,
                is_commentary: false,
                is_audio_description: false,
            }]
        );
        // The video's first, then its Subtitle Files'
        let text_tracks: Vec<(&TextTrack, Option<&str>)> = media_file
            .text_tracks
            .iter()
            .map(|track| (&track.track, track.subtitle_file_path.as_deref()))
            .collect();
        assert_eq!(
            text_tracks
                .iter()
                .map(|(track, path)| (track.language.as_deref(), track.is_sdh, *path))
                .collect::<Vec<_>>(),
            [
                (Some("en"), true, None),
                (
                    Some("fr"),
                    false,
                    Some("Chernobyl/Season 1/Chernobyl S01E01-E02.fr.srt")
                ),
            ]
        );
    }

    #[database_test]
    async fn keeps_the_files_whose_path_has_every_word_in_any_order_and_case(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        for path in [
            "The Matrix (1999)/The Matrix 1080p.mkv",
            "1080P/Matrix Reloaded.mkv",
            "The Matrix (1999)/The Matrix 720p.mkv",
            "Amélie (2001)/Amélie 1080p.mkv",
        ] {
            support::create_media_file(&db, source_id, path).await;
        }
        let search = MediaFileQuery {
            search: " matrix  1080P ".to_owned(),
            direction: SortDirection::Ascending,
            ..every_file()
        };

        assert_eq!(
            paths(&db, &search).await,
            [
                "The Matrix (1999)/The Matrix 1080p.mkv",
                "1080P/Matrix Reloaded.mkv"
            ]
        );
    }

    #[database_test]
    async fn matches_percent_and_underscore_as_themselves(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        for path in [
            "100% Wolf.mkv",
            "1000 Wolves.mkv",
            "Up_2009.mkv",
            "Up 2009.mkv",
        ] {
            support::create_media_file(&db, source_id, path).await;
        }
        let search = |words: &str| MediaFileQuery {
            search: words.to_owned(),
            ..every_file()
        };

        assert_eq!(paths(&db, &search("100%")).await, ["100% Wolf.mkv"]);
        assert_eq!(paths(&db, &search("up_")).await, ["Up_2009.mkv"]);
    }

    #[database_test]
    async fn keeps_a_sources_files_and_the_unmatched_ones_which_it_counts(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = support::create_filesystem_source(&db, MediaType::Movie).await;
        let other = support::create_filesystem_source(&db, MediaType::Movie).await;
        let (_, amelie) = create_movie(&db, 194, "Amélie").await;
        let matched = support::create_media_file(&db, radarr, "Amélie.mkv").await;
        support::hold_part(&db, matched, amelie, 1).await;
        support::create_media_file(&db, radarr, "Home video.mkv").await;
        support::create_media_file(&db, other, "Other.mkv").await;
        let sources_files = MediaFileQuery {
            source_id: Some(radarr),
            ..every_file()
        };
        let sources_unmatched_files = MediaFileQuery {
            only_unmatched: true,
            ..sources_files.clone()
        };

        let all = page(&db, &sources_files, 1).await;
        let unmatched = page(&db, &sources_unmatched_files, 1).await;

        assert_eq!(paths_of(&all), ["Home video.mkv", "Amélie.mkv"]);
        assert_eq!((all.total_count, all.unmatched_count), (2, 1));
        assert_eq!(paths_of(&unmatched), ["Home video.mkv"]);
        assert_eq!((unmatched.total_count, unmatched.unmatched_count), (1, 1));
    }

    #[database_test]
    async fn pages_by_20_and_returns_the_last_page_for_one_past_it(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        for number in 1..=61 {
            support::create_media_file(&db, source_id, &format!("{number:02}.mkv")).await;
        }
        let oldest_first = MediaFileQuery {
            direction: SortDirection::Ascending,
            ..every_file()
        };

        let second = page(&db, &oldest_first, 2).await;
        let past_the_last = page(&db, &oldest_first, 9).await;

        assert_eq!(second.page, 2);
        assert_eq!(second.page_size, 20);
        assert_eq!(second.total_count, 61);
        assert_eq!(second.media_files.len(), 20);
        assert_eq!(second.media_files[0].path, "21.mkv");
        assert_eq!(past_the_last.page, 4);
        assert_eq!(paths_of(&past_the_last), ["61.mkv"]);
    }

    #[database_test]
    async fn has_one_empty_page_without_files(db: PgPool) {
        let db = watch_club::db::instrument(db);

        let empty = page(&db, &every_file(), 3).await;

        assert_eq!(empty.page, 1);
        assert_eq!(empty.total_count, 0);
        assert_eq!(paths_of(&empty), Vec::<String>::new());
    }

    #[database_test]
    async fn sorts_by_title_in_the_locale_with_the_unmatched_files_names_then_by_path(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Amélie").await;
        let (_, brazil) = create_movie(&db, 68, "Brazil").await;
        sqlx::query!(
            r#"
            UPDATE content_localizations
            SET title = 'Le Fabuleux Destin d''Amélie Poulain'
            WHERE content_id = $1 AND locale = 'fr-FR'
            "#,
            amelie_id as ContentId,
        )
        .execute(&db)
        .await
        .unwrap();
        for (path, media_id) in [
            ("b/Amélie 720p.mkv", Some(amelie)),
            ("Movies/caché.mkv", None),
            ("a/Amélie 1080p.mkv", Some(amelie)),
            ("Brazil.mkv", Some(brazil)),
            ("Zodiac.mkv", None),
        ] {
            let media_file_id = support::create_media_file(&db, source_id, path).await;
            if let Some(media_id) = media_id {
                support::hold_part(&db, media_file_id, media_id, 1).await;
            }
        }
        let by_title = |direction| MediaFileQuery {
            sort: MediaFileSort::Title,
            direction,
            ..every_file()
        };
        let in_french = media_files::list(
            &db,
            &by_title(SortDirection::Ascending),
            NonZeroU32::MIN,
            Locale::FrFr,
        )
        .await
        .unwrap();

        assert_eq!(
            paths(&db, &by_title(SortDirection::Ascending)).await,
            [
                "a/Amélie 1080p.mkv",
                "b/Amélie 720p.mkv",
                "Brazil.mkv",
                "Movies/caché.mkv",
                "Zodiac.mkv"
            ]
        );
        assert_eq!(
            paths(&db, &by_title(SortDirection::Descending)).await,
            [
                "Zodiac.mkv",
                "Movies/caché.mkv",
                "Brazil.mkv",
                "b/Amélie 720p.mkv",
                "a/Amélie 1080p.mkv"
            ]
        );
        assert_eq!(
            paths_of(&in_french),
            [
                "Brazil.mkv",
                "Movies/caché.mkv",
                "a/Amélie 1080p.mkv",
                "b/Amélie 720p.mkv",
                "Zodiac.mkv"
            ]
        );
    }
}

mod match_by_hand {
    use super::*;

    #[database_test]
    async fn matches_an_unmatched_video_to_a_movie_which_joins_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Amélie.mkv").await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Amélie").await;

        match_by_hand(&db, media_file_id, &[amelie]).await.unwrap();

        assert_eq!(held(&db, media_file_id).await, [(amelie, 1)]);
        let joined_today = sqlx::query_scalar!(
            r#"
            SELECT added_to_library_at > now() - interval '1 minute' AS "joined_today!"
            FROM contents
            WHERE id = $1
            "#,
            amelie_id as ContentId,
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert!(joined_today);
    }

    #[database_test]
    async fn tells_every_app_that_a_content_joined_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Amélie.mkv").await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Amélie").await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::match_by_hand(&context, media_file_id, &BTreeSet::from([amelie]))
            .await
            .unwrap();

        // Its Play or Request button now offers Play, to every User
        let change = Change::Availability {
            content_id: amelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }

    #[database_test]
    async fn tells_every_app_about_a_content_that_was_in_the_library_already(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Am\u{e9}lie 4K.mkv").await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Am\u{e9}lie").await;
        // Another file brought it into the Library, so it only gets its date once
        support::add_to_library(&db, amelie_id).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::match_by_hand(&context, media_file_id, &BTreeSet::from([amelie]))
            .await
            .unwrap();

        // What it offers changed all the same: another file plays it now
        let change = Change::Availability {
            content_id: amelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }

    #[database_test]
    async fn matches_a_video_to_two_tv_show_episodes(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id = support::create_media_file(&db, source_id, "Pilot.mkv").await;
        let episodes = create_tv_show(&db, 87108, "Chernobyl").await;

        match_by_hand(&db, media_file_id, &episodes).await.unwrap();

        let mut expected = vec![(episodes[0], 1), (episodes[1], 1)];
        expected.sort();
        assert_eq!(held(&db, media_file_id).await, expected);
    }

    #[database_test]
    async fn replaces_the_parts_of_a_matched_file_whose_old_content_leaves_browse(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Brazil.mkv").await;
        let (_, amelie) = create_movie(&db, 194, "Amélie").await;
        let (_, brazil) = create_movie(&db, 68, "Brazil").await;
        support::hold_part(&db, media_file_id, amelie, 1).await;

        match_by_hand(&db, media_file_id, &[brazil]).await.unwrap();

        assert_eq!(held(&db, media_file_id).await, [(brazil, 1)]);
        let browse = BrowseQuery {
            content_type: ContentType::Movie,
            genres: Vec::new(),
            decades: Vec::new(),
            original_languages: Vec::new(),
            min_rating: None,
            sort: LibrarySort::Title,
        };
        let library = library::browse(&db, &browse, None, Locale::EnUs)
            .await
            .unwrap();
        let titles: Vec<&str> = library
            .contents
            .iter()
            .map(|content| content.title.as_str())
            .collect();
        assert_eq!(titles, ["Brazil"]);
    }

    #[database_test]
    async fn tells_every_app_about_the_content_the_file_leaves(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Brazil.mkv").await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Amélie").await;
        let (brazil_id, brazil) = create_movie(&db, 68, "Brazil").await;
        let (zodiac_id, _) = create_movie(&db, 1_949, "Zodiac").await;
        // The only file the first Movie had, which the match gives to the other one
        support::hold_part(&db, media_file_id, amelie, 1).await;
        let changes = Box::pin(context.changes.subscribe(&user));

        media_files::match_by_hand(&context, media_file_id, &BTreeSet::from([brazil]))
            .await
            .unwrap();

        // A change of our own ends the stream, so a missing one fails rather than waits for it
        let last_change = Change::Availability {
            content_id: zodiac_id,
        };
        context.changes.publish(last_change, Audience::Everyone);
        let published: Vec<Change> = changes
            .take_while(|change| std::future::ready(*change != last_change))
            .collect()
            .await;

        // One Movie plays now, the other has no file left: both buttons changed
        assert_eq!(published.len(), 2);
        assert!(published.contains(&Change::Availability {
            content_id: brazil_id,
        }));
        assert!(published.contains(&Change::Availability {
            content_id: amelie_id,
        }));
    }

    #[database_test]
    async fn creates_the_first_part_of_a_sports_event_that_has_none(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::SportsEvent).await;
        let media_file_id = support::create_media_file(&db, source_id, "UFC 300.mkv").await;
        let ufc_300 = support::create_content(
            &db,
            ContentType::SportsEvent,
            "ev-369605",
            "UFC 300",
            Some("2024-04-13"),
        )
        .await;
        let media_id = support::media_ids(&db, ufc_300).await[0];

        match_by_hand(&db, media_file_id, &[media_id])
            .await
            .unwrap();

        assert_eq!(held(&db, media_file_id).await, [(media_id, 1)]);
    }

    #[database_test]
    async fn leaves_a_file_matched_to_no_media_unmatched(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Amélie.mkv").await;
        let (_, amelie) = create_movie(&db, 194, "Amélie").await;
        support::hold_part(&db, media_file_id, amelie, 1).await;

        match_by_hand(&db, media_file_id, &[]).await.unwrap();

        assert_eq!(held(&db, media_file_id).await, []);
    }

    #[database_test]
    async fn refuses_media_of_another_media_type_than_the_sources(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let sonarr = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id = support::create_media_file(&db, sonarr, "Pilot.mkv").await;
        let episodes = create_tv_show(&db, 87108, "Chernobyl").await;
        support::hold_part(&db, media_file_id, episodes[0], 1).await;
        let (_, amelie) = create_movie(&db, 194, "Amélie").await;

        let error = match_by_hand(&db, media_file_id, &[amelie]).await;

        assert!(matches!(error, Err(MatchByHandError::UnsuitableMedia)));
        assert_eq!(held(&db, media_file_id).await, [(episodes[0], 1)]);
    }

    #[database_test]
    async fn refuses_episodes_of_two_tv_shows_and_a_media_that_doesnt_exist(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id = support::create_media_file(&db, source_id, "Pilot.mkv").await;
        let chernobyl = create_tv_show(&db, 87108, "Chernobyl").await;
        let dark = create_tv_show(&db, 70523, "Dark").await;
        let gone = create_tv_show(&db, 1, "Gone").await;
        sqlx::query!("DELETE FROM media WHERE id = $1", gone[0] as MediaId)
            .execute(&db)
            .await
            .unwrap();

        let two_tv_shows = match_by_hand(&db, media_file_id, &[chernobyl[0], dark[0]]).await;
        let gone_media = match_by_hand(&db, media_file_id, &[chernobyl[0], gone[0]]).await;

        assert!(matches!(
            two_tv_shows,
            Err(MatchByHandError::UnsuitableMedia)
        ));
        assert!(matches!(gone_media, Err(MatchByHandError::UnsuitableMedia)));
        assert_eq!(held(&db, media_file_id).await, []);
    }

    #[database_test]
    async fn refuses_a_media_file_that_doesnt_exist(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = removed_media_file(&db, source_id).await;
        let (_, amelie) = create_movie(&db, 194, "Amélie").await;

        let error = match_by_hand(&db, media_file_id, &[amelie]).await;

        assert!(matches!(error, Err(MatchByHandError::MediaFileNotFound)));
    }

    #[database_test]
    async fn completes_the_content_request_of_a_downloaded_movie_matched_by_hand(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Amélie.mkv").await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Amélie").await;
        requests::request_content(&support::app_context(&db).await, user.id, amelie_id)
            .await
            .unwrap();
        // A Source downloaded it, and its file came in Unmatched
        support::finish_download(&db, amelie_id).await;

        match_by_hand(&db, media_file_id, &[amelie]).await.unwrap();
        requests::sync_content_requests_with_sources(&support::app_context(&db).await)
            .await
            .unwrap();

        let my_requests = requests::list_for_user(&db, user.id, Locale::EnUs)
            .await
            .unwrap();
        assert_eq!(my_requests.ready.len(), 1);
    }
}

mod delete_media_file {
    use super::*;

    #[database_test]
    async fn removes_the_media_file_with_its_tracks_but_not_its_parts(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Amélie.mkv").await;
        let kept = support::create_media_file(&db, source_id, "Brazil.mkv").await;
        let (_, amelie) = create_movie(&db, 194, "Amélie").await;
        support::hold_part(&db, media_file_id, amelie, 1).await;
        sqlx::query!(
            r#"
            WITH subtitle_file AS (
                INSERT INTO subtitle_files (media_file_id, path, size, modified_at, changed_at)
                VALUES ($1, 'Amélie.fr.srt', 1, now(), now())
            )
            INSERT INTO audio_tracks (
                media_file_id, stream_index, codec, is_default, is_commentary,
                is_audio_description
            )
            VALUES ($1, 1, 'eac3', true, false, false)
            "#,
            media_file_id as MediaFileId,
        )
        .execute(&db)
        .await
        .unwrap();

        media_files::delete_media_file(&support::app_context(&db).await, media_file_id)
            .await
            .unwrap();

        let page = page(&db, &every_file(), 1).await;
        assert_eq!(
            page.media_files
                .iter()
                .map(|media_file| media_file.id)
                .collect::<Vec<_>>(),
            [kept]
        );
        let left = sqlx::query!(
            r#"
            SELECT (SELECT count(*) FROM audio_tracks) AS "audio_tracks!",
                (SELECT count(*) FROM subtitle_files) AS "subtitle_files!",
                (SELECT count(*) FROM media_parts) AS "parts!"
            "#
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(
            (left.audio_tracks, left.subtitle_files, left.parts),
            (0, 0, 1)
        );
    }

    #[database_test]
    async fn refuses_a_media_file_that_doesnt_exist(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = removed_media_file(&db, source_id).await;

        let error =
            media_files::delete_media_file(&support::app_context(&db).await, media_file_id).await;

        assert!(matches!(
            error,
            Err(RemoveMediaFileError::MediaFileNotFound)
        ));
    }

    #[database_test]
    async fn tells_every_app_that_a_content_left_the_library(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Am\u{e9}lie.mkv").await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Am\u{e9}lie").await;
        support::hold_part(&db, media_file_id, amelie, 1).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::delete_media_file(&context, media_file_id)
            .await
            .unwrap();

        // The Movie has no file left: its Play or Request button offers Request once more
        let change = Change::Availability {
            content_id: amelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }

    #[database_test]
    async fn tells_every_app_about_the_content_even_when_another_file_holds_it(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let removed = support::create_media_file(&db, source_id, "Am\u{e9}lie.mkv").await;
        let kept = support::create_media_file(&db, source_id, "Am\u{e9}lie 4K.mkv").await;
        let (amelie_id, amelie) = create_movie(&db, 194, "Am\u{e9}lie").await;
        support::hold_part(&db, removed, amelie, 1).await;
        support::hold_part(&db, kept, amelie, 1).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::delete_media_file(&context, removed)
            .await
            .unwrap();

        // The Movie keeps a file, but the apps reload what it offers all the same
        let change = Change::Availability {
            content_id: amelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }
}
