//! App Sign-In Links, which sign a User in to the mobile app without their password. The User creates
//! one for themselves in the web app, and opens it on their phone.
//!
//! A link works once. A new password also cancels it, see `users::change_password` and
//! `users::reset_password`.

use anyhow::Context;
use jiff::SignedDuration;
use secrecy::SecretString;
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use super::{
    sessions::{self, SessionToken},
    token::SecretToken,
    users::{CurrentUser, UserId, UserRow},
};
use crate::{AppContext, db::Pool};

/// The time an App Sign-In Link works for, from its creation: enough to install the app first.
const LINK_LIFETIME: SignedDuration = SignedDuration::from_mins(30);

/// Creates the User's App Sign-In Link, which replaces their last one, and returns its token.
#[tracing::instrument(skip_all, fields(user.id = %user_id))]
pub async fn create(context: &AppContext, user_id: UserId) -> anyhow::Result<SecretString> {
    let db = &context.db;
    let token = SecretToken::random().context("failed to generate an App Sign-In Link's token")?;
    // The database's clock, which signing in checks the expiry against
    sqlx::query!(
        r#"
        INSERT INTO app_sign_in_links (user_id, token_hash, expires_at)
        VALUES ($1, $2, now() + make_interval(secs => $3))
        ON CONFLICT (user_id) DO UPDATE
        SET token_hash = excluded.token_hash, expires_at = excluded.expires_at
        "#,
        user_id as UserId,
        &token.hash(),
        LINK_LIFETIME.as_secs_f64(),
    )
    .with_operation("INSERT", "app_sign_in_links")
    .execute(db)
    .await
    .context("failed to create an App Sign-In Link")?;

    tracing::event!(
        name: "accounts.app_sign_in_link.created",
        Level::INFO,
        "created an App Sign-In Link",
    );
    Ok(token.encode().into())
}

/// Returns the username of the User that the link with this token signs in, or None when it no longer
/// works: it expired, was used, replaced or cancelled, or never existed. The link still works after.
#[tracing::instrument(skip_all)]
pub async fn username(db: &Pool, token: &str) -> anyhow::Result<Option<String>> {
    let Some(token) = SecretToken::decode(token) else {
        return Ok(None);
    };
    let username = sqlx::query_scalar!(
        r#"
        SELECT u.username
        FROM app_sign_in_links l
        JOIN users u ON u.id = l.user_id
        WHERE l.token_hash = $1 AND l.expires_at > now()
        "#,
        &token.hash(),
    )
    .with_operation("SELECT", "app_sign_in_links")
    .fetch_optional(db)
    .await
    .context("failed to check an App Sign-In Link")?;
    Ok(username)
}

/// The reason an App Sign-In Link signed nobody in.
#[derive(Debug, thiserror::Error)]
pub enum AppSignInError {
    /// The link expired, was used, replaced or cancelled, or never existed
    #[error("the App Sign-In Link no longer works")]
    LinkNoLongerWorks,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Uses the link with this token, which then stops working, and signs its User in on a new device.
/// Returns them with their session token.
#[tracing::instrument(skip_all)]
pub async fn sign_in(
    context: &AppContext,
    token: &str,
) -> Result<(CurrentUser, SessionToken), AppSignInError> {
    let db = &context.db;
    let Some(token) = SecretToken::decode(token) else {
        return Err(AppSignInError::LinkNoLongerWorks);
    };

    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    // Deletes the link as it uses it, so that it works once, even for two requests at once
    let user = sqlx::query_as!(
        UserRow,
        r#"
        DELETE FROM app_sign_in_links l
        USING users u
        WHERE l.token_hash = $1 AND l.expires_at > now() AND u.id = l.user_id
        RETURNING u.id, u.username, u.profile_picture_id, u.locale, u.audio_language,
            u.subtitle_language, u.languages_without_subtitles, u.prefers_sdh,
            u.is_instance_administrator
        "#,
        &token.hash(),
    )
    .with_operation("DELETE", "app_sign_in_links")
    .fetch_optional(&mut transaction)
    .await
    .context("failed to use an App Sign-In Link")?
    .map(CurrentUser::from);
    let Some(user) = user else {
        return Err(AppSignInError::LinkNoLongerWorks);
    };

    let session_token = sessions::create(&mut transaction, user.id).await?;
    transaction
        .commit()
        .await
        .context("failed to sign in with an App Sign-In Link")?;

    tracing::event!(
        name: "accounts.sign_in.succeeded",
        Level::INFO,
        user.id = %user.id,
        user.name = user.username,
        "signed in with an App Sign-In Link",
    );
    Ok((user, session_token))
}
