//! The ID of a User's Profile Picture, in every answer that has Users.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::domain::contents::ContentType;
use watch_club_test_macros::database_test;

use crate::support::{self, Client, PASSWORD};

/// Returns the answer to a request that has to succeed.
async fn get(client: &mut Client, uri: &str) -> Value {
    let response = client.get(uri).await;
    assert_eq!(response.status, StatusCode::OK, "{uri}: {response:?}");
    response.body
}

#[database_test]
async fn shows_wherever_a_user_does(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let context = support::app_context(&db).await;
    // Ada is the Instance Administrator, who sees the list of Users, and Remy has a picture
    let ada = support::create_instance_administrator(&db).await;
    let remy = support::create_user(&db, "remy").await;
    let picture_id = json!(support::give_profile_picture(&context, remy.id).await);
    let adelie = support::create_content(&db, ContentType::Movie, "9000001", "Adélie", None).await;
    let mut adas_browser = Client::with_context(context.clone());
    adas_browser.sign_in(&ada).await;
    let mut remys_browser = Client::with_context(context.clone());

    // His own answers
    let credentials = json!({ "username": "remy", "password": PASSWORD });
    let signed_in = remys_browser.post("/api/auth/login", credentials).await;
    assert_eq!(signed_in.body["profile_picture_id"], picture_id);
    let me = get(&mut remys_browser, "/api/me").await;
    assert_eq!(me["profile_picture_id"], picture_id);
    let preferences = remys_browser
        .put("/api/me/preferences", me["preferences"].clone())
        .await;
    assert_eq!(preferences.body["profile_picture_id"], picture_id);

    // The lists of Users
    let users = get(&mut adas_browser, "/api/users").await;
    assert_eq!(users[0]["profile_picture_id"], Value::Null);
    assert_eq!(users[1]["profile_picture_id"], picture_id);
    let recipients = get(&mut adas_browser, "/api/conversations/recipients").await;
    assert_eq!(recipients[0]["profile_picture_id"], picture_id);

    // A Conversation that he starts
    let recommended = remys_browser
        .post(
            "/api/conversations",
            json!({ "content_id": adelie, "recipient_ids": [ada.id], "text": "Watch it" }),
        )
        .await;
    let conversation_path = format!(
        "/api/conversations/{}",
        recommended.body["id"].as_str().unwrap()
    );
    let inbox = get(&mut adas_browser, "/api/conversations").await;
    let conversation = get(&mut adas_browser, &conversation_path).await;
    let posted = remys_browser
        .post(
            &format!("{conversation_path}/messages"),
            json!({ "text": "Did you?" }),
        )
        .await;
    for author in [
        &inbox[0]["recommendation"]["author"],
        &inbox[0]["last_message"]["author"],
        &conversation["messages"][0]["author"],
        &posted.body["author"],
    ] {
        assert_eq!(author["profile_picture_id"], picture_id);
    }
    for participants in [&inbox[0]["participants"], &conversation["participants"]] {
        assert_eq!(participants[0]["profile_picture_id"], Value::Null);
        assert_eq!(participants[1]["profile_picture_id"], picture_id);
    }

    // A Playlist that he shares, with a Content he added
    let created = remys_browser
        .post("/api/playlists", json!({ "name": "Weekend" }))
        .await;
    let playlist_path = format!("/api/playlists/{}", created.body["id"].as_str().unwrap());
    remys_browser
        .put(&format!("{playlist_path}/items/{adelie}"), json!(null))
        .await;
    remys_browser
        .put(
            &format!("{playlist_path}/access"),
            json!([{ "user_id": ada.id, "access": "view" }]),
        )
        .await;
    let playlists = get(&mut adas_browser, "/api/playlists").await;
    assert_eq!(
        playlists["shared"][0]["owner"]["profile_picture_id"],
        picture_id
    );
    let items = get(&mut adas_browser, &format!("{playlist_path}/items")).await;
    assert_eq!(
        items["items"][0]["added_by"]["profile_picture_id"],
        picture_id
    );
    let for_you = get(&mut adas_browser, "/api/for-you").await;
    assert_eq!(for_you[0]["owner"]["profile_picture_id"], picture_id);
    assert_eq!(
        for_you[1]["recommended_by"]["profile_picture_id"],
        picture_id
    );

    // A Playlist shared with him
    let created = adas_browser
        .post("/api/playlists", json!({ "name": "Classics" }))
        .await;
    let access_path = format!(
        "/api/playlists/{}/access",
        created.body["id"].as_str().unwrap()
    );
    adas_browser
        .put(
            &access_path,
            json!([{ "user_id": remy.id, "access": "view" }]),
        )
        .await;
    let access = get(&mut adas_browser, &access_path).await;
    assert_eq!(access[0]["user"]["profile_picture_id"], picture_id);
    let playlists = get(&mut remys_browser, "/api/playlists").await;
    assert_eq!(
        playlists["shared"][0]["shared_with"][0]["user"]["profile_picture_id"],
        picture_id
    );

    // The Watchers of what he watched
    let media_ids = support::media_ids(&db, adelie).await;
    support::set_release_date(&db, media_ids[0], "2003-10-08").await;
    let watched = remys_browser
        .put(
            &format!("/api/contents/{adelie}/watched"),
            json!({ "is_watched": true, "scope": { "kind": "media", "media_id": media_ids[0] } }),
        )
        .await;
    assert_eq!(watched.status, StatusCode::NO_CONTENT, "{watched:?}");
    let watchers = get(
        &mut adas_browser,
        &format!("/api/contents/{adelie}/watchers"),
    )
    .await;
    assert_eq!(watchers[0]["user"]["profile_picture_id"], picture_id);

    // What he's watching now, and finished
    let media_id = support::add_to_library(&db, adelie).await;
    let media_file_id = support::media_file_of(&db, media_id).await;
    let played = support::play(&mut remys_browser, support::PHONE, media_file_id).await;
    let screen_token = support::screen_token(&played);
    for second in [60.0, 7_000.0] {
        support::save_position(&mut remys_browser, screen_token, media_file_id, second).await;
    }
    let _screen = support::watch(&context, &remy, media_file_id).await;
    let watching_now = get(&mut adas_browser, "/api/watching-now").await;
    assert_eq!(watching_now[0]["user"]["profile_picture_id"], picture_id);
    let feed = get(&mut adas_browser, "/api/activity-feed").await;
    assert_eq!(feed["entries"][0]["user"]["profile_picture_id"], picture_id);
}
