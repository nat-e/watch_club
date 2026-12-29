use sqlx::PgPool;
use watch_club::domain::accounts::app_sign_in_links::{self, AppSignInError};
use watch_club_test_macros::database_test;

use crate::support;

#[database_test]
async fn a_link_works_once_even_for_two_requests_at_once(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let user = support::create_user(&db, "ada").await;
    let token = support::create_app_sign_in_link(&db, user.id).await;
    let context = support::app_context(&db).await;

    let (first, second) = tokio::join!(
        app_sign_in_links::sign_in(&context, &token),
        app_sign_in_links::sign_in(&context, &token),
    );

    let refused = [&first, &second]
        .into_iter()
        .filter(|signed_in| matches!(signed_in, Err(AppSignInError::LinkNoLongerWorks)))
        .count();
    assert!(first.is_ok() || second.is_ok(), "{first:?} {second:?}");
    assert_eq!(refused, 1, "{first:?} {second:?}");
}
