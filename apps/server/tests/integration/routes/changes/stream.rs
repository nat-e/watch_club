use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    changes::{Audience, Change},
    domain::contents::ContentType,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

#[database_test]
async fn sends_the_changes_for_the_user(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    let ada = support::create_user(&db, "ada").await;
    let grace = support::create_user(&db, "grace").await;
    let content_id =
        support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let change = Change::Availability { content_id };
    let mut browser = Client::with_context(context.clone());
    browser.sign_in(&ada).await;

    let mut stream = browser.open_stream("/api/changes").await;
    context.changes.publish(change, Audience::User(grace.id));
    context.changes.publish(change, Audience::Everyone);

    assert_eq!(stream.status, StatusCode::OK);
    assert_eq!(stream.headers["content-type"], "text/event-stream");
    // Reverse proxies must send each event as it comes
    assert_eq!(stream.headers["x-accel-buffering"], "no");
    // Sent at once, for the apps that only know the stream is open once it sends something
    let ping = stream.next_event().await.unwrap();
    assert_eq!(ping, "event: ping\ndata: alive");
    // The change for the other User is left out
    let event = stream.next_event().await.unwrap();
    let data = event.strip_prefix("data: ").expect("an event carries data");
    assert_eq!(
        serde_json::from_str::<Value>(data).unwrap(),
        json!({ "kind": "availability", "content_id": content_id.to_string() }),
    );
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);

    let response = Client::new(&db).await.get("/api/changes").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
