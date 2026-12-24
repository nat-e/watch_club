use sqlx::PgPool;
use watch_club::domain::accounts::instance_name::{self, InstanceName};
use watch_club_test_macros::database_test;

use crate::support;

#[database_test]
async fn the_database_refuses_a_second_row(db: PgPool) {
    for is_singleton in [true, false] {
        let inserted = sqlx::query!(
            "INSERT INTO instance_settings (is_singleton, name) VALUES ($1, 'Second')",
            is_singleton,
        )
        .execute(&db)
        .await;

        assert!(
            matches!(inserted, Err(sqlx::Error::Database(_))),
            "{inserted:?}"
        );
    }
}

#[database_test]
async fn fails_when_the_row_is_missing(db: PgPool) {
    let db = watch_club::db::instrument(db);
    sqlx::query!("DELETE FROM instance_settings")
        .execute(&db)
        .await
        .unwrap();
    let context = support::app_context(&db).await;

    let name = InstanceName::parse("Movie Night").unwrap();
    assert!(instance_name::change(&context, name).await.is_err());
    assert!(instance_name::get(&db).await.is_err());
}
