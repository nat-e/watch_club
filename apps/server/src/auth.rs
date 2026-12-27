//! Finds the signed-in User of an API request from its session token. Browsers send the token in
//! the `session` cookie, which this module sets and clears; the mobile apps send it in an
//! `Authorization: Bearer` header.
//!
//! Players send neither with the files of a stream, nor does a phone's browser with a download, so
//! their URLs carry a stream token instead: the session's ID and the Media File's, sealed with the
//! Instance's encryption key.
//!
//! A Screen, such as a Player or a Chromecast, has a token of its own for the few requests it makes as
//! one, which seals a `ScreenTicket`. Those requests never read the cookie, so any origin can send
//! them, such as the page that Google Cast opens on a TV. No other request takes the token.

use std::{convert::Infallible, future};

use axum::{
    extract::{FromRef, FromRequestParts, OptionalFromRequestParts, Path},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use axum_extra::{
    extract::{
        CookieJar, Query,
        cookie::{Cookie, SameSite},
    },
    headers::{Authorization, HeaderMapExt, authorization::Bearer},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;

use crate::{
    db::Pool,
    domain::{
        accounts::{
            sessions::{self, SESSION_LIFETIME, SessionId, SessionToken},
            users::CurrentUser,
        },
        library::media_files::MediaFileId,
        playback_sessions::ScreenTicket,
    },
    error::ApiError,
    utils::encryption::{EncryptionKey, SealedAs},
};

pub(crate) const SESSION_COOKIE: &str = "session";

/// Lets endpoints take an `Option<SessionToken>` argument: the request's session token, or None
/// when it has none. For endpoints that need the token rather than the User, such as sign-out.
impl<S: Send + Sync> OptionalFromRequestParts<S> for SessionToken {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Option<Self>, Infallible>> + Send {
        future::ready(Ok(request_session_token(parts)))
    }
}

/// Returns the request's session token: the mobile apps' in the `Authorization` header, or the
/// browser's in the session cookie.
fn request_session_token(parts: &Parts) -> Option<SessionToken> {
    match parts.headers.typed_get::<Authorization<Bearer>>() {
        Some(authorization) => SessionToken::decode(authorization.token()),
        None => CookieJar::from_headers(&parts.headers)
            .get(SESSION_COOKIE)
            .and_then(|cookie| SessionToken::decode(cookie.value())),
    }
}

/// The signed-in User and the session that keeps them signed in, for the endpoints that act on
/// the session itself, such as keeping it while signing out the User's other devices. Requests
/// without a valid session fail with a 401.
pub(crate) struct CurrentSession {
    pub(crate) user: CurrentUser,
    pub(crate) token: SessionToken,
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentSession
where
    Pool: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let Some(token) = request_session_token(parts) else {
            return Err(ApiError::Unauthorized.into_response());
        };
        let user = sessions::get_current_user(&Pool::from_ref(state), &token)
            .await
            .map_err(|error| ApiError::from(error).into_response())?;
        let user = user.ok_or_else(|| ApiError::Unauthorized.into_response())?;
        Ok(Self { user, token })
    }
}

/// Lets endpoints take a `CurrentUser` argument: the signed-in User, for the endpoints that need
/// one. Requests without a valid session fail with a 401.
impl<S: Send + Sync> FromRequestParts<S> for CurrentUser
where
    Pool: FromRef<S>,
{
    // The response of an `ApiError`, which is private to the crate unlike `CurrentUser`
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let session = CurrentSession::from_request_parts(parts, state).await?;
        Ok(session.user)
    }
}

/// Proof that the Instance Administrator signed the request, with their User: endpoints only they
/// can call take it as an argument. Requests without a valid session fail with a 401, and other
/// Users' with a 403. Their `security` names the `instance_administrator` role, so that their
/// description lists the 403.
pub(crate) struct InstanceAdministrator(pub(crate) CurrentUser);

impl<S: Send + Sync> FromRequestParts<S> for InstanceAdministrator
where
    Pool: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let current_user = CurrentUser::from_request_parts(parts, state).await?;
        if !current_user.is_instance_administrator {
            return Err(ApiError::Forbidden.into_response());
        }
        Ok(Self(current_user))
    }
}

/// Returns a stream token for the session and the Media File: their IDs, sealed with the
/// encryption key, which every player, `AirPlay`, Chromecast and browser can send in a URL.
pub(crate) fn mint_stream_token(
    key: &EncryptionKey,
    session_id: SessionId,
    media_file_id: MediaFileId,
) -> String {
    let mut ids = Vec::with_capacity(SessionId::BYTES + 16);
    ids.extend_from_slice(session_id.as_bytes());
    ids.extend_from_slice(media_file_id.as_bytes());
    URL_SAFE_NO_PAD.encode(key.seal(SealedAs::StreamToken, &ids))
}

/// A request for a Media File's stream or its download, which carries its token in its query string
/// rather than a cookie or a header: the signed-in User it was minted for, the Media File it asks for, and the token itself, which
/// the playlists write into the URLs they answer with.
///
/// A request without a token, or whose path names no Media File, fails with the API's 400, as any
/// malformed request does. One whose token isn't the Media File's, or whose session ended, fails
/// with a 401.
pub(crate) struct StreamRequest {
    pub(crate) user: CurrentUser,
    pub(crate) media_file_id: MediaFileId,
    pub(crate) token: String,
}

impl<S: Send + Sync> FromRequestParts<S> for StreamRequest
where
    Pool: FromRef<S>,
    EncryptionKey: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        // Players and browsers show their own error, so a token a stream request can't be served
        // with answers without a body
        let unauthorized = || StatusCode::UNAUTHORIZED.into_response();

        let query = Query::<StreamTokenQuery>::from_request_parts(parts, state)
            .await
            .map_err(|rejection| ApiError::from(rejection).into_response())?;
        let path = <Path<StreamMediaFile> as FromRequestParts<S>>::from_request_parts(parts, state)
            .await
            .map_err(|rejection| ApiError::from(rejection).into_response())?;
        let key = EncryptionKey::from_ref(state);
        let (session_id, media_file_id) =
            read_stream_token(&key, &query.token).ok_or_else(unauthorized)?;
        if media_file_id != path.media_file_id {
            return Err(unauthorized());
        }

        let user = sessions::get_current_user_by_id(&Pool::from_ref(state), &session_id)
            .await
            .map_err(|error| ApiError::from(error).into_response())?;
        let user = user.ok_or_else(unauthorized)?;
        Ok(Self {
            user,
            media_file_id,
            token: query.0.token,
        })
    }
}

/// The token that a stream request carries, which its URL came with.
#[derive(Deserialize)]
struct StreamTokenQuery {
    token: String,
}

/// The Media File a stream request asks for, which its path names first.
#[derive(Deserialize)]
struct StreamMediaFile {
    media_file_id: MediaFileId,
}

/// Returns the session and the Media File that a stream token was minted for, or None when another
/// key sealed it, or nothing did.
fn read_stream_token(key: &EncryptionKey, token: &str) -> Option<(SessionId, MediaFileId)> {
    let sealed = URL_SAFE_NO_PAD.decode(token).ok()?;
    let ids = key.open(SealedAs::StreamToken, &sealed).ok()?;
    let (session_id, media_file_id) = ids.split_at_checked(SessionId::BYTES)?;
    Some((
        SessionId::from_bytes(session_id.try_into().ok()?),
        MediaFileId::from_bytes(media_file_id.try_into().ok()?),
    ))
}

/// A request of a Screen, which its Screen token signs in the `Authorization` header: the User it acts
/// for, and the Screen that the token was minted for.
///
/// A request without a valid token, or whose device signed out, fails with a 401.
pub(crate) struct ScreenRequest {
    pub(crate) user: CurrentUser,
    pub(crate) ticket: ScreenTicket,
}

impl<S: Send + Sync> FromRequestParts<S> for ScreenRequest
where
    Pool: FromRef<S>,
    EncryptionKey: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let unauthorized = || ApiError::Unauthorized.into_response();

        let authorization = parts
            .headers
            .typed_get::<Authorization<Bearer>>()
            .ok_or_else(unauthorized)?;
        let ticket = read_screen_token(&EncryptionKey::from_ref(state), authorization.token())
            .ok_or_else(unauthorized)?;
        let user = sessions::get_current_user_by_id(&Pool::from_ref(state), &ticket.session_id)
            .await
            .map_err(|error| ApiError::from(error).into_response())?
            .ok_or_else(unauthorized)?;
        Ok(Self { user, ticket })
    }
}

/// Returns a Screen token, which holds the ticket sealed with the encryption key.
pub(crate) fn mint_screen_token(key: &EncryptionKey, ticket: &ScreenTicket) -> String {
    let ticket = serde_json::to_vec(ticket).expect("a ticket is JSON");
    URL_SAFE_NO_PAD.encode(key.seal(SealedAs::ScreenToken, &ticket))
}

/// Returns the ticket that a Screen token holds, or None when another key sealed it, or nothing did.
pub(crate) fn read_screen_token(key: &EncryptionKey, token: &str) -> Option<ScreenTicket> {
    let sealed = URL_SAFE_NO_PAD.decode(token).ok()?;
    let ticket = key.open(SealedAs::ScreenToken, &sealed).ok()?;
    serde_json::from_slice(&ticket).ok()
}

/// The browser's session cookie, which keeps it signed in. Scripts can't read it, and other
/// sites can't make the browser send it.
pub(crate) struct SessionCookie {
    jar: CookieJar,
    secure: bool,
}

impl<S: Send + Sync> FromRequestParts<S> for SessionCookie {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Infallible>> + Send {
        // Behind a reverse proxy that serves HTTPS. Clients can fake the header, but it only
        // changes their own cookie
        let secure = parts
            .headers
            .get("x-forwarded-proto")
            .is_some_and(|proto| proto == "https");
        future::ready(Ok(Self {
            jar: CookieJar::from_headers(&parts.headers),
            secure,
        }))
    }
}

impl SessionCookie {
    /// Keeps the browser signed in with the token for the session's lifetime.
    pub(crate) fn set(self, token: &SessionToken) -> CookieJar {
        let max_age = time::Duration::seconds(SESSION_LIFETIME.as_secs());
        let cookie = Cookie::build((SESSION_COOKIE, token.encode()))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Strict)
            .secure(self.secure)
            .max_age(max_age);
        self.jar.add(cookie)
    }

    pub(crate) fn remove(self) -> CookieJar {
        self.jar.remove(Cookie::build(SESSION_COOKIE).path("/"))
    }
}
