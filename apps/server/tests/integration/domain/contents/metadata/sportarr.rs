use std::{
    num::NonZeroU32,
    time::{Duration, Instant},
};

use jiff::civil::date;
use serde_json::{Value, json};
use watch_club::domain::contents::{
    CreditKind, ExternalContentId, Image, ImageSource, MediaType, SearchResult,
    metadata::{SportarrId, SportsEventToDownload, SportsLeague},
};
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path},
};

use crate::support::{FakeSportarr, fake_sportarr::fixture};

/// Returns sportarr.net's answer to a search that found these Sports Events.
fn search_answer(events: &[Value]) -> Value {
    json!({"data": {"search": events}})
}

#[tokio::test]
async fn search_returns_the_events_with_the_querys_words_in_their_title_without_their_description()
{
    let sportarr = FakeSportarr::start().await;
    Mock::given(method("GET"))
        // `%` stands for any text, in place of the spaces and punctuation
        .and(path("/search/event/Toro%25%C3%81vila%25vs%25Lindholm"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("search_events")))
        .expect(1)
        .mount(&sportarr.server)
        .await;

    let found = sportarr
        .client()
        .search("Toro Ávila vs. Lindholm", NonZeroU32::MIN)
        .await
        .unwrap();

    // The fixture is an answer to `toro`
    assert_eq!(found.results.len(), 6);
    assert_eq!(
        found.results[3],
        SearchResult {
            external_content_id: ExternalContentId::SportsEvent(SportarrId::new("ev-9000001")),
            title: "Toro Ávila vs Edgar Lindholm".to_owned(),
            date: Some(date(2024, 11, 9)),
            overview: None,
            poster: Image::new([ImageSource {
                url: "https://sportarr.net/static/images/event/00/\
                      00000000-0000-4000-8000-000000000001/poster_thesportsdb_000000000011.jpg\
                      ?v=g1-000000000011"
                    .to_owned(),
                width: 680,
                height: 1000,
            }]),
            creators: vec!["Boxing".to_owned()],
        }
    );
    assert_eq!(found.next_page, None);
}

#[tokio::test]
async fn search_calls_sportarr_anonymously() {
    let sportarr = FakeSportarr::start().await;
    sportarr
        .answer("/search/event/toro", search_answer(&[]))
        .await;

    sportarr
        .client()
        .search("toro", NonZeroU32::MIN)
        .await
        .unwrap();

    let requests = sportarr.server.received_requests().await.unwrap();
    assert!(!requests[0].headers.contains_key("authorization"));
}

#[tokio::test]
async fn search_leaves_out_what_sportarr_lacks() {
    let sportarr = FakeSportarr::start().await;
    let event = json!({
        "idEvent": "ev-1",
        "strEvent": "Untitled",
        "strLeague": "",
        "dateEvent": null,
        "strPoster": null,
    });
    sportarr
        .answer("/search/event/untitled", search_answer(&[event]))
        .await;

    let found = sportarr
        .client()
        .search("untitled", NonZeroU32::MIN)
        .await
        .unwrap();

    let result = &found.results[0];
    assert_eq!(
        (result.date, &result.poster, result.creators.as_slice()),
        (None, &None, [].as_slice())
    );
}

#[tokio::test]
async fn search_finds_nothing_on_the_next_pages_without_asking_sportarr() {
    let sportarr = FakeSportarr::start().await;

    let found = sportarr
        .client()
        .search("toro", NonZeroU32::new(2).unwrap())
        .await
        .unwrap();

    assert_eq!(found.results, []);
    assert!(
        sportarr
            .server
            .received_requests()
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn search_fails_with_the_status_sportarr_answers() {
    let sportarr = FakeSportarr::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(400).set_body_string("Bad Request"))
        .mount(&sportarr.server)
        .await;

    let error = sportarr
        .client()
        .search("toro", NonZeroU32::MIN)
        .await
        .unwrap_err();

    let error = format!("{error:#}");
    assert!(
        error.starts_with(
            "failed to search sportarr.net: HTTP status client error (400 Bad Request) for url"
        ),
        "{error}"
    );
}

#[tokio::test]
async fn fetch_sports_event_returns_it_with_its_one_media() {
    let sportarr = FakeSportarr::start().await;
    sportarr
        .answer("/lookup/event/ev-9000001", fixture("event"))
        .await;

    let event = sportarr
        .client()
        .fetch_sports_event(&SportarrId::new("ev-9000001"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        event.id,
        ExternalContentId::SportsEvent(SportarrId::new("ev-9000001"))
    );
    assert_eq!(event.original_title, "Toro Ávila vs Edgar Lindholm");
    assert_eq!(event.release_date, Some(date(2024, 11, 9)));
    assert_eq!(event.origin_country.as_deref(), Some("US"));
    assert!(event.texts.overviews.original.is_some());
    assert!(event.texts.posters.original.is_some());
    assert_eq!(
        event.backdrop.unwrap().sources(),
        [ImageSource {
            url: "https://sportarr.net/static/images/event/00/00000000-0000-4000-8000-000000000001/backdrop_thesportsdb_000000000014.jpg?v=g1-000000000014".to_owned(),
            width: 1280,
            height: 720,
        }]
    );
    let credits: Vec<_> = event
        .credits
        .iter()
        .map(|credit| (credit.kind, credit.name.as_str()))
        .collect();
    assert_eq!(credits, [(CreditKind::League, "Boxing")]);
    assert_eq!(event.media.len(), 1);
    assert_eq!(event.media[0].media_type, MediaType::SportsEvent);
    assert_eq!(event.media[0].release_date, Some(date(2024, 11, 9)));
}

#[tokio::test]
async fn fetch_sports_event_is_none_when_sportarr_doesnt_know_the_id() {
    let sportarr = FakeSportarr::start().await;
    sportarr
        .answer("/lookup/event/ev-0", json!({"data": []}))
        .await;

    let found = sportarr
        .client()
        .fetch_sports_event(&SportarrId::new("ev-0"))
        .await
        .unwrap();

    assert_eq!(found, None);
}

/// Returns what Sportarr needs to download the fixture's event, with these fields in place of its
/// own.
async fn fetch_event_to_download(changes: Value) -> anyhow::Result<Option<SportsEventToDownload>> {
    let sportarr = FakeSportarr::start().await;
    let mut answer = fixture("event");
    for (field, value) in changes.as_object().unwrap() {
        answer["data"][0][field] = value.clone();
    }
    sportarr.answer("/lookup/event/ev-9000001", answer).await;

    sportarr
        .client()
        .fetch_event_to_download(&SportarrId::new("ev-9000001"))
        .await
}

#[tokio::test]
async fn fetch_event_to_download_returns_its_league_sport_and_time() {
    let event = fetch_event_to_download(json!({"strTimestamp": "2024-11-09T03:00:00+00:00"}))
        .await
        .unwrap();

    assert_eq!(
        event,
        Some(SportsEventToDownload {
            id: SportarrId::new("ev-9000001"),
            title: "Toro Ávila vs Edgar Lindholm".to_owned(),
            sport: "Combat".to_owned(),
            league: SportsLeague {
                id: "lg-900001".to_owned(),
                name: "Boxing".to_owned(),
            },
            season: Some("2024".to_owned()),
            round: Some("101".to_owned()),
            starts_at: "2024-11-09T03:00:00Z".parse().unwrap(),
        })
    );
}

#[tokio::test]
async fn fetch_event_to_download_reads_a_time_without_an_offset_in_utc() {
    let event = fetch_event_to_download(json!({"strTimestamp": "2024-11-09T03:00:00"}))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(event.starts_at, "2024-11-09T03:00:00Z".parse().unwrap());
}

#[tokio::test]
async fn fetch_event_to_download_starts_at_midnight_utc_without_a_time() {
    let event = fetch_event_to_download(json!({"strTimestamp": null}))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(event.starts_at, "2024-11-09T00:00:00Z".parse().unwrap());
}

#[tokio::test]
async fn fetch_event_to_download_fails_without_a_league_a_sport_or_a_date() {
    for missing in [
        json!({"idLeague": ""}),
        json!({"strSport": null}),
        json!({"strTimestamp": null, "dateEvent": null}),
    ] {
        let result = fetch_event_to_download(missing).await;

        assert!(result.is_err(), "{result:?}");
    }
}

#[tokio::test]
async fn fetch_event_to_download_is_none_when_sportarr_doesnt_know_the_id() {
    let sportarr = FakeSportarr::start().await;
    sportarr
        .answer("/lookup/event/ev-0", json!({"data": []}))
        .await;

    let found = sportarr
        .client()
        .fetch_event_to_download(&SportarrId::new("ev-0"))
        .await
        .unwrap();

    assert_eq!(found, None);
}

/// Answers sportarr.net's lookups of an event `times` times, or every time, with a 429 that asks
/// to wait `retry_after` seconds, as past 20 lookups a minute.
async fn limit_lookups(sportarr: &FakeSportarr, retry_after: &str, times: Option<u64>) {
    let mock = Mock::given(method("GET"))
        .and(path("/lookup/event/ev-9000001"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", retry_after))
        .with_priority(1);
    let mock = match times {
        Some(times) => mock.up_to_n_times(times),
        None => mock,
    };
    mock.mount(&sportarr.server).await;
}

#[tokio::test]
async fn fetch_sports_event_waits_the_time_sportarr_asks_when_it_limits_lookups() {
    let sportarr = FakeSportarr::start().await;
    limit_lookups(&sportarr, "1", Some(1)).await;
    sportarr
        .answer("/lookup/event/ev-9000001", fixture("event"))
        .await;

    let started = Instant::now();
    let event = sportarr
        .client()
        .fetch_sports_event(&SportarrId::new("ev-9000001"))
        .await
        .unwrap();

    assert!(event.is_some());
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!(sportarr.server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn fetch_sports_event_fails_when_sportarr_still_limits_lookups_after_3_waits() {
    let sportarr = FakeSportarr::start().await;
    limit_lookups(&sportarr, "0", None).await;

    let error = sportarr
        .client()
        .fetch_sports_event(&SportarrId::new("ev-9000001"))
        .await
        .unwrap_err();

    let error = format!("{error:#}");
    assert!(error.contains("429 Too Many Requests"), "{error}");
    assert_eq!(sportarr.server.received_requests().await.unwrap().len(), 4);
}

#[tokio::test]
async fn fetch_sports_event_fails_at_once_when_sportarr_asks_to_wait_over_a_minute() {
    let sportarr = FakeSportarr::start().await;
    limit_lookups(&sportarr, "61", None).await;

    let error = sportarr
        .client()
        .fetch_sports_event(&SportarrId::new("ev-9000001"))
        .await
        .unwrap_err();

    let error = format!("{error:#}");
    assert!(error.contains("429 Too Many Requests"), "{error}");
    assert_eq!(sportarr.server.received_requests().await.unwrap().len(), 1);
}
