use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use watch_club::{
    AppContext,
    domain::{
        contents::{ContentType, MediaId},
        requests::RequestableContents,
        sources::servarr::ServarrAppKind,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

/// An ID no Content has
const UNKNOWN_ID: &str = "01a1f51d-b4d0-7612-b428-7d695b6a08c4";

/// Returns the progress in a Movie nobody started, whose Media is this one.
fn not_started(media_id: MediaId, is_in_library: bool) -> Value {
    json!({
        "status": "not_started",
        "next_media": {
            "id": media_id,
            "group_number": null,
            "number_in_group": null,
            "is_in_library": is_in_library,
            "can_resume": false,
        },
        "percent": null,
        "can_mark_watched": true,
    })
}

#[database_test]
async fn offers_to_request_a_movie_then_shows_the_status_of_its_request(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id = support::create_content(
        &db,
        ContentType::Movie,
        "9000001",
        "Adélie",
        Some("2003-10-08"),
    )
    .await;
    let media_id = support::media_ids(&db, content_id).await[0];
    support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let uri = format!("/api/contents/play-state?content_ids={content_id}");

    let before = browser.get(&uri).await;
    browser
        .put(&format!("/api/me/requests/{content_id}"), json!(null))
        .await;
    let after = browser.get(&uri).await;

    assert_eq!(before.status, StatusCode::OK, "{before:?}");
    assert_eq!(
        before.body,
        json!({
            content_id.to_string(): {
                "availability": { "kind": "requestable" },
                "watch_progress": not_started(media_id, false),
            },
        })
    );
    assert_eq!(
        after.body,
        json!({
            content_id.to_string(): {
                "availability": { "kind": "requested", "status": { "kind": "searching" } },
                "watch_progress": not_started(media_id, false),
            },
        })
    );
}

#[database_test]
async fn answers_for_every_content_at_once(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let adelie_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let brambles_id =
        support::create_content(&db, ContentType::Movie, "9000006", "Brambles", None).await;
    let frankenstein_id =
        support::create_content(&db, ContentType::Book, "28722", "Frankenstein", None).await;
    support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
    let adelie_media_id = support::media_ids(&db, adelie_id).await[0];
    let frankenstein_media_id = support::media_ids(&db, frankenstein_id).await[0];
    let brambles_media_id = support::add_to_library(&db, brambles_id).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!(
            "/api/contents/play-state?content_ids={adelie_id}&content_ids={brambles_id}&content_ids={frankenstein_id}"
        ))
        .await;

    assert_eq!(
        response.body,
        json!({
            adelie_id.to_string(): {
                "availability": { "kind": "requestable" },
                "watch_progress": not_started(adelie_media_id, false),
            },
            brambles_id.to_string(): {
                "availability": { "kind": "in_library" },
                "watch_progress": not_started(brambles_media_id, true),
            },
            frankenstein_id.to_string(): {
                "availability": { "kind": "not_requestable", "reason": "no_source" },
                "watch_progress": not_started(frankenstein_media_id, false),
            },
        })
    );
}

#[database_test]
async fn says_that_a_movie_is_not_open_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    support::create_unreachable_app_source(&db, ServarrAppKind::Radarr).await;
    let mut browser = Client::with_context(AppContext {
        requestable_contents: RequestableContents::OpenContentsOnly,
        ..support::app_context(&db).await
    });
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!(
            "/api/contents/play-state?content_ids={content_id}"
        ))
        .await;

    assert_eq!(
        response.body[content_id.to_string()]["availability"],
        json!({ "kind": "not_requestable", "reason": "not_open_content" })
    );
}

#[database_test]
async fn refuses_more_contents_than_one_call_takes(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;
    let content_ids: Vec<String> = (0..101)
        .map(|number| format!("content_ids={}", Uuid::from_u128(number)))
        .collect();

    let response = browser
        .get(&format!(
            "/api/contents/play-state?{}",
            content_ids.join("&")
        ))
        .await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST, "{response:?}");
    assert_eq!(response.body["code"], "invalid_request");
    // The apps read the limit from the API's document, and its message says it too
    assert_eq!(response.body["message"], "at most 100 Contents at a time");
}

#[database_test]
async fn refuses_the_whole_call_for_an_unknown_content(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut browser = Client::new(&db).await;
    browser.sign_in(&user).await;

    let response = browser
        .get(&format!(
            "/api/contents/play-state?content_ids={content_id}&content_ids={UNKNOWN_ID}"
        ))
        .await;

    assert_eq!(
        response.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{response:?}"
    );
    assert_eq!(response.body["code"], "unknown_content");
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db)
        .await
        .get(&format!(
            "/api/contents/play-state?content_ids={UNKNOWN_ID}"
        ))
        .await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
