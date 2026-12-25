use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use watch_club::{
    db::Pool,
    domain::{
        accounts::users::{self, CurrentUser},
        contents::{ContentId, ContentType},
        conversations::{self, MessageText},
        playlists::{self, PlaylistAccess, PlaylistId, PlaylistName},
        requests,
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client};

async fn create_movie(db: &Pool, tmdb_id: &str, title: &str) -> ContentId {
    support::create_content(db, ContentType::Movie, tmdb_id, title, None).await
}

/// Has the User request the Content, and a Source download it, which completes the Content Request.
async fn complete_request(db: &Pool, user: &CurrentUser, content_id: ContentId) {
    let context = support::app_context(db).await;
    requests::request_content(&context, user.id, content_id)
        .await
        .unwrap();
    support::add_to_library(db, content_id).await;
    support::finish_download(db, content_id).await;
    requests::sync_content_requests_with_sources(&context)
        .await
        .unwrap();
}

/// Creates a Playlist, which its owner shares with the User.
async fn share_playlist(
    db: &Pool,
    owner: &CurrentUser,
    user: &CurrentUser,
    name: &str,
) -> PlaylistId {
    let playlist_id = playlists::create(db, owner.id, PlaylistName::parse(name).unwrap())
        .await
        .unwrap();
    playlists::share(db, owner.id, playlist_id, [(user.id, PlaylistAccess::View)])
        .await
        .unwrap();
    playlist_id
}

/// Returns what the API answers for the User's For You.
async fn for_you(db: &Pool, user: &CurrentUser) -> Value {
    let mut browser = Client::new(db).await;
    browser.sign_in(user).await;
    let response = browser.get("/api/for-you").await;
    assert_eq!(response.status, StatusCode::OK, "{response:?}");
    response.body
}

/// Returns the title or the name of each item of the User's For You, in order.
async fn titles(db: &Pool, user: &CurrentUser) -> Vec<String> {
    let items = for_you(db, user).await;
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let title = match item["kind"].as_str().unwrap() {
                "completed_request" => &item["content"]["title"],
                "shared_playlist" => &item["name"],
                _ => &item["title"],
            };
            title.as_str().unwrap().to_owned()
        })
        .collect()
}

#[database_test]
async fn mixes_the_three_kinds_the_newest_first_whatever_the_replies(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let adelie = create_movie(&db, "9000001", "Adélie").await;
    let brambles = create_movie(&db, "9000006", "Brambles").await;
    let poster = json!([{ "url": "https://example.com/adelie.jpg", "width": 300, "height": 450 }]);
    sqlx::query!(
        "UPDATE content_localizations SET poster = $2 WHERE content_id = $1",
        adelie as ContentId,
        poster,
    )
    .execute(&db)
    .await
    .unwrap();

    let conversation_id =
        support::recommend_content(&db, &remy, adelie, &[&ada], Some("Watch it!")).await;
    complete_request(&db, &ada, brambles).await;
    let playlist_id = share_playlist(&db, &remy, &ada, "Weekend").await;
    playlists::add_content(&db, remy.id, playlist_id, adelie)
        .await
        .unwrap();
    conversations::post_message(
        &support::app_context(&db).await,
        remy.id,
        conversation_id,
        MessageText::parse("Did you?").unwrap(),
    )
    .await
    .unwrap();

    let mut items = for_you(&db, &ada).await;

    // The times come from the database, so only their presence shows here
    for (item, time) in items.as_array_mut().unwrap().iter_mut().zip([
        "shared_at",
        "completed_at",
        "recommended_at",
    ]) {
        let time = item.as_object_mut().unwrap().remove(time).unwrap();
        assert!(time.is_string(), "{time}");
    }
    assert_eq!(
        items,
        json!([
            {
                "kind": "shared_playlist",
                "id": playlist_id,
                "name": "Weekend",
                "owner": { "id": remy.id, "username": "remy", "profile_picture_id": null },
                "poster": poster,
                "content_counts": [{ "content_type": "movie", "count": 1 }],
            },
            {
                "kind": "completed_request",
                "content": {
                    "id": brambles,
                    "content_type": "movie",
                    "external_id": "9000006",
                    "title": "Brambles",
                    "poster": null,
                },
            },
            {
                "kind": "recommendation",
                "conversation_id": conversation_id,
                "title": "Adélie",
                "poster": poster,
                "recommended_by": { "id": remy.id, "username": "remy", "profile_picture_id": null },
                "text": "Watch it!",
            },
        ])
    );
}

#[database_test]
async fn keeps_the_5_latest(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let adelie = create_movie(&db, "9000001", "Adélie").await;

    support::recommend_content(&db, &remy, adelie, &[&ada], None).await;
    for name in ["One", "Two", "Three"] {
        share_playlist(&db, &remy, &ada, name).await;
    }
    let brambles = create_movie(&db, "9000006", "Brambles").await;
    complete_request(&db, &ada, brambles).await;
    support::recommend_content(&db, &remy, brambles, &[&ada], None).await;

    assert_eq!(
        titles(&db, &ada).await,
        ["Brambles", "Brambles", "Three", "Two", "One"]
    );
}

#[database_test]
async fn leaves_out_the_users_own_and_what_was_addressed_to_others(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let lea = support::create_user(&db, "lea").await;
    let adelie = create_movie(&db, "9000001", "Adélie").await;

    support::recommend_content(&db, &ada, adelie, &[&remy], None).await;
    support::recommend_content(&db, &remy, adelie, &[&lea], None).await;
    complete_request(&db, &remy, adelie).await;
    share_playlist(&db, &ada, &remy, "Ada's").await;
    share_playlist(&db, &remy, &lea, "Remy's").await;

    assert_eq!(for_you(&db, &ada).await, json!([]));
}

#[database_test]
async fn leaves_out_the_requests_on_the_way_or_whose_content_left_the_library(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let adelie = create_movie(&db, "9000001", "Adélie").await;
    let brambles = create_movie(&db, "9000006", "Brambles").await;

    requests::request_content(&support::app_context(&db).await, ada.id, adelie)
        .await
        .unwrap();
    complete_request(&db, &ada, brambles).await;
    let while_in_library = titles(&db, &ada).await;
    sqlx::query!("DELETE FROM media_files")
        .execute(&db)
        .await
        .unwrap();

    assert_eq!(while_in_library, ["Brambles"]);
    assert_eq!(for_you(&db, &ada).await, json!([]));
}

#[database_test]
async fn keeps_the_recommendation_of_a_deleted_user(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let ada = support::create_user(&db, "ada").await;
    let remy = support::create_user(&db, "remy").await;
    let adelie = create_movie(&db, "9000001", "Adélie").await;
    support::recommend_content(&db, &remy, adelie, &[&ada], None).await;

    users::delete(&support::app_context(&db).await, remy.id)
        .await
        .unwrap();

    let items = for_you(&db, &ada).await;
    assert_eq!(items[0]["title"], "Adélie");
    assert_eq!(items[0]["recommended_by"], Value::Null);
}

#[database_test]
async fn refuses_requests_without_a_session(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let response = Client::new(&db).await.get("/api/for-you").await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
}
