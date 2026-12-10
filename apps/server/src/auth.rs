//! Finds the signed-in User of an API request from its session token. Browsers send the token in
//! the `session` cookie, which this module sets and clears; the mobile apps send it in an
//! `Authorization: Bearer` header.
//!
//! Players send neither with the files of a stream, so their URLs carry a stream token instead:
//! the session's ID and the Media File's, sealed with the Instance's encryption key.

use std::{convert::Infallible, future};

use axum::{
    extract::{FromRef, FromRequestParts, OptionalFromRequestParts, Query, RawPathParams},
    http::request::Parts,
    response::{IntoResponse, Response},
};
use axum_extra::{
    extract::{
        CookieJar,
        cookie::{Cookie, SameSite},
    },
    headers::{Authorization, HeaderMapExt, authorization::Bearer},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use secrecy::ExposeSecret;
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    db::Pool,
    domain::{
        accounts::{
            sessions::{self, SESSION_LIFETIME, SessionId, SessionToken},
            users::CurrentUser,
        },
        library::media_files::MediaFileId,
    },
    error::ApiError,
    utils::encryption::{EncryptedSecret, EncryptionKey},
};

pub(crate) const SESSION_COOKIE: &str = "session";

/// The path parameter that every stream request names its Media File by, which its token must
/// match
const MEDIA_FILE_PARAMETER: &str = "media_file_id";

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
/// encryption key, which every player, `AirPlay` and Chromecast can send in a URL.
pub(crate) fn mint_stream_token(
    key: &EncryptionKey,
    session: &SessionToken,
    media_file_id: MediaFileId,
) -> String {
    let sealed = key.encrypt(&format!("{}:{media_file_id}", session.id().encode()).into());
    URL_SAFE_NO_PAD.encode(sealed.as_bytes())
}

/// The signed-in User of a stream request, from the `token` of its query string, for the Media
/// File in its path. Requests without a valid token, or whose session ended, fail with a 401.
pub(crate) struct StreamUser(pub(crate) CurrentUser);

impl<S: Send + Sync> FromRequestParts<S> for StreamUser
where
    Pool: FromRef<S>,
    EncryptionKey: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let unauthorized = || ApiError::Unauthorized.into_response();

        let token = Query::<StreamTokenQuery>::from_request_parts(parts, state)
            .await
            .map_err(|_| unauthorized())?;
        let key = EncryptionKey::from_ref(state);
        let (session_id, media_file_id) =
            read_stream_token(&key, &token.token).ok_or_else(unauthorized)?;
        if request_media_file(parts, state).await != Some(media_file_id) {
            return Err(unauthorized());
        }

        let user = sessions::get_current_user_by_id(&Pool::from_ref(state), &session_id)
            .await
            .map_err(|error| ApiError::from(error).into_response())?;
        user.map(Self).ok_or_else(unauthorized)
    }
}

/// The token that a stream request carries, which its URL came with.
#[derive(Deserialize)]
struct StreamTokenQuery {
    token: String,
}

/// Returns the session and the Media File that a stream token was minted for, or None when another
/// key sealed it, or nothing did.
fn read_stream_token(key: &EncryptionKey, token: &str) -> Option<(SessionId, MediaFileId)> {
    let sealed = EncryptedSecret::from_bytes(URL_SAFE_NO_PAD.decode(token).ok()?);
    let opened = key.decrypt(&sealed).ok()?;
    let (session_id, media_file_id) = opened.expose_secret().split_once(':')?;
    Some((
        SessionId::decode(session_id)?,
        MediaFileId(media_file_id.parse::<Uuid>().ok()?),
    ))
}

/// Returns the Media File a stream request asks for, from its path.
async fn request_media_file<S: Send + Sync>(parts: &mut Parts, state: &S) -> Option<MediaFileId> {
    let parameters = RawPathParams::from_request_parts(parts, state).await.ok()?;
    let media_file_id = parameters
        .iter()
        .find(|(name, _)| *name == MEDIA_FILE_PARAMETER)?
        .1
        .parse::<Uuid>()
        .ok()?;
    Some(MediaFileId(media_file_id))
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
