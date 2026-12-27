use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sqlx::PgPool;
use watch_club::db::Pool;
use watch_club::domain::accounts::{
    sessions::{self, SessionToken, SignInError},
    users::{CurrentUser, UserId},
};
use watch_club_test_macros::database_test;

use crate::support::{self, BCRYPT_2A_HASH, BCRYPT_2B_HASH, PASSWORD};

/// Signs the User in with `PASSWORD`, and returns the token of the session it starts.
async fn new_session(db: &Pool, user: &CurrentUser) -> SessionToken {
    let (_, token) = sessions::sign_in(
        &support::app_context(db).await,
        &user.username,
        PASSWORD.into(),
    )
    .await
    .unwrap();
    token
}

mod sign_in {
    use super::*;

    #[database_test]
    async fn signs_in_the_user_with_this_password(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "ada").await;
        let password_hash = support::saved_password_hash(&db, user.id).await;

        let (signed_in, token) =
            sessions::sign_in(&support::app_context(&db).await, " ada ", PASSWORD.into())
                .await
                .unwrap();

        assert_eq!(signed_in, user);
        assert_eq!(
            support::saved_password_hash(&db, user.id).await,
            password_hash
        );
        let current_user = sessions::get_current_user(&db, &token).await.unwrap();
        assert_eq!(current_user, Some(user));
    }

    #[database_test]
    async fn gives_each_device_its_own_token(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "ada").await;

        let phone = new_session(&db, &user).await;
        let laptop = new_session(&db, &user).await;

        assert_ne!(phone.encode(), laptop.encode());
    }

    #[database_test]
    async fn fails_for_a_wrong_password(db: PgPool) {
        let db = watch_club::db::instrument(db);
        support::create_user(&db, "ada").await;

        let signed_in = sessions::sign_in(
            &support::app_context(&db).await,
            "ada",
            "wrong password".into(),
        )
        .await;

        assert!(
            matches!(signed_in, Err(SignInError::WrongCredentials)),
            "{signed_in:?}"
        );
    }

    #[database_test]
    async fn fails_for_an_unknown_username(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let signed_in =
            sessions::sign_in(&support::app_context(&db).await, "ada", PASSWORD.into()).await;

        assert!(
            matches!(signed_in, Err(SignInError::WrongCredentials)),
            "{signed_in:?}"
        );
    }
}

mod sign_in_with_a_bcrypt_hash {
    use super::*;

    /// Creates the User `ada`, whose password has this hash.
    async fn create_user_with_hash(db: &Pool, password_hash: &str) -> CurrentUser {
        let user = support::create_user(db, "ada").await;
        support::set_password_hash(db, user.id, password_hash).await;
        user
    }

    /// Signs `ada` in with the password.
    async fn sign_in(db: &Pool, password: &str) -> Result<(), SignInError> {
        sessions::sign_in(&support::app_context(db).await, "ada", password.into())
            .await
            .map(|_| ())
    }

    #[database_test]
    async fn replaces_it_with_an_argon2_hash_of_the_same_password(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "ada").await;

        for bcrypt_hash in [BCRYPT_2A_HASH, BCRYPT_2B_HASH] {
            support::set_password_hash(&db, user.id, bcrypt_hash).await;

            sign_in(&db, PASSWORD).await.unwrap();

            let new_hash = support::saved_password_hash(&db, user.id).await;
            assert!(new_hash.starts_with("$argon2"), "{new_hash}");
            sign_in(&db, PASSWORD).await.unwrap();
            assert_eq!(support::saved_password_hash(&db, user.id).await, new_hash);
        }
    }

    #[database_test]
    async fn accepts_a_password_over_72_bytes(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "ada").await;
        let long_password = ["long password"; 6].join(" ");

        // Made by `bcrypt_elixir` too
        for bcrypt_hash in [
            "$2a$04$uFLK0conXCiS3tC2sd0lFOByEfvQBCXA3T78az38Ar7tbXjU/bJnq",
            "$2b$04$5BaRpT6WVQrSsO.wy.lQqOEJGRUZySsxn0DYzShyp3BP/onXKo3vu",
        ] {
            support::set_password_hash(&db, user.id, bcrypt_hash).await;

            sign_in(&db, &long_password).await.unwrap();
            sign_in(&db, &long_password).await.unwrap();
        }
    }

    #[database_test]
    async fn refuses_a_space_around_the_password_and_keeps_the_hash(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = create_user_with_hash(&db, BCRYPT_2B_HASH).await;

        for password in [format!(" {PASSWORD}"), format!("{PASSWORD} ")] {
            let signed_in = sign_in(&db, &password).await;

            assert!(
                matches!(signed_in, Err(SignInError::WrongCredentials)),
                "{signed_in:?}"
            );
            assert_eq!(
                support::saved_password_hash(&db, user.id).await,
                BCRYPT_2B_HASH
            );
        }
    }

    #[database_test]
    async fn keeps_it_for_a_wrong_password(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = create_user_with_hash(&db, BCRYPT_2B_HASH).await;

        let signed_in = sign_in(&db, "wrong password").await;

        assert!(
            matches!(signed_in, Err(SignInError::WrongCredentials)),
            "{signed_in:?}"
        );
        assert_eq!(
            support::saved_password_hash(&db, user.id).await,
            BCRYPT_2B_HASH
        );
    }

    #[database_test]
    async fn never_overwrites_a_password_changed_meanwhile(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = create_user_with_hash(&db, BCRYPT_2B_HASH).await;
        let changed_hash = password_auth::generate_hash("new password");
        let mut transaction = db.begin().await.unwrap();
        sqlx::query!(
            "UPDATE users SET password_hash = $2 WHERE id = $1",
            user.id as UserId,
            changed_hash,
        )
        .execute(&mut transaction)
        .await
        .unwrap();

        // The sign-in checks the old password, then waits for the change to save its new hash
        let (signed_in, ()) = tokio::join!(sign_in(&db, PASSWORD), async {
            support::wait_for_a_blocked_query(&db).await;
            transaction.commit().await.unwrap();
        });

        signed_in.unwrap();
        assert_eq!(
            support::saved_password_hash(&db, user.id).await,
            changed_hash
        );
    }

    #[database_test]
    async fn signs_in_even_when_the_new_hash_is_not_saved(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = create_user_with_hash(&db, BCRYPT_2B_HASH).await;
        sqlx::query("ALTER TABLE users ADD CHECK (password_hash LIKE '$2%')")
            .execute(&db)
            .await
            .unwrap();

        sign_in(&db, PASSWORD).await.unwrap();

        assert_eq!(
            support::saved_password_hash(&db, user.id).await,
            BCRYPT_2B_HASH
        );
    }
}

mod session_token {
    use super::*;

    #[test]
    fn decode_rejects_text_that_is_not_a_token() {
        assert!(SessionToken::decode("").is_none());
        assert!(SessionToken::decode("not base64!").is_none());
        assert!(SessionToken::decode(&URL_SAFE_NO_PAD.encode([0; 31])).is_none());
        assert!(SessionToken::decode(&URL_SAFE_NO_PAD.encode([0; 33])).is_none());
    }

    #[test]
    fn debug_hides_the_token() {
        let text = URL_SAFE_NO_PAD.encode([7; 32]);
        let token = SessionToken::decode(&text).unwrap();

        let debug = format!("{token:?}");
        // Neither as text nor as its bytes, which are all 7s
        assert!(!debug.contains(&text) && !debug.contains('7'));
    }
}

mod get_current_user {
    use super::*;

    #[database_test]
    async fn is_none_for_a_token_that_never_signed_in(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let token = SessionToken::decode(&"A".repeat(43)).unwrap();

        let signed_in = sessions::get_current_user(&db, &token).await.unwrap();

        assert_eq!(signed_in, None);
    }

    #[database_test]
    async fn is_none_once_the_session_expired(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "ada").await;
        let token = new_session(&db, &user).await;
        support::expire_sessions(&db, user.id).await;

        let signed_in = sessions::get_current_user(&db, &token).await.unwrap();

        assert_eq!(signed_in, None);
    }
}

mod sign_out {
    use super::*;

    #[database_test]
    async fn signs_out_this_device_only(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let user = support::create_user(&db, "ada").await;
        let phone = new_session(&db, &user).await;
        let laptop = new_session(&db, &user).await;

        sessions::sign_out(&support::app_context(&db).await, &phone)
            .await
            .unwrap();

        assert_eq!(sessions::get_current_user(&db, &phone).await.unwrap(), None);
        assert_eq!(
            sessions::get_current_user(&db, &laptop).await.unwrap(),
            Some(user)
        );
    }
}

mod delete_expired {
    use super::*;

    #[database_test]
    async fn deletes_only_the_expired_sessions(db: PgPool) {
        let db = watch_club::db::instrument(db);
        let ada = support::create_user(&db, "ada").await;
        let bob = support::create_user(&db, "bob").await;
        new_session(&db, &ada).await;
        new_session(&db, &ada).await;
        let bobs = new_session(&db, &bob).await;
        support::expire_sessions(&db, ada.id).await;

        let deleted = sessions::delete_expired(&support::app_context(&db).await)
            .await
            .unwrap();

        assert_eq!(deleted, 2);
        let left = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM sessions"#)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(left, 1);
        assert_eq!(
            sessions::get_current_user(&db, &bobs).await.unwrap(),
            Some(bob)
        );
    }
}
