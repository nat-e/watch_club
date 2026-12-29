use std::num::NonZeroU32;

use jiff::civil::date;
use serde_json::{Value, json};
use watch_club::domain::{
    accounts::preferences::Locale,
    contents::{
        CreditKind, ExternalContentId, Genre, Image, ImageSource, Language, MediaType,
        SearchResult, metadata::TmdbId,
    },
};
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{header, method, path, query_param, query_param_is_missing},
};

use crate::support::{
    FakeTmdb,
    fake_tmdb::{TOKEN, fixture},
};

/// Returns TMDB's answer to a search, with these results and pages.
fn search_page(page: u32, total_pages: u32, results: &Value) -> Value {
    json!({"page": page, "results": results, "total_pages": total_pages, "total_results": 20})
}

/// Returns a TMDB search result for a Movie with this ID and title, and nothing else.
fn movie(id: u32, title: &str) -> Value {
    json!({
        "id": id,
        "title": title,
        "original_title": title,
        "original_language": "en",
        "overview": "",
        "poster_path": null,
        "backdrop_path": null,
        "genre_ids": [],
        "popularity": 1.0,
        "release_date": "",
        "video": false,
        "vote_average": 0.0,
        "vote_count": 0,
        "adult": false,
    })
}

/// Returns a TMDB search result for a video with this ID and title: what TMDB lists as a movie but
/// flags as not truly one, such as a filmed sports event.
fn video(id: u32, title: &str) -> Value {
    let mut video = movie(id, title);
    video["video"] = json!(true);
    video
}

#[tokio::test]
async fn search_movies_returns_a_page_of_movies_in_the_locales_language() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(header("authorization", format!("Bearer {TOKEN}")))
        .and(query_param("query", "adélie marchand"))
        .and(query_param("page", "2"))
        .and(query_param("include_adult", "false"))
        .and(query_param("language", "fr-FR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("search_movie")))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = tmdb
        .client()
        .search_movies("adélie marchand", NonZeroU32::new(2).unwrap(), Locale::FrFr)
        .await
        .unwrap();

    assert_eq!(found.results.len(), 4);
    assert_eq!(
        found.results[0],
        SearchResult {
            external_content_id: ExternalContentId::Movie(TmdbId::new(9_000_001)),
            title: "Adélie".to_owned(),
            date: Some(date(2003, 10, 8)),
            overview: Some(
                "On a windswept Breton island, the quiet yet stubborn Adélie Marchand inherits a \
                 lighthouse that has been dark for thirty years. Soon Adelie is mending lamps, nets \
                 and old quarrels alike. Then a stranger rows ashore in the fog, with a map of an \
                 island that nobody else can see."
                    .to_owned()
            ),
            poster: Image::new(
                [
                    (92, 138),
                    (154, 231),
                    (185, 278),
                    (342, 513),
                    (500, 750),
                    (780, 1170)
                ]
                .map(|(width, height)| ImageSource {
                    url: format!(
                        "https://image.tmdb.org/t/p/w{width}/adelie-poster-en.jpg"
                    ),
                    width,
                    height,
                })
            ),
            creators: Vec::new(),
        }
    );
    assert_eq!(found.results[2].poster, None);
    // The fixture is TMDB's first page of 43
    assert_eq!(found.next_page, NonZeroU32::new(2));
}

#[tokio::test]
async fn search_movies_leaves_out_the_videos() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer(
        "/search/movie",
        search_page(
            1,
            1,
            &json!([
                video(9_000_012, "ICF 112: Ferrand vs. Lindholm"),
                movie(9_000_003, "The Paper Comet")
            ]),
        ),
    )
    .await;

    let found = tmdb
        .client()
        .search_movies("icf", NonZeroU32::MIN, Locale::EnUs)
        .await
        .unwrap();

    let titles: Vec<_> = found.results.iter().map(|result| &result.title).collect();
    assert_eq!(titles, ["The Paper Comet"]);
}

#[tokio::test]
async fn search_movies_reads_the_next_page_when_one_has_only_videos() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_page(
            1,
            3,
            &json!([video(4, "Adélie Live")]),
        )))
        .expect(1)
        .mount(&tmdb.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_page(
            2,
            3,
            &json!([movie(3, "Adélie")]),
        )))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = tmdb
        .client()
        .search_movies("adélie", NonZeroU32::MIN, Locale::EnUs)
        .await
        .unwrap();

    let titles: Vec<_> = found.results.iter().map(|result| &result.title).collect();
    assert_eq!(titles, ["Adélie"]);
    assert_eq!(found.next_page, NonZeroU32::new(3));
}

#[tokio::test]
async fn search_movies_reads_5_pages_at_most() {
    let tmdb = FakeTmdb::start().await;
    for page in 1..=5 {
        Mock::given(method("GET"))
            .and(path("/search/movie"))
            .and(query_param("page", page.to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_json(search_page(
                page,
                10,
                &json!([video(page, "Adélie Live")]),
            )))
            .expect(1)
            .mount(&tmdb.server)
            .await;
    }

    let found = tmdb
        .client()
        .search_movies("adélie", NonZeroU32::MIN, Locale::EnUs)
        .await
        .unwrap();

    assert_eq!(found.results, []);
    assert_eq!(found.next_page, NonZeroU32::new(6));
}

#[tokio::test]
async fn search_movies_leaves_out_the_overview_and_date_tmdb_sends_empty() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer(
        "/search/movie",
        search_page(1, 1, &json!([movie(1, "Untitled")])),
    )
    .await;

    let found = tmdb
        .client()
        .search_movies("untitled", NonZeroU32::MIN, Locale::EnUs)
        .await
        .unwrap();

    let result = &found.results[0];
    assert_eq!((result.date, result.overview.as_deref()), (None, None));
}

#[tokio::test]
async fn search_movies_has_no_next_page_on_the_last_one() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer("/search/movie", search_page(3, 3, &json!([movie(1, "Ox")])))
        .await;

    let found = tmdb
        .client()
        .search_movies("ox", NonZeroU32::new(3).unwrap(), Locale::EnUs)
        .await
        .unwrap();

    assert_eq!(found.next_page, None);
}

#[tokio::test]
async fn search_movies_stops_at_the_last_page_tmdb_serves() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer(
        "/search/movie",
        search_page(500, 1000, &json!([movie(1, "The")])),
    )
    .await;

    let found = tmdb
        .client()
        .search_movies("the", NonZeroU32::new(500).unwrap(), Locale::EnUs)
        .await
        .unwrap();

    assert_eq!(found.next_page, None);
}

#[tokio::test]
async fn search_movies_fails_with_the_status_tmdb_answers() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "success": false,
            "status_code": 7,
            "status_message": "Invalid API key: You must be granted a valid key.",
        })))
        .mount(&tmdb.server)
        .await;

    let error = tmdb
        .client()
        .search_movies("adelie", NonZeroU32::MIN, Locale::EnUs)
        .await
        .unwrap_err();

    let error = format!("{error:#}");
    assert!(
        error.starts_with(
            "failed to search TMDB for Movies: HTTP status client error (401 Unauthorized) for url"
        ),
        "{error}"
    );
}

#[tokio::test]
async fn search_movies_fails_when_tmdb_has_no_search() {
    // Answers 404 to every request
    let tmdb = FakeTmdb::start().await;

    let error = tmdb
        .client()
        .search_movies("adelie", NonZeroU32::MIN, Locale::EnUs)
        .await
        .unwrap_err();

    let error = format!("{error:#}");
    assert!(
        error.starts_with(
            "failed to search TMDB for Movies: HTTP status client error (404 Not Found) for url"
        ),
        "{error}"
    );
}

#[tokio::test]
async fn search_movies_fails_without_trying_again_when_tmdb_is_unavailable() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let error = tmdb
        .client()
        .search_movies("adelie", NonZeroU32::MIN, Locale::EnUs)
        .await
        .unwrap_err();

    let error = format!("{error:#}");
    assert!(error.contains("503 Service Unavailable"), "{error}");
}

#[tokio::test]
async fn search_tv_shows_returns_a_page_of_tv_shows_in_the_locales_language() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/tv"))
        .and(query_param("query", "adélie"))
        .and(query_param("page", "1"))
        .and(query_param("include_adult", "false"))
        .and(query_param("language", "fr-FR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("search_tv")))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = tmdb
        .client()
        .search_tv_shows("adélie", NonZeroU32::MIN, Locale::FrFr)
        .await
        .unwrap();

    assert_eq!(found.results.len(), 1);
    let tv_show = &found.results[0];
    assert_eq!(
        tv_show.external_content_id,
        ExternalContentId::TvShow(TmdbId::new(9_000_025))
    );
    assert_eq!(tv_show.title, "Adélie and the Otters");
    assert_eq!(tv_show.date, Some(date(2018, 10, 1)));
    assert!(tv_show.overview.is_some());
    assert!(tv_show.poster.is_some());
    // The fixture is TMDB's first page of 3
    assert_eq!(found.next_page, NonZeroU32::new(2));
}

#[tokio::test]
async fn fetch_movie_asks_for_everything_in_every_locales_language_at_once() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/movie/9000001"))
        .and(header("authorization", format!("Bearer {TOKEN}")))
        .and(query_param("language", "en-US"))
        .and(query_param(
            "append_to_response",
            "translations,images,videos,credits,external_ids",
        ))
        .and(query_param("include_image_language", "en,fr,pl,null"))
        .and(query_param("include_video_language", "en,fr,pl"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("movie_details")))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let movie = tmdb
        .client()
        .fetch_movie(TmdbId::new(9_000_001))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(movie.id, ExternalContentId::Movie(TmdbId::new(9_000_001)));
}

#[tokio::test]
async fn fetch_movie_returns_its_metadata_with_its_one_media() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;

    let movie = tmdb
        .client()
        .fetch_movie(TmdbId::new(9_000_001))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(movie.original_title, "Le Phare d'Adélie Marchand");
    assert_eq!(movie.original_language.as_deref(), Some("fr"));
    assert_eq!(movie.origin_country.as_deref(), Some("FR"));
    assert_eq!(movie.release_date, Some(date(2003, 10, 8)));
    assert_eq!(movie.genres, [Genre::Comedy, Genre::Romance]);
    assert_eq!(movie.rating, Some(6.8));
    assert_eq!(movie.external_ids.imdb.as_deref(), Some("tt99000001"));
    // The backdrop without text, rather than the most voted one
    assert_eq!(
        movie.backdrop.unwrap().sources()[0].url,
        "https://image.tmdb.org/t/p/w300/adelie-backdrop.jpg"
    );
    assert_eq!(movie.media.len(), 1);
    assert_eq!(movie.media[0].media_type, MediaType::Movie);
    assert_eq!(movie.media[0].runtime_seconds, Some(104 * 60));
}

#[tokio::test]
async fn fetch_movie_has_no_original_language_when_tmdb_says_it_has_none() {
    let tmdb = FakeTmdb::start().await;
    let mut details = fixture("movie_details");
    // TMDB's code for no language, such as a film without dialogue's
    details["original_language"] = json!("xx");
    tmdb.answer("/movie/9000001", details).await;

    let movie = tmdb
        .client()
        .fetch_movie(TmdbId::new(9_000_001))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(movie.original_language, None);
}

#[tokio::test]
async fn fetch_movie_returns_its_director_then_its_actors_in_billing_order() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;

    let movie = tmdb
        .client()
        .fetch_movie(TmdbId::new(9_000_001))
        .await
        .unwrap()
        .unwrap();

    let credits: Vec<_> = movie
        .credits
        .iter()
        .map(|credit| {
            (
                credit.kind,
                credit.name.as_str(),
                credit.character.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        credits,
        [
            (CreditKind::Director, "Marie-Claire Delorme", None),
            (CreditKind::Actor, "Inès Caradec", Some("Adélie Marchand")),
            (
                CreditKind::Actor,
                "Lucas Fontanel",
                Some("Tristan Kermarec")
            ),
            (CreditKind::Actor, "Bastien", Some("Raphaël Marchand")),
            (CreditKind::Actor, "Gérard Vasseur", Some("Armand Corbel")),
        ]
    );
    assert_eq!(
        movie.credits[0].external_ids.tmdb.as_deref(),
        Some("9200011")
    );
}

#[tokio::test]
async fn fetch_movie_titles_its_original_languages_translation_with_its_original_title() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;

    let movie = tmdb
        .client()
        .fetch_movie(TmdbId::new(9_000_001))
        .await
        .unwrap()
        .unwrap();

    // TMDB leaves the title of the original language's translation empty
    let french = Language::new("fr", Some("FR".to_owned()));
    assert!(
        movie
            .texts
            .titles
            .translated
            .contains(&(french, "Le Phare d'Adélie Marchand".to_owned())),
        "{:?}",
        movie.texts.titles
    );
}

#[tokio::test]
async fn fetch_movie_returns_its_youtube_trailers_by_language_the_best_first() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;

    let movie = tmdb
        .client()
        .fetch_movie(TmdbId::new(9_000_001))
        .await
        .unwrap()
        .unwrap();

    // Leaves out the clips and featurettes, and puts the trailers before the teasers
    let trailers: Vec<_> = movie
        .texts
        .trailer_urls
        .translated
        .iter()
        .map(|(language, url)| (language.code.as_str(), url.as_str()))
        .collect();
    assert_eq!(
        trailers,
        [
            ("fr", "https://www.youtube.com/watch?v=example-fr1"),
            ("en", "https://www.youtube.com/watch?v=example-en1"),
            ("en", "https://www.youtube.com/watch?v=example-en2"),
        ]
    );
}

#[tokio::test]
async fn fetch_tv_show_returns_its_episodes_with_their_texts_in_each_locale() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer_fixtures().await;

    let tv_show = tmdb
        .client()
        .fetch_tv_show(TmdbId::new(9_000_002))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(tv_show.original_title, "Cinder Cove");
    assert_eq!(tv_show.external_ids.tvdb.as_deref(), Some("9300002"));
    assert_eq!(tv_show.media.len(), 5);
    let episode = &tv_show.media[1];
    assert_eq!(episode.media_type, MediaType::TvShowEpisode);
    assert_eq!(
        (episode.group_number, episode.number_in_group),
        (Some(1), Some(2))
    );
    assert_eq!(episode.release_date, Some(date(2017, 3, 14)));
    assert_eq!(episode.runtime_seconds, Some(57 * 60));
    assert!(episode.image.is_some());
    assert_eq!(
        episode.texts.titles.translated,
        [
            (
                Language::new("en", Some("US".to_owned())),
                "Keep the Lamps Lit".to_owned()
            ),
            (
                Language::new("fr", Some("FR".to_owned())),
                "Gardez les lampes allumées".to_owned()
            ),
            (
                Language::new("pl", Some("PL".to_owned())),
                "Niech płoną lampy".to_owned()
            ),
        ]
    );
}

#[tokio::test]
async fn fetch_tv_show_asks_for_the_seasons_it_didnt_guess_20_at_a_time_in_each_locale() {
    let tmdb = FakeTmdb::start().await;
    // Season 0 holds the specials, which WatchClub leaves out
    let first_seasons = season_appends(1..=15);
    Mock::given(method("GET"))
        .and(path("/tv/9000004"))
        .and(query_param("language", "en-US"))
        .and(query_param(
            "append_to_response",
            format!("translations,images,videos,credits,external_ids,{first_seasons}"),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(tv_show(0..=37, 1..=15)))
        .expect(1)
        .mount(&tmdb.server)
        .await;
    for (language, seasons) in [
        ("en-US", 16..=35),
        ("en-US", 36..=37),
        ("fr-FR", 1..=20),
        ("fr-FR", 21..=37),
        ("pl-PL", 1..=20),
        ("pl-PL", 21..=37),
    ] {
        Mock::given(method("GET"))
            .and(path("/tv/9000004"))
            .and(query_param("language", language))
            .and(query_param(
                "append_to_response",
                season_appends(seasons.clone()),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(appended_seasons(seasons)))
            .expect(1)
            .mount(&tmdb.server)
            .await;
    }

    let tv_show = tmdb
        .client()
        .fetch_tv_show(TmdbId::new(9_000_004))
        .await
        .unwrap()
        .unwrap();

    let seasons: Vec<_> = tv_show
        .media
        .iter()
        .filter_map(|episode| episode.group_number)
        .collect();
    assert_eq!(seasons, (1..=37).collect::<Vec<_>>());
}

#[tokio::test]
async fn fetch_tv_show_leaves_out_the_titles_tmdb_makes_up_for_untranslated_episodes() {
    let tmdb = FakeTmdb::start().await;
    let mut details = tv_show(1..=1, 1..=1);
    details["season/1"]["episodes"][0]["name"] = json!("Pilot");
    details["season/1"]["episodes"][0]["overview"] = json!("Nell opens the café.");
    let mut french = appended_seasons(1..=1);
    french["season/1"]["episodes"][0]["name"] = json!("Épisode 1");
    french["season/1"]["episodes"][0]["overview"] = json!("");
    tmdb.answer_in("/tv/9000004", Locale::EnUs, details).await;
    tmdb.answer_in("/tv/9000004", Locale::FrFr, french).await;
    let mut polish = appended_seasons(1..=1);
    polish["season/1"]["episodes"][0]["name"] = json!("Odcinek 1");
    polish["season/1"]["episodes"][0]["overview"] = json!("");
    tmdb.answer_in("/tv/9000004", Locale::PlPl, polish).await;

    let tv_show = tmdb
        .client()
        .fetch_tv_show(TmdbId::new(9_000_004))
        .await
        .unwrap()
        .unwrap();

    let texts = &tv_show.media[0].texts;
    let english = Language::new("en", Some("US".to_owned()));
    assert_eq!(
        texts.titles.translated,
        [(english.clone(), "Pilot".to_owned())]
    );
    assert_eq!(
        texts.overviews.translated,
        [(english, "Nell opens the café.".to_owned())]
    );
}

#[tokio::test]
async fn fetch_tv_show_takes_tmdbs_runtime_of_0_as_unknown() {
    let tmdb = FakeTmdb::start().await;
    let mut details = tv_show(1..=1, 1..=1);
    details["season/1"]["episodes"][0]["runtime"] = json!(0);
    tmdb.answer_in("/tv/9000004", Locale::EnUs, details).await;
    for locale in [Locale::FrFr, Locale::PlPl] {
        tmdb.answer_in("/tv/9000004", locale, appended_seasons(1..=1))
            .await;
    }

    let tv_show = tmdb
        .client()
        .fetch_tv_show(TmdbId::new(9_000_004))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(tv_show.media[0].runtime_seconds, None);
}

#[tokio::test]
async fn fetch_is_none_when_tmdb_has_nothing_with_the_id() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/tv/9000001"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "success": false,
            "status_code": 34,
            "status_message": "The resource you requested could not be found.",
        })))
        .mount(&tmdb.server)
        .await;

    let found = tmdb
        .client()
        .fetch_tv_show(TmdbId::new(9_000_001))
        .await
        .unwrap();

    assert_eq!(found, None);
}

#[tokio::test]
async fn find_movie_by_imdb_id_returns_the_first_movie_tmdb_knows_with_it() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/find/tt99000001"))
        .and(query_param("external_source", "imdb_id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "movie_results": [{"id": 9_000_001}, {"id": 9_000_009}],
            "person_results": [],
            "tv_results": [],
        })))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = tmdb
        .client()
        .find_movie_by_imdb_id("tt99000001")
        .await
        .unwrap();

    assert_eq!(found, Some(TmdbId::new(9_000_001)));
}

#[tokio::test]
async fn find_movie_by_imdb_id_is_none_when_tmdb_knows_no_movie_with_it() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer(
        "/find/tt0000001",
        json!({"movie_results": [], "person_results": [], "tv_results": []}),
    )
    .await;

    let found = tmdb
        .client()
        .find_movie_by_imdb_id("tt0000001")
        .await
        .unwrap();

    assert_eq!(found, None);
}

#[tokio::test]
async fn find_movie_by_title_returns_the_best_match_of_the_year() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param("query", "Adélie"))
        .and(query_param("primary_release_year", "2003"))
        .and(query_param("include_adult", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_page(
            1,
            1,
            &json!([movie(9_000_001, "Adélie"), movie(9_000_009, "Adélie again")]),
        )))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = tmdb
        .client()
        .find_movie_by_title("Adélie", Some(2003))
        .await
        .unwrap();

    assert_eq!(found, Some(TmdbId::new(9_000_001)));
}

#[tokio::test]
async fn find_movie_by_title_searches_every_year_when_the_file_names_none() {
    let tmdb = FakeTmdb::start().await;
    Mock::given(method("GET"))
        .and(path("/search/movie"))
        .and(query_param_is_missing("primary_release_year"))
        .respond_with(ResponseTemplate::new(200).set_body_json(search_page(
            1,
            1,
            &json!([movie(9_000_001, "Adélie")]),
        )))
        .expect(1)
        .mount(&tmdb.server)
        .await;

    let found = tmdb
        .client()
        .find_movie_by_title("Adélie", None)
        .await
        .unwrap();

    assert_eq!(found, Some(TmdbId::new(9_000_001)));
}

#[tokio::test]
async fn find_movie_by_title_is_none_when_no_movie_matches() {
    let tmdb = FakeTmdb::start().await;
    tmdb.answer("/search/movie", search_page(1, 1, &json!([])))
        .await;

    let found = tmdb
        .client()
        .find_movie_by_title("Adélie", Some(2003))
        .await
        .unwrap();

    assert_eq!(found, None);
}

/// Returns TMDB's `append_to_response` for these seasons, such as `season/1,season/2`.
fn season_appends(seasons: impl IntoIterator<Item = i32>) -> String {
    seasons
        .into_iter()
        .map(|season| format!("season/{season}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Returns the details of a TV Show with these seasons, and nothing else, with the `appended`
/// ones.
fn tv_show(
    seasons: impl IntoIterator<Item = i32>,
    appended: impl IntoIterator<Item = i32>,
) -> Value {
    let mut details = json!({
        "original_name": "Corner Booth",
        "original_language": "en",
        "seasons": seasons
            .into_iter()
            .map(|season| json!({"season_number": season}))
            .collect::<Vec<_>>(),
        "translations": {"translations": []},
        "images": {"posters": [], "backdrops": []},
        "videos": {"results": []},
        "credits": {"cast": [], "crew": []},
        "external_ids": {},
    });
    details
        .as_object_mut()
        .unwrap()
        .extend(appended_seasons(appended).as_object().unwrap().clone());
    details
}

/// Returns a TV Show's details with only these seasons, of one TV Show Episode each.
fn appended_seasons(seasons: impl IntoIterator<Item = i32>) -> Value {
    seasons
        .into_iter()
        .map(|season| {
            let episode = json!({"episode_number": 1, "name": format!("Season {season} premiere")});
            (
                format!("season/{season}"),
                json!({"season_number": season, "episodes": [episode]}),
            )
        })
        .collect()
}
