//! The Media Browser, through `library::media_files`: the Media Files it lists, how its search,
//! filters and sorts narrow and order them, its pages, matching a Media File by hand, correcting its
//! tracks, or removing it.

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
            LibrarySort,
            media_files::{
                self, CorrectTrackError, DetectedAudioTrack, DetectedTextTrack, HeldPart,
                MatchByHandError, MediaFileAudioTrack, MediaFileId, MediaFilePage, MediaFileQuery,
                MediaFileSort, MediaFileTextTrack, RemoveMediaFileError, SortDirection,
                TextTrackCorrection,
            },
            tracks::{AudioTrack, TextTrack, TrackId, VideoTrack},
        },
        requests,
        sources::SourceId,
    },
};
use watch_club_test_macros::database_test;

use super::{query, titles};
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

/// Returns the Media Browser's query of the files that match the search, the oldest first.
fn search(words: &str) -> MediaFileQuery {
    MediaFileQuery {
        search: words.to_owned(),
        direction: SortDirection::Ascending,
        ..every_file()
    }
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
        Some("2003-10-08"),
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
        Some("2017-03-07"),
    )
    .await;
    support::add_episodes(
        db,
        tv_show_id,
        &[(1, 1, "2:34:56"), (1, 2, "Keep the Lamps Lit")],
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
        support::create_media_file(&db, movies, "Adélie.mkv").await;
        support::create_media_file(&db, books, "Frankenstein.epub").await;
        support::create_media_file(&db, movies, "Brambles.mkv").await;
        let oldest_first = MediaFileQuery {
            direction: SortDirection::Ascending,
            ..every_file()
        };

        assert_eq!(
            paths(&db, &every_file()).await,
            ["Brambles.mkv", "Frankenstein.epub", "Adélie.mkv"]
        );
        assert_eq!(
            paths(&db, &oldest_first).await,
            ["Adélie.mkv", "Frankenstein.epub", "Brambles.mkv"]
        );
    }

    #[database_test]
    async fn lists_each_files_content_parts_and_tracks(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let episodes = create_tv_show(&db, 9_000_002, "Cinder Cove").await;
        let path = "Cinder Cove/Season 1/Cinder Cove S01E01-E02.mkv";
        let media_file_id = support::create_media_file(&db, source_id, path).await;
        support::hold_part(&db, media_file_id, episodes[1], 1).await;
        support::hold_part(&db, media_file_id, episodes[0], 1).await;
        sqlx::query!(
            r#"
            WITH video AS (
                UPDATE video_tracks
                SET codec = 'hevc', width = 3840, height = 2160, hdr_format = 'hdr10'
                WHERE media_file_id = $1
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
                VALUES ($1, 'Cinder Cove/Season 1/Cinder Cove S01E01-E02.fr.srt', 1, now(), now())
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
        assert_eq!(content.title, "Cinder Cove");
        assert_eq!(content.external_content_id.external_id(), "9000002");
        assert_eq!(
            media_file.parts,
            [
                HeldPart {
                    media_id: episodes[0],
                    group_number: Some(1),
                    number_in_group: Some(1),
                    title: Some("2:34:56".to_owned()),
                    number: 1,
                    name: None,
                },
                HeldPart {
                    media_id: episodes[1],
                    group_number: Some(1),
                    number_in_group: Some(2),
                    title: Some("Keep the Lamps Lit".to_owned()),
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
        let audio_tracks: Vec<&AudioTrack> = media_file
            .audio_tracks
            .iter()
            .map(|track| &track.track)
            .collect();
        assert_eq!(
            audio_tracks,
            [&AudioTrack {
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
                    Some("Cinder Cove/Season 1/Cinder Cove S01E01-E02.fr.srt")
                ),
            ]
        );
    }

    #[database_test]
    async fn keeps_the_files_whose_path_has_every_word_in_any_order_and_case(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        for path in [
            "The Paper Comet (1998)/The Paper Comet 1080p.mkv",
            "1080P/Paper Comet Returns.mkv",
            "The Paper Comet (1998)/The Paper Comet 720p.mkv",
            "Adélie (2003)/Adélie 1080p.mkv",
        ] {
            support::create_media_file(&db, source_id, path).await;
        }

        assert_eq!(
            paths(&db, &search(" comet  1080P ")).await,
            [
                "The Paper Comet (1998)/The Paper Comet 1080p.mkv",
                "1080P/Paper Comet Returns.mkv"
            ]
        );
    }

    #[database_test]
    async fn matches_percent_and_underscore_as_themselves(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        for path in [
            "100% Kettle.mkv",
            "1000 Kettles.mkv",
            "Ox_2009.mkv",
            "Ox 2009.mkv",
        ] {
            support::create_media_file(&db, source_id, path).await;
        }

        assert_eq!(paths(&db, &search("100%")).await, ["100% Kettle.mkv"]);
        assert_eq!(paths(&db, &search("ox_")).await, ["Ox_2009.mkv"]);
    }

    #[database_test]
    async fn finds_a_file_by_its_contents_title_in_the_locale(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let (paper_comet_id, paper_comet) = create_movie(&db, 9_000_001, "The Paper Comet").await;
        sqlx::query!(
            r#"
            UPDATE content_localizations
            SET title = 'La Comète de papier'
            WHERE content_id = $1 AND locale = 'fr-FR'
            "#,
            paper_comet_id as ContentId,
        )
        .execute(&db)
        .await
        .unwrap();
        let media_file_id = support::create_media_file(&db, source_id, "tpc.mkv").await;
        support::hold_part(&db, media_file_id, paper_comet, 1).await;

        let in_french = media_files::list(&db, &search("papier"), NonZeroU32::MIN, Locale::FrFr)
            .await
            .unwrap();
        let in_english = page(&db, &search("papier"), 1).await;

        assert_eq!(paths_of(&in_french), ["tpc.mkv"]);
        assert_eq!(in_french.total_count, 1);
        assert_eq!(paths_of(&in_english), Vec::<String>::new());
        assert_eq!(in_english.total_count, 0);
    }

    #[database_test]
    async fn finds_each_word_in_the_path_or_the_title(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let (_, paper_comet) = create_movie(&db, 9_000_001, "The Paper Comet").await;
        for path in ["TPC1080p.mkv", "TPC720p.mkv"] {
            let media_file_id = support::create_media_file(&db, source_id, path).await;
            support::hold_part(&db, media_file_id, paper_comet, 1).await;
        }

        assert_eq!(paths(&db, &search("1080p comet")).await, ["TPC1080p.mkv"]);
        assert_eq!(
            paths(&db, &search("1080p comet kettle")).await,
            Vec::<String>::new()
        );
    }

    #[database_test]
    async fn ignores_accents_in_the_path_and_the_title(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let (_, elan) = create_movie(&db, 9_000_001, "Élan").await;
        let media_file_id = support::create_media_file(&db, source_id, "Forêt.mkv").await;
        support::hold_part(&db, media_file_id, elan, 1).await;

        for words in ["foret elan", "FORÊT ÉLAN", "fôret èlan"] {
            assert_eq!(paths(&db, &search(words)).await, ["Forêt.mkv"], "{words}");
        }
    }

    #[database_test]
    async fn finds_and_counts_an_unmatched_file_only_by_its_path(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        support::create_media_file(&db, source_id, "Home video 1080p.mkv").await;

        let found = page(&db, &search("video 1080p"), 1).await;
        let not_found = page(&db, &search("video kettle"), 1).await;

        assert_eq!(paths_of(&found), ["Home video 1080p.mkv"]);
        assert_eq!((found.total_count, found.unmatched_count), (1, 1));
        assert_eq!(paths_of(&not_found), Vec::<String>::new());
        assert_eq!((not_found.total_count, not_found.unmatched_count), (0, 0));
    }

    #[database_test]
    async fn finds_and_counts_once_a_file_of_two_tv_show_episodes(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let episodes = create_tv_show(&db, 9_000_002, "Cinder Cove").await;
        let media_file_id = support::create_media_file(&db, source_id, "S01E01-E02.mkv").await;
        for episode in episodes {
            support::hold_part(&db, media_file_id, episode, 1).await;
        }

        let found = page(&db, &search("cinder"), 1).await;

        assert_eq!(paths_of(&found), ["S01E01-E02.mkv"]);
        assert_eq!((found.total_count, found.unmatched_count), (1, 0));
    }

    #[database_test]
    async fn keeps_a_sources_files_and_the_unmatched_ones_which_it_counts(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let radarr = support::create_filesystem_source(&db, MediaType::Movie).await;
        let other = support::create_filesystem_source(&db, MediaType::Movie).await;
        let (_, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        let matched = support::create_media_file(&db, radarr, "Adélie.mkv").await;
        support::hold_part(&db, matched, adelie, 1).await;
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

        assert_eq!(paths_of(&all), ["Home video.mkv", "Adélie.mkv"]);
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
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        let (_, brambles) = create_movie(&db, 9_000_006, "Brambles").await;
        sqlx::query!(
            r#"
            UPDATE content_localizations
            SET title = 'Le Phare d''Adélie Marchand'
            WHERE content_id = $1 AND locale = 'fr-FR'
            "#,
            adelie_id as ContentId,
        )
        .execute(&db)
        .await
        .unwrap();
        for (path, media_id) in [
            ("b/Adélie 720p.mkv", Some(adelie)),
            ("Movies/corvée.mkv", None),
            ("a/Adélie 1080p.mkv", Some(adelie)),
            ("Brambles.mkv", Some(brambles)),
            ("Zephyr Street.mkv", None),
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
                "a/Adélie 1080p.mkv",
                "b/Adélie 720p.mkv",
                "Brambles.mkv",
                "Movies/corvée.mkv",
                "Zephyr Street.mkv"
            ]
        );
        assert_eq!(
            paths(&db, &by_title(SortDirection::Descending)).await,
            [
                "Zephyr Street.mkv",
                "Movies/corvée.mkv",
                "Brambles.mkv",
                "b/Adélie 720p.mkv",
                "a/Adélie 1080p.mkv"
            ]
        );
        assert_eq!(
            paths_of(&in_french),
            [
                "Brambles.mkv",
                "Movies/corvée.mkv",
                "a/Adélie 1080p.mkv",
                "b/Adélie 720p.mkv",
                "Zephyr Street.mkv"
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
        let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Adélie").await;

        match_by_hand(&db, media_file_id, &[adelie]).await.unwrap();

        assert_eq!(held(&db, media_file_id).await, [(adelie, 1)]);
        let joined_today = sqlx::query_scalar!(
            r#"
            SELECT added_to_library_at > now() - interval '1 minute' AS "joined_today!"
            FROM contents
            WHERE id = $1
            "#,
            adelie_id as ContentId,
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
        let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::match_by_hand(&context, media_file_id, &BTreeSet::from([adelie]))
            .await
            .unwrap();

        // Its Play or Request button now offers Play, to every User
        let change = Change::Availability {
            content_id: adelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }

    #[database_test]
    async fn tells_every_app_about_a_content_that_was_in_the_library_already(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Ad\u{e9}lie 4K.mkv").await;
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Ad\u{e9}lie").await;
        // Another file brought it into the Library, so it only gets its date once
        support::add_to_library(&db, adelie_id).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::match_by_hand(&context, media_file_id, &BTreeSet::from([adelie]))
            .await
            .unwrap();

        // What it offers changed all the same: another file plays it now
        let change = Change::Availability {
            content_id: adelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }

    #[database_test]
    async fn matches_a_video_to_two_tv_show_episodes(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id = support::create_media_file(&db, source_id, "Pilot.mkv").await;
        let episodes = create_tv_show(&db, 9_000_002, "Cinder Cove").await;

        match_by_hand(&db, media_file_id, &episodes).await.unwrap();

        let mut expected = vec![(episodes[0], 1), (episodes[1], 1)];
        expected.sort();
        assert_eq!(held(&db, media_file_id).await, expected);
    }

    #[database_test]
    async fn replaces_the_parts_of_a_matched_file_whose_old_content_leaves_browse(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Brambles.mkv").await;
        let (_, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        let (_, brambles) = create_movie(&db, 9_000_006, "Brambles").await;
        support::hold_part(&db, media_file_id, adelie, 1).await;

        match_by_hand(&db, media_file_id, &[brambles])
            .await
            .unwrap();

        assert_eq!(held(&db, media_file_id).await, [(brambles, 1)]);
        let movies = query(ContentType::Movie, LibrarySort::Title);
        assert_eq!(titles(&db, &movies).await, ["Brambles"]);
    }

    #[database_test]
    async fn tells_every_app_about_the_content_the_file_leaves(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Brambles.mkv").await;
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        let (brambles_id, brambles) = create_movie(&db, 9_000_006, "Brambles").await;
        let (zephyr_street_id, _) = create_movie(&db, 9_000_007, "Zephyr Street").await;
        // The only file the first Movie had, which the match gives to the other one
        support::hold_part(&db, media_file_id, adelie, 1).await;
        let changes = Box::pin(context.changes.subscribe(&user));

        media_files::match_by_hand(&context, media_file_id, &BTreeSet::from([brambles]))
            .await
            .unwrap();

        // A change of our own ends the stream, so a missing one fails rather than waits for it
        let last_change = Change::Availability {
            content_id: zephyr_street_id,
        };
        context.changes.publish(last_change, Audience::Everyone);
        let published: Vec<Change> = changes
            .take_while(|change| std::future::ready(*change != last_change))
            .collect()
            .await;

        // One Movie plays now, the other has no file left: both buttons changed
        assert_eq!(published.len(), 2);
        assert!(published.contains(&Change::Availability {
            content_id: brambles_id,
        }));
        assert!(published.contains(&Change::Availability {
            content_id: adelie_id,
        }));
    }

    #[database_test]
    async fn creates_the_first_part_of_a_sports_event_that_has_none(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::SportsEvent).await;
        let media_file_id = support::create_media_file(&db, source_id, "ICF 112.mkv").await;
        let icf_112 = support::create_content(
            &db,
            ContentType::SportsEvent,
            "ev-9000002",
            "ICF 112",
            Some("2024-05-11"),
        )
        .await;
        let media_id = support::media_ids(&db, icf_112).await[0];

        match_by_hand(&db, media_file_id, &[media_id])
            .await
            .unwrap();

        assert_eq!(held(&db, media_file_id).await, [(media_id, 1)]);
    }

    #[database_test]
    async fn leaves_a_file_matched_to_no_media_unmatched(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
        let (_, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        support::hold_part(&db, media_file_id, adelie, 1).await;

        match_by_hand(&db, media_file_id, &[]).await.unwrap();

        assert_eq!(held(&db, media_file_id).await, []);
    }

    #[database_test]
    async fn refuses_media_of_another_media_type_than_the_sources(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let sonarr = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id = support::create_media_file(&db, sonarr, "Pilot.mkv").await;
        let episodes = create_tv_show(&db, 9_000_002, "Cinder Cove").await;
        support::hold_part(&db, media_file_id, episodes[0], 1).await;
        let (_, adelie) = create_movie(&db, 9_000_001, "Adélie").await;

        let error = match_by_hand(&db, media_file_id, &[adelie]).await;

        assert!(matches!(error, Err(MatchByHandError::UnsuitableMedia)));
        assert_eq!(held(&db, media_file_id).await, [(episodes[0], 1)]);
    }

    #[database_test]
    async fn refuses_episodes_of_two_tv_shows_and_a_media_that_doesnt_exist(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::TvShowEpisode).await;
        let media_file_id = support::create_media_file(&db, source_id, "Pilot.mkv").await;
        let cinder_cove = create_tv_show(&db, 9_000_002, "Cinder Cove").await;
        let driftwood = create_tv_show(&db, 9_000_008, "Driftwood").await;
        let gone = create_tv_show(&db, 1, "Gone").await;
        sqlx::query!("DELETE FROM media WHERE id = $1", gone[0] as MediaId)
            .execute(&db)
            .await
            .unwrap();

        let two_tv_shows = match_by_hand(&db, media_file_id, &[cinder_cove[0], driftwood[0]]).await;
        let gone_media = match_by_hand(&db, media_file_id, &[cinder_cove[0], gone[0]]).await;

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
        let (_, adelie) = create_movie(&db, 9_000_001, "Adélie").await;

        let error = match_by_hand(&db, media_file_id, &[adelie]).await;

        assert!(matches!(error, Err(MatchByHandError::MediaFileNotFound)));
    }

    #[database_test]
    async fn completes_the_content_request_of_a_downloaded_movie_matched_by_hand(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "remy").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        support::request_content(&db, user.id, adelie_id).await;
        // A Source downloaded it, and its file came in Unmatched
        support::finish_download(&db, adelie_id).await;

        match_by_hand(&db, media_file_id, &[adelie]).await.unwrap();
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
        let media_file_id = support::create_media_file(&db, source_id, "Adélie.mkv").await;
        let kept = support::create_media_file(&db, source_id, "Brambles.mkv").await;
        let (_, adelie) = create_movie(&db, 9_000_001, "Adélie").await;
        support::hold_part(&db, media_file_id, adelie, 1).await;
        sqlx::query!(
            r#"
            WITH subtitle_file AS (
                INSERT INTO subtitle_files (media_file_id, path, size, modified_at, changed_at)
                VALUES ($1, 'Adélie.fr.srt', 1, now(), now())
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
        let media_file_id = support::create_media_file(&db, source_id, "Ad\u{e9}lie.mkv").await;
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Ad\u{e9}lie").await;
        support::hold_part(&db, media_file_id, adelie, 1).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::delete_media_file(&context, media_file_id)
            .await
            .unwrap();

        // The Movie has no file left: its Play or Request button offers Request once more
        let change = Change::Availability {
            content_id: adelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }

    #[database_test]
    async fn tells_every_app_about_the_content_even_when_another_file_holds_it(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let user = support::create_user(&db, "ada").await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let removed = support::create_media_file(&db, source_id, "Ad\u{e9}lie.mkv").await;
        let kept = support::create_media_file(&db, source_id, "Ad\u{e9}lie 4K.mkv").await;
        let (adelie_id, adelie) = create_movie(&db, 9_000_001, "Ad\u{e9}lie").await;
        support::hold_part(&db, removed, adelie, 1).await;
        support::hold_part(&db, kept, adelie, 1).await;
        let mut changes = Box::pin(context.changes.subscribe(&user));

        media_files::delete_media_file(&context, removed)
            .await
            .unwrap();

        // The Movie keeps a file, but the apps reload what it offers all the same
        let change = Change::Availability {
            content_id: adelie_id,
        };
        assert_eq!(changes.next().await, Some(change));
    }
}

/// Returns the Audio Tracks and the Text Tracks of the Media File, as the Media Browser lists them.
async fn listed_tracks(
    db: &Pool,
    media_file_id: MediaFileId,
) -> (Vec<MediaFileAudioTrack>, Vec<MediaFileTextTrack>) {
    let page = page(db, &every_file(), 1).await;
    let media_file = page
        .media_files
        .into_iter()
        .find(|media_file| media_file.id == media_file_id)
        .unwrap();
    (media_file.audio_tracks, media_file.text_tracks)
}

/// Saves a video with an Audio Track and a Text Track, both detected in this language, if any.
async fn create_video_in(db: &Pool, language: Option<&str>) -> (MediaFileId, TrackId, TrackId) {
    let source_id = support::create_filesystem_source(db, MediaType::Movie).await;
    let media_file_id = support::create_media_file(db, source_id, "Sandglass.mkv").await;
    support::create_tracks(db, media_file_id, 1080, &["en"], &["en"]).await;
    sqlx::query!(
        r#"
        WITH audio AS (UPDATE audio_tracks SET language = $2 WHERE media_file_id = $1)
        UPDATE text_tracks SET language = $2 WHERE media_file_id = $1
        "#,
        media_file_id as MediaFileId,
        language,
    )
    .execute(db)
    .await
    .unwrap();
    let (audio, text) = listed_tracks(db, media_file_id).await;
    (media_file_id, audio[0].id, text[0].id)
}

mod correct_audio_track {
    use super::*;

    /// Returns the language that the only correction of an Audio Track holds.
    async fn saved_correction(db: &Pool) -> Option<String> {
        sqlx::query_scalar!("SELECT corrected_language FROM audio_tracks")
            .fetch_one(db)
            .await
            .unwrap()
    }

    #[database_test]
    async fn corrects_the_language_and_keeps_what_was_detected(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, track_id, _) = create_video_in(&db, Some("en")).await;

        // The second one replaces the first
        for language in ["sv", "da"] {
            media_files::correct_audio_track(&db, media_file_id, track_id, Some(language))
                .await
                .unwrap();

            let (audio, _) = listed_tracks(&db, media_file_id).await;
            assert_eq!(audio[0].id, track_id);
            assert_eq!(audio[0].track.language.as_deref(), Some(language));
            assert_eq!(
                audio[0].detected,
                DetectedAudioTrack {
                    language: Some("en".to_owned())
                }
            );
        }
    }

    #[database_test]
    async fn saves_a_language_however_its_written_unless_it_was_detected(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, track_id, _) = create_video_in(&db, Some("fr")).await;

        for (language, saved) in [
            (Some("dan"), Some("da")),
            (Some("fre"), None),
            (Some("pt-br"), Some("pt-BR")),
            // Goes back to what was detected
            (None, None),
        ] {
            media_files::correct_audio_track(&db, media_file_id, track_id, language)
                .await
                .unwrap();

            assert_eq!(
                saved_correction(&db).await.as_deref(),
                saved,
                "{language:?}"
            );
        }
    }

    #[database_test]
    async fn refuses_a_language_that_isnt_one(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, track_id, _) = create_video_in(&db, Some("en")).await;

        for language in ["xx", "und", "", "Danish"] {
            let corrected =
                media_files::correct_audio_track(&db, media_file_id, track_id, Some(language))
                    .await;

            assert!(
                matches!(corrected, Err(CorrectTrackError::UnknownLanguage)),
                "{language}"
            );
        }
        assert_eq!(saved_correction(&db).await, None);
    }

    #[database_test]
    async fn refuses_a_track_of_another_file_or_kind(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, track_id, text_track_id) = create_video_in(&db, Some("en")).await;
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let other_file = support::create_media_file(&db, source_id, "Brambles.mkv").await;

        for (media_file_id, track_id) in [(other_file, track_id), (media_file_id, text_track_id)] {
            let corrected =
                media_files::correct_audio_track(&db, media_file_id, track_id, Some("da")).await;

            assert!(matches!(corrected, Err(CorrectTrackError::TrackNotFound)));
        }
        assert_eq!(saved_correction(&db).await, None);
    }

    #[database_test]
    async fn refuses_a_track_that_is_being_deleted(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, track_id, _) = create_video_in(&db, Some("en")).await;
        // As an import that reads its file again does, and a removal of the file
        let mut deletion = db.begin().await.unwrap();
        sqlx::query!("DELETE FROM audio_tracks")
            .execute(&mut deletion)
            .await
            .unwrap();

        let (corrected, ()) = tokio::join!(
            media_files::correct_audio_track(&db, media_file_id, track_id, Some("da")),
            async {
                support::wait_for_a_blocked_query(&db).await;
                deletion.commit().await.unwrap();
            },
        );

        assert!(matches!(corrected, Err(CorrectTrackError::TrackNotFound)));
    }

    #[database_test]
    async fn gives_versions_and_downloads_the_corrected_languages(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let source_id = support::create_filesystem_source(&db, MediaType::Movie).await;
        let media_file_id = support::create_media_file(&db, source_id, "Sandglass.mkv").await;
        support::create_tracks(&db, media_file_id, 1080, &["en", "fr", "da"], &[]).await;
        let (audio, _) = listed_tracks(&db, media_file_id).await;

        // Two tracks are then in Danish, which the summary lists once
        media_files::correct_audio_track(&db, media_file_id, audio[0].id, Some("da"))
            .await
            .unwrap();

        let mut transaction = db.begin().await.unwrap();
        let summaries = media_files::list_video_summaries(&mut transaction, &[media_file_id])
            .await
            .unwrap();
        assert_eq!(summaries[&media_file_id].audio_languages, ["da", "fr"]);
    }
}

mod correct_text_track {
    use super::*;

    fn correction(language: Option<&str>, is_forced: bool, is_sdh: bool) -> TextTrackCorrection {
        TextTrackCorrection {
            language: language.map(str::to_owned),
            is_forced,
            is_sdh,
        }
    }

    /// Returns the details that the only correction of a Text Track holds.
    async fn saved_correction(db: &Pool) -> (Option<String>, Option<bool>, Option<bool>) {
        let row = sqlx::query!(
            "SELECT corrected_language, corrected_is_forced, corrected_is_sdh FROM text_tracks"
        )
        .fetch_one(db)
        .await
        .unwrap();
        (
            row.corrected_language,
            row.corrected_is_forced,
            row.corrected_is_sdh,
        )
    }

    #[database_test]
    async fn corrects_the_details_and_keeps_what_was_detected(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, _, track_id) = create_video_in(&db, Some("en")).await;

        media_files::correct_text_track(
            &db,
            media_file_id,
            track_id,
            &correction(Some("da"), true, true),
        )
        .await
        .unwrap();

        let (_, text) = listed_tracks(&db, media_file_id).await;
        assert_eq!(text[0].id, track_id);
        assert_eq!(text[0].track.language.as_deref(), Some("da"));
        assert!(text[0].track.is_forced && text[0].track.is_sdh);
        assert_eq!(
            text[0].detected,
            DetectedTextTrack {
                language: Some("en".to_owned()),
                is_forced: false,
                is_sdh: false,
            }
        );
    }

    #[database_test]
    async fn saves_only_what_differs_from_what_was_detected(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, _, track_id) = create_video_in(&db, Some("en")).await;

        for (corrected, saved) in [
            (
                correction(Some("da"), false, true),
                (Some("da".to_owned()), None, Some(true)),
            ),
            // The language goes back, and SDH stays
            (
                correction(Some("eng"), false, true),
                (None, None, Some(true)),
            ),
            (correction(None, false, false), (None, None, None)),
        ] {
            media_files::correct_text_track(&db, media_file_id, track_id, &corrected)
                .await
                .unwrap();

            assert_eq!(saved_correction(&db).await, saved, "{corrected:?}");
        }
    }

    #[database_test]
    async fn marks_a_track_without_a_language_as_sdh(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, _, track_id) = create_video_in(&db, None).await;

        media_files::correct_text_track(
            &db,
            media_file_id,
            track_id,
            &correction(None, false, true),
        )
        .await
        .unwrap();

        let (_, text) = listed_tracks(&db, media_file_id).await;
        assert_eq!(text[0].track.language, None);
        assert!(text[0].track.is_sdh);
    }

    #[database_test]
    async fn refuses_an_unknown_language_and_a_track_of_another_kind(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let (media_file_id, audio_track_id, track_id) = create_video_in(&db, Some("en")).await;

        let in_unknown_language = media_files::correct_text_track(
            &db,
            media_file_id,
            track_id,
            &correction(Some("xx"), true, true),
        )
        .await;
        let of_another_kind = media_files::correct_text_track(
            &db,
            media_file_id,
            audio_track_id,
            &correction(Some("da"), true, true),
        )
        .await;

        assert!(matches!(
            in_unknown_language,
            Err(CorrectTrackError::UnknownLanguage)
        ));
        assert!(matches!(
            of_another_kind,
            Err(CorrectTrackError::TrackNotFound)
        ));
        assert_eq!(saved_correction(&db).await, (None, None, None));
    }
}
