//! Browse, through `domain::library`: the Content it lists, in which order, how its filters narrow
//! it, its pages, and the choices of its filters.

mod media_files;

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::{ContentId, ContentType, Genre},
        library::{self, BrowseQuery, FilterChoices, LibraryPage, LibrarySort},
    },
};
use watch_club_test_macros::database_test;

use crate::support;

/// A Content to save, with what Browse filters and sorts it by.
#[derive(Clone, Copy)]
struct Facts<'a> {
    release_date: Option<&'a str>,
    genres: &'a [Genre],
    rating: Option<f32>,
    original_language: Option<&'a str>,
}

/// A Content without any of the facts Browse filters and sorts by.
const NO_FACTS: Facts = Facts {
    release_date: None,
    genres: &[],
    rating: None,
    original_language: None,
};

/// Returns Browse's query of the Content Type, unfiltered, in the order.
fn query(content_type: ContentType, sort: LibrarySort) -> BrowseQuery {
    BrowseQuery {
        content_type,
        genres: Vec::new(),
        decades: Vec::new(),
        original_languages: Vec::new(),
        min_rating: None,
        sort,
    }
}

/// Saves a Content of the type with these facts, whose External ID is a number, and returns its ID.
/// A TV Show gets two TV Show Episodes.
async fn create(
    db: &Pool,
    content_type: ContentType,
    external_id: u32,
    title: &str,
    facts: Facts<'_>,
) -> ContentId {
    let content_id = support::create_content(
        db,
        content_type,
        &external_id.to_string(),
        title,
        facts.release_date,
    )
    .await;
    sqlx::query!(
        r#"
        UPDATE contents
        SET genres = $2, rating = $3, original_language = $4
        WHERE id = $1
        "#,
        content_id as ContentId,
        facts.genres as &[Genre],
        facts.rating,
        facts.original_language,
    )
    .execute(db)
    .await
    .unwrap();
    if content_type == ContentType::TvShow {
        sqlx::query!(
            r#"
            INSERT INTO media (content_id, media_type, group_number, number_in_group)
            VALUES ($1, 'tv_show_episode', 1, 1), ($1, 'tv_show_episode', 1, 2)
            "#,
            content_id as ContentId,
        )
        .execute(db)
        .await
        .unwrap();
    }
    content_id
}

/// Saves a Content of the type with these facts, brings it into the Library, and returns its ID.
async fn add(
    db: &Pool,
    content_type: ContentType,
    external_id: u32,
    title: &str,
    facts: Facts<'_>,
) -> ContentId {
    let content_id = create(db, content_type, external_id, title, facts).await;
    support::add_to_library(db, content_id).await;
    content_id
}

/// Saves a Movie with these facts, brings it into the Library, and returns its ID.
async fn add_movie(db: &Pool, external_id: u32, title: &str, facts: Facts<'_>) -> ContentId {
    add(db, ContentType::Movie, external_id, title, facts).await
}

/// Returns the page of Browse after the Content, in English.
async fn page(db: &Pool, query: &BrowseQuery, after: Option<ContentId>) -> LibraryPage {
    library::browse(db, query, after, Locale::EnUs)
        .await
        .unwrap()
}

/// Returns the titles of Browse's first page, in English.
async fn titles(db: &Pool, query: &BrowseQuery) -> Vec<String> {
    titles_of(&page(db, query, None).await)
}

fn titles_of(page: &LibraryPage) -> Vec<String> {
    page.contents
        .iter()
        .map(|content| content.title.clone())
        .collect()
}

#[database_test]
async fn lists_the_content_types_contents_in_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movie(&db, 1, "Amélie", NO_FACTS).await;
    // Opened, but without a Media File
    create(&db, ContentType::Movie, 2, "Brazil", NO_FACTS).await;
    add(&db, ContentType::TvShow, 3, "Chernobyl", NO_FACTS).await;

    assert_eq!(
        titles(&db, &query(ContentType::Movie, LibrarySort::RecentlyAdded)).await,
        ["Amélie"]
    );
}

#[database_test]
async fn lists_a_tv_show_once_a_file_holds_one_of_its_episodes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add(&db, ContentType::TvShow, 1, "Chernobyl", NO_FACTS).await;
    create(&db, ContentType::TvShow, 2, "Dark", NO_FACTS).await;

    assert_eq!(
        titles(&db, &query(ContentType::TvShow, LibrarySort::RecentlyAdded)).await,
        ["Chernobyl"]
    );
}

#[database_test]
async fn lists_the_books_in_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add(&db, ContentType::Book, 1, "Dune", NO_FACTS).await;

    let page = page(
        &db,
        &query(ContentType::Book, LibrarySort::RecentlyAdded),
        None,
    )
    .await;

    assert_eq!(titles_of(&page), ["Dune"]);
    assert_eq!(page.next_after, None);
}

#[database_test]
async fn sorts_the_latest_to_join_the_library_first(db: PgPool) {
    let db = watch_club::db::instrument(db);
    for (external_id, title) in [(1, "Amélie"), (2, "Brazil"), (3, "Caché")] {
        add_movie(&db, external_id, title, NO_FACTS).await;
    }

    assert_eq!(
        titles(&db, &query(ContentType::Movie, LibrarySort::RecentlyAdded)).await,
        ["Caché", "Brazil", "Amélie"]
    );
}

#[database_test]
async fn sorts_by_rating_and_by_release_date_with_the_contents_without_them_last(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let amelie = Facts {
        release_date: Some("2001-04-25"),
        rating: Some(7.5),
        ..NO_FACTS
    };
    let caché = Facts {
        release_date: Some("2005-10-05"),
        rating: Some(8.1),
        ..NO_FACTS
    };
    let delicatessen = Facts {
        release_date: Some("1991-04-17"),
        rating: Some(6.9),
        ..NO_FACTS
    };
    add_movie(&db, 1, "Amélie", amelie).await;
    add_movie(&db, 2, "Brazil", NO_FACTS).await;
    add_movie(&db, 3, "Caché", caché).await;
    add_movie(&db, 4, "Delicatessen", delicatessen).await;

    let sorted = async |sort| titles(&db, &query(ContentType::Movie, sort)).await;
    assert_eq!(
        sorted(LibrarySort::BestRated).await,
        ["Caché", "Amélie", "Delicatessen", "Brazil"]
    );
    assert_eq!(
        sorted(LibrarySort::Newest).await,
        ["Caché", "Amélie", "Delicatessen", "Brazil"]
    );
    assert_eq!(
        sorted(LibrarySort::Oldest).await,
        ["Delicatessen", "Amélie", "Caché", "Brazil"]
    );
}

#[database_test]
async fn sorts_by_title_case_and_accents_aside(db: PgPool) {
    let db = watch_club::db::instrument(db);
    for (external_id, title) in [(1, "Zodiac"), (2, "eve"), (3, "Élite"), (4, "Eden")] {
        add_movie(&db, external_id, title, NO_FACTS).await;
    }

    assert_eq!(
        titles(&db, &query(ContentType::Movie, LibrarySort::Title)).await,
        ["Eden", "Élite", "eve", "Zodiac"]
    );
}

#[database_test]
async fn sorts_by_the_titles_in_the_users_locale(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let amelie = add_movie(&db, 1, "Amélie", NO_FACTS).await;
    add_movie(&db, 2, "Brazil", NO_FACTS).await;
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = 'Le Fabuleux Destin d''Amélie Poulain'
        WHERE content_id = $1 AND locale = 'fr-FR'
        "#,
        amelie as ContentId,
    )
    .execute(&db)
    .await
    .unwrap();

    let in_french = library::browse(
        &db,
        &query(ContentType::Movie, LibrarySort::Title),
        None,
        Locale::FrFr,
    )
    .await
    .unwrap();

    assert_eq!(
        titles_of(&in_french),
        ["Brazil", "Le Fabuleux Destin d'Amélie Poulain"]
    );
}

#[database_test]
async fn keeps_the_contents_with_any_of_a_filters_choices(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let amelie = Facts {
        release_date: Some("2001-04-25"),
        genres: &[Genre::Comedy, Genre::Romance],
        original_language: Some("fr"),
        ..NO_FACTS
    };
    let brazil = Facts {
        release_date: Some("1985-02-20"),
        genres: &[Genre::Drama, Genre::ScienceFiction],
        original_language: Some("en"),
        ..NO_FACTS
    };
    let caché = Facts {
        release_date: Some("2005-10-05"),
        genres: &[Genre::Thriller],
        original_language: Some("fr"),
        ..NO_FACTS
    };
    add_movie(&db, 1, "Amélie", amelie).await;
    add_movie(&db, 2, "Brazil", brazil).await;
    add_movie(&db, 3, "Caché", caché).await;
    add_movie(&db, 4, "Delicatessen", NO_FACTS).await;
    let all = query(ContentType::Movie, LibrarySort::Title);

    let by_genre = BrowseQuery {
        genres: vec![Genre::Comedy, Genre::Drama],
        ..all.clone()
    };
    let by_decade = BrowseQuery {
        decades: vec![1980, 2000],
        ..all.clone()
    };
    let by_language = BrowseQuery {
        original_languages: vec!["fr".to_owned(), "de".to_owned()],
        ..all.clone()
    };
    assert_eq!(titles(&db, &by_genre).await, ["Amélie", "Brazil"]);
    assert_eq!(titles(&db, &by_decade).await, ["Amélie", "Brazil", "Caché"]);
    assert_eq!(titles(&db, &by_language).await, ["Amélie", "Caché"]);
}

#[database_test]
async fn keeps_the_contents_rated_at_least_the_minimum(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movie(
        &db,
        1,
        "Amélie",
        Facts {
            rating: Some(7.0),
            ..NO_FACTS
        },
    )
    .await;
    add_movie(
        &db,
        2,
        "Brazil",
        Facts {
            rating: Some(6.9),
            ..NO_FACTS
        },
    )
    .await;
    add_movie(&db, 3, "Caché", NO_FACTS).await;

    let rated_7 = BrowseQuery {
        min_rating: Some(7),
        ..query(ContentType::Movie, LibrarySort::Title)
    };
    assert_eq!(titles(&db, &rated_7).await, ["Amélie"]);
}

#[database_test]
async fn keeps_the_contents_that_match_every_filter(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let matching = Facts {
        release_date: Some("1995-05-31"),
        genres: &[Genre::Drama],
        rating: Some(8.0),
        original_language: Some("fr"),
    };
    add_movie(&db, 1, "La Haine", matching).await;
    let others = [
        Facts {
            rating: Some(6.0),
            ..matching
        },
        Facts {
            release_date: Some("2005-10-05"),
            ..matching
        },
        Facts {
            genres: &[Genre::Comedy],
            ..matching
        },
        Facts {
            original_language: Some("en"),
            ..matching
        },
    ];
    for (external_id, facts) in (2..).zip(others) {
        add_movie(&db, external_id, "Another", facts).await;
    }

    let filtered = BrowseQuery {
        content_type: ContentType::Movie,
        genres: vec![Genre::Drama],
        decades: vec![1990],
        original_languages: vec!["fr".to_owned()],
        min_rating: Some(7),
        sort: LibrarySort::RecentlyAdded,
    };
    assert_eq!(titles(&db, &filtered).await, ["La Haine"]);
}

#[database_test]
async fn pages_through_the_library_after_the_last_content_of_each_page(db: PgPool) {
    let db = watch_club::db::instrument(db);
    // The same release date, so that only their IDs order them
    let facts = Facts {
        release_date: Some("2001-04-25"),
        ..NO_FACTS
    };
    let mut content_ids = Vec::new();
    for external_id in 1..=41 {
        content_ids.push(add_movie(&db, external_id, "Amélie", facts).await);
    }
    let newest = query(ContentType::Movie, LibrarySort::Newest);

    let first_page = page(&db, &newest, None).await;
    let second_page = page(&db, &newest, first_page.next_after).await;

    assert_eq!(first_page.contents.len(), 40);
    assert_eq!(
        first_page.next_after,
        first_page.contents.last().map(|content| content.id)
    );
    assert_eq!(second_page.contents.len(), 1);
    assert_eq!(second_page.next_after, None);
    let mut listed: Vec<ContentId> = first_page
        .contents
        .iter()
        .chain(&second_page.contents)
        .map(|content| content.id)
        .collect();
    listed.sort_by_key(ToString::to_string);
    content_ids.sort_by_key(ToString::to_string);
    assert_eq!(listed, content_ids);
}

#[database_test]
async fn has_no_next_page_after_a_full_last_page(db: PgPool) {
    let db = watch_club::db::instrument(db);
    for external_id in 1..=40 {
        add_movie(&db, external_id, "Amélie", NO_FACTS).await;
    }

    let page = page(&db, &query(ContentType::Movie, LibrarySort::Title), None).await;

    assert_eq!(page.contents.len(), 40);
    assert_eq!(page.next_after, None);
}

#[database_test]
async fn pages_after_a_content_that_browse_doesnt_list(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movie(&db, 1, "Amélie", NO_FACTS).await;
    add_movie(&db, 2, "Caché", NO_FACTS).await;
    // Not in the Library, as when the filters changed since the page before
    let brazil = create(&db, ContentType::Movie, 3, "Brazil", NO_FACTS).await;

    let page = page(
        &db,
        &query(ContentType::Movie, LibrarySort::Title),
        Some(brazil),
    )
    .await;

    assert_eq!(titles_of(&page), ["Caché"]);
}

#[database_test]
async fn has_an_empty_page_after_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movie(&db, 1, "Amélie", NO_FACTS).await;
    let unknown = create(&db, ContentType::Movie, 2, "Brazil", NO_FACTS).await;
    sqlx::query!("DELETE FROM contents WHERE id = $1", unknown as ContentId)
        .execute(&db)
        .await
        .unwrap();

    let page = page(
        &db,
        &query(ContentType::Movie, LibrarySort::RecentlyAdded),
        Some(unknown),
    )
    .await;

    assert_eq!(titles_of(&page), Vec::<String>::new());
    assert_eq!(page.next_after, None);
}

#[database_test]
async fn offers_the_genres_decades_and_languages_of_the_content_types_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let movies = [
        ("1995-05-31", [Genre::Drama, Genre::Crime].as_slice(), "fr"),
        ("2001-04-25", &[Genre::Comedy, Genre::Drama], "fr"),
        ("1999-10-15", &[Genre::Drama], "en"),
    ];
    for (external_id, (release_date, genres, language)) in (1..).zip(movies) {
        let facts = Facts {
            release_date: Some(release_date),
            genres,
            rating: None,
            original_language: Some(language),
        };
        add_movie(&db, external_id, "Movie", facts).await;
    }
    let western = Facts {
        release_date: Some("1952-07-24"),
        genres: &[Genre::Western],
        rating: None,
        original_language: Some("de"),
    };
    create(&db, ContentType::Movie, 4, "Not in the Library", western).await;
    add(&db, ContentType::TvShow, 5, "Another Content Type", western).await;
    add_movie(&db, 6, "Without a fact", NO_FACTS).await;

    let choices = library::filter_choices(&db, ContentType::Movie)
        .await
        .unwrap();

    assert_eq!(
        choices,
        FilterChoices {
            genres: vec![Genre::Drama, Genre::Comedy, Genre::Crime],
            decades: vec![2000, 1990],
            original_languages: vec!["fr".to_owned(), "en".to_owned()],
        }
    );
}
