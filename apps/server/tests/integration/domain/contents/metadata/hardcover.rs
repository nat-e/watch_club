use std::num::NonZeroU32;

use jiff::civil::date;
use secrecy::SecretString;
use serde_json::{Value, json};
use watch_club::domain::contents::{
    CreditKind, ExternalContentId, Image, ImageSource, MediaType, SearchResult,
    metadata::{Hardcover, HardcoverId},
};
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{body_partial_json, body_string_contains, header, method, path},
};

use crate::support::{
    self, FakeHardcover,
    fake_hardcover::{TOKEN, fixture},
};

/// Returns Hardcover's answer to a search that found `found` Books, with these on its page.
fn search_page(found: u32, documents: &[Value]) -> Value {
    let hits: Vec<_> = documents
        .iter()
        .map(|document| json!({"document": document}))
        .collect();
    json!({"data": {"search": {"results": {"found": found, "page": 1, "hits": hits}}}})
}

/// Returns a Book in Hardcover's search results with this ID and title, and nothing else.
fn book(id: u32, title: &str) -> Value {
    json!({
        "id": id.to_string(),
        "title": title,
        "release_year": null,
        "release_date": null,
        "description": null,
        "image": {"url": null, "width": null, "height": null, "color": null},
        "contributions": [],
    })
}

#[tokio::test]
async fn search_returns_the_best_matches_and_most_read_books_first_with_their_creators() {
    let hardcover = FakeHardcover::start().await;
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header("authorization", format!("Bearer {TOKEN}")))
        .and(body_partial_json(json!({
            "variables": {"query": "balthazar", "page": 1, "perPage": 20},
        })))
        .and(body_string_contains(
            "_text_match(buckets: 3):desc,users_count:desc",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("search_books")))
        .expect(1)
        .mount(&hardcover.server)
        .await;

    let found = hardcover
        .client()
        .search("balthazar", NonZeroU32::MIN)
        .await
        .unwrap();

    assert_eq!(found.results.len(), 5);
    assert_eq!(
        found.results[1],
        SearchResult {
            external_content_id: ExternalContentId::Book(HardcoverId::new(9_100_002)),
            title: "Balthazar and the Copper Whisk".to_owned(),
            date: Some(date(1973, 1, 1)),
            overview: Some(
                "Every cake in Little Crumb falls flat on the same morning. Balthazar blames the \
                 weather—his sister blames his whisk—and the two of them set out to beat an egg on \
                 the highest hill in the county."
                    .to_owned()
            ),
            poster: Image::new([ImageSource {
                url: "https://assets.hardcover.app/edition/9120002/\
                      0000000000000000000000000000000000000002.jpeg"
                    .to_owned(),
                width: 376,
                height: 500,
            }]),
            // Without the translators
            creators: vec!["Rémi Castellane".to_owned(), "Hugo Berthier".to_owned()],
        }
    );
    // The fixture is the first page of 43 Books, cut to 5 of its 20
    assert_eq!(found.next_page, NonZeroU32::new(2));
}

#[tokio::test]
async fn search_signs_in_with_the_token_as_hardcover_shows_it() {
    let hardcover = FakeHardcover::start().await;
    Mock::given(method("POST"))
        .and(header("authorization", format!("Bearer {TOKEN}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_page(0, &[])))
        .expect(1)
        .mount(&hardcover.server)
        .await;
    let token = SecretString::from(format!("Bearer {TOKEN}"));
    let client = Hardcover::with_base_url(
        &support::http_client(),
        &token,
        hardcover.server.uri().parse().unwrap(),
    )
    .unwrap();

    client.search("balthazar", NonZeroU32::MIN).await.unwrap();
}

#[tokio::test]
async fn search_leaves_out_what_hardcover_lacks() {
    let hardcover = FakeHardcover::start().await;
    let mut untitled = book(1, "Untitled");
    untitled["description"] = json!(" \r\n");
    hardcover
        .answer("SearchBooks", search_page(1, &[untitled]))
        .await;

    let found = hardcover
        .client()
        .search("untitled", NonZeroU32::MIN)
        .await
        .unwrap();

    let result = &found.results[0];
    assert_eq!(result.date, None);
    assert_eq!(result.overview, None);
    assert_eq!(result.poster, None);
    assert_eq!(result.creators, [] as [String; 0]);
}

#[tokio::test]
async fn search_lists_a_creator_once_and_counts_a_contribution_without_a_role() {
    let hardcover = FakeHardcover::start().await;
    let mut balthazar = book(1, "Balthazar");
    balthazar["contributions"] = json!([
        {"author": {"name": "Rémi Castellane"}, "contribution": null},
        {"author": {"name": "Hugo Berthier"}, "contribution": "Author"},
        {"author": {"name": "Hugo Berthier"}, "contribution": "Illustrations"},
        {"author": {"name": "Clara Whitfield"}, "contribution": "Translator"},
    ]);
    hardcover
        .answer("SearchBooks", search_page(1, &[balthazar]))
        .await;

    let found = hardcover
        .client()
        .search("balthazar", NonZeroU32::MIN)
        .await
        .unwrap();

    assert_eq!(
        found.results[0].creators,
        ["Rémi Castellane", "Hugo Berthier"]
    );
}

#[tokio::test]
async fn search_has_no_next_page_once_every_book_is_on_a_page() {
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer("SearchBooks", search_page(40, &[book(1, "Sandglass")]))
        .await;
    let client = hardcover.client();

    let second = client
        .search("sandglass", NonZeroU32::new(2).unwrap())
        .await;
    let first = client.search("sandglass", NonZeroU32::MIN).await;

    assert_eq!(second.unwrap().next_page, None);
    assert_eq!(first.unwrap().next_page, NonZeroU32::new(2));
}

#[tokio::test]
async fn search_fails_with_the_errors_hardcover_answers() {
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer(
            "SearchBooks",
            json!({"errors": [{
                "message": "field 'nope' not found in type: 'books'",
                "extensions": {"code": "validation-failed"},
            }]}),
        )
        .await;

    let error = hardcover
        .client()
        .search("sandglass", NonZeroU32::MIN)
        .await
        .unwrap_err();

    assert_eq!(
        format!("{error:#}"),
        "Hardcover failed a query: field 'nope' not found in type: 'books'"
    );
}

#[tokio::test]
async fn search_fails_with_the_status_hardcover_answers() {
    let hardcover = FakeHardcover::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "invalid_token",
            "error_description": "Token is not associated with a user",
        })))
        .mount(&hardcover.server)
        .await;

    let error = hardcover
        .client()
        .search("sandglass", NonZeroU32::MIN)
        .await
        .unwrap_err();

    let error = format!("{error:#}");
    assert!(
        error.starts_with(
            "failed to query Hardcover: HTTP status client error (401 Unauthorized) for url"
        ),
        "{error}"
    );
}

/// Returns a Book in Hardcover's search results with this ID, title, authors and editions' titles.
fn book_by(id: u32, title: &str, authors: &[&str], alternative_titles: &[&str]) -> Value {
    let contributions: Vec<_> = authors
        .iter()
        .map(|name| json!({"contribution": "Author", "author": {"id": 1, "name": name}}))
        .collect();
    let mut book = book(id, title);
    book["contributions"] = json!(contributions);
    book["alternative_titles"] = json!(alternative_titles);
    book
}

#[tokio::test]
async fn find_book_by_title_takes_the_first_book_with_the_title_by_one_of_the_authors() {
    let hardcover = FakeHardcover::start().await;
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(body_partial_json(json!({
            "variables": {"query": "The Tinker Hollis, E.M.W.", "page": 1, "perPage": 20},
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_page(
            4,
            &[
                book_by(1, "Summary: The Tinker", &["Quick Digest Publishing"], &[]),
                book_by(2, "The Tinker & The Clockwork Sea", &["E.M.W. Hollis"], &[]),
                book_by(
                    3,
                    "The Tinker, or A Winter's Errand",
                    &["E.M.W. Hollis"],
                    &["Le Rétameur", "The Tinker"],
                ),
                book_by(4, "The Tinker", &["Someone Else"], &[]),
            ],
        )))
        .expect(1)
        .mount(&hardcover.server)
        .await;

    let found = hardcover
        .client()
        .find_book_by_title("The Tinker", Some("Hollis, E.M.W."))
        .await
        .unwrap();

    assert_eq!(found, Some(HardcoverId::new(3)));
}

#[tokio::test]
async fn find_book_by_title_ignores_case_accents_and_punctuation() {
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer(
            "SearchBooks",
            search_page(
                2,
                &[
                    book_by(1, "Emma", &["Jane Austen"], &[]),
                    book_by(2, "Emma", &["Charlotte Brontë"], &[]),
                    book_by(3, "Ashlight: The Silver Road", &["Marcus Thorne"], &[]),
                ],
            ),
        )
        .await;
    let client = hardcover.client();

    let emma = client
        .find_book_by_title("emma", Some("Charlotte Bronte"))
        .await
        .unwrap();
    let silver_road = client
        .find_book_by_title("Ashlight - The Silver Road", Some("Marcus Thorne"))
        .await
        .unwrap();

    assert_eq!(emma, Some(HardcoverId::new(2)));
    assert_eq!(silver_road, Some(HardcoverId::new(3)));
}

#[tokio::test]
async fn find_book_by_title_finds_the_title_and_the_author_in_the_parts_of_a_name() {
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer(
            "SearchBooks",
            search_page(
                2,
                &[
                    book_by(1, "Sandglass Rising", &["Nora Whitlock"], &[]),
                    book_by(2, "Sandglass", &["Nora Whitlock"], &[]),
                ],
            ),
        )
        .await;
    let client = hardcover.client();

    let sandglass = client
        .find_book_by_title("Nora Whitlock - Sandglass", None)
        .await
        .unwrap();
    let without_author = client.find_book_by_title("Sandglass", None).await.unwrap();

    assert_eq!(sandglass, Some(HardcoverId::new(2)));
    assert_eq!(without_author, None);
}

#[tokio::test]
async fn find_book_by_title_searches_without_a_series_number_unless_the_title_is_a_number() {
    let hardcover = FakeHardcover::start().await;
    let answer = search_page(
        2,
        &[
            book_by(
                1,
                "Ashlight: The Silver Road",
                &["Marcus Thorne"],
                &["The Silver Road"],
            ),
            book_by(2, "1907", &["Edith Hale"], &[]),
        ],
    );
    for query in [
        "The Silver Road Marcus Thorne",
        "Edith Hale",
        "1907 Edith Hale",
    ] {
        Mock::given(method("POST"))
            .and(path("/graphql"))
            .and(body_partial_json(json!({"variables": {"query": query}})))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer.clone()))
            .expect(1)
            .mount(&hardcover.server)
            .await;
    }
    let client = hardcover.client();

    let silver_road = client
        .find_book_by_title("01 - The Silver Road", Some("Marcus Thorne"))
        .await
        .unwrap();
    let flat_1907 = client
        .find_book_by_title("Edith Hale - 1907", None)
        .await
        .unwrap();
    let foldered_1907 = client
        .find_book_by_title("1907", Some("Edith Hale"))
        .await
        .unwrap();

    assert_eq!(silver_road, Some(HardcoverId::new(1)));
    assert_eq!(flat_1907, Some(HardcoverId::new(2)));
    assert_eq!(foldered_1907, Some(HardcoverId::new(2)));
}

#[tokio::test]
async fn find_book_by_title_takes_an_author_not_an_illustrator() {
    let hardcover = FakeHardcover::start().await;
    let mut alice = book_by(
        1,
        "Alice's Adventures in Wonderland",
        &["Lewis Carroll"],
        &[],
    );
    alice["contributions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"contribution": "Illustrator", "author": {"id": 2, "name": "John Tenniel"}}));
    hardcover
        .answer("SearchBooks", search_page(1, &[alice]))
        .await;
    let client = hardcover.client();

    let in_illustrators_folder = client
        .find_book_by_title("Alice's Adventures in Wonderland", Some("John Tenniel"))
        .await
        .unwrap();
    let in_authors_folder = client
        .find_book_by_title("Alice's Adventures in Wonderland", Some("Lewis Carroll"))
        .await
        .unwrap();

    assert_eq!(in_illustrators_folder, None);
    assert_eq!(in_authors_folder, Some(HardcoverId::new(1)));
}

#[tokio::test]
async fn fetch_book_returns_it_with_its_authors_and_its_ebook() {
    let hardcover = FakeHardcover::start().await;
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(body_partial_json(json!({"variables": {"id": 9_100_001}})))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("book")))
        .expect(1)
        .mount(&hardcover.server)
        .await;

    let book = hardcover
        .client()
        .fetch_book(HardcoverId::new(9_100_001))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        book.id,
        ExternalContentId::Book(HardcoverId::new(9_100_001))
    );
    assert_eq!(book.original_title, "Balthazar the Baker");
    assert_eq!(book.release_date, Some(date(1972, 10, 4)));
    assert!(book.texts.overviews.original.is_some());
    assert_eq!(
        book.texts.posters.original.unwrap().sources(),
        [ImageSource {
            url: "https://assets.hardcover.app/edition/9120001/0000000000000000000000000000000000000001.jpeg".to_owned(),
            width: 377,
            height: 500,
        }]
    );
    let credits: Vec<_> = book
        .credits
        .iter()
        .map(|credit| (credit.kind, credit.name.as_str(), credit.photo.is_some()))
        .collect();
    assert_eq!(
        credits,
        [
            (CreditKind::Author, "Rémi Castellane", true),
            (CreditKind::Author, "Hugo Berthier", false),
        ]
    );
    let media: Vec<_> = book
        .media
        .iter()
        .map(|media| (media.media_type, media.release_date))
        .collect();
    assert_eq!(media, [(MediaType::Ebook, Some(date(1972, 10, 4)))]);
}

#[tokio::test]
async fn fetch_book_credits_each_person_once_per_role_and_leaves_out_translators() {
    let hardcover = FakeHardcover::start().await;
    let contribution = |id: u32, name: &str, role: Option<&str>| json!({"contribution": role, "author": {"id": id, "name": name, "image": null}});
    hardcover
        .answer(
            "Book",
            json!({"data": {"books_by_pk": {
                "title": "Balthazar the Baker",
                "contributions": [
                    contribution(1, "Rémi Castellane", None),
                    contribution(1, "Rémi Castellane", Some("Author")),
                    contribution(2, "Hugo Berthier", Some("Illustrations")),
                    contribution(3, "Clara Whitfield", Some("Translator")),
                ],
            }}}),
        )
        .await;

    let book = hardcover
        .client()
        .fetch_book(HardcoverId::new(9_100_001))
        .await
        .unwrap()
        .unwrap();

    let credits: Vec<_> = book
        .credits
        .iter()
        .map(|credit| (credit.kind, credit.name.as_str()))
        .collect();
    assert_eq!(
        credits,
        [
            (CreditKind::Author, "Rémi Castellane"),
            (CreditKind::Illustrator, "Hugo Berthier"),
        ]
    );
}

#[tokio::test]
async fn fetch_book_is_none_when_hardcover_has_no_book_with_the_id() {
    let hardcover = FakeHardcover::start().await;
    hardcover
        .answer("Book", json!({"data": {"books_by_pk": null}}))
        .await;

    let found = hardcover
        .client()
        .fetch_book(HardcoverId::new(999_999_999))
        .await
        .unwrap();

    assert_eq!(found, None);
}
