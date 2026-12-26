//! The search of the Library's Content by title.

use std::num::NonZeroU32;

use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::preferences::Locale,
        contents::{self, ContentId, ContentType, CreditKind, SearchResults, SearchScope},
    },
};
use watch_club_test_macros::database_test;

use crate::support;

/// Saves a Content with this title in every Locale, brings it into the Library, and returns its ID.
async fn add_content(
    db: &Pool,
    content_type: ContentType,
    external_id: &str,
    title: &str,
) -> ContentId {
    let content_id = support::create_content(db, content_type, external_id, title, None).await;
    if content_type == ContentType::TvShow {
        support::add_episodes(db, content_id, &[(1, 1, "The Pilot")]).await;
    }
    support::add_to_library(db, content_id).await;
    content_id
}

/// Brings a Movie with each of these titles into the Library.
async fn add_movies(db: &Pool, titles: &[&str]) {
    for (index, title) in titles.iter().enumerate() {
        let external_id = (9_000_001 + index).to_string();
        add_content(db, ContentType::Movie, &external_id, title).await;
    }
}

/// Changes the Content's title and overview in the Locale.
async fn translate(db: &Pool, content_id: ContentId, locale: Locale, title: &str, overview: &str) {
    sqlx::query!(
        r#"
        UPDATE content_localizations
        SET title = $3, overview = $4
        WHERE content_id = $1 AND locale = $2
        "#,
        content_id as ContentId,
        locale as Locale,
        title,
        overview,
    )
    .execute(db)
    .await
    .unwrap();
}

/// Gives the Content these credits, in this order.
async fn add_credits(db: &Pool, content_id: ContentId, credits: &[(CreditKind, &str)]) {
    for (position, (kind, name)) in (0..).zip(credits) {
        sqlx::query!(
            r#"
            INSERT INTO content_credits (content_id, position, kind, name, external_ids)
            VALUES ($1, $2, $3, $4, '{}')
            "#,
            content_id as ContentId,
            position,
            *kind as CreditKind,
            name,
        )
        .execute(db)
        .await
        .unwrap();
    }
}

/// Returns a page of the search in the Library, in English.
async fn search_page(db: &Pool, query: &str, scope: SearchScope, page: u32) -> SearchResults {
    let page = NonZeroU32::new(page).unwrap();
    contents::search_in_library(db, query, scope, page, Locale::EnUs)
        .await
        .unwrap()
}

/// Returns the titles on the first page of the search in the Library, in English.
async fn found_titles(db: &Pool, query: &str, scope: SearchScope) -> Vec<String> {
    titles(search_page(db, query, scope, 1).await)
}

/// Returns the titles of the Movies on the first page of the search in the Library.
async fn found_movies(db: &Pool, query: &str) -> Vec<String> {
    found_titles(db, query, SearchScope::MoviesAndTvShows).await
}

fn titles(found: SearchResults) -> Vec<String> {
    found
        .results
        .into_iter()
        .map(|result| result.title)
        .collect()
}

#[database_test]
async fn finds_only_the_content_types_of_the_scope(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_content(&db, ContentType::Movie, "9000001", "Harbor").await;
    add_content(&db, ContentType::TvShow, "9000001", "Harbor Nights").await;
    add_content(&db, ContentType::SportsEvent, "ev-9000001", "Harbor Race").await;
    add_content(&db, ContentType::Book, "9100001", "Harbor Tales").await;

    let movies_and_tv_shows = found_titles(&db, "harbor", SearchScope::MoviesAndTvShows).await;
    let sports_events = found_titles(&db, "harbor", SearchScope::SportsEvents).await;
    let books = found_titles(&db, "harbor", SearchScope::Books).await;

    assert_eq!(movies_and_tv_shows, ["Harbor", "Harbor Nights"]);
    assert_eq!(sports_events, ["Harbor Race"]);
    assert_eq!(books, ["Harbor Tales"]);
}

#[database_test]
async fn finds_a_content_once_by_any_of_its_titles_with_its_texts_in_the_locale(db: PgPool) {
    let db = watch_club::db::instrument(db);
    // Its original title, which its French one repeats
    let title = "Le Voyage dans la Lune";
    let content_id = add_content(&db, ContentType::Movie, "9000001", title).await;
    let english = ("A Trip to the Moon", "Astronomers fly to the Moon.");
    let polish = ("Podróż na Księżyc", "Astronomowie lecą na Księżyc.");
    translate(&db, content_id, Locale::EnUs, english.0, english.1).await;
    translate(&db, content_id, Locale::PlPl, polish.0, polish.1).await;

    for query in ["voyage lune", "trip moon", "podroz"] {
        let found = search_page(&db, query, SearchScope::MoviesAndTvShows, 1).await;

        assert_eq!(found.results.len(), 1, "{query}");
        assert_eq!(found.results[0].title, english.0, "{query}");
        assert_eq!(
            found.results[0].overview.as_deref(),
            Some(english.1),
            "{query}"
        );
    }
}

#[database_test]
async fn finds_a_content_by_an_original_title_that_no_locale_has(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let content_id = add_content(&db, ContentType::Movie, "9000001", "Himmelskibet").await;
    for locale in [Locale::EnUs, Locale::FrFr, Locale::PlPl] {
        translate(&db, content_id, locale, "A Trip to Mars", "").await;
    }

    assert_eq!(found_movies(&db, "himmel").await, ["A Trip to Mars"]);
}

#[database_test]
async fn matches_the_start_of_words_in_any_order(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movies(&db, &["Man with a Movie Camera", "The Cameraman"]).await;

    assert_eq!(found_movies(&db, "man").await, ["Man with a Movie Camera"]);
    assert_eq!(
        found_movies(&db, "cam mov").await,
        ["Man with a Movie Camera"]
    );
    assert_eq!(
        found_movies(&db, "camera").await,
        ["The Cameraman", "Man with a Movie Camera"]
    );
}

#[database_test]
async fn matches_whatever_the_case_and_accents(db: PgPool) {
    let db = watch_club::db::instrument(db);
    // The last one's accent is a character of its own, after its letter
    let titles = [
        "Łódź Nocą",
        "Le Cœur du phare",
        "Человек с киноаппаратом",
        "Ade\u{301}lie",
    ];
    add_movies(&db, &titles).await;

    for (query, title) in [
        ("lodz", titles[0]),
        ("ŁÓDŹ", titles[0]),
        ("COEUR", titles[1]),
        ("cœur", titles[1]),
        ("ЧЕЛОВЕК кино", titles[2]),
        ("adelie", titles[3]),
        ("adélie", titles[3]),
        ("ade\u{301}lie", titles[3]),
    ] {
        assert_eq!(found_movies(&db, query).await, [title], "{query}");
    }
    // The accent doesn't split the word
    assert_eq!(found_movies(&db, "lie").await, Vec::<String>::new());
}

#[database_test]
async fn matches_nothing_unless_one_title_has_every_word(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let title = "Le Voyage dans la Lune";
    let content_id = add_content(&db, ContentType::Movie, "9000001", title).await;
    translate(&db, content_id, Locale::EnUs, "A Trip to the Moon", "").await;

    assert_eq!(found_movies(&db, "voyage mars").await, Vec::<String>::new());
    assert_eq!(found_movies(&db, "voyage moon").await, Vec::<String>::new());
}

#[database_test]
async fn separates_words_at_punctuation(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movies(&db, &["Don't Change Your Husband"]).await;

    assert_eq!(
        found_movies(&db, "don't").await,
        ["Don't Change Your Husband"]
    );
    assert_eq!(found_movies(&db, "dont").await, Vec::<String>::new());
}

#[database_test]
async fn matches_nothing_for_a_query_without_words(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movies(&db, &["The Kid"]).await;

    for query in ["", "  ", "!!!", "%", "_"] {
        assert!(found_movies(&db, query).await.is_empty(), "{query}");
    }
}

#[database_test]
async fn lists_the_shortest_matching_title_first(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movies(&db, &["The Kid Brother", "The Kid", "Kid Auto Races"]).await;

    assert_eq!(
        found_movies(&db, "kid").await,
        ["The Kid", "Kid Auto Races", "The Kid Brother"]
    );
}

#[database_test]
async fn pages_hold_20_results(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let numbered: Vec<_> = (10..31).map(|number| format!("Harbor {number}")).collect();
    let numbered: Vec<_> = numbered.iter().map(String::as_str).collect();
    add_movies(&db, &numbered).await;
    let scope = SearchScope::MoviesAndTvShows;

    let first = search_page(&db, "harbor", scope, 1).await;
    let second = search_page(&db, "harbor", scope, 2).await;
    let past_the_last = search_page(&db, "harbor", scope, 3).await;
    let furthest = search_page(&db, "harbor", scope, u32::MAX).await;

    assert_eq!(first.next_page, NonZeroU32::new(2));
    assert_eq!(second.next_page, None);
    assert_eq!([titles(first), titles(second)].concat(), numbered);
    assert_eq!(past_the_last, SearchResults::default());
    assert_eq!(furthest, SearchResults::default());
}

#[database_test]
async fn has_no_next_page_after_exactly_20_results(db: PgPool) {
    let db = watch_club::db::instrument(db);
    add_movies(&db, &["Harbor"; 20]).await;

    let found = search_page(&db, "harbor", SearchScope::MoviesAndTvShows, 1).await;

    assert_eq!(found.results.len(), 20);
    assert_eq!(found.next_page, None);
}

#[database_test]
async fn returns_a_sports_event_with_its_league_and_no_overview(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let title = "Toro Ávila vs Edgar Lindholm";
    let content_id = add_content(&db, ContentType::SportsEvent, "ev-9000001", title).await;
    translate(&db, content_id, Locale::EnUs, title, "Twelve rounds.").await;
    add_credits(&db, content_id, &[(CreditKind::League, "Boxing")]).await;

    let found = search_page(&db, "toro", SearchScope::SportsEvents, 1).await;

    assert_eq!(found.results[0].creators, ["Boxing"]);
    assert_eq!(found.results[0].overview, None);
}

#[database_test]
async fn returns_a_book_with_its_authors_and_illustrators_once_each(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let title = "Balthazar the Baker";
    let content_id = add_content(&db, ContentType::Book, "9100001", title).await;
    let credits = [
        (CreditKind::Narrator, "Ines Valcourt"),
        (CreditKind::Author, "Rémi Castellane"),
        (CreditKind::Illustrator, "Hugo Berthier"),
        (CreditKind::Illustrator, "Rémi Castellane"),
    ];
    add_credits(&db, content_id, &credits).await;

    let found = search_page(&db, "balthazar", SearchScope::Books, 1).await;

    assert_eq!(
        found.results[0].creators,
        ["Rémi Castellane", "Hugo Berthier"]
    );
}

#[database_test]
async fn returns_a_movie_without_its_director_and_actors(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let content_id = add_content(&db, ContentType::Movie, "9000001", "Harbor").await;
    let credits = [
        (CreditKind::Director, "Ines Valcourt"),
        (CreditKind::Actor, "Hugo Berthier"),
    ];
    add_credits(&db, content_id, &credits).await;

    let found = search_page(&db, "harbor", SearchScope::MoviesAndTvShows, 1).await;

    assert_eq!(found.results[0].creators, Vec::<String>::new());
}
